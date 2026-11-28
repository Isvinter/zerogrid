//! Importing tour packages exported by Trail into Base.
//!
//! The media files in `fixtures/tours/src/` are tiny and were made with:
//!
//! ```sh
//! ffmpeg -f lavfi -i color=c=blue:s=64x48 -frames:v 1 a.jpg
//! ffmpeg -f lavfi -i color=c=green:s=64x48 -frames:v 1 b.jpg
//! ffmpeg -f lavfi -i color=c=red:s=64x48 -frames:v 1 c.jpg
//! ffmpeg -f lavfi -i color=c=yellow:s=64x48 -frames:v 1 d.jpg
//! ffmpeg -f lavfi -i sine=frequency=440:duration=1 -c:a aac -b:a 32k voice.m4a
//! ```
//!
//! `cargo test -p core-app --test tour_import -- --ignored write_tour_fixture`
//! writes `fixtures/tours/zugspitze-mini.zip` from them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_app::{
    App, AppError, AppListener, ImportMode, MediaInput, RecordingStatus, SectionInfo, TourImport,
    TourManifest,
};
use core_gpx::{GpxDocument, parse_gpx, write_gpx};
use core_location::{Fix, SourceStatus};
use core_storage::{MediaKind, MediaSource};
use core_track::SegmentReason;
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// 2027-01-15 08:00:00 UTC.
const T0: i64 = 1_800_000_000_000;
/// Seconds between the points of the fixture track.
const STEP_S: i64 = 30;

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "core-app-tour-import-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// App A (Trail) and App B (Base) in folders of their own, and a folder for packages.
struct Pair {
    a: App,
    b: App,
    dir: PathBuf,
}

fn pair(name: &str) -> Pair {
    let dir = temp_dir(name);
    for sub in ["a", "b", "out"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    Pair {
        a: App::open(&dir.join("a/app.sqlite"), Arc::new(Quiet)).unwrap(),
        b: App::open(&dir.join("b/app.sqlite"), Arc::new(Quiet)).unwrap(),
        dir,
    }
}

fn fixture_src(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/tours/src")
        .join(name)
}

/// Copies a fixture file into the media folder of `app`.
fn media_file(app: &App, name: &str, as_name: &str) -> String {
    std::fs::create_dir_all(app.media_dir()).unwrap();
    std::fs::copy(fixture_src(name), app.media_dir().join(as_name)).unwrap();
    format!("media/{as_name}")
}

/// Time of point `i` of the fixture track.
fn time(i: i64) -> i64 {
    T0 + i * STEP_S * 1000
}

/// Position of point `i`: 10 m further north per point, near the Zugspitze.
fn place(i: i64) -> (f64, f64) {
    (47.40 + i as f64 * 10.0 / 111_195.08, 10.99)
}

/// Where the walk is at point `i`: during the rest (points 21..=30) it stays.
fn walked(i: i64) -> i64 {
    match i {
        ..=20 => i,
        21..=30 => 20,
        _ => i - 10,
    }
}

fn point_xml(i: i64) -> String {
    let p = walked(i);
    let (lat, lon) = place(p);
    let t = time::OffsetDateTime::from_unix_timestamp(time(i) / 1000)
        .unwrap()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap();
    format!(
        "<trkpt lat=\"{lat:.7}\" lon=\"{lon:.7}\"><ele>{:.1}</ele><time>{t}</time></trkpt>",
        1000.0 + p as f64 * 2.0
    )
}

fn segment_xml(points: std::ops::RangeInclusive<i64>, activity: &str, reason: &str) -> String {
    let points: String = points.map(point_xml).collect();
    format!(
        "<trkseg>{points}<extensions><zg:section activity=\"{activity}\" reason=\"{reason}\"/></extensions></trkseg>"
    )
}

/// Three sections: hiking (points 0..=20), a rest (21..=30), hiking (31..=50).
fn tour_gpx() -> String {
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\
         <gpx version=\"1.1\" creator=\"test\" xmlns=\"http://www.topografix.com/GPX/1/1\" \
         xmlns:zg=\"urn:zerogrid:gpx:1\"><trk><name>Zugspitze mini</name><type>hike</type>\
         {}{}{}</trk></gpx>",
        segment_xml(0..=20, "hike", "start"),
        segment_xml(21..=30, "hike", "rest"),
        segment_xml(31..=50, "hike", "rest_end"),
    )
}

/// The ids of the fixture tour in App A.
struct Tour {
    id: Uuid,
    sections: Vec<Uuid>,
    /// Photos a, b, c, d.
    photos: Vec<Uuid>,
    voice: Uuid,
    text: Uuid,
}

impl Tour {
    fn media(&self) -> Vec<Uuid> {
        let mut all = self.photos.clone();
        all.extend([self.voice, self.text]);
        all
    }
}

fn add_media(
    app: &App,
    track: Uuid,
    section: usize,
    kind: MediaKind,
    file: Option<String>,
    text: Option<&str>,
    point: i64,
) -> Uuid {
    let source = match kind {
        MediaKind::Photo => MediaSource::Camera,
        MediaKind::Voice => MediaSource::Spoken,
        MediaKind::Text => MediaSource::Typed,
    };
    let (lat, lon) = place(walked(point));
    app.add_track_media(
        track,
        Some(section),
        MediaInput {
            kind,
            source,
            file,
            text: text.map(str::to_owned),
            time_ms: Some(time(point) + 5_000),
            lat: Some(lat),
            lon: Some(lon),
        },
    )
    .unwrap()
    .record
    .id
}

/// The fixture tour in `app`: 3 sections, 4 photos (2 in the rest), a voice
/// note with audio and no text, a text note.
fn build_tour(app: &App) -> Tour {
    let id = app.import_gpx(&tour_gpx(), None).unwrap()[0].id;
    let sections = app.section_ids(id).unwrap();
    let photo = |section, name: &str, point| {
        let file = media_file(app, name, &format!("{}-{name}", Uuid::now_v7()));
        add_media(app, id, section, MediaKind::Photo, Some(file), None, point)
    };
    let photos = vec![
        photo(0, "a.jpg", 10),
        photo(1, "b.jpg", 23),
        photo(1, "c.jpg", 27),
        photo(2, "d.jpg", 40),
    ];
    let voice_file = media_file(app, "voice.m4a", &format!("{}.m4a", Uuid::now_v7()));
    let voice = add_media(app, id, 2, MediaKind::Voice, Some(voice_file), None, 45);
    let text = add_media(
        app,
        id,
        0,
        MediaKind::Text,
        None,
        Some("Blick auf den Eibsee"),
        5,
    );
    Tour {
        id,
        sections,
        photos,
        voice,
        text,
    }
}

fn export(p: &Pair, tour: &Tour, name: &str) -> PathBuf {
    let dest = p.dir.join("out").join(name);
    p.a.export_tour(tour.id, &dest, 60).unwrap();
    dest
}

fn read_zip(path: &Path) -> Vec<(String, Vec<u8>)> {
    let mut zip = ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    (0..zip.len())
        .map(|i| {
            let mut entry = zip.by_index(i).unwrap();
            let mut data = Vec::new();
            entry.read_to_end(&mut data).unwrap();
            (entry.name().unwrap().into_owned(), data)
        })
        .collect()
}

fn write_zip(path: &Path, entries: &[(String, Vec<u8>)]) {
    let mut zip = ZipWriter::new(std::fs::File::create(path).unwrap());
    for (name, data) in entries {
        zip.start_file(name.as_str(), SimpleFileOptions::default())
            .unwrap();
        zip.write_all(data).unwrap();
    }
    zip.finish().unwrap();
}

/// Rewrites a package: `edit` may change the manifest, the GPX and the entries.
fn rewrite(
    path: &Path,
    edit: impl FnOnce(&mut TourManifest, &mut GpxDocument, &mut Vec<(String, Vec<u8>)>),
) {
    let mut entries = read_zip(path);
    let get = |entries: &[(String, Vec<u8>)], name: &str| {
        entries
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| d.clone())
            .unwrap()
    };
    let mut manifest: TourManifest = serde_json::from_slice(&get(&entries, "tour.json")).unwrap();
    let mut gpx = parse_gpx(&String::from_utf8(get(&entries, "track.gpx")).unwrap()).unwrap();
    edit(&mut manifest, &mut gpx, &mut entries);
    for (name, data) in &mut entries {
        match name.as_str() {
            "tour.json" => *data = serde_json::to_vec_pretty(&manifest).unwrap(),
            "track.gpx" => *data = write_gpx(&gpx).unwrap().into_bytes(),
            _ => {}
        }
    }
    write_zip(path, &entries);
}

fn imported(result: TourImport) -> (core_storage::TrackRecord, usize) {
    match result {
        TourImport::Imported { track, added } => (track, added),
        other => panic!("expected Imported, got {other:?}"),
    }
}

fn merged(result: TourImport) -> (usize, bool) {
    match result {
        TourImport::Merged {
            added,
            track_changed,
            ..
        } => (added, track_changed),
        other => panic!("expected Merged, got {other:?}"),
    }
}

/// Media of a track in `app` by id.
fn media_of(app: &App, track: Uuid) -> HashMap<Uuid, core_app::MediaDetail> {
    app.track_detail(track)
        .unwrap()
        .media
        .into_iter()
        .map(|m| (m.record.id, m))
        .collect()
}

/// Every file below `dir`, relative to it.
fn files_below(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for entry in entries {
        let path = entry.unwrap().path();
        if path.is_dir() {
            out.extend(files_below(&path));
        } else {
            out.push(path);
        }
    }
    out
}

#[test]
fn import_into_empty_base_keeps_ids() {
    let p = pair("empty");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");

    let (track, added) = imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!(track.id, tour.id);
    assert_eq!(track.name.as_deref(), Some("Zugspitze mini"));
    assert_eq!(added, 6);
    assert_eq!(p.b.section_ids(tour.id).unwrap(), tour.sections);

    let detail = p.b.track_detail(tour.id).unwrap();
    assert_eq!(detail.sections.len(), 3);
    assert_eq!(detail.sections[1].reason, SegmentReason::Rest);
    let source = media_of(&p.a, tour.id);
    let media = media_of(&p.b, tour.id);
    let mut ids: Vec<Uuid> = media.keys().copied().collect();
    let mut expected = tour.media();
    ids.sort();
    expected.sort();
    assert_eq!(ids, expected);
    for (id, m) in &media {
        let a = &source[id].record;
        assert_eq!(m.record.segment_id, a.segment_id, "section of {id}");
        assert_eq!(m.record.time_ms, a.time_ms);
        assert_eq!(m.record.lat, a.lat);
        assert_eq!(m.record.text, a.text);
        assert_eq!(m.record.created_at_ms, a.created_at_ms);
    }
    for photo in &tour.photos {
        let file = media[photo].record.file.clone().unwrap();
        assert_eq!(file, format!("media/{photo}.jpg"));
        assert!(p.dir.join("b").join(&file).is_file());
    }
    let voice = media[&tour.voice].record.file.clone().unwrap();
    assert_eq!(voice, format!("media/{}.m4a", tour.voice));
    assert_eq!(
        std::fs::read(p.dir.join("b").join(voice)).unwrap(),
        std::fs::read(fixture_src("voice.m4a")).unwrap()
    );
    assert_eq!(media[&tour.text].record.file, None);
    // Nothing left half-written.
    assert!(
        files_below(&p.b.media_dir())
            .iter()
            .all(|f| f.extension().is_some_and(|e| e != "part"))
    );
}

#[test]
fn second_import_adds_nothing() {
    let p = pair("twice");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());

    let (added, changed) = merged(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!((added, changed), (0, false));
    assert_eq!(media_of(&p.b, tour.id).len(), 6);
    assert_eq!(p.b.list_tracks().unwrap().len(), 1);
    assert_eq!(files_below(&p.b.media_dir()).len(), 5);
}

#[test]
fn new_media_in_trail_are_added_base_edits_stay() {
    let p = pair("merge");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());

    p.b.set_media_text(tour.text, "In Base geändert").unwrap();
    p.b.delete_media(tour.photos[0]).unwrap();
    p.a.set_media_text(tour.text, "In Trail geändert").unwrap();
    let file = media_file(&p.a, "d.jpg", "new.jpg");
    let new = add_media(&p.a, tour.id, 2, MediaKind::Photo, Some(file), None, 48);
    let zip = export(&p, &tour, "tour2.zip");

    let (added, changed) = merged(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!((added, changed), (1, false));
    let media = media_of(&p.b, tour.id);
    assert_eq!(
        media[&tour.text].record.text.as_deref(),
        Some("In Base geändert")
    );
    assert!(!media.contains_key(&tour.photos[0]));
    assert!(
        !p.b.media_dir()
            .join(format!("{}.jpg", tour.photos[0]))
            .exists()
    );
    assert_eq!(media[&new].record.segment_id, Some(tour.sections[2]));
    assert!(p.b.media_dir().join(format!("{new}.jpg")).is_file());
}

#[test]
fn changed_track_is_reported_then_replaced() {
    let p = pair("changed");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());

    // Split the last section (points 31..=50) after point 42: the photo at
    // point 40 stays, the voice note at point 45 belongs to the new section.
    let split = Uuid::now_v7();
    rewrite(&zip, |manifest, gpx, _| {
        let track = &mut gpx.tracks[0];
        let mut tail = track.segments[2].clone();
        tail.points = track.segments[2].points.split_off(12);
        tail.reason = SegmentReason::ActivityChange;
        track.segments.push(tail);
        let mut info: SectionInfo = manifest.sections[2].clone();
        info.id = split;
        info.index = 3;
        info.reason = SegmentReason::ActivityChange;
        manifest.sections.push(info);
    });

    let before = p.b.track_detail(tour.id).unwrap();
    let (added, changed) = merged(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!((added, changed), (0, true));
    assert_eq!(p.b.track_detail(tour.id).unwrap(), before);

    let (added, changed) = merged(p.b.import_tour(&zip, ImportMode::ReplaceTrack).unwrap());
    assert_eq!((added, changed), (0, true));
    let mut sections = tour.sections.clone();
    sections.push(split);
    assert_eq!(p.b.section_ids(tour.id).unwrap(), sections);
    let detail = p.b.track_detail(tour.id).unwrap();
    assert_eq!(detail.line[2].len(), 12);
    assert_eq!(detail.line[3].len(), 8);
    let media = media_of(&p.b, tour.id);
    assert_eq!(media[&tour.photos[0]].record.segment_id, Some(sections[0]));
    assert_eq!(media[&tour.photos[1]].record.segment_id, Some(sections[1]));
    assert_eq!(media[&tour.photos[3]].record.segment_id, Some(sections[2]));
    assert_eq!(media[&tour.voice].record.segment_id, Some(split));

    // Now the same as the package.
    let (added, changed) = merged(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!((added, changed), (0, false));
}

#[test]
fn deleted_tour_asks_then_recreates() {
    let p = pair("deleted");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    p.b.delete_track(tour.id).unwrap();

    for mode in [ImportMode::Default, ImportMode::ReplaceTrack] {
        match p.b.import_tour(&zip, mode).unwrap() {
            TourImport::Deleted { track_id, name } => {
                assert_eq!(track_id, tour.id);
                assert_eq!(name.as_deref(), Some("Zugspitze mini"));
            }
            other => panic!("expected Deleted, got {other:?}"),
        }
    }
    assert!(p.b.list_tracks().unwrap().is_empty());
    assert!(files_below(&p.b.media_dir()).is_empty());

    let (track, added) = imported(p.b.import_tour(&zip, ImportMode::Recreate).unwrap());
    assert_eq!(track.id, tour.id);
    assert_eq!(added, 6);
    assert_eq!(media_of(&p.b, tour.id).len(), 6);
    assert_eq!(files_below(&p.b.media_dir()).len(), 5);
}

fn assert_refused(p: &Pair, zip: &Path) {
    let err = p.b.import_tour(zip, ImportMode::Default).unwrap_err();
    assert!(matches!(err, AppError::TourPackage(_)), "{err:?}");
    assert_eq!(err.code(), "tour_package");
    assert!(p.b.list_tracks().unwrap().is_empty());
    assert!(files_below(&p.b.media_dir()).is_empty());
}

#[test]
fn not_a_package_is_refused_and_leaves_nothing() {
    let p = pair("refused");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");

    let no_manifest = p.dir.join("out/no-manifest.zip");
    let entries: Vec<_> = read_zip(&zip)
        .into_iter()
        .filter(|(n, _)| n != "tour.json")
        .collect();
    write_zip(&no_manifest, &entries);
    assert_refused(&p, &no_manifest);

    let version_2 = p.dir.join("out/version-2.zip");
    std::fs::copy(&zip, &version_2).unwrap();
    rewrite(&version_2, |manifest, _, _| manifest.version = 2);
    assert_refused(&p, &version_2);

    let sections = p.dir.join("out/sections.zip");
    std::fs::copy(&zip, &sections).unwrap();
    rewrite(&sections, |manifest, _, _| {
        manifest.sections.pop();
    });
    assert_refused(&p, &sections);

    let not_zip = p.dir.join("out/not.zip");
    std::fs::write(&not_zip, "just text").unwrap();
    assert_refused(&p, &not_zip);
}

#[test]
fn hostile_paths_are_ignored() {
    let p = pair("hostile");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    let photo = tour.photos[0];
    rewrite(&zip, |manifest, _, entries| {
        let m = manifest.media.iter_mut().find(|m| m.id == photo).unwrap();
        m.file = Some("fotos/../../evil.jpg".to_owned());
        entries.retain(|(n, _)| !n.contains(&photo.to_string()));
        entries.push(("fotos/../../evil.jpg".to_owned(), b"evil".to_vec()));
        entries.push(("../evil.jpg".to_owned(), b"evil".to_vec()));
    });

    let (_, added) = imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!(added, 5);
    assert!(!media_of(&p.b, tour.id).contains_key(&photo));
    let all = files_below(&p.dir);
    assert!(
        all.iter()
            .all(|f| f.file_name().is_some_and(|n| n != "evil.jpg")),
        "{all:?}"
    );
    assert!(!p.dir.parent().unwrap().join("evil.jpg").exists());
    assert_eq!(files_below(&p.b.media_dir()).len(), 4);
}

/// Every live medium of `track` in `app` that names a file has it.
fn assert_files_present(app: &App, data: &Path, track: Uuid) {
    for m in media_of(app, track).values() {
        if let Some(file) = &m.record.file {
            assert!(data.join(file).is_file(), "{file} of {}", m.record.id);
        }
    }
    let parts: Vec<_> = files_below(&app.media_dir())
        .into_iter()
        .filter(|f| f.extension().is_some_and(|e| e == "part"))
        .collect();
    assert!(parts.is_empty(), "{parts:?}");
}

#[test]
fn media_known_from_another_tour_keep_their_files() {
    let p = pair("known-elsewhere");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    let photo = p.b.media_dir().join(format!("{}.jpg", tour.photos[0]));
    let before = std::fs::read(&photo).unwrap();

    // Another tour whose media carry the same ids, with other content.
    let other = p.dir.join("out/other.zip");
    std::fs::copy(&zip, &other).unwrap();
    let other_id = Uuid::now_v7();
    rewrite(&other, |manifest, _, entries| {
        manifest.tour.id = other_id;
        for section in &mut manifest.sections {
            section.id = Uuid::now_v7();
        }
        for (name, data) in entries.iter_mut() {
            if name.starts_with("fotos/") {
                *data = b"other".to_vec();
            }
        }
    });
    let (track, added) = imported(p.b.import_tour(&other, ImportMode::Default).unwrap());
    assert_eq!(track.id, other_id);
    assert_eq!(added, 0);
    assert_eq!(std::fs::read(&photo).unwrap(), before);
    assert_eq!(media_of(&p.b, tour.id).len(), 6);
    assert_files_present(&p.b, &p.dir.join("b"), tour.id);

    // Recreating the other tour after deleting it leaves them alone as well.
    p.b.delete_track(other_id).unwrap();
    let (_, added) = imported(p.b.import_tour(&other, ImportMode::Recreate).unwrap());
    assert_eq!(added, 0);
    assert_eq!(std::fs::read(&photo).unwrap(), before);
    assert_files_present(&p.b, &p.dir.join("b"), tour.id);
}

#[test]
fn imports_at_the_same_time_leave_every_record_its_file() {
    for round in 0..4 {
        let p = pair(&format!("parallel-{round}"));
        let tour = build_tour(&p.a);
        let zip = export(&p, &tour, "tour.zip");
        let results: Vec<TourImport> = std::thread::scope(|s| {
            let runs: Vec<_> = (0..3)
                .map(|_| s.spawn(|| p.b.import_tour(&zip, ImportMode::Default).unwrap()))
                .collect();
            runs.into_iter().map(|r| r.join().unwrap()).collect()
        });
        let firsts = results
            .iter()
            .filter(|r| matches!(r, TourImport::Imported { added: 6, .. }))
            .count();
        assert_eq!(firsts, 1, "{results:?}");
        assert_eq!(media_of(&p.b, tour.id).len(), 6);
        assert_files_present(&p.b, &p.dir.join("b"), tour.id);
        assert_eq!(files_below(&p.b.media_dir()).len(), 5);
    }
}

#[test]
fn voice_note_without_file_keeps_text() {
    let p = pair("voice-text");
    let tour = build_tour(&p.a);
    p.a.set_media_transcript(tour.voice, "Gipfel erreicht")
        .unwrap();
    let file = media_of(&p.a, tour.id)[&tour.voice]
        .record
        .file
        .clone()
        .unwrap();
    std::fs::remove_file(p.dir.join("a").join(file)).unwrap();
    // A second voice note without file nor text is not taken over.
    let zip = export(&p, &tour, "tour.zip");
    let silent = Uuid::now_v7();
    rewrite(&zip, |manifest, _, _| {
        let mut m = manifest
            .media
            .iter()
            .find(|m| m.id == tour.voice)
            .unwrap()
            .clone();
        m.id = silent;
        m.text = None;
        manifest.media.push(m);
    });

    let (_, added) = imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    assert_eq!(added, 6);
    let media = media_of(&p.b, tour.id);
    let voice = &media[&tour.voice].record;
    assert_eq!(voice.file, None);
    assert_eq!(voice.text.as_deref(), Some("Gipfel erreicht"));
    assert!(voice.transcribed);
    assert!(!media.contains_key(&silent));

    // A voice note may also be added without audio if it has a text.
    let added =
        p.b.add_track_media(
            tour.id,
            None,
            MediaInput {
                kind: MediaKind::Voice,
                source: MediaSource::Spoken,
                file: None,
                text: Some("Nur Text".to_owned()),
                time_ms: None,
                lat: None,
                lon: None,
            },
        )
        .unwrap();
    assert_eq!(added.record.file, None);
    let err =
        p.b.add_track_media(
            tour.id,
            None,
            MediaInput {
                kind: MediaKind::Voice,
                source: MediaSource::Spoken,
                file: None,
                text: Some("  ".to_owned()),
                time_ms: None,
                lat: None,
                lon: None,
            },
        )
        .unwrap_err();
    assert_eq!(err.code(), "invalid_media");
}

#[test]
fn delete_media_audio_requires_text() {
    let p = pair("delete-audio");
    let tour = build_tour(&p.a);
    let zip = export(&p, &tour, "tour.zip");
    imported(p.b.import_tour(&zip, ImportMode::Default).unwrap());
    let audio = p.b.media_dir().join(format!("{}.m4a", tour.voice));
    assert!(audio.is_file());

    let err = p.b.delete_media_audio(tour.voice).unwrap_err();
    assert_eq!(err.code(), "invalid_media");
    let err = p.b.delete_media_audio(tour.photos[0]).unwrap_err();
    assert_eq!(err.code(), "invalid_media");
    assert!(audio.is_file());

    p.b.set_media_transcript(tour.voice, "Gipfel erreicht")
        .unwrap();
    let detail = p.b.delete_media_audio(tour.voice).unwrap();
    assert_eq!(detail.record.file, None);
    assert_eq!(detail.record.text.as_deref(), Some("Gipfel erreicht"));
    assert!(!audio.exists());
    assert_eq!(media_of(&p.b, tour.id)[&tour.voice].record.file, None);
}

#[test]
fn modes_are_named_in_snake_case() {
    assert_eq!(
        serde_json::to_string(&ImportMode::ReplaceTrack).unwrap(),
        "\"replace_track\""
    );
    let deleted = TourImport::Deleted {
        track_id: Uuid::nil(),
        name: None,
    };
    let json = serde_json::to_value(&deleted).unwrap();
    assert_eq!(json["kind"], "deleted");
}

/// Writes `fixtures/tours/zugspitze-mini.zip`, the package later tests and the
/// UI self-tests import.
#[test]
#[ignore = "writes the fixture into the repository"]
fn write_tour_fixture() {
    let p = pair("fixture");
    let tour = build_tour(&p.a);
    let dest =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/tours/zugspitze-mini.zip");
    p.a.export_tour(tour.id, &dest, 60).unwrap();
    let size = std::fs::metadata(&dest).unwrap().len();
    assert!(size < 200 * 1024, "{size} bytes");
    // The fixture imports as it should.
    let (_, added) = imported(p.b.import_tour(&dest, ImportMode::Default).unwrap());
    assert_eq!(added, 6);
}
