//! The protocol between Trail and Base: the pairing code, the signatures and
//! the messages. Both sides use this module and nothing else of each other.

use std::fmt;

use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::TransferError;

/// Version of the protocol, in the pairing code and in [`Hello`].
pub const VERSION: u32 = 1;
/// Every request goes to a path below this one.
pub const PATH_PREFIX: &str = "/transfer/v1/";
/// Target of the only unsigned request.
pub const HELLO_TARGET: &str = "/transfer/v1/hello";
/// Target of the only signed request allowed before a device is paired.
pub const PAIR_TARGET: &str = "/transfer/v1/pair";

/// The kind of an upload that is a tour package.
pub const KIND_TOUR: &str = "tour";
/// The kind of an upload that is a flight.
pub const KIND_FLIGHT: &str = "flight";

/// Target of everything about the flight with this id.
pub fn flight_target(id: Uuid) -> String {
    format!("{PATH_PREFIX}flights/{id}")
}

pub const SESSION_HEADER: &str = "X-ZG-Session";
pub const COUNTER_HEADER: &str = "X-ZG-Counter";
pub const DIGEST_HEADER: &str = "X-ZG-Digest";
pub const MAC_HEADER: &str = "X-ZG-Mac";

/// Largest body of a `hello`.
pub const MAX_HELLO: u64 = 4 << 10;
/// Largest body of any other request with JSON.
pub const MAX_JSON: u64 = 1 << 20;
/// Largest piece of an upload.
pub const MAX_CHUNK: u64 = 4 << 20;

const CODE_PREFIX: &str = "zerogrid://pair?";

/// A key of 32 bytes. Never shown in `Debug` output.
#[derive(Clone)]
pub struct Secret([u8; 32]);

impl Secret {
    /// A new key from the random number generator of the system.
    pub fn random() -> Result<Secret, TransferError> {
        random_bytes().map(Secret)
    }

    pub fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }
}

impl From<[u8; 32]> for Secret {
    fn from(bytes: [u8; 32]) -> Self {
        Secret(bytes)
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// Random bytes from the system.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], TransferError> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|_| TransferError::Internal)?;
    Ok(bytes)
}

/// A random id; unlike the ids of tours it does not tell when it was made.
pub fn random_id() -> Result<Uuid, TransferError> {
    Ok(uuid::Builder::from_random_bytes(random_bytes()?).into_uuid())
}

/// What the QR code for pairing says.
#[derive(Debug, Clone)]
pub struct PairCode {
    /// Where Base listens, like `http://192.0.2.1:8080/`.
    pub address: String,
    pub base_id: Uuid,
    /// The id the device gets with this code.
    pub device_id: Uuid,
    pub key: Secret,
}

impl PairCode {
    /// The content of the QR code. It contains the key.
    pub fn to_url(&self) -> String {
        format!(
            "{CODE_PREFIX}v={VERSION}&a={}&b={}&d={}&k={}",
            self.address,
            self.base_id,
            self.device_id,
            to_hex(self.key.as_bytes())
        )
    }

    /// Reads the content of a QR code. Anything but exactly the fields of
    /// [`PairCode::to_url`], each of them once, is not a pairing code.
    pub fn parse(url: &str) -> Result<PairCode, TransferError> {
        parse_code(url).ok_or(TransferError::PairCode)
    }
}

fn parse_code(url: &str) -> Option<PairCode> {
    let (mut version, mut address, mut base, mut device, mut key) = (None, None, None, None, None);
    for field in url.strip_prefix(CODE_PREFIX)?.split('&') {
        let (name, value) = field.split_once('=')?;
        let slot = match name {
            "v" => &mut version,
            "a" => &mut address,
            "b" => &mut base,
            "d" => &mut device,
            "k" => &mut key,
            _ => return None,
        };
        if slot.replace(value).is_some() {
            return None;
        }
    }
    if version? != VERSION.to_string() {
        return None;
    }
    Some(PairCode {
        address: address.filter(|a| is_address(a))?.to_owned(),
        base_id: parse_id(base?)?,
        device_id: parse_id(device?)?,
        key: Secret(parse_hex(key?)?),
    })
}

/// Whether `address` is an HTTP address with a host that fits into a pairing
/// code and that paths can be appended to: no user, query or fragment.
pub fn is_address(address: &str) -> bool {
    let Some(rest) = address
        .strip_prefix("http://")
        .or_else(|| address.strip_prefix("https://"))
    else {
        return false;
    };
    if !rest
        .chars()
        .all(|c| c.is_ascii_graphic() && !"&?#@\\".contains(c))
    {
        return false;
    }
    let authority = rest.split('/').next().unwrap_or_default();
    // The colons of an IPv6 address are inside its brackets.
    let (host, port) = match authority.rfind(':') {
        Some(at) if !authority.ends_with(']') => (&authority[..at], Some(&authority[at + 1..])),
        _ => (authority, None),
    };
    !host.is_empty() && host != "[]" && port.is_none_or(|p| p.parse::<u16>().is_ok_and(|p| p > 0))
}

/// An id exactly as it is written everywhere in the protocol: in lower case
/// and with hyphens.
pub fn parse_id(text: &str) -> Option<Uuid> {
    Uuid::parse_str(text)
        .ok()
        .filter(|id| id.to_string() == text)
}

/// Bytes in lower-case hexadecimal.
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// 32 bytes from exactly 64 lower-case hexadecimal digits.
pub fn parse_hex(text: &str) -> Option<[u8; 32]> {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let text: &[u8; 64] = text.as_bytes().try_into().ok()?;
    let mut bytes = [0; 32];
    for (byte, [high, low]) in bytes.iter_mut().zip(text.as_chunks::<2>().0) {
        *byte = digit(*high)? << 4 | digit(*low)?;
    }
    Some(bytes)
}

pub fn sha256(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// HMAC-SHA-256 over the label and the parts. Before each of them, the label
/// included, comes its length as a big-endian `u32`, so that bytes cannot move
/// from one to the next unnoticed. No part is anywhere near 4 GiB.
pub fn mac(key: &Secret, label: &str, parts: &[&[u8]]) -> [u8; 32] {
    hmac_of(key, label, parts).finalize().into_bytes().into()
}

/// Whether `tag` is the [`mac`] of the same things, compared in constant time.
pub fn verify(key: &Secret, label: &str, parts: &[&[u8]], tag: &[u8]) -> bool {
    hmac_of(key, label, parts).verify_slice(tag).is_ok()
}

fn hmac_of(key: &Secret, label: &str, parts: &[&[u8]]) -> Hmac<Sha256> {
    // HMAC fills a key up to the 64 bytes of a SHA-256 block with zeros. With
    // a key of that size nothing can fail, unlike with a slice.
    let mut block = [0; 64];
    block[..32].copy_from_slice(&key.0);
    let mut hmac = Hmac::<Sha256>::new(&block.into());
    for part in std::iter::once(&label.as_bytes()).chain(parts) {
        let length = u32::try_from(part.len()).unwrap_or(u32::MAX);
        hmac.update(&length.to_be_bytes());
        hmac.update(part);
    }
    hmac
}

/// What both sides know after a `hello`; they get the same session key from it.
#[derive(Debug, Clone)]
pub struct Handshake {
    pub base_id: Uuid,
    pub device_id: Uuid,
    pub installation_id: Uuid,
    pub session_id: Uuid,
    pub client_nonce: [u8; 32],
    pub server_nonce: [u8; 32],
}

impl Handshake {
    fn parts(&self) -> [&[u8]; 6] {
        [
            self.base_id.as_bytes(),
            self.device_id.as_bytes(),
            self.installation_id.as_bytes(),
            self.session_id.as_bytes(),
            &self.client_nonce,
            &self.server_nonce,
        ]
    }

    /// How Base proves that it knows the key.
    pub fn proof(&self, key: &Secret) -> [u8; 32] {
        mac(key, "zg1 base", &self.parts())
    }

    /// Trail must check this, and the id of Base, before it sends anything else.
    pub fn verify_proof(&self, key: &Secret, proof: &[u8]) -> bool {
        verify(key, "zg1 base", &self.parts(), proof)
    }

    pub fn session_key(&self, key: &Secret) -> Secret {
        Secret(mac(key, "zg1 session", &self.parts()))
    }
}

/// What the signature of a request covers.
#[derive(Debug, Clone, Copy)]
pub struct RequestParts<'a> {
    pub method: &'a str,
    /// Path and query.
    pub target: &'a str,
    pub counter: u64,
    pub content_length: u64,
    /// SHA-256 of the body.
    pub digest: &'a [u8; 32],
}

impl RequestParts<'_> {
    pub fn sign(&self, session: &Secret) -> [u8; 32] {
        self.with_parts(|parts| mac(session, "zg1 request", parts))
    }

    pub fn verify(&self, session: &Secret, tag: &[u8]) -> bool {
        self.with_parts(|parts| verify(session, "zg1 request", parts, tag))
    }

    fn with_parts<T>(&self, use_parts: impl FnOnce(&[&[u8]]) -> T) -> T {
        use_parts(&[
            self.method.as_bytes(),
            self.target.as_bytes(),
            &self.counter.to_be_bytes(),
            &self.content_length.to_be_bytes(),
            self.digest,
        ])
    }
}

/// What the signature of a response covers.
#[derive(Debug, Clone, Copy)]
pub struct ResponseParts<'a> {
    /// The counter of the request.
    pub counter: u64,
    pub status: u16,
    pub body: &'a [u8],
}

impl ResponseParts<'_> {
    pub fn sign(&self, session: &Secret) -> [u8; 32] {
        self.with_parts(|parts| mac(session, "zg1 response", parts))
    }

    pub fn verify(&self, session: &Secret, tag: &[u8]) -> bool {
        self.with_parts(|parts| verify(session, "zg1 response", parts, tag))
    }

    fn with_parts<T>(&self, use_parts: impl FnOnce(&[&[u8]]) -> T) -> T {
        use_parts(&[
            &self.counter.to_be_bytes(),
            &self.status.to_be_bytes(),
            &sha256(self.body),
        ])
    }
}

// --- messages ---------------------------------------------------------------

/// 32 bytes as lower-case hexadecimal in JSON.
pub mod hex32 {
    use serde::{Deserialize, Deserializer, Serializer, de::Error};

    pub fn serialize<S: Serializer>(bytes: &[u8; 32], to: S) -> Result<S::Ok, S::Error> {
        to.serialize_str(&super::to_hex(bytes))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<[u8; 32], D::Error> {
        let text = String::deserialize(from)?;
        super::parse_hex(&text).ok_or_else(|| D::Error::custom("not 64 hexadecimal digits"))
    }
}

/// Opens a session (`POST hello`, unsigned).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hello {
    pub version: u32,
    pub device_id: Uuid,
    pub installation_id: Uuid,
    #[serde(with = "hex32")]
    pub client_nonce: [u8; 32],
}

/// Answers [`Hello`]; see [`Handshake`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloReply {
    pub base_id: Uuid,
    pub session_id: Uuid,
    #[serde(with = "hex32")]
    pub server_nonce: [u8; 32],
    #[serde(with = "hex32")]
    pub proof: [u8; 32],
}

/// Pairs the device (`POST pair`); answered with `{}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PairRequest {
    pub name: String,
}

/// Answers `POST compare`, whose body is `TourMarks` of the application.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CompareReply {
    pub state: CompareState,
}

/// What Base has of a tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CompareState {
    New,
    Complete,
    Updates,
    Deleted,
}

/// Announces a package (`POST uploads`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeginUpload {
    /// [`KIND_TOUR`] or [`KIND_FLIGHT`].
    pub kind: String,
    pub item_id: Uuid,
    pub size: u64,
    #[serde(with = "hex32")]
    pub sha256: [u8; 32],
    /// What to call it, for kinds that have no name of their own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Answers everything about an upload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UploadReply {
    pub id: Uuid,
    pub state: UploadState,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum UploadState {
    /// `offset` is the position of the next piece.
    Receiving {
        offset: u64,
    },
    Importing,
    /// `missing` photos and notes could not be taken over.
    Done {
        missing: u32,
    },
    /// Base asks its user.
    Waiting {
        missing: u32,
    },
    DeletedInBase,
    Superseded,
    Failed {
        code: String,
    },
}

/// The body of every error that has a code.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorReply {
    pub code: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: &str = "11111111-1111-4111-8111-111111111111";
    const DEVICE: &str = "22222222-2222-4222-8222-222222222222";

    fn code() -> PairCode {
        PairCode {
            address: "http://192.0.2.1:8080/".into(),
            base_id: BASE.parse().unwrap(),
            device_id: DEVICE.parse().unwrap(),
            key: Secret([0xab; 32]),
        }
    }

    #[test]
    fn a_begin_without_name_is_read_and_written_as_before() {
        let old = r#"{"kind":"tour","item_id":"6f9c1b8e-0000-4000-8000-000000000001","size":5,"sha256":"0000000000000000000000000000000000000000000000000000000000000000"}"#;
        let begin: BeginUpload = serde_json::from_str(old).unwrap();
        assert_eq!(begin.name, None);
        assert!(!serde_json::to_string(&begin).unwrap().contains("name"));
    }

    fn rejected(url: &str) {
        match PairCode::parse(url) {
            Err(e) => assert_eq!(e.code(), "transfer_pair_code", "{url}"),
            Ok(_) => panic!("accepted {url}"),
        }
    }

    #[test]
    fn mac_frames_parts() {
        let key = Secret([7; 32]);
        let tag = mac(&key, "x", &[b"ab", b"c"]);
        assert_ne!(tag, mac(&key, "x", &[b"a", b"bc"]));
        assert_ne!(tag, mac(&key, "xa", &[b"b", b"c"]));
        assert_ne!(tag, mac(&key, "x", &[b"ab", b"c", b""]));
        assert!(verify(&key, "x", &[b"ab", b"c"], &tag));
        assert!(!verify(&key, "x", &[b"a", b"bc"], &tag));
        assert!(!verify(&Secret([8; 32]), "x", &[b"ab", b"c"], &tag));
        // Neither a part of the tag nor nothing at all will do.
        assert!(!verify(&key, "x", &[b"ab", b"c"], &tag[..31]));
        assert!(!verify(&key, "x", &[b"ab", b"c"], b""));
    }

    #[test]
    fn mac_known_vector() {
        // Computed with Python's hmac, see the framing at `mac`.
        assert_eq!(
            to_hex(&mac(&Secret([7; 32]), "zg1 test", &[b"a", b"bc"])),
            "7558dbde12d059b49a82985c45f2abd3e8dfdc39265b6effbedb02eef2c7b544"
        );
    }

    #[test]
    fn pair_code_roundtrip() {
        let url = code().to_url();
        assert_eq!(
            url,
            format!(
                "zerogrid://pair?v=1&a=http://192.0.2.1:8080/&b={BASE}&d={DEVICE}&k={}",
                "ab".repeat(32)
            )
        );
        let read = PairCode::parse(&url).unwrap();
        assert_eq!(read.address, "http://192.0.2.1:8080/");
        assert_eq!(read.base_id, code().base_id);
        assert_eq!(read.device_id, code().device_id);
        assert_eq!(read.key.0, [0xab; 32]);
        for address in ["https://base.example", "http://[2001:db8::1]:80/"] {
            let code = PairCode {
                address: address.into(),
                ..code()
            };
            assert_eq!(PairCode::parse(&code.to_url()).unwrap().address, address);
        }
    }

    #[test]
    fn pair_code_rejects_foreign_codes() {
        let good = code().to_url();
        rejected("");
        rejected("http://192.0.2.1:8080/");
        rejected("zerogrid://pair?");
        rejected(&good.replace("v=1", "v=2"));
        rejected(&good.replace("v=1&", ""));
        rejected(&good[..good.len() - 1]);
        rejected(&good.replace("abab", "ABAB"));
        rejected(&good.replace("abab", "xyxy"));
        rejected(&good.replace(BASE, "base"));
        for field in good.split_once('?').unwrap().1.split('&') {
            rejected(&format!("{good}&{field}"));
            rejected(&good.replace(field, ""));
        }
        rejected(&format!("{good}&x=1"));
        for address in [
            "",
            "file:///x",
            "http://",
            "http:///x",
            "https://:8080/",
            "http://[]:80/",
            "http://192.0.2.1:/",
            "http://192.0.2.1:99999/",
            "http://user@192.0.2.1/",
            "http://192.0.2.1/?x",
            "http://192.0.2.1/ x",
        ] {
            rejected(&good.replace("http://192.0.2.1:8080/", address));
        }
    }

    #[test]
    fn secret_debug_is_redacted() {
        let secret = Secret([0xab; 32]);
        assert_eq!(format!("{secret:?}"), "[redacted]");
        let code = format!("{:?}", code());
        assert!(code.contains("[redacted]"), "{code}");
        assert!(!code.contains("171") && !code.contains("abab"), "{code}");
        let (a, b) = (Secret::random().unwrap(), Secret::random().unwrap());
        assert_ne!(a.0, b.0);
        assert_ne!(a.0, [0; 32]);
    }

    #[test]
    fn messages_look_like_the_protocol() {
        let json = |state: &UploadState| serde_json::to_string(state).unwrap();
        assert_eq!(
            json(&UploadState::Receiving { offset: 5 }),
            r#"{"kind":"receiving","offset":5}"#
        );
        assert_eq!(
            json(&UploadState::DeletedInBase),
            r#"{"kind":"deleted_in_base"}"#
        );
        assert_eq!(
            serde_json::to_string(&CompareReply {
                state: CompareState::Updates
            })
            .unwrap(),
            r#"{"state":"updates"}"#
        );
        let hello = Hello {
            version: VERSION,
            device_id: code().device_id,
            installation_id: code().base_id,
            client_nonce: [0xab; 32],
        };
        let text = serde_json::to_string(&hello).unwrap();
        let nonce = "ab".repeat(32);
        assert_eq!(
            text,
            format!(
                r#"{{"version":1,"device_id":"{DEVICE}","installation_id":"{BASE}","client_nonce":"{nonce}"}}"#
            )
        );
        assert_eq!(serde_json::from_str::<Hello>(&text).unwrap(), hello);
        assert!(serde_json::from_str::<Hello>(&text.replace("abab", "ABAB")).is_err());
    }
}
