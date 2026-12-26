//! The zlib streams in files that are told apart by their sha256: the same
//! content has to give the same bytes on every device and in every build.
//!
//! Not with flate2: it takes zlib-rs as soon as any crate of the build turns
//! that feature on, as Typst does. zlib-rs writes other bytes, and refuses a few
//! damaged files that miniz reads.

use miniz_oxide::deflate::core::CompressorOxide;
use miniz_oxide::deflate::stream::deflate;
use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZError, MZFlush, MZStatus};

const LEVEL: u8 = 6;
/// Input, output and flushes go to the compressor in the steps of flate2, which
/// wrote the files there are already.
const BUFFER: usize = 32 * 1024;

/// Appends `raw` as a zlib stream to `out`. Nothing at all if that fails, which
/// it cannot with a buffer that is emptied each time.
pub(crate) fn append_zlib(mut out: Vec<u8>, mut raw: &[u8]) -> Vec<u8> {
    let mut compressor: Box<CompressorOxide> = Box::default();
    compressor.set_format_and_level(DataFormat::Zlib, LEVEL);
    let mut buffer = vec![0; BUFFER];
    loop {
        let flush = if raw.is_empty() {
            MZFlush::Finish
        } else {
            MZFlush::None
        };
        let step = deflate(&mut compressor, raw, &mut buffer, flush);
        out.extend_from_slice(&buffer[..step.bytes_written]);
        raw = &raw[step.bytes_consumed..];
        match step.status {
            Ok(MZStatus::StreamEnd) => return out,
            Ok(MZStatus::Ok) if step.bytes_written + step.bytes_consumed > 0 => {}
            _ => return Vec::new(),
        }
    }
}

/// Why a stream was not unpacked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    /// Also cut off, or with something after its end.
    Damaged,
    /// More than allowed comes out of it; no more than that was unpacked.
    TooLarge,
}

/// What the zlib stream `packed` holds, at most `most` bytes. Input and flushes
/// go to miniz as from flate2.
pub(crate) fn unpack_zlib(mut packed: &[u8], most: usize) -> Result<Vec<u8>, Refused> {
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    let mut buffer = vec![0; BUFFER];
    let mut raw = Vec::new();
    loop {
        let at_end = packed.is_empty();
        let flush = if at_end {
            MZFlush::Finish
        } else {
            MZFlush::None
        };
        let step = inflate(&mut state, packed, &mut buffer, flush);
        packed = &packed[step.bytes_consumed..];
        let whole = match step.status {
            Ok(MZStatus::StreamEnd) => true,
            // No room or no more input: it goes on as long as something comes.
            Ok(MZStatus::Ok) | Err(MZError::Buf) => {
                if step.bytes_written == 0 && (at_end || step.bytes_consumed == 0) {
                    return Err(Refused::Damaged);
                }
                false
            }
            Ok(MZStatus::NeedDict) | Err(_) => return Err(Refused::Damaged),
        };
        if step.bytes_written > most - raw.len() {
            return Err(Refused::TooLarge);
        }
        raw.extend_from_slice(&buffer[..step.bytes_written]);
        if whole {
            return match packed.is_empty() {
                true => Ok(raw),
                false => Err(Refused::Damaged),
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::items::sha_hex;

    #[test]
    fn a_long_input_gives_the_bytes_flate2_gave() {
        // Several blocks and buffers, a third of it noise.
        let mut noise = 1u32;
        let raw: Vec<u8> = (0..300_000u32)
            .map(|i| {
                noise = noise.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                if i % 3 == 0 {
                    (noise >> 16) as u8
                } else {
                    (i / 100) as u8
                }
            })
            .collect();
        let packed = append_zlib(b"head".to_vec(), &raw);
        let stream = packed.strip_prefix(b"head").unwrap();
        assert_eq!(stream.len(), 260_617);
        let sha: [u8; 32] = Sha256::digest(stream).into();
        // Made with flate2 1.1.11 and its miniz backend.
        assert_eq!(
            sha_hex(&sha),
            "537894d582f07b73fa3c87b3506c25516e1fbae2f412ab9e769be0fbdc0ae58c"
        );
    }
}
