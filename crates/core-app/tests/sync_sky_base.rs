//! Sky (`sky_sync`) and Base at one real test server, with the account
//! `alex`; rounds run by hand. Sky's flights folder is a throw-away folder.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use common::sync::{PASSWORD, WIFI, now_ms, quiet};
use common::{open, ramp_routing_dir, temp_dir};
use core_app::{App, FlightEntry, FlightImport, FlightMode, SignIn, recording_id};
use core_storage::{Scope, Storage};
use core_sync::round::Report;
use core_sync::store::MAX_FILE_BYTES;
use sha2::{Digest, Sha256};
use sky_sync::{FlightSync, SkySync};
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn};

/// The name Sky gave the flight of `sky.igc`.
const NAME: &str = "2026-11-14-101500.igc";

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/flights/{name}")))
        .unwrap()
}

fn sky_igc() -> Vec<u8> {
    fixture("sky.igc")
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&Sha256::digest(igc).into())
}

/// A Base signed in as `alex`, and a Sky that is not signed in yet.
struct World {
    dir: PathBuf,
    b_dir: PathBuf,
    server: RunningServer,
    user: Uuid,
    b: App,
    sky: SkySync,
    flights_dir: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
        let _ = fs::remove_dir_all(&self.b_dir);
    }
}

impl World {
    fn new(name: &str) -> World {
        let dir = temp_dir(&format!("sky-base-{name}"));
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
        let b_dir = ramp_routing_dir(&format!("sky-base-{name}-b"));
        let b = open(&b_dir);
        core_app::testing::set_sync_manual(&b, true);
        b.set_account_server(&server.url).unwrap();
        let way = SignIn::Invite {
            code,
            password: PASSWORD.into(),
        };
        let user = b.sign_in(way, "Base", true).unwrap().user_id;
        let flights_dir = dir.join("sky/flights");
        fs::create_dir_all(&flights_dir).unwrap();
        let sky = SkySync::open(&dir.join("sky/sync"), &flights_dir);
        World {
            dir,
            b_dir,
            server,
            user,
            b,
            sky,
            flights_dir,
        }
    }

    fn sign_in_sky(&self) {
        let way = sky_sync::SignIn::Password {
            login: "alex".into(),
            password: PASSWORD.into(),
        };
        self.sky.sign_in(&self.server.url, "iPhone", way).unwrap();
    }

    fn base_round(&self) -> Report {
        core_app::testing::sync_round(&self.b, self.user, WIFI, MAX_FILE_BYTES).unwrap()
    }

    fn sky_round(&self) -> Report {
        let cancel = AtomicBool::new(false);
        self.sky.round(true, &cancel).unwrap();
        self.sky.last_report().unwrap_or_default()
    }

    /// Rounds on Base and Sky until a round on each moves nothing.
    fn settle(&self) {
        for _ in 0..8 {
            let (b, s) = (self.base_round(), self.sky_round());
            if b == quiet() && s == quiet() {
                return;
            }
        }
        panic!("the rounds do not end");
    }

    fn flights(&self) -> Vec<FlightEntry> {
        self.b.tours_overview().unwrap().flights
    }

    fn sky_files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.flights_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn lines(&self) -> usize {
        self.server.log_lines().len()
    }

    fn file_requests_since(&self, start: usize) -> Vec<String> {
        let lines = self.server.log_lines()[start..].to_vec();
        lines
            .into_iter()
            .filter(|l| l.contains("/api/v1/files"))
            .collect()
    }

    fn storage(&self) -> Storage {
        let mut storage = Storage::open(&self.b_dir.join("app.sqlite")).unwrap();
        storage.set_scope(Scope::Owner(self.user));
        storage
    }
}

fn imported(app: &App, igc: &[u8], name: &str) -> Uuid {
    match app
        .import_flight_bytes(igc, name, FlightMode::Default)
        .unwrap()
    {
        FlightImport::Imported { flight } => flight,
        other => panic!("{other:?}"),
    }
}

#[test]
fn sky_flight_reaches_the_logbook() {
    let world = World::new("logbook");
    fs::write(world.flights_dir.join(NAME), sky_igc()).unwrap();
    world.sign_in_sky();
    let report = world.sky_round();
    assert_eq!((report.pushed, report.uploaded), (1, 1), "{report:?}");
    world.base_round();

    let flights = world.flights();
    assert_eq!(flights.len(), 1, "{flights:?}");
    assert!(flights[0].confirmed && flights[0].has_track, "{flights:?}");
    let detail = world.b.track_detail(flights[0].id).unwrap().flight.unwrap();
    assert_eq!(detail.recordings.len(), 1);
    assert_eq!(detail.recordings[0].id, id_of(&sky_igc()));
    world.settle();
    assert_eq!(world.flights().len(), 1);
    assert_eq!(world.sky_files(), [NAME]);
    assert_eq!(world.sky.flight_states().unwrap()[NAME], FlightSync::Synced);
}

#[test]
fn sent_before_is_one_flight() {
    let world = World::new("sent-before");
    // Sent to Base directly before there were accounts.
    let flight = imported(&world.b, &sky_igc(), NAME);
    world.base_round();
    world.base_round();
    let before = world.b.tours_overview().unwrap();
    fs::write(world.flights_dir.join(NAME), sky_igc()).unwrap();
    world.sign_in_sky();

    let start = world.lines();
    let report = world.sky_round();
    assert_eq!((report.uploaded, report.downloaded), (0, 0), "{report:?}");
    assert!(world.file_requests_since(start).is_empty());
    assert_eq!(world.sky.flight_states().unwrap()[NAME], FlightSync::Synced);
    world.settle();

    assert_eq!(world.b.tours_overview().unwrap(), before);
    let flights = world.flights();
    assert_eq!(flights.len(), 1);
    assert_eq!(flights[0].id, flight);
    assert!(world.b.tours_overview().unwrap().questions.is_empty());
    assert_eq!(world.sky_files(), [NAME]);
}

#[test]
fn deleting_in_sky_deletes_the_flight_in_base() {
    let world = World::new("delete-in-sky");
    fs::write(world.flights_dir.join(NAME), sky_igc()).unwrap();
    world.sign_in_sky();
    world.settle();
    assert_eq!(world.flights().len(), 1);

    world.sky.delete_flight(NAME).unwrap();
    world.sky_round();
    world.base_round();
    assert!(world.flights().is_empty(), "{:?}", world.flights());
    world.settle();
    assert!(world.flights().is_empty());
    assert!(world.sky_files().is_empty());
}

#[test]
fn deleting_in_base_removes_the_file_in_sky() {
    let world = World::new("delete-in-base");
    fs::write(world.flights_dir.join(NAME), sky_igc()).unwrap();
    world.sign_in_sky();
    world.settle();
    let flight = world.flights()[0].id;

    world.b.delete_track(flight).unwrap();
    world.base_round();
    world.sky_round();
    assert!(world.sky_files().is_empty());
    world.settle();
    assert!(world.sky_files().is_empty());
    assert!(world.flights().is_empty());
}

#[test]
fn file_imported_in_base_reaches_sky() {
    let world = World::new("from-base");
    let gaggle = fixture("gaggle.igc");
    imported(&world.b, &gaggle, "2026-11-14-gaggle.igc");
    world.base_round();
    world.sign_in_sky();
    let report = world.sky_round();
    assert_eq!(report.downloaded, 1, "{report:?}");
    assert_eq!(world.sky_files(), ["2026-11-14-gaggle.igc"]);
    let placed = fs::read(world.flights_dir.join("2026-11-14-gaggle.igc")).unwrap();
    assert_eq!(placed, gaggle);
    world.settle();
    assert_eq!(world.flights().len(), 1);
    assert_eq!(world.sky_files().len(), 1);
}

#[test]
fn old_base_deletion_brings_the_flight_back() {
    let world = World::new("old-deletion");
    world.base_round();
    // Deleted in Base by a version that did not synchronise flights.
    let flight = imported(&world.b, &sky_igc(), NAME);
    world.b.delete_track(flight).unwrap();
    let mut storage = world.storage();
    let mut row = storage.account(world.user).unwrap().unwrap();
    row.sync_level = 2;
    storage.save_account(&row).unwrap();
    drop(storage);

    // Its file is still on the phone.
    fs::write(world.flights_dir.join(NAME), sky_igc()).unwrap();
    world.sign_in_sky();
    world.sky_round();
    world.base_round();
    world.settle();
    assert_eq!(world.sky_files(), [NAME]);
    let flights = world.flights();
    assert_eq!(flights.len(), 1, "{flights:?}");
    assert!(flights[0].has_track);

    // Deleted once more, it is gone everywhere.
    world.b.delete_track(flights[0].id).unwrap();
    world.settle();
    assert!(world.flights().is_empty());
    assert!(world.sky_files().is_empty());
}
