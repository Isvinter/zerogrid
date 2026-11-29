//! Adding photos from disk to a tour.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_app::{App, AppError, AppListener, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_storage::{MediaKind, MediaSource};
use core_track::{Activity, RestParams, SegmentReason};
use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use uuid::Uuid;

/// 2027-01-15 08:00:00 UTC.
const T0: i64 = 1_800_000_000_000;

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("core-app-photos-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(name: &str) -> (App, PathBuf) {
    let dir = dir(name);
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    (app, dir)
}

fn fix(i: i64) -> Fix {
    Fix {
        lat: 47.0 + i as f64 * 5.0 / 111_195.08,
        lon: 11.0,
        ele: Some(700.0),
        time_ms: T0 + i * 1000,
        h_accuracy_m: Some(4.0),
        speed_mps: None,
        course_deg: None,
    }
}

/// A finished track: 0..10 s as bike, 20..30 s as hike.
fn finished_track(app: &App) -> Uuid {
    let id = app
        .start_recording(Activity::Bike)
        .unwrap()
        .track_id
        .unwrap();
    for i in 0..10 {
        app.handle_fix(fix(i));
    }
    app.switch_recording_activity(Activity::Hike).unwrap();
    for i in 20..30 {
        app.handle_fix(fix(i));
    }
    app.stop_recording().unwrap().unwrap();
    id
}

/// The fixture JPEG with an APP1 segment holding `DateTimeOriginal` (taken at
/// UTC+01:00) and the GPS position, as given.
fn jpeg_with_exif(time: Option<&str>, gps: Option<(f64, f64)>) -> Vec<u8> {
    jpeg_with_offset(time, Some("+01:00"), gps)
}

/// Like [`jpeg_with_exif`], with `OffsetTimeOriginal` as given (none: not written).
fn jpeg_with_offset(time: Option<&str>, offset: Option<&str>, gps: Option<(f64, f64)>) -> Vec<u8> {
    let plain =
        std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tours/src/a.jpg"))
            .unwrap();
    let ascii = |s: &str| Value::Ascii(vec![s.as_bytes().to_vec()]);
    let dms = |deg: f64| {
        let d = deg.abs().floor();
        let m = ((deg.abs() - d) * 60.0).floor();
        let s = ((deg.abs() - d) * 60.0 - m) * 60.0;
        Value::Rational(vec![
            Rational {
                num: d as u32,
                denom: 1,
            },
            Rational {
                num: m as u32,
                denom: 1,
            },
            Rational {
                num: (s * 1000.0).round() as u32,
                denom: 1000,
            },
        ])
    };
    let mut fields = Vec::new();
    if let Some(time) = time {
        fields.push(Field {
            tag: Tag::DateTimeOriginal,
            ifd_num: In::PRIMARY,
            value: ascii(time),
        });
        if let Some(offset) = offset {
            fields.push(Field {
                tag: Tag::OffsetTimeOriginal,
                ifd_num: In::PRIMARY,
                value: ascii(offset),
            });
        }
    }
    if let Some((lat, lon)) = gps {
        let side =
            |negative: bool, minus: &str, plus: &str| ascii(if negative { minus } else { plus });
        fields.push(Field {
            tag: Tag::GPSLatitudeRef,
            ifd_num: In::PRIMARY,
            value: side(lat < 0.0, "S", "N"),
        });
        fields.push(Field {
            tag: Tag::GPSLatitude,
            ifd_num: In::PRIMARY,
            value: dms(lat),
        });
        fields.push(Field {
            tag: Tag::GPSLongitudeRef,
            ifd_num: In::PRIMARY,
            value: side(lon < 0.0, "W", "E"),
        });
        fields.push(Field {
            tag: Tag::GPSLongitude,
            ifd_num: In::PRIMARY,
            value: dms(lon),
        });
    }
    if fields.is_empty() {
        return plain;
    }
    let mut writer = Writer::new();
    for field in &fields {
        writer.push_field(field);
    }
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).unwrap();
    let mut app1 = b"Exif\0\0".to_vec();
    app1.extend(tiff.into_inner());
    let mut out = plain[..2].to_vec();
    out.extend([0xFF, 0xE1]);
    out.extend(((app1.len() + 2) as u16).to_be_bytes());
    out.extend(app1);
    out.extend(&plain[2..]);
    out
}

fn write_photo(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn media_files(app: &App) -> Vec<String> {
    std::fs::read_dir(app.media_dir())
        .map(|d| {
            d.map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default()
}

#[test]
fn photo_with_gps_and_time_is_placed_there() {
    let (app, dir) = open("gps");
    let track = finished_track(&app);
    // 09:00:05 at UTC+01:00 is 5 s after T0, in the first section.
    let bytes = jpeg_with_exif(Some("2027:01:15 09:00:05"), Some((47.5, 11.25)));
    let path = write_photo(&dir, "IMG_0001.JPG", &bytes);

    let added = app.add_photo_file(track, &path, 0).unwrap();

    let r = &added.record;
    assert_eq!(r.kind, MediaKind::Photo);
    assert_eq!(r.source, MediaSource::Library);
    assert_eq!(r.time_ms, Some(T0 + 5000));
    assert!((r.lat.unwrap() - 47.5).abs() < 1e-6, "{:?}", r.lat);
    assert!((r.lon.unwrap() - 11.25).abs() < 1e-6, "{:?}", r.lon);
    assert_eq!(added.section, Some(0));
    assert_eq!(r.original_name.as_deref(), Some("IMG_0001.JPG"));
    let file = r.file.as_deref().unwrap();
    assert!(
        file.starts_with("media/") && file.ends_with(".jpg"),
        "{file}"
    );
    assert_eq!(std::fs::read(dir.join(file)).unwrap(), bytes);
    assert_eq!(media_files(&app).len(), 1, "no .part is left");
}

#[test]
fn photo_with_time_only_is_placed_on_the_track() {
    let (app, dir) = open("time-only");
    let track = finished_track(&app);
    let bytes = jpeg_with_exif(Some("2027:01:15 09:00:05"), None);
    let path = write_photo(&dir, "IMG_0002.jpg", &bytes);

    let added = app.add_photo_file(track, &path, 0).unwrap();

    let r = &added.record;
    assert_eq!(r.time_ms, Some(T0 + 5000));
    assert!((r.lat.unwrap() - fix(5).lat).abs() < 1e-9, "{:?}", r.lat);
    assert!((r.lon.unwrap() - 11.0).abs() < 1e-9);
    assert_eq!(added.section, Some(0));
}

#[test]
fn photo_without_exif_has_no_place() {
    let (app, dir) = open("no-exif");
    let track = finished_track(&app);
    let path = write_photo(&dir, "plain.jpeg", &jpeg_with_exif(None, None));

    let added = app.add_photo_file(track, &path, 0).unwrap();

    let r = &added.record;
    assert_eq!((r.lat, r.lon), (None, None));
    assert_eq!(added.section, None);
    // The beginning of the tour.
    assert_eq!(r.time_ms, Some(T0));
    assert!(r.file.as_deref().unwrap().ends_with(".jpeg"));
}

#[test]
fn photo_in_rest_time_belongs_to_the_rest() {
    let (app, dir) = open("rest");
    let track = app
        .start_recording(Activity::Bike)
        .unwrap()
        .track_id
        .unwrap();
    app.set_rest_detection(Some(RestParams::DEFAULT));
    for i in 0..=10 {
        app.handle_fix(fix(i));
    }
    for t in 11..=370 {
        app.handle_fix(Fix {
            time_ms: T0 + t * 1000,
            ..fix(10)
        });
    }
    app.stop_recording().unwrap().unwrap();
    let detail = app.track_detail(track).unwrap();
    let rest = detail
        .sections
        .iter()
        .find(|s| s.reason == SegmentReason::Rest)
        .expect("the track has a rest");
    let time = rest.start_ms + 20_000;
    let local = time::OffsetDateTime::from_unix_timestamp(time / 1000 + 3600).unwrap();
    let stamp = format!(
        "{:04}:{:02}:{:02} {:02}:{:02}:{:02}",
        local.year(),
        u8::from(local.month()),
        local.day(),
        local.hour(),
        local.minute(),
        local.second()
    );
    let path = write_photo(&dir, "rest.jpg", &jpeg_with_exif(Some(&stamp), None));

    let added = app.add_photo_file(track, &path, 0).unwrap();

    assert_eq!(added.record.time_ms, Some(time));
    assert_eq!(added.section, Some(rest.index));
}

#[test]
fn not_an_image_is_refused() {
    let (app, dir) = open("refused");
    let track = finished_track(&app);
    let text = write_photo(&dir, "notes.txt", b"hello");
    let fake = write_photo(&dir, "fake.jpg", b"this is not a picture at all");

    for path in [&text, &fake] {
        let err = app.add_photo_file(track, path, 0).unwrap_err();
        assert!(matches!(err, AppError::MediaFile(_)), "{err:?}");
    }
    assert!(app.track_detail(track).unwrap().media.is_empty());
    assert!(media_files(&app).is_empty(), "{:?}", media_files(&app));
}

#[test]
fn photo_without_offset_uses_the_given_local_offset() {
    let (app, dir) = open("no-offset");
    let track = finished_track(&app);
    // 10:00:05 local; at UTC+02:00 that is 08:00:05 UTC, 5 s after T0.
    let bytes = jpeg_with_offset(Some("2027:01:15 10:00:05"), None, None);
    let path = write_photo(&dir, "local.jpg", &bytes);

    let added = app.add_photo_file(track, &path, 120).unwrap();
    let r = &added.record;
    assert_eq!(r.time_ms, Some(T0 + 5000));
    assert!((r.lat.unwrap() - fix(5).lat).abs() < 1e-9, "{:?}", r.lat);
    assert_eq!(added.section, Some(0));

    // The same photo in UTC is two hours later: off the track.
    let utc = app.add_photo_file(track, &path, 0).unwrap();
    assert_eq!(utc.record.time_ms, Some(T0 + 2 * 3_600_000 + 5000));
    assert_eq!(utc.record.lat, None);
}

/// Some cameras write 0/0 when they do not know where they are.
#[test]
fn gps_of_exactly_zero_is_no_place() {
    let (app, dir) = open("gps-zero");
    let track = finished_track(&app);
    let time = Some("2027:01:15 09:00:05");
    let bytes = jpeg_with_exif(time, Some((0.0, 0.0)));
    let path = write_photo(&dir, "zero.jpg", &bytes);
    let r = app.add_photo_file(track, &path, 0).unwrap().record;
    // Where the track was at that time.
    assert!((r.lat.unwrap() - fix(5).lat).abs() < 1e-9, "{:?}", r.lat);
    assert!((r.lon.unwrap() - 11.0).abs() < 1e-9, "{:?}", r.lon);

    let bytes = jpeg_with_exif(None, Some((0.0, 0.0)));
    let path = write_photo(&dir, "zero-untimed.jpg", &bytes);
    let r = app.add_photo_file(track, &path, 0).unwrap().record;
    assert_eq!((r.lat, r.lon), (None, None));

    // Only one of them being zero is a real place.
    for place in [(0.0, 11.0), (47.0, 0.0)] {
        let path = write_photo(&dir, "real.jpg", &jpeg_with_exif(time, Some(place)));
        let r = app.add_photo_file(track, &path, 0).unwrap().record;
        assert_eq!(r.lat.zip(r.lon), Some(place));
    }
}

/// Such a tour has no beginning that the photo could take its time from.
#[test]
fn photo_without_exif_in_a_tour_without_times() {
    let (app, dir) = open("no-times");
    let gpx = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk><trkseg>
        <trkpt lat="47.0" lon="11.0"/><trkpt lat="47.001" lon="11.0"/>
        </trkseg></trk></gpx>"#;
    let track = app.import_gpx(gpx, Some(Activity::Hike)).unwrap()[0].id;
    let path = write_photo(&dir, "plain.jpg", &jpeg_with_exif(None, None));

    let added = app.add_photo_file(track, &path, 0).unwrap();

    let detail = app.track_detail(track).unwrap();
    assert_eq!(detail.record.started_at_ms, None);
    assert_eq!(detail.media, std::slice::from_ref(&added));
    let r = &added.record;
    assert_eq!((r.time_ms, r.lat, r.lon), (None, None, None));
    assert_eq!(added.section, None);
    assert_eq!(r.original_name.as_deref(), Some("plain.jpg"));
    assert!(dir.join(r.file.as_deref().unwrap()).is_file());
}
