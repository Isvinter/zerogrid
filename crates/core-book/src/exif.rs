//! When and where a photo was taken, as its file says.

use std::path::Path;

use ::picture_tools::metadata::{self, PictureExif};

use crate::when::LocalTime;

/// The time a photo was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Taken {
    /// As the clock of the camera showed it.
    pub local: LocalTime,
    /// How far that clock was ahead of UTC, in minutes, where the file says it.
    pub offset_min: Option<i32>,
}

/// `None` if the file cannot be read or says no valid time.
pub fn read_taken(file: &Path) -> Option<Taken> {
    taken(&metadata::read_exif(file))
}

/// Where the photo was taken, as longitude and latitude.
pub fn read_place(file: &Path) -> Option<[f64; 2]> {
    place(&metadata::read_exif(file))
}

pub(crate) fn taken(found: &PictureExif) -> Option<Taken> {
    let clock = found.taken?.assume_utc();
    Some(Taken {
        local: LocalTime(clock.unix_timestamp() * 1000),
        offset_min: found
            .offset_min
            .map(i32::from)
            // No zone on earth is further from UTC.
            .filter(|minutes| minutes.abs() <= 18 * 60),
    })
}

pub(crate) fn place(found: &PictureExif) -> Option<[f64; 2]> {
    found.place.map(|(lat, lon)| [lon, lat])
}

#[cfg(test)]
pub(crate) mod tests {
    use std::io::Cursor;
    use std::path::{Path, PathBuf};

    use ::exif::experimental::Writer;
    use ::exif::{Field, In, Rational, Tag, Value};

    use super::*;

    fn ascii(tag: Tag, text: &str) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![text.as_bytes().to_vec()]),
        }
    }

    fn degrees(tag: Tag, parts: [u32; 3]) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(
                parts
                    .iter()
                    .map(|&num| Rational { num, denom: 1 })
                    .collect(),
            ),
        }
    }

    /// The fields of a photo taken at `time`, with an `offset` if given.
    pub(crate) fn taken_fields(time: &str, offset: Option<&str>) -> Vec<Field> {
        let mut fields = vec![ascii(Tag::DateTimeOriginal, time)];
        fields.extend(offset.map(|o| ascii(Tag::OffsetTimeOriginal, o)));
        fields
    }

    /// Writes a JPEG without a picture that carries `fields` as EXIF data.
    pub(crate) fn jpeg(dir: &Path, name: &str, fields: &[Field]) -> PathBuf {
        let mut bytes = vec![0xFF, 0xD8];
        if !fields.is_empty() {
            let mut writer = Writer::new();
            fields.iter().for_each(|f| writer.push_field(f));
            let mut tiff = Cursor::new(Vec::new());
            writer.write(&mut tiff, false).unwrap();
            let tiff = tiff.into_inner();
            bytes.extend([0xFF, 0xE1]);
            bytes.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
            bytes.extend(b"Exif\0\0");
            bytes.extend(tiff);
        }
        bytes.extend([0xFF, 0xD9]);
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn the_clock_of_the_camera_counts() {
        let dir = tempfile::tempdir().unwrap();
        let photo = jpeg(
            dir.path(),
            "a.jpg",
            &taken_fields("2013:07:13 07:20:00", None),
        );
        let taken = read_taken(&photo).unwrap();
        assert_eq!(
            (taken.local.clock().as_str(), taken.offset_min),
            ("07:20", None)
        );
        assert_eq!(taken.local.date().to_string(), "2013-07-13");
    }

    #[test]
    fn an_offset_in_the_photo_is_kept() {
        let dir = tempfile::tempdir().unwrap();
        let photo = jpeg(
            dir.path(),
            "a.jpg",
            &taken_fields("2013:07:13 07:20:00", Some("+07:00")),
        );
        let taken = read_taken(&photo).unwrap();
        assert_eq!(taken.offset_min, Some(420));
        assert_eq!(taken.local.clock(), "07:20");
    }

    #[test]
    fn a_photo_without_a_time_has_none() {
        let dir = tempfile::tempdir().unwrap();
        assert!(read_taken(&jpeg(dir.path(), "bare.jpg", &[])).is_none());
        let blank = jpeg(
            dir.path(),
            "blank.jpg",
            &taken_fields("    :  :     :  :  ", None),
        );
        assert!(read_taken(&blank).is_none());
        let no_such_day = jpeg(
            dir.path(),
            "bad.jpg",
            &taken_fields("2013:02:30 07:20:00", None),
        );
        assert!(read_taken(&no_such_day).is_none());
        assert!(read_taken(&dir.path().join("missing.jpg")).is_none());
    }

    #[test]
    fn the_place_is_longitude_then_latitude() {
        let dir = tempfile::tempdir().unwrap();
        let fields = [
            ascii(Tag::GPSLatitudeRef, "S"),
            degrees(Tag::GPSLatitude, [10, 30, 0]),
            ascii(Tag::GPSLongitudeRef, "E"),
            degrees(Tag::GPSLongitude, [20, 15, 0]),
        ];
        let photo = jpeg(dir.path(), "a.jpg", &fields);
        assert_eq!(read_place(&photo), Some([20.25, -10.5]));
        assert_eq!(read_place(&jpeg(dir.path(), "b.jpg", &[])), None);
    }

    #[test]
    fn the_place_zero_is_unknown() {
        let dir = tempfile::tempdir().unwrap();
        let fields = [
            ascii(Tag::GPSLatitudeRef, "N"),
            degrees(Tag::GPSLatitude, [0, 0, 0]),
            ascii(Tag::GPSLongitudeRef, "E"),
            degrees(Tag::GPSLongitude, [0, 0, 0]),
        ];
        assert_eq!(read_place(&jpeg(dir.path(), "a.jpg", &fields)), None);
    }
}
