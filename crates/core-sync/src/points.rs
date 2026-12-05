//! The binary file of a track's points, version 1.
//!
//! Layout: `ZGTP`, one version byte, then a zlib stream (level 6) over: the number of
//! sections (`u32` LE); per section its number of points (`u32` LE) and per point `lat`
//! and `lon` (`f64` LE, bits unchanged), a flag byte (bit 0 `ele`, 1 `time_ms`,
//! 2 `h_accuracy_m`, 3 `speed_mps`), then the fields present in that order (`f64`, `i64`,
//! `f32`, `f32`, all LE). Nothing is rounded. The section ids are not in the file.

use std::io::{Read, Write};

use core_track::TrackPoint;
use flate2::Compression;
use flate2::bufread::ZlibDecoder;
use flate2::write::ZlibEncoder;

pub const POINTS_VERSION: u8 = 1;
/// Limit of the unpacked size.
pub const MAX_POINTS_BYTES: usize = 256 << 20;

const MAGIC: &[u8; 4] = b"ZGTP";
const KNOWN_FLAGS: u8 = 0b1111;

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum PointsError {
    #[error("not a points file")]
    NotPoints,
    #[error("unknown points file version {0}")]
    Version(u8),
    #[error("damaged points file")]
    Damaged,
    #[error("points file too large")]
    TooLarge,
}

/// One slice per section, in the order of `TrackData::sections`.
pub fn encode_points(sections: &[&[TrackPoint]]) -> Vec<u8> {
    let mut raw: Vec<u8> = Vec::new();
    raw.extend_from_slice(&len_u32(sections.len()).to_le_bytes());
    for section in sections {
        raw.extend_from_slice(&len_u32(section.len()).to_le_bytes());
        for point in *section {
            raw.extend_from_slice(&point.lat.to_le_bytes());
            raw.extend_from_slice(&point.lon.to_le_bytes());
            let flags = u8::from(point.ele.is_some())
                | u8::from(point.time_ms.is_some()) << 1
                | u8::from(point.h_accuracy_m.is_some()) << 2
                | u8::from(point.speed_mps.is_some()) << 3;
            raw.push(flags);
            if let Some(ele) = point.ele {
                raw.extend_from_slice(&ele.to_le_bytes());
            }
            if let Some(time) = point.time_ms {
                raw.extend_from_slice(&time.to_le_bytes());
            }
            if let Some(accuracy) = point.h_accuracy_m {
                raw.extend_from_slice(&accuracy.to_le_bytes());
            }
            if let Some(speed) = point.speed_mps {
                raw.extend_from_slice(&speed.to_le_bytes());
            }
        }
    }
    let mut out = Vec::with_capacity(5 + raw.len() / 2);
    out.extend_from_slice(MAGIC);
    out.push(POINTS_VERSION);
    let mut encoder = ZlibEncoder::new(out, Compression::new(6));
    // Writing to a Vec cannot fail.
    let _ = encoder.write_all(&raw);
    encoder.finish().unwrap_or_default()
}

/// Section and point counts are `u32`; more than that cannot be stored (and cannot occur:
/// the unpacked size is limited far below).
fn len_u32(len: usize) -> u32 {
    u32::try_from(len).unwrap_or(u32::MAX)
}

struct Reader<'a> {
    rest: &'a [u8],
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], PointsError> {
        let (head, tail) = self
            .rest
            .split_first_chunk::<N>()
            .ok_or(PointsError::Damaged)?;
        self.rest = tail;
        Ok(*head)
    }
}

pub fn decode_points(bytes: &[u8]) -> Result<Vec<Vec<TrackPoint>>, PointsError> {
    let rest = bytes.strip_prefix(MAGIC).ok_or(PointsError::NotPoints)?;
    let (&version, mut stream) = rest.split_first().ok_or(PointsError::NotPoints)?;
    if version != POINTS_VERSION {
        return Err(PointsError::Version(version));
    }

    let mut raw = Vec::new();
    let limit = (MAX_POINTS_BYTES as u64).saturating_add(1);
    ZlibDecoder::new(&mut stream)
        .take(limit)
        .read_to_end(&mut raw)
        .map_err(|_| PointsError::Damaged)?;
    if raw.len() > MAX_POINTS_BYTES {
        return Err(PointsError::TooLarge);
    }
    if !stream.is_empty() {
        return Err(PointsError::Damaged);
    }

    let mut reader = Reader { rest: &raw };
    let section_count = u32::from_le_bytes(reader.take()?);
    let mut sections = Vec::new();
    for _ in 0..section_count {
        let count = u32::from_le_bytes(reader.take()?);
        let mut points = Vec::new();
        for _ in 0..count {
            let lat = f64::from_le_bytes(reader.take()?);
            let lon = f64::from_le_bytes(reader.take()?);
            let [flags] = reader.take()?;
            if flags & !KNOWN_FLAGS != 0 {
                return Err(PointsError::Damaged);
            }
            let ele = if flags & 1 != 0 {
                Some(f64::from_le_bytes(reader.take()?))
            } else {
                None
            };
            let time_ms = if flags & 2 != 0 {
                Some(i64::from_le_bytes(reader.take()?))
            } else {
                None
            };
            let h_accuracy_m = if flags & 4 != 0 {
                Some(f32::from_le_bytes(reader.take()?))
            } else {
                None
            };
            let speed_mps = if flags & 8 != 0 {
                Some(f32::from_le_bytes(reader.take()?))
            } else {
                None
            };
            points.push(TrackPoint {
                lat,
                lon,
                ele,
                time_ms,
                h_accuracy_m,
                speed_mps,
            });
        }
        sections.push(points);
    }
    if !reader.rest.is_empty() {
        return Err(PointsError::Damaged);
    }
    Ok(sections)
}

#[cfg(test)]
mod tests {
    use sha2::{Digest, Sha256};

    use super::*;
    use crate::items::sha_hex;

    fn point(lat: f64, lon: f64) -> TrackPoint {
        TrackPoint {
            lat,
            lon,
            ele: None,
            time_ms: None,
            h_accuracy_m: None,
            speed_mps: None,
        }
    }

    fn bits(sections: &[Vec<TrackPoint>]) -> Vec<Vec<[u64; 6]>> {
        let opt = |v: Option<f64>| v.map_or(u64::MAX, f64::to_bits);
        sections
            .iter()
            .map(|s| {
                s.iter()
                    .map(|p| {
                        [
                            p.lat.to_bits(),
                            p.lon.to_bits(),
                            opt(p.ele),
                            p.time_ms.map_or(u64::MAX, |t| t as u64),
                            p.h_accuracy_m.map_or(u64::MAX, |v| u64::from(v.to_bits())),
                            p.speed_mps.map_or(u64::MAX, |v| u64::from(v.to_bits())),
                        ]
                    })
                    .collect()
            })
            .collect()
    }

    fn encode(sections: &[Vec<TrackPoint>]) -> Vec<u8> {
        let slices: Vec<&[TrackPoint]> = sections.iter().map(Vec::as_slice).collect();
        encode_points(&slices)
    }

    #[test]
    fn round_trip_keeps_every_bit() {
        let sections = vec![
            vec![
                point(48.123456789012345, 11.5),
                TrackPoint {
                    ele: Some(512.25),
                    ..point(-0.0, 0.0)
                },
                TrackPoint {
                    time_ms: Some(-1_700_000_000_123),
                    ..point(f64::MIN_POSITIVE, -179.999999999)
                },
                TrackPoint {
                    h_accuracy_m: Some(3.5),
                    ..point(1.0, 2.0)
                },
                TrackPoint {
                    speed_mps: Some(0.1),
                    ..point(1.0, 2.0)
                },
                TrackPoint {
                    lat: 47.0,
                    lon: 8.0,
                    ele: Some(-0.0),
                    time_ms: Some(i64::MAX),
                    h_accuracy_m: Some(f32::MIN_POSITIVE),
                    speed_mps: Some(-0.0),
                },
            ],
            vec![],
            vec![point(0.1 + 0.2, 1.0 / 3.0)],
        ];
        let back = decode_points(&encode(&sections)).unwrap();
        assert_eq!(bits(&back), bits(&sections));

        let none: Vec<Vec<TrackPoint>> = vec![];
        assert_eq!(decode_points(&encode(&none)).unwrap(), none);
    }

    fn fixed() -> Vec<Vec<TrackPoint>> {
        vec![
            vec![
                TrackPoint {
                    lat: 48.1,
                    lon: 11.5,
                    ele: Some(520.0),
                    time_ms: Some(1_000),
                    h_accuracy_m: Some(4.0),
                    speed_mps: Some(1.5),
                },
                point(48.2, 11.6),
            ],
            vec![TrackPoint {
                time_ms: Some(3_000),
                ..point(48.3, 11.7)
            }],
        ]
    }

    #[test]
    fn same_points_same_bytes() {
        assert_eq!(encode(&fixed()), encode(&fixed()));
    }

    #[test]
    fn golden_bytes() {
        let bytes = encode(&fixed());
        let sha: [u8; 32] = Sha256::digest(&bytes).into();
        assert_eq!(
            sha_hex(&sha),
            "d6c551d949750adcbbe1949a82a4fc9b09f029916c7c99da55641be730eb4ee7"
        );
    }

    #[test]
    fn refuses_garbage() {
        let good = encode(&fixed());
        assert_eq!(decode_points(b"nope"), Err(PointsError::NotPoints));
        assert_eq!(decode_points(b""), Err(PointsError::NotPoints));
        let mut v2 = good.clone();
        v2[4] = 2;
        assert_eq!(decode_points(&v2), Err(PointsError::Version(2)));
        assert_eq!(
            decode_points(&good[..good.len() - 3]),
            Err(PointsError::Damaged)
        );
        let mut extra = good.clone();
        extra.push(0);
        assert_eq!(decode_points(&extra), Err(PointsError::Damaged));
    }

    fn pack(raw: &[u8]) -> Vec<u8> {
        let mut encoder = ZlibEncoder::new(b"ZGTP\x01".to_vec(), Compression::new(6));
        encoder.write_all(raw).unwrap();
        encoder.finish().unwrap()
    }

    #[test]
    fn refuses_unknown_flags_and_trailing_content() {
        let mut raw = Vec::new();
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1u32.to_le_bytes());
        raw.extend_from_slice(&1f64.to_le_bytes());
        raw.extend_from_slice(&2f64.to_le_bytes());
        raw.push(0b1_0000);
        assert_eq!(decode_points(&pack(&raw)), Err(PointsError::Damaged));

        let mut raw = Vec::new();
        raw.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(decode_points(&pack(&raw)), Ok(vec![]));
        raw.push(0);
        assert_eq!(decode_points(&pack(&raw)), Err(PointsError::Damaged));
    }

    #[test]
    fn refuses_too_large() {
        let raw = vec![0u8; MAX_POINTS_BYTES + 1];
        assert_eq!(decode_points(&pack(&raw)), Err(PointsError::TooLarge));
    }
}
