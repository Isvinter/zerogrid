//! Photos taken from the disk: copied into the media folder and placed on the
//! track by their EXIF data, or else by their time.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use core_storage::{MediaKind, MediaSource};
use core_track::Track;
use picture_tools::EXTENSIONS;
use picture_tools::metadata::PictureExif;
use time::UtcOffset;
use uuid::Uuid;

use crate::media::{MEDIA_DIR, MediaDetail, MediaInput};
use crate::tour_import::{section_for_time, section_ranges};
use crate::{App, AppError};

/// What EXIF says about a photo.
#[derive(Debug, Default, PartialEq)]
struct PhotoExif {
    time_ms: Option<i64>,
    place: Option<(f64, f64)>,
}

impl App {
    /// Adds a photo from the disk to a track. The file is copied into the media
    /// folder; the track keeps the name it had. The photo is placed by EXIF:
    /// its time (taken to be `local_offset_min` minutes east of UTC if EXIF has no valid offset)
    /// gives the section, its GPS position the place. Without GPS the place is
    /// where the track was at that time, if it was. Without a time the photo
    /// belongs to the whole track, at its beginning, without a place.
    pub fn add_photo_file(
        &self,
        track: Uuid,
        source: &Path,
        local_offset_min: i32,
    ) -> Result<MediaDetail, AppError> {
        let ext = picture_ext(source)?.ok_or_else(|| {
            AppError::MediaFile(format!("`{}` is not a supported picture", source.display()))
        })?;
        let found = read_exif(source, local_offset_min);
        let (section, lat_lon) = {
            let inner = self.shared.inner();
            let loaded = inner.storage.load_track(track)?;
            let ids = inner.storage.segment_ids(track)?;
            let section = found.time_ms.and_then(|t| {
                let id = section_for_time(&section_ranges(&loaded, &ids), t)?;
                ids.iter().position(|&s| s == id)
            });
            let place = found
                .place
                .or_else(|| found.time_ms.and_then(|t| position_at(&loaded, t)));
            (section, place)
        };

        let name = format!("{}.{ext}", Uuid::now_v7());
        let file = format!("{MEDIA_DIR}/{name}");
        let target = self.shared.data_dir.join(&file);
        {
            let _parts = self.shared.keep_media_parts();
            copy_into_place(source, &target)?;
        }
        let added = self.add_track_media(
            track,
            section,
            MediaInput {
                kind: MediaKind::Photo,
                source: MediaSource::Library,
                file: Some(file),
                text: None,
                time_ms: found.time_ms,
                lat: lat_lon.map(|p| p.0),
                lon: lat_lon.map(|p| p.1),
            },
        );
        let added = added.inspect_err(|_| {
            let _ = std::fs::remove_file(&target);
        })?;
        if let Some(original) = source.file_name().and_then(|n| n.to_str()) {
            let named = self
                .shared
                .inner()
                .storage
                .set_media_original_name(added.record.id, original);
            if let Err(e) = named {
                let _ = self.delete_media(added.record.id);
                return Err(e.into());
            }
        }
        self.shared.changed_locally();
        let inner = self.shared.inner();
        let record = inner.storage.media(added.record.id)?;
        Ok(MediaDetail { record, ..added })
    }
}

/// The extension, in lower case, of a file that Base takes as a picture:
/// `None` unless it is one of those and the file begins like its format.
pub fn picture_ext(source: &Path) -> Result<Option<String>, AppError> {
    let ext = source.extension().and_then(|e| e.to_str());
    let ext = ext.map(str::to_ascii_lowercase);
    let Some(ext) = ext.filter(|e| EXTENSIONS.contains(&e.as_str())) else {
        return Ok(None);
    };
    Ok(looks_like_image(source, &ext)?.then_some(ext))
}

/// Copies through a file of its own that gets its name only when complete.
fn copy_into_place(source: &Path, target: &Path) -> Result<(), AppError> {
    let mut part = target.as_os_str().to_owned();
    part.push(format!(".{}.part", Uuid::now_v7().simple()));
    let part = std::path::PathBuf::from(part);
    let copied = std::fs::copy(source, &part).and_then(|_| std::fs::rename(&part, target));
    copied.map_err(|e| {
        let _ = std::fs::remove_file(&part);
        AppError::MediaFile(format!("`{}`: {e}", source.display()))
    })
}

/// Whether the first bytes of the file are those of the picture format `ext` names.
fn looks_like_image(path: &Path, ext: &str) -> Result<bool, AppError> {
    let mut head = Vec::with_capacity(12);
    File::open(path)
        .and_then(|f| f.take(12).read_to_end(&mut head))
        .map_err(|e| AppError::MediaFile(format!("`{}`: {e}", path.display())))?;
    Ok(match ext {
        "jpg" | "jpeg" => head.starts_with(&[0xFF, 0xD8, 0xFF]),
        "png" => head.starts_with(&[0x89, b'P', b'N', b'G']),
        "webp" => head.len() >= 12 && &head[..4] == b"RIFF" && &head[8..12] == b"WEBP",
        // HEIC and HEIF are ISO base media files: size, then `ftyp`.
        _ => head.len() >= 8 && &head[4..8] == b"ftyp",
    })
}

/// Time and GPS position of a photo; nothing if it has no (readable) EXIF.
fn read_exif(path: &Path, local_offset_min: i32) -> PhotoExif {
    let found = picture_tools::metadata::read_exif(path);
    PhotoExif {
        time_ms: taken_ms(&found, local_offset_min),
        place: found.place,
    }
}

/// Unix time of an EXIF date; without an offset the given local one.
fn taken_ms(found: &PictureExif, local_offset_min: i32) -> Option<i64> {
    let offset_s = match found.offset_min {
        Some(minutes) => i32::from(minutes) * 60,
        None => local_offset_min.checked_mul(60)?,
    };
    let offset = UtcOffset::from_whole_seconds(offset_s).ok()?;
    Some(found.taken?.assume_offset(offset).unix_timestamp() * 1000)
}

/// Where the track was at `time_ms`: between the two points with a time around
/// it, in proportion to the time; `None` outside the time of the track.
pub(crate) fn position_at(track: &Track, time_ms: i64) -> Option<(f64, f64)> {
    let mut before: Option<(i64, f64, f64)> = None;
    for p in track.segments.iter().flat_map(|s| &s.points) {
        let Some(t) = p.time_ms else { continue };
        if t == time_ms {
            return Some((p.lat, p.lon));
        }
        if t < time_ms {
            before = Some((t, p.lat, p.lon));
        } else if let Some((t0, lat0, lon0)) = before {
            let f = (time_ms - t0) as f64 / (t - t0) as f64;
            return Some((lat0 + (p.lat - lat0) * f, lon0 + (p.lon - lon0) * f));
        } else {
            return None;
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_track::{Segment, SegmentReason, TrackPoint};

    fn point(t: Option<i64>, lat: f64, lon: f64) -> TrackPoint {
        TrackPoint {
            lat,
            lon,
            ele: None,
            time_ms: t,
            h_accuracy_m: None,
            speed_mps: None,
        }
    }

    #[test]
    fn position_at_interpolates_and_stays_inside() {
        let track = Track {
            name: None,
            activity: None,
            segments: vec![
                Segment {
                    points: vec![point(Some(1000), 10.0, 20.0), point(Some(2000), 11.0, 22.0)],
                    activity: None,
                    reason: SegmentReason::default(),
                },
                Segment {
                    points: vec![point(None, 0.0, 0.0), point(Some(4000), 15.0, 30.0)],
                    activity: None,
                    reason: SegmentReason::default(),
                },
            ],
        };
        assert_eq!(position_at(&track, 1500), Some((10.5, 21.0)));
        // At a point, and across the gap between sections.
        assert_eq!(position_at(&track, 2000), Some((11.0, 22.0)));
        assert_eq!(position_at(&track, 3000), Some((13.0, 26.0)));
        // Before the first and after the last point with a time.
        assert_eq!(position_at(&track, 999), None);
        assert_eq!(position_at(&track, 4001), None);
        assert_eq!(position_at(&Track::default(), 1500), None);
    }
}
