//! The flight log between two Bases (`a` and `b`) of the same user, through a
//! real test server; rounds run by hand. A bare client with the access of
//! `a` stands in for Sky where a recording comes from elsewhere.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::sync::{PASSWORD, WIFI, now_ms, quiet};
use common::{open, ramp_routing_dir, temp_dir};
use core_app::{
    App, FlightChange, FlightDetail, FlightImport, FlightMode, MediaInput, SignIn, flight_id_of,
    recording_id,
};
use core_storage::{HandTime, MediaKind, MediaSource, Scope, Storage, SyncKind};
use core_sync::content::{LogbookData, RecordingData};
use core_sync::items::{
    FileRef, Item, KIND_FLIGHT, KIND_RECORDING, PushOutcome, ROLE_IGC, sha_hex,
};
use core_sync::round::Report;
use core_sync::store::MAX_FILE_BYTES;
use core_sync::sync_client::SyncClient;
use flight_core::flight_recording::FlightRecording;
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn};

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/flights/{name}")))
        .unwrap()
}

fn gaggle() -> Vec<u8> {
    fixture("gaggle.igc")
}

/// A second recording of the flight of `gaggle.igc`.
fn second() -> Vec<u8> {
    fixture("second.igc")
}

/// Another flight, the same day.
fn sky() -> Vec<u8> {
    fixture("sky.igc")
}

fn sha_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&sha_of(igc))
}

/// First and last point of a file.
fn span_of(igc: &[u8]) -> (i64, i64) {
    let read = FlightRecording::read(igc).unwrap();
    (
        read.points[0].time_ms,
        read.points[read.points.len() - 1].time_ms,
    )
}

/// Two Bases signed in with the same account, each with a region that has a
/// terrain model, so that both detect the same takeoffs.
struct Bases {
    dir: PathBuf,
    a_dir: PathBuf,
    b_dir: PathBuf,
    /// Runs while the Bases live.
    _server: RunningServer,
    user: Uuid,
    a: App,
    b: App,
}

impl Drop for Bases {
    fn drop(&mut self) {
        for dir in [&self.dir, &self.a_dir, &self.b_dir] {
            let _ = fs::remove_dir_all(dir);
        }
    }
}

impl Bases {
    fn new(name: &str) -> Bases {
        let dir = temp_dir(&format!("logbook-{name}"));
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("server/library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("server/data")),
            public_url: None,
            apple: None,
            calls: None,
        };
        let server = spawn(config).unwrap();
        let code = server
            .accounts()
            .unwrap()
            .add_user("alex", "Alex", now_ms())
            .unwrap();
        let base = |side: &str| {
            let dir = ramp_routing_dir(&format!("logbook-{name}-{side}"));
            let app = open(&dir);
            core_app::testing::set_sync_manual(&app, true);
            app.set_account_server(&server.url).unwrap();
            (dir, app)
        };
        let (a_dir, a) = base("a");
        let (b_dir, b) = base("b");
        let way = SignIn::Invite {
            code,
            password: PASSWORD.into(),
        };
        let user = a.sign_in(way, "Base A", true).unwrap().user_id;
        let way = SignIn::Password {
            login: "alex".into(),
            password: PASSWORD.into(),
        };
        b.sign_in(way, "Base B", true).unwrap();
        Bases {
            dir,
            a_dir,
            b_dir,
            _server: server,
            user,
            a,
            b,
        }
    }

    fn round(&self, app: &App) -> Report {
        core_app::testing::sync_round(app, self.user, WIFI, MAX_FILE_BYTES).unwrap()
    }

    /// Rounds on `a`, then `b`, until a round on each moves nothing.
    fn sync(&self) {
        for _ in 0..8 {
            let (a, b) = (self.round(&self.a), self.round(&self.b));
            if a == quiet() && b == quiet() {
                return;
            }
        }
        panic!("the rounds do not end");
    }

    fn storage(&self, dir: &Path) -> Storage {
        let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
        storage.set_scope(Scope::Owner(self.user));
        storage
    }

    fn client(&self) -> SyncClient {
        let row = self
            .storage(&self.a_dir)
            .account(self.user)
            .unwrap()
            .unwrap();
        SyncClient::new(&row.server, row.token.as_deref().unwrap()).unwrap()
    }

    fn server_items(&self) -> Vec<Item> {
        let changes = self.client().changes(0).unwrap();
        assert!(!changes.more);
        changes.items.into_iter().map(|i| i.item).collect()
    }

    fn server_item(&self, id: Uuid) -> Option<Item> {
        self.server_items().into_iter().find(|item| item.id == id)
    }

    /// Sends the recording `igc` with its file, as Sky does. Returns its id.
    fn send(&self, igc: &[u8]) -> Uuid {
        let id = id_of(igc);
        let (first_ms, last_ms) = span_of(igc);
        let data = RecordingData {
            file_name: "2026-11-14-flug.igc".into(),
            device: Some("Sky".into()),
            first_ms,
            last_ms,
        };
        let item = Item {
            kind: KIND_RECORDING.into(),
            id,
            parent: None,
            updated_at_ms: last_ms,
            deleted: false,
            format: 1,
            data: serde_json::to_value(data).unwrap(),
            files: vec![FileRef {
                role: ROLE_IGC.into(),
                sha256: sha_hex(&sha_of(igc)),
                size: igc.len() as u64,
                present: false,
            }],
        };
        let outcomes = self.client().push(&[item]).unwrap();
        assert!(
            matches!(outcomes[..], [PushOutcome::Accepted { .. }]),
            "{outcomes:?}"
        );
        let cancel = std::sync::atomic::AtomicBool::new(false);
        let mut source = std::io::Cursor::new(igc);
        self.client()
            .upload(
                &sha_of(igc),
                igc.len() as u64,
                &mut source,
                &cancel,
                &mut |_, _| {},
            )
            .unwrap();
        id
    }

    /// Where the server keeps the file `igc` of alex.
    fn stored(&self, igc: &[u8]) -> PathBuf {
        let sha = sha_hex(&sha_of(igc));
        self.dir
            .join("server/data/files")
            .join(self.user.to_string())
            .join(&sha[..2])
            .join(&sha)
    }
}

fn imported(app: &App, igc: &[u8]) -> FlightImport {
    app.import_flight_bytes(igc, "x.igc", FlightMode::Default)
        .unwrap()
}

fn flight_of(app: &App, igc: &[u8]) -> Uuid {
    match imported(app, igc) {
        FlightImport::Imported { flight } => flight,
        other => panic!("{other:?}"),
    }
}

fn detail(app: &App, flight: Uuid) -> FlightDetail {
    app.track_detail(flight).unwrap().flight.unwrap()
}

/// What a photo or note shows, and the bytes of its file.
type Shown = (
    Uuid,
    MediaKind,
    Option<String>,
    Option<usize>,
    Option<i64>,
    Option<Vec<u8>>,
);

fn media(app: &App, dir: &Path, flight: Uuid) -> Vec<Shown> {
    let mut media: Vec<Shown> = app
        .track_detail(flight)
        .unwrap()
        .media
        .into_iter()
        .map(|m| {
            let r = m.record;
            let bytes = r.file.map(|file| fs::read(dir.join(file)).unwrap());
            (r.id, r.kind, r.text, m.section, r.time_ms, bytes)
        })
        .collect();
    media.sort_by_key(|m| m.0);
    media
}

/// Both Bases show the same flight log: the list, every flight with its
/// recordings, name, photos and notes; neither asks a question.
fn same_log(bases: &Bases) {
    let (a, b) = (
        bases.a.tours_overview().unwrap(),
        bases.b.tours_overview().unwrap(),
    );
    assert_eq!(a.flights, b.flights);
    assert!(a.questions.is_empty(), "{:?}", a.questions);
    assert!(b.questions.is_empty(), "{:?}", b.questions);
    for flight in &a.flights {
        let id = flight.id;
        assert_eq!(detail(&bases.a, id), detail(&bases.b, id), "{id}");
        let name = |app: &App| app.track_detail(id).unwrap().record.name;
        assert_eq!(name(&bases.a), name(&bases.b));
        assert_eq!(
            media(&bases.a, &bases.a_dir, id),
            media(&bases.b, &bases.b_dir, id)
        );
    }
}

fn hand_time() -> HandTime {
    HandTime {
        date: "2026-11-20".into(),
        start_ms: None,
        duration_s: Some(1_800),
    }
}

/// A flight from `gaggle.igc` in both Bases, everything synchronised.
fn one_flight(name: &str) -> (Bases, Uuid) {
    let bases = Bases::new(name);
    let flight = flight_of(&bases.a, &gaggle());
    bases.sync();
    same_log(&bases);
    (bases, flight)
}

#[test]
fn empty_base_fills() {
    let bases = Bases::new("fills");
    let a = &bases.a;
    // A flight by hand at the time of `sky.igc`, which is "not the same".
    let (first_ms, last_ms) = span_of(&sky());
    let hand = a
        .add_flight(HandTime {
            date: "2026-11-14".into(),
            start_ms: Some(first_ms),
            duration_s: Some(u32::try_from((last_ms - first_ms) / 1000).unwrap()),
        })
        .unwrap();
    let FlightImport::Waiting { recording: sky_id } = imported(a, &sky()) else {
        panic!("not asked");
    };
    let from_file = a.answer_flight_question(sky_id, hand, false).unwrap();
    a.rename_track(from_file, "Abendflug").unwrap();
    a.change_flight(from_file, FlightChange::Pilot("kim".into()))
        .unwrap();
    a.change_flight(from_file, FlightChange::TakeoffSite("Nordhang".into()))
        .unwrap();
    // Two recordings, the second chosen, with times set by hand.
    let two = flight_of(a, &gaggle());
    let FlightImport::Waiting {
        recording: second_id,
    } = imported(a, &second())
    else {
        panic!("not asked");
    };
    assert_eq!(a.answer_flight_question(second_id, two, true).unwrap(), two);
    a.choose_recording(two, second_id).unwrap();
    let (first_ms, last_ms) = span_of(&second());
    a.set_recording_times(two, second_id, Some((first_ms + 60_000, last_ms - 60_000)))
        .unwrap();
    // A photo and a note.
    fs::create_dir_all(bases.a_dir.join("media")).unwrap();
    fs::write(bases.a_dir.join("media/landing.jpg"), b"\xff\xd8\xff photo").unwrap();
    let photo = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some("media/landing.jpg".into()),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    a.add_track_media(two, Some(0), photo).unwrap();
    let note = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some("Gelandet".into()),
        time_ms: None,
        lat: None,
        lon: None,
    };
    a.add_track_media(two, None, note).unwrap();

    bases.sync();
    same_log(&bases);
    let list = bases.b.tours_overview().unwrap().flights;
    assert_eq!(list.len(), 3, "{list:?}");
    let two_b = detail(&bases.b, two);
    assert_eq!(two_b.recordings.len(), 2);
    assert!(
        two_b
            .recordings
            .iter()
            .any(|r| r.id == second_id && r.active && r.corrected)
    );
    assert_eq!(media(&bases.b, &bases.b_dir, two).len(), 2);
    let named = bases.b.track_detail(from_file).unwrap().record.name;
    assert_eq!(named.as_deref(), Some("Abendflug"));
    assert_eq!(
        detail(&bases.b, from_file).fields.pilot.as_deref(),
        Some("kim")
    );
    // The answer travelled with the flight by hand.
    let entry = bases.server_item(hand).unwrap();
    let data: LogbookData = serde_json::from_value(entry.data).unwrap();
    assert_eq!(data.apart, [sky_id]);
    // One more round on each moves nothing.
    assert_eq!(bases.round(&bases.a), quiet());
    assert_eq!(bases.round(&bases.b), quiet());
}

#[test]
fn field_change_travels_both_ways() {
    let (bases, flight) = one_flight("field-both-ways");
    bases
        .a
        .change_flight(flight, FlightChange::Pilot("kim".into()))
        .unwrap();
    bases.sync();
    assert_eq!(
        detail(&bases.b, flight).fields.pilot.as_deref(),
        Some("kim")
    );
    bases
        .b
        .change_flight(flight, FlightChange::Glider("Schirm".into()))
        .unwrap();
    bases.sync();
    let fields = detail(&bases.a, flight).fields;
    assert_eq!(fields.pilot.as_deref(), Some("kim"));
    assert_eq!(fields.glider.as_deref(), Some("Schirm"));
    same_log(&bases);
}

#[test]
fn later_change_wins() {
    let (bases, flight) = one_flight("later-wins");
    bases
        .a
        .change_flight(flight, FlightChange::TakeoffSite("Nord".into()))
        .unwrap();
    std::thread::sleep(std::time::Duration::from_millis(5));
    bases
        .b
        .change_flight(flight, FlightChange::TakeoffSite("Süd".into()))
        .unwrap();
    bases.sync();
    for app in [&bases.a, &bases.b] {
        let site = detail(app, flight).fields.takeoff_site;
        assert_eq!(site.as_deref(), Some("Süd"));
    }
    same_log(&bases);
}

#[test]
fn choice_and_times_travel() {
    let (bases, flight) = one_flight("choice-times");
    let FlightImport::Waiting {
        recording: second_id,
    } = imported(&bases.a, &second())
    else {
        panic!("not asked");
    };
    bases
        .a
        .answer_flight_question(second_id, flight, true)
        .unwrap();
    bases.sync();
    same_log(&bases);

    bases.a.choose_recording(flight, second_id).unwrap();
    bases.sync();
    let active = |app: &App| {
        let detail = detail(app, flight);
        detail.recordings.into_iter().find(|r| r.active).unwrap().id
    };
    assert_eq!(active(&bases.b), second_id);
    same_log(&bases);

    let (first_ms, last_ms) = span_of(&second());
    let times = (first_ms + 30_000, last_ms - 30_000);
    bases
        .a
        .set_recording_times(flight, second_id, Some(times))
        .unwrap();
    bases.sync();
    let set = detail(&bases.b, flight);
    let set = set.recordings.iter().find(|r| r.id == second_id).unwrap();
    assert!(set.corrected && (set.start_ms, set.end_ms) == times);
    same_log(&bases);

    let detached = bases.a.detach_recording(flight, second_id).unwrap();
    bases.sync();
    same_log(&bases);
    let list = bases.b.tours_overview().unwrap().flights;
    assert_eq!(list.len(), 2, "{list:?}");
    assert!(list.iter().any(|f| f.id == detached));
    let left = detail(&bases.b, flight);
    assert_eq!(left.recordings.len(), 1);
    assert!(left.recordings[0].id == id_of(&gaggle()) && left.recordings[0].active);
    let moved = detail(&bases.b, detached);
    assert_eq!(moved.recordings.len(), 1);
    assert_eq!(moved.recordings[0].id, second_id);
}

#[test]
fn deleted_flight_is_deleted_on_the_other() {
    let (bases, flight) = one_flight("deleted");
    bases.a.delete_track(flight).unwrap();
    bases.sync();
    assert!(bases.b.tours_overview().unwrap().flights.is_empty());
    assert!(bases.server_item(flight).unwrap().deleted);
    let recording = id_of(&gaggle());
    assert!(bases.server_item(recording).unwrap().deleted);
    let row = bases
        .storage(&bases.b_dir)
        .sync_recording(recording)
        .unwrap();
    assert!(row.deleted);
}

#[test]
fn hand_flight_travels_and_is_deleted() {
    let bases = Bases::new("hand");
    let hand = bases.a.add_flight(hand_time()).unwrap();
    bases
        .a
        .change_flight(hand, FlightChange::LandingSite("Wiese".into()))
        .unwrap();
    bases.sync();
    same_log(&bases);
    let there = detail(&bases.b, hand);
    assert!(there.by_hand && there.recordings.is_empty());
    assert_eq!(there.hand, Some(hand_time()));
    assert_eq!(there.fields.landing_site.as_deref(), Some("Wiese"));

    bases.b.delete_track(hand).unwrap();
    bases.sync();
    assert!(bases.a.tours_overview().unwrap().flights.is_empty());
    assert!(bases.server_item(hand).unwrap().deleted);
}

#[test]
fn field_change_while_recordings_are_missing() {
    let bases = Bases::new("missing");
    let flight = flight_of(&bases.a, &gaggle());
    let recording = id_of(&gaggle());
    bases.round(&bases.a);
    // The file cannot be fetched for now.
    let stored = bases.stored(&gaggle());
    let away = stored.with_extension("away");
    fs::rename(&stored, &away).unwrap();
    bases.round(&bases.b);
    let list = bases.b.tours_overview().unwrap().flights;
    assert_eq!(list.len(), 1, "{list:?}");
    assert!(list[0].id == flight && !list[0].has_track);
    let pending = |app: &App| app.track_detail(flight).unwrap().flight.unwrap().pending;
    // The server's state waits for its recording on `b` only.
    assert!(pending(&bases.b) && !pending(&bases.a));
    bases
        .b
        .change_flight(flight, FlightChange::Pilot("kim".into()))
        .unwrap();
    let report = bases.round(&bases.b);
    assert_eq!(report.pushed, 1, "{report:?}");

    let entry = bases.server_item(flight).unwrap();
    let data: LogbookData = serde_json::from_value(entry.data).unwrap();
    assert_eq!(data.pilot.as_deref(), Some("kim"));
    let named: Vec<Uuid> = data.recordings.iter().map(|r| r.id).collect();
    assert_eq!((named, data.active), (vec![recording], Some(recording)));

    // Once the file is there, the flight gets its track.
    fs::rename(&away, &stored).unwrap();
    bases.b.sync_now();
    bases.sync();
    assert!(bases.b.tours_overview().unwrap().flights[0].has_track);
    assert!(!pending(&bases.b));
    same_log(&bases);
}

#[test]
fn two_bases_one_new_recording() {
    let bases = Bases::new("one-new");
    let recording = bases.send(&gaggle());
    // Each makes its flight before it knows the other's.
    bases.round(&bases.a);
    bases.round(&bases.b);
    bases.sync();
    same_log(&bases);
    for app in [&bases.a, &bases.b] {
        let list = app.tours_overview().unwrap().flights;
        assert_eq!(list.len(), 1, "{list:?}");
        assert_eq!(list[0].id, flight_id_of(recording));
    }
    let flights = bases.server_items();
    let flights = flights.iter().filter(|i| i.kind == KIND_FLIGHT);
    assert_eq!(flights.count(), 1);
}

#[test]
fn answer_travels() {
    for same in [true, false] {
        let (bases, flight) = one_flight(&format!("answer-{same}"));
        let second_id = bases.send(&second());
        bases.round(&bases.a);
        // `b` asks too, until the answer arrives.
        bases.round(&bases.b);
        let asked = bases.b.tours_overview().unwrap().questions;
        assert_eq!(asked.len(), 1, "{same}: {asked:?}");
        let answered = bases
            .a
            .answer_flight_question(second_id, flight, same)
            .unwrap();
        bases.sync();
        same_log(&bases);
        let list = bases.b.tours_overview().unwrap().flights;
        assert_eq!(list.len(), if same { 1 } else { 2 }, "{same}: {list:?}");
        let there = detail(&bases.b, answered);
        assert!(there.recordings.iter().any(|r| r.id == second_id), "{same}");
        let entry = bases.server_item(flight).unwrap();
        let data: LogbookData = serde_json::from_value(entry.data).unwrap();
        let apart: &[Uuid] = if same { &[] } else { &[second_id] };
        assert_eq!(data.apart, apart, "{same}");
    }
}

#[test]
fn waiting_recording_is_settled_when_its_flight_is_deleted_elsewhere() {
    let bases = Bases::new("released");
    // A flight by hand at the time of `sky.igc`, on both.
    let (first_ms, last_ms) = span_of(&sky());
    let hand = bases
        .a
        .add_flight(HandTime {
            date: "2026-11-14".into(),
            start_ms: Some(first_ms),
            duration_s: Some(u32::try_from((last_ms - first_ms) / 1000).unwrap()),
        })
        .unwrap();
    bases.sync();
    // A recording from Sky: `b` asks whether it is the flight by hand.
    let recording = bases.send(&sky());
    bases.round(&bases.b);
    let asked = bases.b.tours_overview().unwrap().questions;
    assert_eq!(asked.len(), 1, "{asked:?}");
    assert_eq!(asked[0].flight, hand);

    // `a` deletes the flight by hand before it knows the recording.
    bases.a.delete_track(hand).unwrap();
    bases.round(&bases.a);
    // `b` takes the deletion alone: the recording gets its own flight at once.
    bases.round(&bases.b);
    let row = bases
        .storage(&bases.b_dir)
        .sync_recording(recording)
        .unwrap();
    assert!(!row.waiting, "{row:?}");
    assert_eq!(row.flight, Some(flight_id_of(recording)));
    let overview = bases.b.tours_overview().unwrap();
    assert!(overview.questions.is_empty(), "{overview:?}");
    assert_eq!(overview.flights.len(), 1, "{overview:?}");

    bases.sync();
    same_log(&bases);
    assert_eq!(bases.a.tours_overview().unwrap().flights.len(), 1);
}

#[test]
fn level_3_pulls_once() {
    let bases = Bases::new("level-3");
    // `b` has a tour at the server already.
    let gpx = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Runde</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;
    bases.b.import_gpx(gpx, None).unwrap();
    bases.round(&bases.b);
    bases.round(&bases.b);
    let flight = flight_of(&bases.a, &gaggle());
    let hand = bases.a.add_flight(hand_time()).unwrap();
    bases.round(&bases.a);
    // As a version that did not synchronise flights left it: level 2, its
    // cursor behind the entries of the flights.
    let last = bases.client().changes(0).unwrap().next;
    let mut storage = bases.storage(&bases.b_dir);
    let mut row = storage.account(bases.user).unwrap().unwrap();
    (row.sync_level, row.cursor) = (2, last);
    storage.save_account(&row).unwrap();
    drop(storage);

    let report = bases.round(&bases.b);
    assert_eq!((report.pushed, report.uploaded), (0, 0), "{report:?}");
    assert_eq!(report.downloaded, 1, "{report:?}");
    let mut listed: Vec<Uuid> = bases
        .b
        .tours_overview()
        .unwrap()
        .flights
        .iter()
        .map(|f| f.id)
        .collect();
    listed.sort_unstable();
    let mut wanted = vec![flight, hand];
    wanted.sort_unstable();
    assert_eq!(listed, wanted);
    let account = bases.storage(&bases.b_dir).account(bases.user).unwrap();
    assert_eq!(account.unwrap().sync_level, 7);
    let mark = bases
        .storage(&bases.b_dir)
        .sync_mark(SyncKind::Flight, flight);
    let mark = mark.unwrap().unwrap();
    assert_eq!(mark.rev, mark.synced_rev);
    same_log(&bases);
    assert_eq!(bases.round(&bases.b), quiet());
}

#[test]
fn photo_on_a_flight_is_a_medium_of_it() {
    let (bases, flight) = one_flight("photo");
    let note = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some("Thermik".into()),
        time_ms: None,
        lat: None,
        lon: None,
    };
    let added = bases.a.add_track_media(flight, Some(0), note).unwrap();
    bases.sync();
    let entry = bases.server_item(added.record.id).unwrap();
    assert_eq!(entry.parent, Some(flight));
    same_log(&bases);
    assert_eq!(media(&bases.b, &bases.b_dir, flight)[0].3, Some(0));
    // Nothing of the flight waits to be sent on either.
    for app in [&bases.a, &bases.b] {
        assert_eq!(app.account_unsynced().unwrap().media, 0);
        assert_eq!(app.account_unsynced().unwrap().flights, 0);
    }
}

#[test]
fn an_open_question_stays_when_its_flight_comes_back() {
    let bases = Bases::new("open-question");
    let a = &bases.a;
    let igc = fixture("sky-no-takeoff.igc");
    let unconfirmed = flight_of(a, &igc);
    let (first_ms, last_ms) = span_of(&igc);
    let hand = a
        .add_flight(HandTime {
            date: "2026-11-14".into(),
            start_ms: Some(first_ms),
            duration_s: Some(u32::try_from((last_ms - first_ms) / 1000).unwrap()),
        })
        .unwrap();
    // Confirmed by the pilot, it may be the flight by hand: asked.
    a.confirm_flight(unconfirmed).unwrap();
    let before = a.tours_overview().unwrap();
    assert_eq!(before.questions.len(), 1, "{before:?}");
    assert_eq!(before.questions[0].flight, hand);

    bases.sync();
    assert_eq!(a.tours_overview().unwrap(), before);
    assert_eq!(bases.round(&bases.a), quiet());
    assert_eq!(bases.round(&bases.b), quiet());
    // No second counted flight on `b`: the one of the file stays unconfirmed.
    let list = bases.b.tours_overview().unwrap().flights;
    assert_eq!(list.len(), 2, "{list:?}");
    let counted: Vec<Uuid> = list.iter().filter(|f| f.confirmed).map(|f| f.id).collect();
    assert_eq!(counted, [hand]);
    let ids = |app: &App| detail(app, unconfirmed).recordings[0].id;
    assert_eq!(ids(&bases.b), ids(a));
}

/// Gives the section of `flight` in the database of `dir` a random id, as
/// flights made before sections had the same id everywhere have.
fn old_section(dir: &Path, flight: Uuid) -> Uuid {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    conn.pragma_update(None, "foreign_keys", false).unwrap();
    let old: Uuid = conn
        .query_row(
            "SELECT id FROM track_segments WHERE track_id = ?1",
            [flight],
            |row| row.get(0),
        )
        .unwrap();
    let new = Uuid::now_v7();
    conn.execute(
        "UPDATE track_segments SET id = ?2 WHERE id = ?1",
        [old, new],
    )
    .unwrap();
    conn.execute(
        "UPDATE track_points SET segment_id = ?2 WHERE segment_id = ?1",
        [old, new],
    )
    .unwrap();
    new
}

fn section_of(dir: &Path, flight: Uuid) -> Uuid {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    conn.query_row(
        "SELECT id FROM track_segments WHERE track_id = ?1",
        [flight],
        |row| row.get(0),
    )
    .unwrap()
}

#[test]
fn media_of_an_old_flight_keep_their_section() {
    let bases = Bases::new("old-section");
    let flight = flight_of(&bases.a, &gaggle());
    let old = old_section(&bases.a_dir, flight);
    fs::create_dir_all(bases.a_dir.join("media")).unwrap();
    fs::write(bases.a_dir.join("media/top.jpg"), b"\xff\xd8\xff photo").unwrap();
    let photo = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some("media/top.jpg".into()),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    bases.a.add_track_media(flight, Some(0), photo).unwrap();
    let note = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some("Thermik".into()),
        time_ms: None,
        lat: None,
        lon: None,
    };
    let note = bases.a.add_track_media(flight, Some(0), note).unwrap();

    bases.sync();
    for (app, dir) in [(&bases.a, &bases.a_dir), (&bases.b, &bases.b_dir)] {
        let shown = media(app, dir, flight);
        assert_eq!(shown.len(), 2);
        assert!(shown.iter().all(|m| m.3 == Some(0)), "{shown:?}");
    }
    same_log(&bases);
    assert_eq!(section_of(&bases.a_dir, flight), old);
    assert_eq!(bases.round(&bases.a), quiet());
    assert_eq!(bases.round(&bases.b), quiet());

    bases
        .b
        .set_media_text(note.record.id, "Viel Thermik")
        .unwrap();
    bases.sync();
    let shown = media(&bases.a, &bases.a_dir, flight);
    let text = shown.iter().find(|m| m.0 == note.record.id).unwrap();
    assert_eq!((text.2.as_deref(), text.3), (Some("Viel Thermik"), Some(0)));
    same_log(&bases);
}
