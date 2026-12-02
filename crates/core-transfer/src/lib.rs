//! The protocol between Trail or Sky and Base, and the client that speaks it.
//! It needs nothing of the application or its database, so every app that
//! sends something to Base can use it alone.

pub mod client;
mod error;
pub mod flight_out;
pub mod log;
pub mod wire;

pub use error::TransferError;

/// 24 hours with a point per second and long lines take about 7 MB.
pub const MAX_IGC_BYTES: u64 = 16 * 1024 * 1024;

use uuid::Builder;
use uuid::Uuid;

/// The id of the recording in a file with this hash, the same everywhere:
/// UUID version 8 (RFC 9562) from the first 16 bytes of the SHA-256.
pub fn recording_id(sha256: &[u8; 32]) -> Uuid {
    let mut bytes = [0; 16];
    bytes.copy_from_slice(&sha256[..16]);
    Builder::from_custom_bytes(bytes).into_uuid()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recording_id_is_fixed() {
        let id = recording_id(&wire::sha256(b"abc"));
        assert_eq!(id.to_string(), "ba7816bf-8f01-8fea-8141-40de5dae2223");
    }
}
