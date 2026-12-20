//! The key of the body data and its sealing. The key is derived on the device
//! from the account password; the server only ever sees the sealed profile.
//! Neither key, password nor profile appear in any `Debug` output.

use std::fmt;

use argon2::Argon2;
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use chacha20poly1305::aead::{Aead, KeyInit, Payload};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use core_sync::content::{PROFILE_FORMAT, ProfileData};
use core_sync::text::normalize_password;
use core_track::BodyProfile;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::accounts::argon2;
use crate::{AppError, TransferError};

const SALT_LABEL: &[u8] = b"zerogrid.profile.salt.v1";
const MARK_LABEL: &[u8] = b"zerogrid.profile.mark.v1";
const AAD_LABEL: &[u8] = b"profile";
const NONCE_LEN: usize = 24;

/// The 32-byte key that seals the body data of one account.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct ProfileKey([u8; 32]);

impl fmt::Debug for ProfileKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ProfileKey(..)")
    }
}

impl ProfileKey {
    /// Argon2id of the normalised password, salted by the account.
    pub(crate) fn derive(user: Uuid, password: &str) -> Result<ProfileKey, AppError> {
        let password = normalize_password(password).ok_or(AppError::WrongPassword)?;
        let mut hasher = Sha256::new();
        hasher.update(SALT_LABEL);
        hasher.update(user.as_bytes());
        let salt = hasher.finalize();
        let mut key = [0u8; 32];
        let argon: Argon2<'_> = argon2()?;
        argon
            .hash_password_into(password.as_bytes(), &salt[..16], &mut key)
            .map_err(|_| TransferError::Internal)?;
        Ok(ProfileKey(key))
    }

    pub(crate) fn from_bytes(bytes: &[u8]) -> Option<ProfileKey> {
        Some(ProfileKey(bytes.try_into().ok()?))
    }

    pub(crate) fn bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// A short name of the key: 16 hex characters that do not reveal it.
    pub(crate) fn mark(&self) -> String {
        // HMAC takes any key length, so this never returns early.
        let Ok(mut mac) = <Hmac<Sha256> as KeyInit>::new_from_slice(&self.0) else {
            return String::new();
        };
        mac.update(MARK_LABEL);
        let tag = mac.finalize().into_bytes();
        tag[..8].iter().map(|b| format!("{b:02x}")).collect()
    }
}

/// Why a sealed profile could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum OpenError {
    /// Sealed with another key (e.g. before a password change).
    OtherKey,
    /// Not readable: changed, cut off or for another account.
    Damaged,
}

fn aad(user: Uuid, v: u32) -> Vec<u8> {
    let mut aad = Vec::with_capacity(AAD_LABEL.len() + 16 + 4);
    aad.extend_from_slice(AAD_LABEL);
    aad.extend_from_slice(user.as_bytes());
    aad.extend_from_slice(&v.to_le_bytes());
    aad
}

pub(crate) fn seal(
    key: &ProfileKey,
    user: Uuid,
    profile: &BodyProfile,
) -> Result<ProfileData, AppError> {
    let plain = serde_json::to_vec(profile).map_err(|_| TransferError::Internal)?;
    let mut nonce = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce).map_err(|_| TransferError::Internal)?;
    let cipher = XChaCha20Poly1305::new((&key.0).into());
    let ct = cipher
        .encrypt(
            &XNonce::from(nonce),
            Payload {
                msg: &plain,
                aad: &aad(user, PROFILE_FORMAT),
            },
        )
        .map_err(|_| TransferError::Internal)?;
    Ok(ProfileData {
        v: PROFILE_FORMAT,
        key: key.mark(),
        nonce: STANDARD.encode(nonce),
        ct: STANDARD.encode(ct),
    })
}

pub(crate) fn open(
    key: &ProfileKey,
    user: Uuid,
    data: &ProfileData,
) -> Result<BodyProfile, OpenError> {
    if data.key != key.mark() {
        return Err(OpenError::OtherKey);
    }
    let nonce: [u8; NONCE_LEN] = STANDARD
        .decode(&data.nonce)
        .ok()
        .and_then(|n| n.try_into().ok())
        .ok_or(OpenError::Damaged)?;
    let ct = STANDARD.decode(&data.ct).map_err(|_| OpenError::Damaged)?;
    let cipher = XChaCha20Poly1305::new((&key.0).into());
    let plain = cipher
        .decrypt(
            &XNonce::from(nonce),
            Payload {
                msg: &ct,
                aad: &aad(user, data.v),
            },
        )
        .map_err(|_| OpenError::Damaged)?;
    serde_json::from_slice(&plain).map_err(|_| OpenError::Damaged)
}

#[cfg(test)]
mod tests {
    use core_track::{Sex, WeightEntry};

    use super::*;

    fn user(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn profile() -> BodyProfile {
        let mut p = BodyProfile::new();
        p.sex = Sex::Female;
        p.birth_year = Some(1987);
        p.height_cm = Some(168.0);
        p.weights.push(WeightEntry {
            from_ms: 1_700_000_000_000,
            kg: 63.25,
            changed_ms: 1_700_000_000_000,
        });
        p
    }

    #[test]
    fn same_password_same_key() {
        let a = ProfileKey::derive(user(1), "correct horse").unwrap();
        let b = ProfileKey::derive(user(1), "correct horse").unwrap();
        assert_eq!(a.bytes(), b.bytes());
        assert_eq!(a.mark(), b.mark());
        assert_eq!(a.mark().len(), 16);
        assert!(a.mark().chars().all(|c| c.is_ascii_hexdigit()));
        assert_eq!(
            ProfileKey::from_bytes(a.bytes()).unwrap().bytes(),
            a.bytes()
        );
        assert!(ProfileKey::from_bytes(&[0u8; 5]).is_none());
    }

    #[test]
    fn other_user_other_key() {
        let a = ProfileKey::derive(user(1), "correct horse").unwrap();
        let b = ProfileKey::derive(user(2), "correct horse").unwrap();
        assert_ne!(a.bytes(), b.bytes());
    }

    #[test]
    fn other_password_other_key() {
        let a = ProfileKey::derive(user(1), "correct horse").unwrap();
        let b = ProfileKey::derive(user(1), "correct horsf").unwrap();
        assert_ne!(a.bytes(), b.bytes());
        assert_ne!(a.mark(), b.mark());
    }

    #[test]
    fn password_is_normalized_like_the_login() {
        let decomposed = ProfileKey::derive(user(1), "pa\u{0308}ssword1").unwrap();
        let composed = ProfileKey::derive(user(1), "p\u{00e4}ssword1").unwrap();
        assert_eq!(decomposed.bytes(), composed.bytes());
        assert!(ProfileKey::derive(user(1), "äöüäöüä").is_err());
    }

    #[test]
    fn seal_then_open_round_trips() {
        let key = ProfileKey::derive(user(1), "correct horse").unwrap();
        let sealed = seal(&key, user(1), &profile()).unwrap();
        assert_eq!(sealed.v, PROFILE_FORMAT);
        assert_eq!(sealed.key, key.mark());
        assert_eq!(open(&key, user(1), &sealed).unwrap(), profile());
    }

    #[test]
    fn two_seals_differ() {
        let key = ProfileKey::derive(user(1), "correct horse").unwrap();
        let a = seal(&key, user(1), &profile()).unwrap();
        let b = seal(&key, user(1), &profile()).unwrap();
        assert_ne!(a.nonce, b.nonce);
        assert_ne!(a.ct, b.ct);
    }

    #[test]
    fn open_with_other_key_says_other_key() {
        let key = ProfileKey::derive(user(1), "correct horse").unwrap();
        let other = ProfileKey::from_bytes(&[7u8; 32]).unwrap();
        let sealed = seal(&key, user(1), &profile()).unwrap();
        assert_eq!(
            open(&other, user(1), &sealed).unwrap_err(),
            OpenError::OtherKey
        );
    }

    #[test]
    fn open_for_other_user_is_damaged() {
        let key = ProfileKey::derive(user(1), "correct horse").unwrap();
        let sealed = seal(&key, user(1), &profile()).unwrap();
        assert_eq!(
            open(&key, user(2), &sealed).unwrap_err(),
            OpenError::Damaged
        );
    }

    #[test]
    fn changed_ciphertext_is_damaged() {
        let key = ProfileKey::derive(user(1), "correct horse").unwrap();
        let sealed = seal(&key, user(1), &profile()).unwrap();
        let mut raw = STANDARD.decode(&sealed.ct).unwrap();
        raw[0] ^= 1;
        let changed = ProfileData {
            ct: STANDARD.encode(raw),
            ..sealed.clone()
        };
        assert_eq!(
            open(&key, user(1), &changed).unwrap_err(),
            OpenError::Damaged
        );
        let broken = ProfileData {
            nonce: "not base64!".into(),
            ..sealed
        };
        assert_eq!(
            open(&key, user(1), &broken).unwrap_err(),
            OpenError::Damaged
        );
    }

    #[test]
    fn sealed_data_shows_nothing() {
        let key = ProfileKey::derive(user(1), "correct horse").unwrap();
        let sealed = seal(&key, user(1), &profile()).unwrap();
        // Nothing but the four fields of the envelope.
        let value = serde_json::to_value(&sealed).unwrap();
        let mut fields: Vec<&String> = value.as_object().unwrap().keys().collect();
        fields.sort();
        assert_eq!(fields, ["ct", "key", "nonce", "v"]);
        // The ciphertext holds none of the plain text (fragments long enough
        // that random bytes never match them by chance).
        let plain = serde_json::to_string(&profile()).unwrap();
        let ct = STANDARD.decode(&sealed.ct).unwrap();
        for fragment in ["\"birth_year\":1987", "\"height_cm\":168.0", "\"kg\":63.25"] {
            assert!(plain.contains(fragment), "{fragment}");
            assert!(
                !ct.windows(fragment.len()).any(|w| w == fragment.as_bytes()),
                "{fragment}"
            );
        }
        assert_eq!(ct.len(), plain.len() + 16);
    }

    #[test]
    fn key_debug_is_redacted() {
        let key = ProfileKey::from_bytes(&[9u8; 32]).unwrap();
        assert_eq!(format!("{key:?}"), "ProfileKey(..)");
    }
}
