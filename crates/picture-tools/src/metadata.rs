//! What the EXIF data of a photo say about when and where it was taken.

use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use exif::{DateTime, In, Reader, Tag, Value};
use time::{Date, Month, PrimitiveDateTime, Time};

/// When and where a photo was taken, as far as its file says it.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PictureExif {
    /// As the clock of the camera showed it.
    pub taken: Option<PrimitiveDateTime>,
    /// How far that clock was ahead of UTC, in minutes, as written: it may be
    /// further than any zone is.
    pub offset_min: Option<i16>,
    /// Latitude and longitude.
    pub place: Option<(f64, f64)>,
}

/// Reads the file once. Nothing if it has no (readable) EXIF data.
pub fn read_exif(path: &Path) -> PictureExif {
    let Ok(file) = File::open(path) else {
        return PictureExif::default();
    };
    let Ok(exif) = Reader::new().read_from_container(&mut BufReader::new(file)) else {
        return PictureExif::default();
    };
    let ascii = |tag| match &exif.get_field(tag, In::PRIMARY)?.value {
        Value::Ascii(parts) => parts.first().map(Vec::as_slice),
        _ => None,
    };
    let taken = ascii(Tag::DateTimeOriginal).and_then(|text| {
        let mut taken = DateTime::from_ascii(text).ok()?;
        if let Some(offset) = ascii(Tag::OffsetTimeOriginal) {
            // A blank or broken offset leaves the time without one.
            let _ = taken.parse_offset(offset);
        }
        let date = Date::from_calendar_date(
            i32::from(taken.year),
            Month::try_from(taken.month).ok()?,
            taken.day,
        )
        .ok()?;
        let time = Time::from_hms(taken.hour, taken.minute, taken.second).ok()?;
        Some((PrimitiveDateTime::new(date, time), taken.offset))
    });
    let degrees = |tag, reference| {
        let Value::Rational(parts) = &exif.get_field(tag, In::PRIMARY)?.value else {
            return None;
        };
        let [d, m, s] = parts.as_slice() else {
            return None;
        };
        let value = d.to_f64() + m.to_f64() / 60.0 + s.to_f64() / 3600.0;
        let negative = matches!(ascii(reference)?.first(), Some(b'S' | b'W'));
        value
            .is_finite()
            .then_some(if negative { -value } else { value })
    };
    let place = degrees(Tag::GPSLatitude, Tag::GPSLatitudeRef)
        .zip(degrees(Tag::GPSLongitude, Tag::GPSLongitudeRef))
        .filter(|(lat, lon)| lat.abs() <= 90.0 && lon.abs() <= 180.0)
        // Written by cameras that do not know where they are.
        .filter(|place| *place != (0.0, 0.0));
    PictureExif {
        taken: taken.map(|(clock, _)| clock),
        offset_min: taken.and_then(|(_, offset)| offset),
        place,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;
    use std::path::PathBuf;

    use exif::experimental::Writer;
    use exif::{Field, Rational};
    use time::{Date, Month, Time};

    use super::*;

    fn ascii(tag: Tag, text: &str) -> Field {
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![text.as_bytes().to_vec()]),
        }
    }

    fn degrees(tag: Tag, degrees: u32) -> Field {
        let part = |num| Rational { num, denom: 1 };
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(vec![part(degrees), part(30), part(0)]),
        }
    }

    /// A JPEG without a picture that carries `fields` as EXIF data.
    fn jpeg(dir: &tempfile::TempDir, fields: &[Field]) -> PathBuf {
        let mut writer = Writer::new();
        fields.iter().for_each(|f| writer.push_field(f));
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let tiff = tiff.into_inner();
        let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
        bytes.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        bytes.extend(b"Exif\0\0");
        bytes.extend(tiff);
        bytes.extend([0xFF, 0xD9]);
        let path = dir.path().join("a.jpg");
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn clock() -> PrimitiveDateTime {
        PrimitiveDateTime::new(
            Date::from_calendar_date(2013, Month::July, 13).unwrap(),
            Time::from_hms(7, 20, 0).unwrap(),
        )
    }

    fn read_time(time: &str, offset: Option<&str>) -> PictureExif {
        let dir = tempfile::tempdir().unwrap();
        let mut fields = vec![ascii(Tag::DateTimeOriginal, time)];
        fields.extend(offset.map(|o| ascii(Tag::OffsetTimeOriginal, o)));
        read_exif(&jpeg(&dir, &fields))
    }

    #[test]
    fn the_time_is_as_written_and_the_offset_beside_it() {
        let found = read_time("2013:07:13 07:20:00", Some("-03:30"));
        assert_eq!(found.taken, Some(clock()));
        assert_eq!(found.offset_min, Some(-210));
        assert_eq!(found.place, None);
    }

    #[test]
    fn an_invalid_offset_text_is_ignored() {
        for offset in [None, Some("      "), Some("seven")] {
            let found = read_time("2013:07:13 07:20:00", offset);
            assert_eq!(found.taken, Some(clock()));
            assert_eq!(found.offset_min, None);
        }
    }

    /// What the caller makes of it is its own decision.
    #[test]
    fn an_offset_no_zone_has_is_given_as_written() {
        let found = read_time("2013:07:13 07:20:00", Some("+99:00"));
        assert_eq!(found.offset_min, Some(5940));
    }

    #[test]
    fn an_invalid_date_gives_no_time() {
        for time in ["2013:02:30 07:20:00", "2013:07:13 25:00:00", "yesterday"] {
            assert_eq!(read_time(time, Some("+01:00")), PictureExif::default());
        }
    }

    #[test]
    fn the_place_is_kept_without_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let fields = [
            ascii(Tag::GPSLatitudeRef, "S"),
            degrees(Tag::GPSLatitude, 10),
            ascii(Tag::GPSLongitudeRef, "E"),
            degrees(Tag::GPSLongitude, 20),
        ];
        let found = read_exif(&jpeg(&dir, &fields));
        assert_eq!(found.taken, None);
        assert_eq!(found.place, Some((-10.5, 20.5)));
    }

    #[test]
    fn a_place_off_the_globe_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let fields = [
            ascii(Tag::GPSLatitudeRef, "N"),
            degrees(Tag::GPSLatitude, 90),
            ascii(Tag::GPSLongitudeRef, "E"),
            degrees(Tag::GPSLongitude, 20),
        ];
        assert_eq!(read_exif(&jpeg(&dir, &fields)).place, None);
    }

    #[test]
    fn a_missing_file_says_nothing() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(
            read_exif(&dir.path().join("none.jpg")),
            PictureExif::default()
        );
    }
}
