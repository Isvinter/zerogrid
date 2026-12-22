//! Access to the relay (coturn) that carries the sound of a call. The server
//! and the relay share a secret; from it the server makes a user name with an
//! end and a password that fits only that name, as coturn's
//! `use-auth-secret` expects. The relay asks nobody whether they are right.

use std::io;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use core_sync::call::TurnAccess;
use ring::hmac;

use crate::config::Calls;

/// How long an access can be used.
const VALID_S: u32 = 7200;
/// Shortest accepted secret, in characters.
const MIN_SECRET_LEN: usize = 32;

/// Hands out access to the relay. Holds the secret, so it has no `Debug`.
pub(crate) struct Turn {
    url: String,
    key: hmac::Key,
}

impl Turn {
    /// Reads the secret of `calls.turn_secret_file`. The error names the
    /// file, never what is in it.
    pub(crate) fn load(calls: &Calls) -> io::Result<Turn> {
        let path = calls.turn_secret_file.display();
        let text = std::fs::read_to_string(&calls.turn_secret_file).map_err(|e| {
            io::Error::new(
                e.kind(),
                format!("cannot read the relay secret {path}: {e}"),
            )
        })?;
        let secret = text.trim();
        if secret.chars().count() < MIN_SECRET_LEN {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "the relay secret in {path} must have at least {MIN_SECRET_LEN} characters"
                ),
            ));
        }
        Ok(Turn::with_secret(&calls.turn_url, secret))
    }

    fn with_secret(url: &str, secret: &str) -> Turn {
        Turn {
            url: url.to_owned(),
            // The relay knows no other way than SHA-1 here.
            key: hmac::Key::new(hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY, secret.as_bytes()),
        }
    }

    /// An access that starts now and names no account.
    pub(crate) fn access(&self, now_s: i64) -> TurnAccess {
        let mut random = [0u8; 8];
        // It only tells accesses apart and protects nothing, so one without
        // randomness is as good.
        let _ = getrandom::fill(&mut random);
        let random: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let end = now_s.saturating_add(i64::from(VALID_S));
        let username = format!("{end}:{random}");
        TurnAccess {
            urls: vec![self.url.clone()],
            credential: self.password(&username),
            username,
            ttl_s: VALID_S,
        }
    }

    fn password(&self, username: &str) -> String {
        STANDARD.encode(hmac::sign(&self.key, username.as_bytes()))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    const URL: &str = "turn:192.0.2.1:3478?transport=udp";
    const SECRET: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn the_password_is_what_coturn_expects() {
        let turn = Turn::with_secret(URL, "testsecret");
        assert_eq!(
            turn.password("1797895880:versuch"),
            "yqwkG4MFSQXHpHFt0b0/cyhSUwo="
        );
        let access = turn.access(1_797_888_680);
        assert_eq!((access.urls, access.ttl_s), (vec![URL.to_string()], 7200));
        let random = access.username.strip_prefix("1797895880:").unwrap();
        assert_eq!(random.len(), 16);
        assert!(random.bytes().all(|b| b.is_ascii_hexdigit()));
        assert_eq!(access.credential, turn.password(&access.username));
        assert_ne!(turn.access(1_797_888_680).username, access.username);
    }

    #[test]
    fn a_missing_secret_stops_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("turn-secret");
        let calls = Calls {
            turn_url: URL.into(),
            turn_secret_file: file.clone(),
        };
        let refused = || Turn::load(&calls).err().unwrap().to_string();
        assert!(refused().contains("turn-secret"));
        // White space around it does not make it longer.
        std::fs::write(&file, format!("  {}   \n", &SECRET[1..])).unwrap();
        let reason = refused();
        assert!(reason.contains("turn-secret"), "{reason}");
        assert!(!reason.contains(&SECRET[1..8]), "{reason}");
        std::fs::write(&file, format!("{SECRET}\n")).unwrap();
        let turn = Turn::load(&calls).unwrap();
        assert_eq!(
            turn.password("1:a"),
            Turn::with_secret(URL, SECRET).password("1:a")
        );
    }
}
