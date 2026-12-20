//! The store of a sync round on the app's storage and media folder: a Trail
//! (`a`) and a Base (`b`) of the same user in throw-away folders, a real test
//! server, rounds run by hand: the apps start none by themselves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::time::Duration;

use common::position;
use common::sync::{
    MOBILE, PASSWORD, Unsigned, WIFI, World, now_ms, put_files_at_the_server, quiet, upload,
};
use core_app::{App, AppError, FileState, ImportMode, MediaInput, SignIn};
use core_location::Fix;
use core_storage::{
    MediaKind, MediaSource, Scope, Storage, SyncBacklog, SyncKind, SyncState, TrackState,
};
use core_sync::items::{FileRef, Item, KIND_MEDIA, KIND_TRACK, PushOutcome, ROLE_POINTS};
use core_sync::store::MAX_FILE_BYTES;
use core_track::{Activity, SECTION_RULES_VERSION, SegmentReason};
use serde_json::json;
use uuid::Uuid;

const DAY_MS: i64 = 86_400_000;

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Imported</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// A recorded tour of `a`: two sections, a photo in the first, a text note in the second.
struct Tour {
    id: Uuid,
    photo: Uuid,
    note: Uuid,
}

impl World {
    /// Records a tour in `a` whose photo has `photo_bytes`.
    fn record(&self, photo_bytes: &[u8]) -> Tour {
        record(&self.a, photo_bytes)
    }

    /// Changes the time of a track in the database of `a`, as a clock would have.
    fn set_updated_at(&self, track: Uuid, at_ms: i64) {
        let conn = rusqlite::Connection::open(self.a_dir().join("app.sqlite")).unwrap();
        let changed = conn
            .execute(
                "UPDATE tracks SET updated_at = ?2 WHERE id = ?1",
                rusqlite::params![track, at_ms],
            )
            .unwrap();
        assert_eq!(changed, 1);
    }
}

/// Records a tour in the Trail `a` whose photo has `photo_bytes`.
fn record(a: &App, photo_bytes: &[u8]) -> Tour {
    let start = now_ms() - 3_600_000;
    a.start_recording(Activity::Hike).unwrap();
    for i in 0..5 {
        a.handle_fix(fix(start, i));
    }
    let name = format!("{}.jpg", Uuid::now_v7());
    std::fs::write(a.media_dir().join(&name), photo_bytes).unwrap();
    let file = format!("media/{name}");
    let photo = a
        .add_recording_media(MediaKind::Photo, MediaSource::Camera, Some(&file), None)
        .unwrap()
        .record
        .id;
    a.switch_recording_activity(Activity::Bike).unwrap();
    for i in 5..10 {
        a.handle_fix(fix(start, i));
    }
    let note = a
        .add_recording_media(
            MediaKind::Text,
            MediaSource::Typed,
            None,
            Some("At the hut"),
        )
        .unwrap()
        .record
        .id;
    let id = a.stop_recording().unwrap().unwrap().id;
    a.rename_track(id, "Morning round").unwrap();
    Tour { id, photo, note }
}

/// A fix inside the terrain model of `b`, every 10 s.
fn fix(start: i64, i: i64) -> Fix {
    let at = position(10.0 + i as f64, 32.0);
    Fix {
        lat: at.lat,
        lon: at.lon,
        ele: Some(500.0 + i as f64),
        time_ms: start + i * 10_000,
        h_accuracy_m: Some(4.0),
        speed_mps: Some(1.2),
        course_deg: None,
    }
}

fn media_detail(app: &App, track: Uuid, id: Uuid) -> core_app::MediaDetail {
    let detail = app.track_detail(track).unwrap();
    detail
        .media
        .into_iter()
        .find(|m| m.record.id == id)
        .unwrap()
}

fn file_of(app: &App, id: Uuid) -> Option<Vec<u8>> {
    std::fs::read(app.media_path(id)?).ok()
}

fn photo_input(app: &App, bytes: &[u8], ext: &str) -> MediaInput {
    let name = format!("{}.{ext}", Uuid::now_v7());
    std::fs::write(app.media_dir().join(&name), bytes).unwrap();
    MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some(format!("media/{name}")),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    }
}

#[test]
fn tour_with_photo_and_note_arrives_whole() {
    let world = World::new("whole");
    let tour = world.record(b"a photo of the summit");
    world.round(&world.a);
    world.round(&world.b);

    let (a, b) = (
        world.a.track_detail(tour.id).unwrap(),
        world.b.track_detail(tour.id).unwrap(),
    );
    assert_eq!(b.record.id, a.record.id);
    assert_eq!(b.record.name.as_deref(), Some("Morning round"));
    assert_eq!(b.record.name, a.record.name);
    assert_eq!(b.record.activity, a.record.activity);
    assert_eq!(b.record.state, TrackState::Finished);
    assert_eq!(b.record.ended_at_ms, a.record.ended_at_ms);
    assert_eq!(b.record.created_at_ms, a.record.created_at_ms);
    let (a_stats, b_stats) = (a.record.stats.unwrap(), b.record.stats.unwrap());
    assert_eq!(
        serde_json::to_value(&b_stats).unwrap(),
        serde_json::to_value(&a_stats).unwrap()
    );
    assert_eq!(b_stats, a_stats);

    let (a_track, b_track) = (
        world.a_storage().load_track(tour.id).unwrap(),
        world.b_storage().load_track(tour.id).unwrap(),
    );
    assert_eq!(a_track.segments.len(), 2);
    assert_eq!(b_track.segments.len(), 2);
    for (a_seg, b_seg) in a_track.segments.iter().zip(&b_track.segments) {
        assert_eq!(a_seg.points.len(), 5);
        assert_eq!(b_seg.activity, a_seg.activity);
        assert_eq!(b_seg.reason, a_seg.reason);
        for (p, q) in a_seg.points.iter().zip(&b_seg.points) {
            assert_eq!(q.lat.to_bits(), p.lat.to_bits());
            assert_eq!(q.lon.to_bits(), p.lon.to_bits());
            assert_eq!(q.ele.map(f64::to_bits), p.ele.map(f64::to_bits));
            assert_eq!(q.time_ms, p.time_ms);
            assert_eq!(q.h_accuracy_m, p.h_accuracy_m);
            assert_eq!(q.speed_mps, p.speed_mps);
        }
    }
    assert_eq!(
        world.b.section_ids(tour.id).unwrap(),
        world.a.section_ids(tour.id).unwrap()
    );

    let photo = media_detail(&world.b, tour.id, tour.photo);
    assert_eq!(photo.section, Some(0));
    assert_eq!(photo.file_state, FileState::Here);
    assert_eq!(
        photo.record.file.as_deref(),
        Some(format!("media/{}.jpg", tour.photo).as_str())
    );
    assert_eq!(
        file_of(&world.b, tour.photo).unwrap(),
        b"a photo of the summit"
    );
    let note = media_detail(&world.b, tour.id, tour.note);
    assert_eq!(note.section, Some(1));
    assert_eq!(note.record.text.as_deref(), Some("At the hut"));
    assert_eq!(note.record.kind, MediaKind::Text);
}

#[test]
fn values_travel_with_the_tour() {
    let world = World::new("values");
    let tour = world.record(b"photo");
    world.round(&world.a);
    let sent = world.a_storage().track(tour.id).unwrap().sections.unwrap();
    assert_eq!(sent.sections.len(), 2);
    let item = world.server_item(tour.id).unwrap();
    assert_eq!(item.data["values"], serde_json::to_value(&sent).unwrap());

    world.round(&world.b);
    assert_eq!(
        world.b_storage().track(tour.id).unwrap().sections,
        Some(sent)
    );
}

/// Puts `data` as a newer state of the tour `id` at the server, as another app would.
fn push_track_data(world: &World, id: Uuid, data: serde_json::Value) {
    let mut item = world.server_item(id).unwrap();
    item.updated_at_ms += 1_000;
    item.data = data;
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
}

#[test]
fn a_tour_from_an_old_client_counts_as_not_computed() {
    let world = World::new("old-client");
    let tour = world.record(b"photo");
    world.round(&world.a);
    let mut data = world.server_item(tour.id).unwrap().data;
    data.as_object_mut().unwrap().remove("values");
    data["name"] = json!("Renamed by an old app");
    push_track_data(&world, tour.id, data);

    world.round(&world.b);
    let b = world.b_storage();
    let record = b.track(tour.id).unwrap();
    assert_eq!(record.name.as_deref(), Some("Renamed by an old app"));
    assert_eq!(record.sections, None);
    assert_eq!(
        b.tours_to_check(1, SECTION_RULES_VERSION).unwrap(),
        [tour.id]
    );

    // Values this version cannot read count as missing, the rest is taken.
    let mut data = world.server_item(tour.id).unwrap().data;
    data["values"] = json!({"v": "newer", "sections": 3});
    data["name"] = json!("Renamed by a newer app");
    push_track_data(&world, tour.id, data);
    world.round(&world.a);
    let a = world.a_storage();
    let record = a.track(tour.id).unwrap();
    assert_eq!(record.name.as_deref(), Some("Renamed by a newer app"));
    assert_eq!(record.sections, None);
    assert_eq!(
        a.tours_to_check(1, SECTION_RULES_VERSION).unwrap(),
        [tour.id]
    );
}

#[test]
fn values_of_a_newer_version_travel_unchanged() {
    let world = World::new("values-newer");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    let newer = SECTION_RULES_VERSION + 1;
    let sent = world.a_storage().track(tour.id).unwrap().sections.unwrap();
    let mut readable = serde_json::to_value(&sent).unwrap();
    readable["v"] = json!(newer);
    readable["sections"][0]["colour"] = json!("red");
    readable["more"] = json!({"x": [1, 2]});
    let other_shape = json!({"v": newer, "sections": {"by_kind": []}});

    for values in [readable, other_shape] {
        let mut data = world.server_item(tour.id).unwrap().data;
        data["values"] = values.clone();
        push_track_data(&world, tour.id, data);
        world.round(&world.b);
        assert_eq!(world.b.refresh_tour_values().unwrap().recomputed, 0);

        // A change of something else goes up with the values as received.
        world.b.rename_track(tour.id, "Renamed in Base").unwrap();
        world.round(&world.b);
        let item = world.server_item(tour.id).unwrap();
        assert_eq!(item.data["name"], json!("Renamed in Base"));
        assert_eq!(item.data["values"], values);
    }
}

#[test]
fn receiving_clears_the_checked_mark() {
    let world = World::new("checked-mark");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.b_storage().set_sections_checked(tour.id, 7).unwrap();
    assert!(
        world
            .b_storage()
            .tours_to_check(7, SECTION_RULES_VERSION)
            .unwrap()
            .is_empty()
    );

    world.a.rename_track(tour.id, "Evening round").unwrap();
    world.round(&world.a);
    world.round(&world.b);
    let b = world.b_storage();
    assert_eq!(
        b.track(tour.id).unwrap().name.as_deref(),
        Some("Evening round")
    );
    assert!(b.track(tour.id).unwrap().sections.is_some());
    assert_eq!(
        b.tours_to_check(7, SECTION_RULES_VERSION).unwrap(),
        [tour.id]
    );
}

#[test]
fn longboard_tour_arrives_as_longboard() {
    let world = World::new("longboard");
    let tour = world.record(b"a photo of the cycle path");
    world
        .a
        .set_track_activity(tour.id, Activity::Longboard)
        .unwrap();
    world.round(&world.a);
    world.round(&world.b);

    let b = world.b.track_detail(tour.id).unwrap();
    assert_eq!(b.record.activity, Activity::Longboard);
    let sections: Vec<_> = b
        .sections
        .iter()
        .filter(|s| s.reason != SegmentReason::Rest)
        .map(|s| s.activity)
        .collect();
    assert!(!sections.is_empty());
    assert!(
        sections.iter().all(|a| *a == Activity::Longboard),
        "{sections:?}"
    );
}

/// The sports of the sections of a tour that are no rests.
fn sports(app: &App, id: Uuid) -> Vec<Activity> {
    app.track_detail(id)
        .unwrap()
        .sections
        .iter()
        .filter(|s| s.reason != SegmentReason::Rest)
        .map(|s| s.activity)
        .collect()
}

#[test]
fn retag_in_base_reaches_trail() {
    let world = World::new("retag");
    let tour = world.record(b"a photo");
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(sports(&world.b, tour.id), [Activity::Hike, Activity::Bike]);

    world.b.rename_track(tour.id, "Morning round Rad").unwrap();
    let done = world
        .b
        .retag_activity(Activity::Bike, Activity::Longboard, true)
        .unwrap();
    assert_eq!(done.len(), 1);
    world.round(&world.b);
    world.round(&world.a);
    // Its first section is a hike: the tour is not listed as Rad, the name stays.
    assert_eq!(
        world
            .a
            .track_detail(tour.id)
            .unwrap()
            .record
            .name
            .as_deref(),
        Some("Morning round Rad")
    );
    assert_eq!(
        sports(&world.a, tour.id),
        [Activity::Hike, Activity::Longboard]
    );
}

#[test]
fn retag_leaves_other_accounts_and_flights() {
    let world = World::new("retag-others");
    let other = Uuid::now_v7();
    let foreign = World::storage(&world.b_dir, other)
        .create_track(
            Some("Her ride"),
            Activity::Bike,
            TrackState::Finished,
            now_ms(),
        )
        .unwrap();
    let flight = world
        .b_storage()
        .create_track(
            Some("Flight"),
            Activity::Flight,
            TrackState::Finished,
            now_ms(),
        )
        .unwrap();
    let mine = world
        .b_storage()
        .create_track(Some("Mine"), Activity::Bike, TrackState::Finished, now_ms())
        .unwrap();

    let done = world
        .b
        .retag_activity(Activity::Bike, Activity::Longboard, true)
        .unwrap();
    assert_eq!(done.iter().map(|d| d.id).collect::<Vec<_>>(), [mine]);
    assert_eq!(
        World::storage(&world.b_dir, other)
            .track(foreign)
            .unwrap()
            .activity,
        Activity::Bike
    );
    assert_eq!(
        world.b_storage().track(flight).unwrap().activity,
        Activity::Flight
    );
    assert_eq!(
        world.b_storage().track(mine).unwrap().activity,
        Activity::Longboard
    );
}

#[test]
fn retag_without_an_open_account_finds_nothing() {
    let world = World::new("retag-locked");
    let mine = world
        .b_storage()
        .create_track(Some("Mine"), Activity::Bike, TrackState::Finished, now_ms())
        .unwrap();
    world.b.lock().unwrap();
    assert_eq!(
        world
            .b
            .retag_activity(Activity::Bike, Activity::Longboard, true)
            .unwrap(),
        []
    );
    assert_eq!(
        world.b_storage().track(mine).unwrap().activity,
        Activity::Bike
    );
}

#[test]
fn a_tool_opens_an_account_of_the_device_without_its_password() {
    let world = World::new("open-by-hand");
    let mine = world
        .b_storage()
        .create_track(Some("Mine"), Activity::Bike, TrackState::Finished, now_ms())
        .unwrap();
    world.b.lock().unwrap();
    assert_eq!(world.b.list_tracks().unwrap(), []);

    assert!(core_app::testing::open_account(&world.b, Uuid::now_v7()).is_err());
    assert_eq!(world.b.list_tracks().unwrap(), []);
    core_app::testing::open_account(&world.b, world.user).unwrap();
    let seen: Vec<Uuid> = world
        .b
        .list_tracks()
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(seen, [mine]);
}

#[test]
fn rename_and_note_travel_back() {
    let world = World::new("back");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);

    world.b.rename_track(tour.id, "Evening round").unwrap();
    world.b.set_media_text(tour.note, "Closed today").unwrap();
    let start = world.server.log_lines().len();
    let sent = world.round(&world.b);
    assert_eq!(sent.pushed, 2);
    let taken = world.round(&world.a);
    assert_eq!(taken.taken, 2);

    let detail = world.a.track_detail(tour.id).unwrap();
    assert_eq!(detail.record.name.as_deref(), Some("Evening round"));
    let note = media_detail(&world.a, tour.id, tour.note);
    assert_eq!(note.record.text.as_deref(), Some("Closed today"));
    let requests = world.requests_since(start);
    assert!(
        !requests
            .iter()
            .any(|l| l.contains(" PUT ") || l.contains("GET /api/v1/files/")),
        "{requests:#?}"
    );
}

#[test]
fn taking_does_not_bounce() {
    let world = World::new("bounce");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    // Base reads the terrain, Trail has none: neither changes the entry.
    assert!(world.b.track_detail(tour.id).unwrap().dem_stats.is_some());
    assert!(world.a.track_detail(tour.id).unwrap().dem_stats.is_none());

    let empty = SyncBacklog::default();
    assert_eq!(world.a_storage().sync_backlog().unwrap(), empty);
    assert_eq!(world.b_storage().sync_backlog().unwrap(), empty);
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn deleted_here_renamed_there_keeps_the_photos() {
    let world = World::new("revive");
    let tour = world.record(b"photo of the lake");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    let photo_file = world.a.media_path(tour.photo).unwrap();

    world.a.delete_track(tour.id).unwrap();
    assert!(!photo_file.exists());
    // Later by the clock.
    std::thread::sleep(Duration::from_millis(5));
    world.b.rename_track(tour.id, "Lake").unwrap();

    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);

    for app in [&world.a, &world.b] {
        let detail = app.track_detail(tour.id).unwrap();
        assert_eq!(detail.record.name.as_deref(), Some("Lake"));
        let mut media: Vec<Uuid> = detail.media.iter().map(|m| m.record.id).collect();
        media.sort();
        let mut expected = vec![tour.photo, tour.note];
        expected.sort();
        assert_eq!(media, expected);
        assert_eq!(file_of(app, tour.photo).unwrap(), b"photo of the lake");
        assert_eq!(
            media_detail(app, tour.id, tour.note).record.text.as_deref(),
            Some("At the hut")
        );
    }
    // Each takes its own last changes back once, then all is quiet.
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn deleted_tour_goes_everywhere() {
    let world = World::new("deleted");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    let b_photo = world.b.media_path(tour.photo).unwrap();
    assert!(b_photo.exists());

    world.a.delete_track(tour.id).unwrap();
    world.round(&world.a);
    let taken = world.round(&world.b);
    assert_eq!(taken.downloaded, 0);
    let listed = world.b.list_tracks().unwrap();
    assert!(listed.iter().all(|t| t.id != tour.id));
    assert!(!b_photo.exists());
    assert!(world.server_item(tour.id).unwrap().deleted);
    // The photos are deleted with their tour, not on their own.
    assert!(!world.server_item(tour.photo).unwrap().deleted);
    // Its files are not fetched again.
    assert_eq!(world.round(&world.b), quiet());
    assert!(!b_photo.exists());
}

#[test]
fn trail_fetches_photos_on_demand() {
    let world = World::new("demand");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    let input = photo_input(&world.b, b"a photo taken with the camera", "png");
    let added = world.b.add_track_media(tour.id, Some(1), input).unwrap();
    let id = added.record.id;
    world.round(&world.b);
    world.round(&world.a);

    let photo = media_detail(&world.a, tour.id, id);
    assert_eq!(photo.file_state, FileState::OnDemand);
    assert_eq!(file_of(&world.a, id), None);

    assert_eq!(world.a_storage().want_track_files(tour.id, 1).unwrap(), 1);
    let fetched = world.round(&world.a);
    assert_eq!(fetched.downloaded, 1);
    let photo = media_detail(&world.a, tour.id, id);
    assert_eq!(photo.file_state, FileState::Here);
    assert_eq!(
        photo.record.file.as_deref(),
        Some(format!("media/{id}.png").as_str())
    );
    assert_eq!(
        file_of(&world.a, id).unwrap(),
        b"a photo taken with the camera"
    );
}

#[test]
fn editing_a_photo_without_its_file_keeps_the_file() {
    let world = World::new("edit-unfetched");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    let input = photo_input(&world.b, b"bytes only Base has", "jpg");
    let id = world
        .b
        .add_track_media(tour.id, None, input)
        .unwrap()
        .record
        .id;
    world.round(&world.b);
    world.round(&world.a);
    let sent = world.server_item(id).unwrap().files;
    assert_eq!(sent.len(), 1);
    assert_eq!(
        media_detail(&world.a, tour.id, id).file_state,
        FileState::OnDemand
    );

    world.a.set_media_text(id, "Summit cross").unwrap();
    assert_eq!(world.round(&world.a).pushed, 1);
    let item = world.server_item(id).unwrap();
    assert_eq!(item.data["text"], "Summit cross");
    assert_eq!(item.data["ext"], "jpg");
    let files: Vec<_> = item
        .files
        .iter()
        .map(|f| (&f.role, &f.sha256, f.size))
        .collect();
    assert_eq!(files, vec![(&sent[0].role, &sent[0].sha256, sent[0].size)]);

    world.round(&world.b);
    let photo = media_detail(&world.b, tour.id, id);
    assert_eq!(photo.record.text.as_deref(), Some("Summit cross"));
    assert_eq!(photo.file_state, FileState::Here);
    assert_eq!(file_of(&world.b, id).unwrap(), b"bytes only Base has");
    // Still not fetched in Trail, and nothing goes back and forth.
    assert_eq!(
        media_detail(&world.a, tour.id, id).file_state,
        FileState::OnDemand
    );
    world.round(&world.a);
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn photo_file_gone_from_disk() {
    let world = World::new("gone");
    let tour = world.record(b"photo");
    let input = photo_input(&world.a, b"second photo", "jpg");
    let second = world
        .a
        .add_track_media(tour.id, Some(1), input)
        .unwrap()
        .record
        .id;
    std::fs::remove_file(world.a.media_path(tour.photo).unwrap()).unwrap();

    let report = world.round(&world.a);
    assert_eq!(report.pushed, 3);
    assert_eq!(report.uploaded, 2);
    assert_eq!(
        World::problems(&world.a_dir(), tour.photo),
        vec!["missing_file".to_owned()]
    );
    assert_eq!(
        media_detail(&world.a, tour.id, tour.photo).file_state,
        FileState::Missing
    );
    let states = world.a_storage().sync_states().unwrap();
    assert_eq!(states.get(&tour.id), Some(&SyncState::Error));
    assert!(world.server_item(tour.id).is_some());
    assert!(world.server_item(tour.note).is_some());
    assert!(world.server_item(second).is_some());
    assert!(world.server_item(tour.photo).is_none());
    // Not tried again until it changes.
    assert_eq!(world.round(&world.a).pushed, 0);
    assert_eq!(world.round(&world.a), quiet());
}

#[test]
fn file_changed_after_hashing() {
    let world = World::new("changed-file");
    let tour = world.record(b"original bytes");
    // The entry goes up and the photo waits for Wi-Fi.
    let first = world.round_with(&world.a, MOBILE, MAX_FILE_BYTES);
    assert_eq!(first.held_back, 1);
    let path = world.a.media_path(tour.photo).unwrap();
    std::fs::write(&path, b"Original bytes").unwrap();

    let failed = world.round(&world.a);
    assert_eq!(failed.failed_files, 1);
    assert_eq!(failed.uploaded, 0);
    let next = world.round(&world.a);
    assert_eq!(next.pushed, 1);
    assert_eq!(next.uploaded, 1);
    assert_eq!(next.failed_files, 0);
    let states = world.a_storage().sync_states().unwrap();
    assert_eq!(states.get(&tour.id), Some(&SyncState::Synced));

    world.round(&world.b);
    assert_eq!(file_of(&world.b, tour.photo).unwrap(), b"Original bytes");
}

#[test]
fn file_above_the_limit_is_a_problem_not_a_loop() {
    // The real limit is 1 GiB; the store takes a lower one for this test.
    let limit = 32 << 10;
    let world = World::new("too-large");
    let tour = world.record(&vec![7u8; 64 << 10]);
    let report = world.round_with(&world.a, WIFI, limit);
    assert_eq!(report.pushed, 3);
    // The points only.
    assert_eq!(report.uploaded, 1);
    assert_eq!(report.failed_files, 0);

    let item = world.server_item(tour.photo).unwrap();
    assert_eq!(item.files.len(), 1);
    assert_eq!(item.files[0].size, 64 << 10);
    assert!(!item.files[0].present);
    assert_eq!(
        World::problems(&world.a_dir(), tour.photo),
        vec!["too_large".to_owned()]
    );
    assert_eq!(
        media_detail(&world.a, tour.id, tour.photo).file_state,
        FileState::Here
    );
    let states = world.a_storage().sync_states().unwrap();
    assert_eq!(states.get(&tour.id), Some(&SyncState::Error));

    world.round_with(&world.a, WIFI, limit);
    assert_eq!(world.round_with(&world.a, WIFI, limit), quiet());
    assert_eq!(
        World::problems(&world.a_dir(), tour.photo),
        vec!["too_large".to_owned()]
    );
}

#[test]
fn clock_was_ahead_while_recording() {
    let world = World::new("clock");
    let tour = world.record(b"photo");
    world.set_updated_at(tour.id, now_ms() + 365 * DAY_MS);
    let before = now_ms();
    let report = world.round(&world.a);
    let after = now_ms();
    assert_eq!(report.rejected_clock, 0);
    assert_eq!(report.pushed, 3);
    let at = world.server_item(tour.id).unwrap().updated_at_ms;
    assert!((before..=after).contains(&at), "{before} {at} {after}");
}

#[test]
fn flights_and_running_recordings_stay_home() {
    let world = World::new("home");
    let flight = world
        .b_storage()
        .create_track(
            Some("Flight"),
            Activity::Flight,
            TrackState::Finished,
            now_ms(),
        )
        .unwrap();
    let start = now_ms() - 600_000;
    world.a.start_recording(Activity::Hike).unwrap();
    for i in 0..3 {
        world.a.handle_fix(fix(start, i));
    }
    let running = world.a.recording_status().track_id.unwrap();

    world.round(&world.a);
    world.round(&world.b);
    let items = world.server_items();
    assert!(
        items
            .iter()
            .all(|i| i.item.id != flight && i.item.id != running)
    );
    let states = world.b_storage().sync_states().unwrap();
    assert!(!states.contains_key(&flight));
    world.a.stop_recording().unwrap();
}

#[test]
fn same_tour_sent_directly_and_synced() {
    let world = World::new("twice");
    let tour = world.record(b"photo sent twice");
    let package = world.dir.join("tour.zip");
    world.a.export_tour(tour.id, &package, 60).unwrap();
    world.b.import_tour(&package, ImportMode::Default).unwrap();

    for _ in 0..2 {
        world.round(&world.a);
        world.round(&world.b);
    }
    let listed: Vec<Uuid> = world
        .b
        .list_tracks()
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(listed, vec![tour.id]);
    let items = world.server_items();
    let tracks = items.iter().filter(|i| i.item.kind == KIND_TRACK).count();
    let media = items.iter().filter(|i| i.item.kind == KIND_MEDIA).count();
    assert_eq!((tracks, media), (1, 2));
    let photos: Vec<_> = std::fs::read_dir(world.b.media_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(photos.len(), 1, "{photos:?}");
    assert_eq!(file_of(&world.b, tour.photo).unwrap(), b"photo sent twice");
}

#[test]
fn store_ignores_who_is_signed_in() {
    let world = World::new("who");
    let code = world
        .server
        .accounts()
        .unwrap()
        .add_user("kim", "Kim", now_ms())
        .unwrap();
    world.b.lock().unwrap();
    let way = SignIn::Invite {
        code,
        password: PASSWORD.into(),
    };
    let kim = world.b.sign_in(way, "Base", true).unwrap().user_id;
    let tour = world.record(b"photo");
    world.round(&world.a);

    // Kim is signed in on Base; the round is alex's.
    assert_eq!(world.round(&world.b).taken, 3);
    assert_eq!(world.b.list_tracks().unwrap(), vec![]);
    assert_eq!(
        World::storage(&world.b_dir, kim).list_tracks().unwrap(),
        vec![]
    );
    let alex: Vec<Uuid> = world
        .b_storage()
        .list_tracks()
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(alex, vec![tour.id]);
    world.b.lock().unwrap();
    world.b.unlock(world.user, PASSWORD).unwrap();
    assert_eq!(file_of(&world.b, tour.photo).unwrap(), b"photo");
}

#[test]
fn export_and_send_skip_a_photo_that_is_not_here() {
    let world = World::new("skip-photo");
    let id = world.b.import_gpx(GPX, None).unwrap()[0].id;
    let input = photo_input(&world.b, b"only in Base", "jpg");
    let photo = world
        .b
        .add_track_media(id, Some(0), input)
        .unwrap()
        .record
        .id;
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(
        media_detail(&world.a, id, photo).file_state,
        FileState::OnDemand
    );

    let package = world.dir.join("without-photo.zip");
    world.a.export_tour(id, &package, 60).unwrap();
    let mut zip = zip::ZipArchive::new(std::fs::File::open(&package).unwrap()).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    assert!(names.iter().all(|n| !n.starts_with("fotos/")), "{names:?}");
    let manifest: serde_json::Value =
        serde_json::from_reader(zip.by_name("tour.json").unwrap()).unwrap();
    let media = manifest["media"].as_array().unwrap();
    assert_eq!(media.len(), 1);
    assert_eq!(media[0]["file"], serde_json::Value::Null);
    assert!(world.a.export_gpx(id).unwrap().contains("<trkpt"));

    // Base takes the package, as it would one sent directly, and keeps its photo.
    world.b.import_tour(&package, ImportMode::Default).unwrap();
    assert_eq!(file_of(&world.b, photo).unwrap(), b"only in Base");
}

#[test]
fn tour_without_points_opens_but_does_not_export() {
    let world = World::new("no-points");
    let id = world.b.import_gpx(GPX, None).unwrap()[0].id;
    world.round(&world.b);
    let item = world.server_item(id).unwrap();
    let points = item.files.iter().find(|f| f.role == ROLE_POINTS).unwrap();
    std::fs::remove_file(world.stored(points)).unwrap();

    let report = world.round(&world.a);
    assert_eq!(report.failed_files, 1);
    let detail = world.a.track_detail(id).unwrap();
    assert_eq!(
        detail.record.name,
        world.b.track_detail(id).unwrap().record.name
    );
    assert!(detail.line.iter().all(Vec::is_empty));
    assert!(!detail.points_here);
    assert!(world.b.track_detail(id).unwrap().points_here);
    assert!(matches!(
        world.a.export_gpx(id),
        Err(AppError::NotFetchedYet)
    ));
    let package = world.dir.join("no-points.zip");
    let exported = world.a.export_tour(id, &package, 60);
    assert!(matches!(exported, Err(AppError::NotFetchedYet)));
    assert_eq!(AppError::NotFetchedYet.code(), "not_fetched_yet");

    // A new name does not take the points away from the others.
    world
        .a
        .rename_track(id, "Renamed without its points")
        .unwrap();
    assert_eq!(world.round(&world.a).pushed, 1);
    let item = world.server_item(id).unwrap();
    assert_eq!(item.data["name"], "Renamed without its points");
    let named = item.files.iter().find(|f| f.role == ROLE_POINTS).unwrap();
    assert_eq!(named.sha256, points.sha256);
    world.round(&world.b);
    let detail = world.b.track_detail(id).unwrap();
    assert_eq!(
        detail.record.name.as_deref(),
        Some("Renamed without its points")
    );
    assert_eq!(detail.line.iter().map(Vec::len).sum::<usize>(), 2);
}

#[test]
fn stale_child_of_a_tour_missing_here_does_not_loop() {
    let world = World::new("orphan");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.b);

    world
        .b
        .set_media_text(tour.note, "Changed in Base")
        .unwrap();
    let at = world
        .b_storage()
        .sync_mark(SyncKind::Media, tour.note)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    // Another device moved the note at the same time to a tour of a
    // format this version cannot read, so Base will never have it.
    let other = Uuid::now_v7();
    let mut note = world.server_item(tour.note).unwrap();
    note.parent = Some(other);
    note.updated_at_ms = at;
    note.data["text"] = json!("Changed elsewhere");
    let newer = Item {
        kind: KIND_TRACK.into(),
        id: other,
        parent: None,
        updated_at_ms: at - 1000,
        deleted: false,
        format: 99,
        data: json!({}),
        files: vec![],
    };
    let outcomes = world.client().push(&[newer, note]).unwrap();
    assert!(
        outcomes
            .iter()
            .all(|o| matches!(o, PushOutcome::Accepted { .. })),
        "{outcomes:?}"
    );

    let first = world.round(&world.b);
    assert_eq!(first.stale, 1);
    assert_eq!(world.round(&world.b), quiet());
    // Nothing is lost here.
    let kept = media_detail(&world.b, tour.id, tour.note);
    assert_eq!(kept.record.text.as_deref(), Some("Changed in Base"));
}

#[test]
fn removed_audio_that_was_never_fetched_reaches_the_server() {
    let world = World::new("audio-gone");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    let name = format!("{}.m4a", Uuid::now_v7());
    std::fs::write(world.b.media_dir().join(&name), b"spoken words").unwrap();
    let input = MediaInput {
        kind: MediaKind::Voice,
        source: MediaSource::Spoken,
        file: Some(format!("media/{name}")),
        text: Some("Spoken words".into()),
        time_ms: None,
        lat: None,
        lon: None,
    };
    let id = world
        .b
        .add_track_media(tour.id, None, input)
        .unwrap()
        .record
        .id;
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(
        media_detail(&world.a, tour.id, id).file_state,
        FileState::OnDemand
    );
    let b_audio = world.b.media_path(id).unwrap();
    assert!(b_audio.exists());

    world.a.delete_media_audio(id).unwrap();
    assert_eq!(world.round(&world.a).pushed, 1);
    let item = world.server_item(id).unwrap();
    assert_eq!(item.files, vec![]);
    assert_eq!(item.data["ext"], serde_json::Value::Null);
    assert_eq!(item.data["text"], "Spoken words");

    world.round(&world.b);
    for app in [&world.a, &world.b] {
        let note = media_detail(app, tour.id, id);
        assert_eq!(note.record.file, None);
        assert_eq!(note.record.text.as_deref(), Some("Spoken words"));
        assert_eq!(note.file_state, FileState::Here);
    }
    assert!(!b_audio.exists());
    world.round(&world.a);
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn a_file_with_a_broken_sha_is_not_taken() {
    let world = World::new("broken-sha");
    let tour = world.record(b"photo kept");
    world.round(&world.a);
    world.round(&world.b);
    let broken = json!([{ "role": "file", "sha256": "not a sha", "size": 10 }]);
    put_files_at_the_server(&world, tour.photo, broken);

    let report = world.round(&world.b);
    assert_eq!(report.taken, 0);
    let photo = media_detail(&world.b, tour.id, tour.photo);
    assert_eq!(photo.file_state, FileState::Here);
    assert_eq!(file_of(&world.b, tour.photo).unwrap(), b"photo kept");
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn stale_entry_of_a_newer_format_does_not_loop() {
    let world = World::new("newer-format");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.b);

    world
        .b
        .set_media_text(tour.note, "Changed in Base")
        .unwrap();
    let at = world
        .b_storage()
        .sync_mark(SyncKind::Media, tour.note)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    // A newer app wrote the note at the same time in a format this one cannot read.
    let mut note = world.server_item(tour.note).unwrap();
    note.updated_at_ms = at;
    note.format = 2;
    note.data["text"] = json!("Changed by a newer app");
    let outcomes = world.client().push(&[note]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));

    let first = world.round(&world.b);
    assert_eq!(first.stale, 1);
    assert_eq!(world.round(&world.b), quiet());
    let kept = media_detail(&world.b, tour.id, tour.note);
    assert_eq!(kept.record.text.as_deref(), Some("Changed in Base"));
    assert_eq!(world.server_item(tour.note).unwrap().format, 2);
}

/// What both devices held before they were signed in: a tour recorded on
/// the phone and sent to Base directly, with a photo, a second photo and a
/// note; a second tour sent the same way; on the phone the second tour and
/// the second photo deleted since, a caption edited on the device that
/// rounds first.
struct Before {
    tour: Tour,
    second_photo: Uuid,
    other: Tour,
    caption: &'static str,
    /// Every photo file a device held, with its bytes and what tells the
    /// file itself apart from one put in its place.
    files: Vec<(&'static str, PathBuf, Vec<u8>, Option<u64>)>,
    phone_points: Vec<Vec<core_track::TrackPoint>>,
}

fn before_first_sync(name: &str, phone_first: bool) -> (World, Before) {
    let unsigned = Unsigned::new(name);
    let (a, b) = (&unsigned.a, &unsigned.b);
    let tour = record(a, b"photo of the first tour");
    let input = photo_input(a, b"second photo of the first tour", "jpg");
    let second_photo = a
        .add_track_media(tour.id, Some(1), input)
        .unwrap()
        .record
        .id;
    let other = record(a, b"photo of the other tour");
    for id in [tour.id, other.id] {
        let package = unsigned.dir.join(format!("{id}.zip"));
        a.export_tour(id, &package, 60).unwrap();
        b.import_tour(&package, ImportMode::Default).unwrap();
    }
    // Later by the clock than the import.
    std::thread::sleep(Duration::from_millis(5));
    a.delete_track(other.id).unwrap();
    a.delete_media(second_photo).unwrap();
    let caption = "Summit in the fog";
    let first = if phone_first { a } else { b };
    first.set_media_text(tour.photo, caption).unwrap();

    let mut files = Vec::new();
    for (side, app, ids) in [
        ("phone", a, vec![tour.photo]),
        ("base", b, vec![tour.photo, second_photo, other.photo]),
    ] {
        for id in ids {
            let path = app.media_path(id).unwrap();
            let bytes = std::fs::read(&path).unwrap();
            let inode = inode(&path);
            files.push((side, path, bytes, inode));
        }
    }
    // Before signing in, the tour has no owner.
    let mut storage = Storage::open(&unsigned.dir.join("a/app.sqlite")).unwrap();
    storage.set_scope(Scope::Unowned);
    let track = storage.load_track(tour.id).unwrap();
    let phone_points = track.segments.into_iter().map(|s| s.points).collect();
    let world = unsigned.sign_in();
    let before = Before {
        tour,
        second_photo,
        other,
        caption,
        files,
        phone_points,
    };
    (world, before)
}

/// The number of the file on its disk; a file removed and fetched again
/// under the same name has another one.
fn inode(path: &Path) -> Option<u64> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).ok().map(|m| m.ino())
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        None
    }
}

/// Rounds in turn, first device first, until all is quiet; every photo file a
/// device held is checked after each round. Base, which held every photo,
/// fetches none (only the phone's richer points).
fn first_rounds(world: &World, before: &Before, phone_first: bool) {
    use sha2::{Digest, Sha256};
    let order = match phone_first {
        true => [&world.a, &world.b],
        false => [&world.b, &world.a],
    };
    let photos: Vec<String> = before
        .files
        .iter()
        .map(|(_, _, bytes, _)| core_sync::items::sha_hex(&Sha256::digest(bytes).into()))
        .collect();
    // The device with the richer points takes the other's state, keeps its
    // points, sends them and takes back its own state: one round more.
    for _ in 0..4 {
        for app in order {
            let start = world.server.log_lines().len();
            world.round(app);
            if std::ptr::eq(app, &world.b) {
                let requests = world.requests_since(start);
                let fetched = requests.iter().filter(|l| {
                    l.contains("GET /api/v1/files/") && photos.iter().any(|sha| l.contains(sha))
                });
                assert_eq!(fetched.count(), 0, "{requests:#?}");
            }
            for (side, path, bytes, number) in &before.files {
                let read = std::fs::read(path);
                assert_eq!(read.ok().as_ref(), Some(bytes), "{side}: {path:?}");
                assert_eq!(&inode(path), number, "{side}: {path:?} was replaced");
            }
        }
    }
}

fn first_sync_of_existing_data(phone_first: bool) {
    let name = format!("first-sync-{}", if phone_first { "phone" } else { "base" });
    let (world, before) = before_first_sync(&name, phone_first);
    first_rounds(&world, &before, phone_first);
    let Before {
        tour,
        second_photo,
        other,
        caption,
        ..
    } = &before;

    // Both tours live in Base with every photo and note.
    let media_of = |app: &App, track: Uuid| {
        let detail = app.track_detail(track).unwrap();
        let mut ids: Vec<Uuid> = detail.media.iter().map(|m| m.record.id).collect();
        ids.sort();
        ids
    };
    let mut expected = vec![tour.photo, tour.note, *second_photo];
    expected.sort();
    assert_eq!(media_of(&world.b, tour.id), expected);
    let mut expected = vec![other.photo, other.note];
    expected.sort();
    assert_eq!(media_of(&world.b, other.id), expected);
    let photo = media_detail(&world.b, tour.id, tour.photo);
    assert_eq!(photo.record.text.as_deref(), Some(*caption));
    assert_eq!(photo.file_state, FileState::Here);
    let photo = media_detail(&world.a, tour.id, tour.photo);
    assert_eq!(photo.record.text.as_deref(), Some(*caption));
    assert_eq!(photo.file_state, FileState::Here);

    // The same sections and as many points on both devices.
    for id in [tour.id, other.id] {
        let (a_track, b_track) = (
            world.a_storage().load_track(id).unwrap(),
            world.b_storage().load_track(id).unwrap(),
        );
        let count = |t: &core_track::Track| {
            t.segments
                .iter()
                .map(|s| s.points.len())
                .collect::<Vec<_>>()
        };
        assert_eq!(count(&a_track), count(&b_track), "{id}");
        assert_eq!(
            world.a.section_ids(id).unwrap(),
            world.b.section_ids(id).unwrap()
        );
    }

    // Nothing is changed any more, and a further round moves nothing.
    for storage in [world.a_storage(), world.b_storage()] {
        assert_eq!(
            storage
                .sync_changed(100, &std::collections::HashSet::new())
                .unwrap(),
            vec![]
        );
    }
    assert_eq!(
        world.b_storage().sync_backlog().unwrap(),
        SyncBacklog::default()
    );
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn first_sync_of_existing_data_loses_nothing() {
    first_sync_of_existing_data(true);
    first_sync_of_existing_data(false);
}

type Points = Vec<Vec<core_track::TrackPoint>>;

/// The points of a track as stored, by section.
fn points_of(storage: &Storage, id: Uuid) -> Points {
    let track = storage.load_track(id).unwrap();
    track.segments.into_iter().map(|s| s.points).collect()
}

/// The points are those of `expected`, bit for bit, every field.
fn assert_same_points(points: &Points, expected: &Points, side: &str) {
    assert_eq!(points.len(), expected.len(), "{side}");
    for (now, then) in points.iter().zip(expected) {
        assert_eq!(now.len(), then.len(), "{side}");
        for (p, q) in now.iter().zip(then) {
            assert_eq!(p.lat.to_bits(), q.lat.to_bits(), "{side}");
            assert_eq!(p.lon.to_bits(), q.lon.to_bits(), "{side}");
            assert_eq!(p.ele.map(f64::to_bits), q.ele.map(f64::to_bits), "{side}");
            assert_eq!(p.time_ms, q.time_ms, "{side}");
            assert_eq!(
                p.h_accuracy_m.map(f32::to_bits),
                q.h_accuracy_m.map(f32::to_bits),
                "{side}"
            );
            assert_eq!(
                p.speed_mps.map(f32::to_bits),
                q.speed_mps.map(f32::to_bits),
                "{side}"
            );
        }
    }
}

/// Nothing is changed on either device, and a further round on each moves
/// nothing: no entry, no file.
fn assert_settled(world: &World) {
    for storage in [world.a_storage(), world.b_storage()] {
        let changed = storage
            .sync_changed(100, &std::collections::HashSet::new())
            .unwrap();
        assert_eq!(changed, vec![]);
        assert_eq!(storage.sync_backlog().unwrap(), SyncBacklog::default());
    }
    for app in [&world.a, &world.b] {
        core_app::testing::take_sync_asked(app);
    }
    let start = world.server.log_lines().len();
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
    // Nor does either ask for a round of its own.
    for app in [&world.a, &world.b] {
        assert!(!core_app::testing::take_sync_asked(app));
    }
    let requests = world.requests_since(start);
    assert!(
        !requests
            .iter()
            .any(|l| l.contains(" PUT ") || l.contains("GET /api/v1/files/")),
        "{requests:#?}"
    );
}

fn first_sync_keeps_the_original_points_in(phone_first: bool) {
    let name = format!(
        "first-points-{}",
        if phone_first { "phone" } else { "base" }
    );
    let (world, before) = before_first_sync(&name, phone_first);
    let id = before.tour.id;
    // Base's copy came from GPX: rounded, without accuracy and speed.
    let imported = points_of(&world.b_storage(), id);
    assert!(imported.iter().flatten().all(|p| p.speed_mps.is_none()));
    let created = world.a_storage().sync_track(id).unwrap().created_at_ms;
    assert!(world.b_storage().sync_track(id).unwrap().created_at_ms > created);

    for app in [&world.a, &world.b] {
        core_app::testing::take_sync_asked(app);
    }
    first_rounds(&world, &before, phone_first);
    // The phone kept its points and asked for a round to send them.
    assert!(core_app::testing::take_sync_asked(&world.a));
    assert_same_points(
        &points_of(&world.a_storage(), id),
        &before.phone_points,
        "phone",
    );
    assert_same_points(
        &points_of(&world.b_storage(), id),
        &before.phone_points,
        "base",
    );
    // The recording device knows when it was made.
    for storage in [world.a_storage(), world.b_storage()] {
        assert_eq!(storage.sync_track(id).unwrap().created_at_ms, created);
    }
    assert_settled(&world);
}

#[test]
fn first_sync_keeps_the_original_points() {
    first_sync_keeps_the_original_points_in(true);
    first_sync_keeps_the_original_points_in(false);
}

#[test]
fn direct_send_after_sync_does_not_degrade_the_original() {
    let world = World::new("direct-after-sync");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    let original = points_of(&world.a_storage(), tour.id);
    assert_same_points(&points_of(&world.b_storage(), tour.id), &original, "base");

    // Changed on the phone and sent directly: Base replaces the track with
    // the package's points, later than the phone's change.
    world.a.set_track_activity(tour.id, Activity::Mtb).unwrap();
    let package = world.dir.join("direct.zip");
    world.a.export_tour(tour.id, &package, 60).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    world
        .b
        .import_tour(&package, ImportMode::ReplaceTrack)
        .unwrap();
    let replaced = points_of(&world.b_storage(), tour.id);
    assert!(replaced.iter().flatten().all(|p| p.speed_mps.is_none()));

    for _ in 0..3 {
        world.round(&world.b);
        world.round(&world.a);
    }
    assert_same_points(&points_of(&world.a_storage(), tour.id), &original, "phone");
    assert_same_points(&points_of(&world.b_storage(), tour.id), &original, "base");
    assert_eq!(
        world.b.track_detail(tour.id).unwrap().record.activity,
        Activity::Mtb
    );
    assert_settled(&world);
}

/// Uploads `points` and makes the server's entry of track `id` name them.
fn put_points_at_the_server(world: &World, id: Uuid, points: &Points) {
    use sha2::{Digest, Sha256};
    let sections: Vec<&[core_track::TrackPoint]> = points.iter().map(Vec::as_slice).collect();
    let bytes = core_sync::points::encode_points(&sections);
    let sha: [u8; 32] = Sha256::digest(&bytes).into();
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut source = std::io::Cursor::new(bytes.clone());
    world
        .client()
        .upload(
            &sha,
            bytes.len() as u64,
            &mut source,
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
    let hex = core_sync::items::sha_hex(&sha);
    let files = json!([{ "role": ROLE_POINTS, "sha256": hex, "size": bytes.len() }]);
    put_files_at_the_server(world, id, files);
}

#[test]
fn a_different_recording_still_replaces() {
    let world = World::new("other-recording");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    // The track really changed elsewhere: a point less, nothing else lost.
    let mut changed = points_of(&world.a_storage(), tour.id);
    changed[0].pop();
    put_points_at_the_server(&world, tour.id, &changed);

    for app in [&world.a, &world.b] {
        let report = world.round(app);
        assert_eq!((report.taken, report.downloaded), (1, 1), "{report:?}");
    }
    assert_same_points(&points_of(&world.a_storage(), tour.id), &changed, "phone");
    assert_same_points(&points_of(&world.b_storage(), tour.id), &changed, "base");
    assert_settled(&world);
}

#[test]
fn equal_richness_takes_the_servers_points() {
    let world = World::new("equal-richness");
    let id = world.b.import_gpx(GPX, None).unwrap()[0].id;
    world.round(&world.b);
    world.round(&world.a);
    world.round(&world.b);
    // The same recording, as another copy without optional values.
    let mut other = points_of(&world.a_storage(), id);
    for p in other.iter_mut().flatten() {
        p.lat += 0.000_01;
    }
    put_points_at_the_server(&world, id, &other);

    let report = world.round(&world.a);
    assert_eq!((report.downloaded, report.pushed), (1, 0), "{report:?}");
    assert_same_points(&points_of(&world.a_storage(), id), &other, "phone");
    world.round(&world.b);
    assert_same_points(&points_of(&world.b_storage(), id), &other, "base");
    assert_settled(&world);
}

#[test]
fn taking_keeps_the_earlier_creation_time() {
    let world = World::new("created-at");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    let created = world.b_storage().sync_track(tour.id).unwrap().created_at_ms;

    // Another device says it was made later: the earlier time stays.
    for (at, kept) in [
        (created + DAY_MS, created),
        (created - 1000, created - 1000),
    ] {
        let mut item = world.server_item(tour.id).unwrap();
        item.data["created_at_ms"] = json!(at);
        item.updated_at_ms = now_ms();
        let outcomes = world.client().push(&[item]).unwrap();
        assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
        assert_eq!(world.round(&world.b).taken, 1);
        let track = world.b_storage().sync_track(tour.id).unwrap();
        assert_eq!(track.created_at_ms, kept);
        // Taking is no change.
        assert_eq!(world.round(&world.b), quiet());
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_replaced_file_stays_until_the_new_one_arrives() {
    use sha2::{Digest, Sha256};
    let world = World::new("replaced");
    let tour = world.record(b"old bytes of the photo");
    world.round(&world.a);
    world.round(&world.b);
    let old = world.b.media_path(tour.photo).unwrap();

    // Another device replaced the file; its bytes are not uploaded yet.
    let new: &[u8] = b"new bytes of the photo";
    let sha: [u8; 32] = Sha256::digest(new).into();
    let hex = core_sync::items::sha_hex(&sha);
    let files = json!([{ "role": "file", "sha256": hex, "size": new.len() }]);
    put_files_at_the_server(&world, tour.photo, files);
    assert_eq!(world.round(&world.b).taken, 1);
    let photo = media_detail(&world.b, tour.id, tour.photo);
    assert_eq!(photo.file_state, FileState::NotUploaded);
    assert_eq!(world.b.media_path(tour.photo).unwrap(), old);
    assert_eq!(std::fs::read(&old).unwrap(), b"old bytes of the photo");

    // A caption written meanwhile names the new file, never the old bytes.
    world.b.set_media_text(tour.photo, "Replaced").unwrap();
    assert_eq!(world.round(&world.b).pushed, 1);
    let item = world.server_item(tour.photo).unwrap();
    assert_eq!(item.files.len(), 1);
    assert_eq!(item.files[0].sha256, hex);

    // Once uploaded, the new file arrives and takes the old one's place.
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut source = std::io::Cursor::new(new);
    world
        .client()
        .upload(&sha, new.len() as u64, &mut source, &cancel, &mut |_, _| {})
        .unwrap();
    assert_eq!(world.round(&world.b).downloaded, 1);
    assert_eq!(file_of(&world.b, tour.photo).unwrap(), new);
    assert!(!old.exists());
    let photo = media_detail(&world.b, tour.id, tour.photo);
    assert_eq!(photo.file_state, FileState::Here);
    assert_eq!(photo.record.text.as_deref(), Some("Replaced"));
    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn a_tour_revived_elsewhere_arrives_with_its_photos() {
    let world = World::new("revived-unseen");
    let tour = world.record(b"photo of the revived tour");
    world.round(&world.a);
    // What a third device still has.
    let mut live = world.server_item(tour.id).unwrap();
    world.a.delete_track(tour.id).unwrap();
    world.round(&world.a);
    // Base signs in while the tour is deleted: it has nothing of it.
    world.round(&world.b);
    assert!(world.b.track_detail(tour.id).is_err());

    // The third device edits it after the deletion: the tour lives again.
    live.updated_at_ms = now_ms();
    live.data["name"] = json!("Revived");
    let outcomes = world.client().push(&[live]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));

    world.round(&world.b);
    let detail = world.b.track_detail(tour.id).unwrap();
    assert_eq!(detail.record.name.as_deref(), Some("Revived"));
    let mut media: Vec<Uuid> = detail.media.iter().map(|m| m.record.id).collect();
    media.sort();
    let mut expected = vec![tour.photo, tour.note];
    expected.sort();
    assert_eq!(media, expected);
    assert_eq!(
        file_of(&world.b, tour.photo).unwrap(),
        b"photo of the revived tour"
    );
}

#[test]
fn a_revival_uploads_files_the_server_dropped_meanwhile() {
    let world = World::new("revived-dropped");
    let tour = world.record(b"photo kept by Base only");
    world.round(&world.a);
    world.round(&world.b);
    let photo = world.server_item(tour.photo).unwrap().files[0].clone();
    world.a.delete_track(tour.id).unwrap();
    world.round(&world.a);
    // Thirty days later the server dropped the file of the deleted tour.
    let conn = rusqlite::Connection::open(world.dir.join("server/data/zerogrid.sqlite")).unwrap();
    let dropped = conn
        .execute(
            "DELETE FROM files WHERE user_id = ?1 AND sha256 = ?2",
            rusqlite::params![world.user, photo.sha256],
        )
        .unwrap();
    assert_eq!(dropped, 1);
    std::fs::remove_file(world.stored(&photo)).unwrap();

    // Base renamed the tour after it was deleted elsewhere: it lives again.
    std::thread::sleep(Duration::from_millis(5));
    world.b.rename_track(tour.id, "Still wanted").unwrap();
    world.round(&world.b);
    assert!(!world.server_item(tour.id).unwrap().deleted);
    // The next round learns the file is gone and brings it up again.
    let report = world.round(&world.b);
    assert_eq!(report.uploaded, 1, "{report:?}");
    assert!(world.stored(&photo).exists());
    let unsynced = world.b_storage().unsynced(None).unwrap();
    assert_eq!((unsynced.tours, unsynced.media), (0, 0));
}

#[test]
fn importing_the_points_of_a_tour_hashes_them_anew() {
    let world = World::new("import-points");
    let tour = world.record(b"photo");
    world.round(&world.a);
    let item = world.server_item(tour.id).unwrap();
    let points = item.files.iter().find(|f| f.role == ROLE_POINTS).unwrap();
    std::fs::remove_file(world.stored(points)).unwrap();
    // Base has the tour without its points.
    assert_eq!(world.round(&world.b).failed_files, 1);
    assert!(
        !world
            .b_storage()
            .sync_file(tour.id, ROLE_POINTS)
            .unwrap()
            .unwrap()
            .held
    );

    let package = world.dir.join("with-points.zip");
    world.a.export_tour(tour.id, &package, 60).unwrap();
    world
        .b
        .import_tour(&package, ImportMode::ReplaceTrack)
        .unwrap();
    assert_eq!(
        world.b_storage().sync_file(tour.id, ROLE_POINTS).unwrap(),
        None
    );
    let report = world.round(&world.b);
    // The tour, its photo moved to the new section, and the points.
    assert_eq!((report.pushed, report.uploaded), (2, 1), "{report:?}");
    let states = world.b_storage().sync_states().unwrap();
    assert_eq!(states.get(&tour.id), Some(&SyncState::Synced));
    assert!(world.b.export_gpx(tour.id).unwrap().contains("<trkpt"));
}

/// Makes the server's entry of medium `id` name `bytes` with extension
/// `ext`, as another device that replaced the file; not uploaded yet.
fn replace_file_at_the_server(world: &World, id: Uuid, bytes: &[u8], ext: &str) -> [u8; 32] {
    use sha2::{Digest, Sha256};
    let sha: [u8; 32] = Sha256::digest(bytes).into();
    let mut item = world.server_item(id).unwrap();
    item.files = vec![FileRef {
        role: "file".into(),
        sha256: core_sync::items::sha_hex(&sha),
        size: bytes.len() as u64,
        present: false,
    }];
    item.data["ext"] = json!(ext);
    item.updated_at_ms = now_ms();
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
    sha
}

#[test]
fn a_replacement_file_arrives_under_its_own_extension() {
    let world = World::new("replaced-ext");
    let tour = world.record(b"old bytes of the photo");
    world.round(&world.a);
    world.round(&world.b);
    let old = world.b.media_path(tour.photo).unwrap();
    assert_eq!(old.extension().unwrap(), "jpg");

    // Another device replaced the photo by one of another kind.
    let new: &[u8] = b"new bytes of the photo, as heic";
    let sha = replace_file_at_the_server(&world, tour.photo, new, "heic");
    assert_eq!(world.round(&world.b).taken, 1);
    // Until it arrives, the old bytes stay readable under a name with the new extension.
    let waiting = world.b.media_path(tour.photo).unwrap();
    assert_eq!(waiting.extension().unwrap(), "heic", "{waiting:?}");
    assert_eq!(std::fs::read(&waiting).unwrap(), b"old bytes of the photo");
    assert!(!old.exists());
    let photo = media_detail(&world.b, tour.id, tour.photo);
    assert_ne!(photo.file_state, FileState::Here);

    // An edit before it arrives names the server's file and extension.
    world.b.set_media_text(tour.photo, "Before").unwrap();
    assert_eq!(world.round(&world.b).pushed, 1);
    let item = world.server_item(tour.photo).unwrap();
    assert_eq!(item.data["ext"], "heic");
    assert_eq!(item.files[0].sha256, core_sync::items::sha_hex(&sha));

    upload(&world, &sha, new);
    assert_eq!(world.round(&world.b).downloaded, 1);
    let placed = world.b.media_path(tour.photo).unwrap();
    assert_eq!(placed.extension().unwrap(), "heic", "{placed:?}");
    assert_eq!(std::fs::read(&placed).unwrap(), new);
    assert!(!old.exists());
    assert!(placed == waiting || !waiting.exists());
    let names: Vec<_> = std::fs::read_dir(world.b.media_dir())
        .unwrap()
        .map(|entry| entry.unwrap().file_name())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");

    // An edit afterwards names the new file with its own extension.
    world.b.set_media_text(tour.photo, "Replaced").unwrap();
    assert_eq!(world.round(&world.b).pushed, 1);
    let item = world.server_item(tour.photo).unwrap();
    assert_eq!(item.data["ext"], "heic");
    assert_eq!(item.files[0].sha256, core_sync::items::sha_hex(&sha));
    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn a_replacement_file_of_the_same_extension_keeps_the_old_name() {
    let world = World::new("replaced-same-ext");
    let tour = world.record(b"old bytes of the photo");
    world.round(&world.a);
    world.round(&world.b);
    let old = world.b.media_path(tour.photo).unwrap();
    replace_file_at_the_server(&world, tour.photo, b"new jpg bytes", "jpg");
    assert_eq!(world.round(&world.b).taken, 1);
    assert_eq!(world.b.media_path(tour.photo).unwrap(), old);
    assert_eq!(std::fs::read(&old).unwrap(), b"old bytes of the photo");
}

#[test]
fn refusing_the_same_points_again_asks_for_no_near_round() {
    let world = World::new("refused-again");
    let tour = world.record(b"photo");
    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    // The same recording without accuracy and speed, named by a state whose
    // time is more than a day after this device's clock: the phone's own
    // state, stamped by its clock, never wins against it.
    let mut poorer = points_of(&world.a_storage(), tour.id);
    for p in poorer.iter_mut().flatten() {
        p.h_accuracy_m = None;
        p.speed_mps = None;
    }
    put_points_at_the_server(&world, tour.id, &poorer);
    let conn = rusqlite::Connection::open(world.dir.join("server/data/zerogrid.sqlite")).unwrap();
    let changed = conn
        .execute(
            "UPDATE items SET updated_at = ?3 WHERE user_id = ?1 AND id = ?2",
            rusqlite::params![world.user, tour.id, now_ms() + 2 * DAY_MS],
        )
        .unwrap();
    assert_eq!(changed, 1);
    core_app::testing::take_sync_asked(&world.a);

    // The first refusal of this file asks for a round soon after.
    let report = world.round(&world.a);
    assert_eq!(report.downloaded, 1, "{report:?}");
    assert!(core_app::testing::take_sync_asked(&world.a));
    // Its push loses against the later state and the same file is refused
    // again: no further near round, only the regular one.
    let report = world.round(&world.a);
    assert_eq!((report.stale, report.downloaded), (1, 1), "{report:?}");
    assert!(!core_app::testing::take_sync_asked(&world.a));
}
