//! The marks of a tour: what decides whether Base's import would take over anything.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;
use std::sync::Arc;

use core_app::{App, AppListener, MediaInput, RecordingStatus, TourMarks};
use core_location::{Fix, SourceStatus};
use core_storage::{MediaKind, MediaSource};
use uuid::Uuid;

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

struct Pair {
    phone: App,
    base: App,
    dir: PathBuf,
}

fn pair(name: &str) -> Pair {
    let dir = std::env::temp_dir().join(format!(
        "core-app-transfer-marks-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["phone", "base"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    Pair {
        phone: App::open(&dir.join("phone/app.sqlite"), Arc::new(Quiet)).unwrap(),
        base: App::open(&dir.join("base/app.sqlite"), Arc::new(Quiet)).unwrap(),
        dir,
    }
}

/// 2027-01-15 08:00:00 UTC.
const T0: i64 = 1_800_000_000_000;

fn point_xml(i: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp(T0 / 1000 + i * 30)
        .unwrap()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    format!(
        "<trkpt lat=\"{:.7}\" lon=\"10.99\"><ele>1000</ele><time>{t}</time></trkpt>",
        47.40 + i as f64 * 0.0001
    )
}

fn segment_xml(points: std::ops::Range<i64>, activity: &str, reason: &str) -> String {
    let points: String = points.map(point_xml).collect();
    format!(
        "<trkseg>{points}<extensions><zg:section activity=\"{activity}\" reason=\"{reason}\"/></extensions></trkseg>"
    )
}

/// Hiking, a rest, biking.
fn gpx() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <gpx version=\"1.1\" creator=\"test\" xmlns=\"http://www.topografix.com/GPX/1/1\" \
         xmlns:zg=\"urn:zerogrid:gpx:1\"><trk><name>Mixed</name><type>hike</type>{}{}{}</trk></gpx>",
        segment_xml(0..20, "hike", "start"),
        segment_xml(20..30, "hike", "rest"),
        segment_xml(30..50, "bike", "activity_change"),
    )
}

fn add(app: &App, track: Uuid, kind: MediaKind, file: Option<String>, text: Option<&str>) -> Uuid {
    let source = match kind {
        MediaKind::Photo => MediaSource::Camera,
        MediaKind::Voice => MediaSource::Spoken,
        MediaKind::Text => MediaSource::Typed,
    };
    app.add_track_media(
        track,
        Some(0),
        MediaInput {
            kind,
            source,
            file,
            text: text.map(str::to_owned),
            time_ms: Some(T0 + 5_000),
            lat: Some(47.4),
            lon: Some(10.99),
        },
    )
    .unwrap()
    .record
    .id
}

fn photo(app: &App, track: Uuid) -> Uuid {
    std::fs::create_dir_all(app.media_dir()).unwrap();
    let name = format!("{}.jpg", Uuid::now_v7());
    std::fs::copy(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tours/src/a.jpg"),
        app.media_dir().join(&name),
    )
    .unwrap();
    add(
        app,
        track,
        MediaKind::Photo,
        Some(format!("media/{name}")),
        None,
    )
}

fn sorted(mut marks: TourMarks) -> TourMarks {
    marks.media.sort();
    marks
}

#[test]
fn marks_survive_package_and_import() {
    let p = pair("survive");
    let id = p.phone.import_gpx(&gpx(), None).unwrap()[0].id;
    photo(&p.phone, id);
    add(
        &p.phone,
        id,
        MediaKind::Text,
        None,
        Some("Blick auf den See"),
    );

    let marks = p.phone.tour_marks(id).unwrap();
    assert_eq!(marks.tour_id, id);
    assert_eq!(marks.sections.len(), 3);
    assert_eq!(
        marks.sections.iter().map(|s| s.points).collect::<Vec<_>>(),
        [20, 10, 20]
    );
    assert_eq!(marks.media.len(), 2);

    let zip = p.dir.join("tour.zip");
    p.phone.export_tour(id, &zip, 60).unwrap();
    p.base
        .import_tour(&zip, core_app::ImportMode::Default)
        .unwrap();
    assert_eq!(
        sorted(p.base.tour_marks(id).unwrap()),
        sorted(p.phone.tour_marks(id).unwrap())
    );
}

#[test]
fn news_is_only_what_import_takes() {
    let p = pair("news");
    let id = p.phone.import_gpx(&gpx(), None).unwrap()[0].id;
    let photo_id = photo(&p.phone, id);
    let note = add(&p.phone, id, MediaKind::Text, None, Some("Text"));
    let done = p.phone.tour_marks(id).unwrap();
    assert!(!done.has_news(&done));

    // Name, note text and a deleted medium are not news.
    p.phone.rename_track(id, "Anders").unwrap();
    p.phone.set_media_text(note, "Neuer Text").unwrap();
    p.phone.delete_media(photo_id).unwrap();
    let now = p.phone.tour_marks(id).unwrap();
    assert_eq!(now.media, [note]);
    assert!(!now.has_news(&done));
    assert!(now.same_track(&done));

    // A new photo is.
    let fresh = photo(&p.phone, id);
    let now = p.phone.tour_marks(id).unwrap();
    assert!(now.has_news(&done));
    assert!(now.same_track(&done));
    assert!(now.media.contains(&fresh));

    // The same media in another order are not.
    let mut shuffled = done.clone();
    shuffled.media.reverse();
    assert!(!done.has_news(&shuffled));

    // Another activity of a section, or another number of points, is.
    let mut other = done.clone();
    other.sections[2].activity = core_storage_activity_other(other.sections[2].activity);
    assert!(other.has_news(&done));
    assert!(!other.same_track(&done));
    let mut fewer = done.clone();
    fewer.sections[0].points -= 1;
    assert!(fewer.has_news(&done));
    let mut reason = done.clone();
    reason.sections[1].reason = core_track::SegmentReason::Gap;
    assert!(!reason.same_track(&done));
}

fn core_storage_activity_other(a: core_track::Activity) -> core_track::Activity {
    if a == core_track::Activity::Hike {
        core_track::Activity::Bike
    } else {
        core_track::Activity::Hike
    }
}
