//! The store of a sync round on the app's storage and media folder: a Trail
//! (`a`) and a Base (`b`) of the same user in throw-away folders, a real test
//! server, rounds run by hand: the apps start none by themselves.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{open, position, ramp_routing_dir, temp_dir};
use core_app::{App, AppError, AppKind, FileState, ImportMode, MediaInput, SignIn};
use core_location::Fix;
use core_storage::{
    MediaKind, MediaSource, Scope, Storage, SyncBacklog, SyncKind, SyncState, TrackState,
};
use core_sync::items::{
    FileRef, Item, KIND_MEDIA, KIND_TRACK, PushOutcome, ROLE_POINTS, ServerItem,
};
use core_sync::round::{Policy, Report};
use core_sync::store::MAX_FILE_BYTES;
use core_sync::sync_client::SyncClient;
use core_track::Activity;
use serde_json::json;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn};

const PASSWORD: &str = "correct horse";
const WIFI: Policy = Policy { large_files: true };
const MOBILE: Policy = Policy { large_files: false };
const DAY_MS: i64 = 86_400_000;

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Imported</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

fn now_ms() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_millis()).unwrap()
}

/// A recorded tour of `a`: two sections, a photo in the first, a text note in the second.
struct Tour {
    id: Uuid,
    photo: Uuid,
    note: Uuid,
}

struct World {
    dir: PathBuf,
    b_dir: PathBuf,
    server: RunningServer,
    user: Uuid,
    a: App,
    b: App,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_dir_all(&self.b_dir);
    }
}

impl World {
    /// A server with `alex`, signed in on a Trail and on a Base whose region
    /// has a terrain model.
    fn new(name: &str) -> World {
        let dir = temp_dir(&format!("sync-store-{name}"));
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("server/library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("server/data")),
            public_url: None,
        };
        let server = spawn(config).unwrap();
        let code = server
            .accounts()
            .unwrap()
            .add_user("alex", "Alex", now_ms())
            .unwrap();

        let b_dir = ramp_routing_dir(&format!("sync-store-{name}-b"));
        let b = open(&b_dir);
        // Rounds run by hand only.
        core_app::testing::set_sync_manual(&b, true);
        b.set_account_server(&server.url).unwrap();
        let way = SignIn::Invite {
            code,
            password: PASSWORD.into(),
        };
        let user = b.sign_in(way, "Base", true).unwrap().user_id;

        std::fs::create_dir_all(dir.join("a")).unwrap();
        let a = open(&dir.join("a"));
        core_app::testing::set_sync_manual(&a, true);
        a.set_app_kind(AppKind::Trail);
        a.set_account_server(&server.url).unwrap();
        let way = SignIn::Password {
            login: "alex".into(),
            password: PASSWORD.into(),
        };
        a.sign_in(way, "Trail", true).unwrap();
        World {
            dir,
            b_dir,
            server,
            user,
            a,
            b,
        }
    }

    fn a_dir(&self) -> PathBuf {
        self.dir.join("a")
    }

    fn round(&self, app: &App) -> Report {
        self.round_with(app, WIFI, MAX_FILE_BYTES)
    }

    fn round_with(&self, app: &App, policy: Policy, max_file_bytes: u64) -> Report {
        core_app::testing::sync_round(app, self.user, policy, max_file_bytes).unwrap()
    }

    /// The database of an app, seen from outside, with alex's entries.
    fn storage(dir: &Path, user: Uuid) -> Storage {
        let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
        storage.set_scope(Scope::Owner(user));
        storage
    }

    fn a_storage(&self) -> Storage {
        World::storage(&self.a_dir(), self.user)
    }

    fn b_storage(&self) -> Storage {
        World::storage(&self.b_dir, self.user)
    }

    /// A client with the access of `a`.
    fn client(&self) -> SyncClient {
        let row = self.a_storage().account(self.user).unwrap().unwrap();
        SyncClient::new(&row.server, row.token.as_deref().unwrap()).unwrap()
    }

    /// Everything the server has of alex.
    fn server_items(&self) -> Vec<ServerItem> {
        let changes = self.client().changes(0).unwrap();
        assert!(!changes.more);
        changes.items
    }

    fn server_item(&self, id: Uuid) -> Option<Item> {
        let items = self.server_items().into_iter();
        items.map(|i| i.item).find(|item| item.id == id)
    }

    /// Where the server keeps a complete file of alex.
    fn stored(&self, file: &FileRef) -> PathBuf {
        self.dir
            .join("server/data/files")
            .join(self.user.to_string())
            .join(&file.sha256[..2])
            .join(&file.sha256)
    }

    /// Records a tour in `a` whose photo has `photo_bytes`.
    fn record(&self, photo_bytes: &[u8]) -> Tour {
        let a = &self.a;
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

    /// The problems stored in the database of `dir` for `item`.
    fn problems(dir: &Path, item: Uuid) -> Vec<String> {
        let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
        let mut stmt = conn
            .prepare("SELECT reason FROM sync_problems WHERE item_id = ?1")
            .unwrap();
        let rows = stmt.query_map([item], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    fn requests_since(&self, start: usize) -> Vec<String> {
        self.server.log_lines()[start..].to_vec()
    }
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

fn quiet() -> Report {
    Report::default()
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

/// Puts `files` into the server's stored entry `id` of the user, as a newer
/// state with the next number.
fn put_files_at_the_server(world: &World, id: Uuid, files: serde_json::Value) {
    let path = world.dir.join("server/data/zerogrid.sqlite");
    let conn = rusqlite::Connection::open(path).unwrap();
    let user = world.user;
    conn.execute(
        "UPDATE sync_seq SET last = last + 1 WHERE user_id = ?1",
        [user],
    )
    .unwrap();
    let changed = conn
        .execute(
            "UPDATE items SET files = ?3, updated_at = updated_at + 1000,
                 seq = (SELECT last FROM sync_seq WHERE user_id = ?1)
             WHERE user_id = ?1 AND id = ?2",
            rusqlite::params![user, id, files.to_string()],
        )
        .unwrap();
    assert_eq!(changed, 1);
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
