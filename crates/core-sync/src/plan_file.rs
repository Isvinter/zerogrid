//! The binary file of a saved route's plan, version 1.
//!
//! Layout: `ZGRP`, one version byte, then a zlib stream (level 6) over the UTF-8 bytes of
//! the stored plan text. The text is neither read, rewritten nor checked: the same string
//! gives the same file on every device.

use std::io::{Read, Write};

use flate2::Compression;
use flate2::bufread::ZlibDecoder;
use flate2::write::ZlibEncoder;

pub const PLAN_FILE_VERSION: u8 = 1;
/// Limit of the unpacked size.
pub const MAX_PLAN_BYTES: usize = 64 << 20;

const MAGIC: &[u8; 4] = b"ZGRP";

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PlanFileError {
    #[error("not a plan file")]
    NotAPlan,
    #[error("unknown plan file version {0}")]
    Version(u8),
    #[error("damaged plan file")]
    Damaged,
    #[error("plan file too large")]
    TooLarge,
}

/// The stored plan text of a route, byte for byte.
pub fn encode_plan(plan_json: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + plan_json.len() / 4);
    out.extend_from_slice(MAGIC);
    out.push(PLAN_FILE_VERSION);
    let mut encoder = ZlibEncoder::new(out, Compression::new(6));
    // Writing to a Vec cannot fail.
    let _ = encoder.write_all(plan_json.as_bytes());
    encoder.finish().unwrap_or_default()
}

pub fn decode_plan(bytes: &[u8]) -> Result<String, PlanFileError> {
    let rest = bytes.strip_prefix(MAGIC).ok_or(PlanFileError::NotAPlan)?;
    let (&version, mut stream) = rest.split_first().ok_or(PlanFileError::NotAPlan)?;
    if version != PLAN_FILE_VERSION {
        return Err(PlanFileError::Version(version));
    }

    let mut raw = Vec::new();
    let limit = (MAX_PLAN_BYTES as u64).saturating_add(1);
    ZlibDecoder::new(&mut stream)
        .take(limit)
        .read_to_end(&mut raw)
        .map_err(|_| PlanFileError::Damaged)?;
    if raw.len() > MAX_PLAN_BYTES {
        return Err(PlanFileError::TooLarge);
    }
    if !stream.is_empty() {
        return Err(PlanFileError::Damaged);
    }
    String::from_utf8(raw).map_err(|_| PlanFileError::Damaged)
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::items::sha_hex;

    const FIXED: &str = r#"{"format":3,"request":{"waypoints":[]}}"#;

    #[test]
    fn round_trip_keeps_every_byte() {
        let big = "{\"a\": \"ä\"}\n".repeat(3 << 20 >> 3);
        assert!(big.len() >= 3 << 20);
        for text in ["", "{}", "{\"name\":\"Süd \u{0}\\u0000 ß\"}", big.as_str()] {
            assert_eq!(decode_plan(&encode_plan(text)).as_deref(), Ok(text));
        }
    }

    #[test]
    fn same_text_same_bytes() {
        assert_eq!(encode_plan(FIXED), encode_plan(FIXED));
    }

    #[test]
    fn golden_bytes() {
        let sha: [u8; 32] = Sha256::digest(encode_plan(FIXED)).into();
        assert_eq!(
            sha_hex(&sha),
            "2653cfac2da511d952f11a001a44ab70d23a5199d881b3bdb626b9db8df6a694"
        );
    }

    fn pack(raw: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(b"ZGRP\x01".to_vec(), Compression::new(6));
        encoder.write_all(raw).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn refuses_garbage() {
        let good = encode_plan(FIXED);
        assert_eq!(decode_plan(b"nope"), Err(PlanFileError::NotAPlan));
        assert_eq!(decode_plan(b""), Err(PlanFileError::NotAPlan));
        let mut other = good.clone();
        other[..4].copy_from_slice(b"ZGTP");
        assert_eq!(decode_plan(&other), Err(PlanFileError::NotAPlan));
        let mut v2 = good.clone();
        v2[4] = 2;
        assert_eq!(decode_plan(&v2), Err(PlanFileError::Version(2)));
        assert_eq!(
            decode_plan(&good[..good.len() - 3]),
            Err(PlanFileError::Damaged)
        );
        let mut extra = good.clone();
        extra.push(0);
        assert_eq!(decode_plan(&extra), Err(PlanFileError::Damaged));
        assert_eq!(
            decode_plan(&pack(&[b'{', 0xff, 0xfe, b'}'])),
            Err(PlanFileError::Damaged)
        );
    }

    #[test]
    fn refuses_too_large() {
        let raw = vec![0u8; MAX_PLAN_BYTES + 1];
        assert_eq!(decode_plan(&pack(&raw)), Err(PlanFileError::TooLarge));
        let raw = vec![0u8; MAX_PLAN_BYTES];
        assert_eq!(
            decode_plan(&pack(&raw)).map(|s| s.len()),
            Ok(MAX_PLAN_BYTES)
        );
    }
}
