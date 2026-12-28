//! Labels of photos beside their files, and that they are nothing to send.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use core_app::{App, AppListener, MediaInput, PhotoRange, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_storage::{MediaKind, MediaSource, PhotoLabel};
use uuid::Uuid;

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk>
    <name>Seeweg</name><type>hiking</type><trkseg>
    <trkpt lat="10.0" lon="20.0"><time>2027-01-15T08:00:00Z</time></trkpt>
    <trkpt lat="10.1" lon="20.0"><time>2027-01-15T09:00:00Z</time></trkpt>
    </trkseg></trk></gpx>"#;

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn photo(app: &App, dir: &Path, tour: Uuid) -> Uuid {
    let file = format!("media/{}.jpg", Uuid::now_v7());
    std::fs::write(dir.join(&file), b"x").unwrap();
    let input = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some(file),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    app.add_track_media(tour, None, input).unwrap().record.id
}

fn label() -> PhotoLabel {
    PhotoLabel {
        kind: "landscape".into(),
        people: 0,
        words: vec!["Berg".into()],
        sentence: "Ein Berg.".into(),
        model: "seer:1b".into(),
        version: 1,
        made_at_ms: 5,
    }
}

#[test]
fn photos_are_told_apart_by_label_and_file() {
    let dir = std::env::temp_dir().join(format!("core-app-labels-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = dir.as_path();
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    let tour = || app.import_gpx(GPX, None).unwrap()[0].id;
    let (a, b) = (tour(), tour());
    let labelled = photo(&app, dir, a);
    let (open, lost) = (photo(&app, dir, a), photo(&app, dir, a));
    let other = photo(&app, dir, b);
    assert!(app.set_photo_label(labelled, &label()).unwrap());
    std::fs::remove_file(app.photo_file(lost).unwrap()).unwrap();
    assert_eq!(app.photo_file(lost), None);

    let found = |range: PhotoRange| {
        let found = app.photos_by_label(range).unwrap();
        let labelled: Vec<Uuid> = found.labelled.iter().map(|p| p.media).collect();
        let mut unlabelled = found.unlabelled;
        unlabelled.sort();
        (labelled, unlabelled, found.missing_files)
    };
    let mut both = [open, other];
    both.sort();
    assert_eq!(found(PhotoRange::All), (vec![labelled], both.to_vec(), 1));
    assert_eq!(
        found(PhotoRange::Tours(&[a])),
        (vec![labelled], vec![open], 1)
    );
    // Unknown ones do not count at all.
    let named = [labelled, other, Uuid::from_u128(7)];
    assert_eq!(
        found(PhotoRange::Photos(&named)),
        (vec![labelled], vec![other], 0)
    );
    assert_eq!(found(PhotoRange::Photos(&[])), (vec![], vec![], 0));

    assert_eq!(app.photo_label(labelled).unwrap(), Some(label()));
    assert_eq!(app.photo_label(open).unwrap(), None);
    assert!(app.photo_label(Uuid::from_u128(7)).is_err());
    let heads = app
        .tour_heads(&HashSet::from([a, Uuid::from_u128(7)]))
        .unwrap();
    assert_eq!(heads.len(), 1);
    assert_eq!(heads[&a].name.as_deref(), Some("Seeweg"));
    assert_eq!(heads[&a].started_at_ms, Some(1_800_000_000_000));
    drop(app);
    std::fs::remove_dir_all(dir).unwrap();
}
