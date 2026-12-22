//! Rounds of Sky against a real test server in throw-away folders: one or
//! two Skies (`a`, `b`) of the same account `alex`.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::{self, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_sync::chat::{chat_id, chat_state_id};
use core_sync::client::AccountClient;
use core_sync::content::{ChatStateData, MessageData, RecordingData};
use core_sync::items::{
    FileRef, Item, KIND_CHAT_STATE, KIND_MESSAGE, KIND_RECORDING, PushOutcome, ROLE_IGC,
    ServerItem, sha_hex,
};
use core_sync::round::Report;
use core_sync::sync_client::SyncClient;
use core_sync::wire::{AppKind, NewDevice, RedeemInvite};
use core_transfer::recording_id;
use core_transfer::wire::sha256;
use flight_core::flight_recording::FlightRecording;
use sky_sync::{FlightSync, SignIn, SkySync};
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn};

const PASSWORD: &str = "correct horse";
/// The name Sky gives the flight of `sky.igc`.
const NAME: &str = "2026-11-14-101500.igc";
const OTHER_NAME: &str = "2026-11-14-120000.igc";

fn now_ms() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_millis()).unwrap()
}

fn fixture(name: &str) -> Vec<u8> {
    fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../fixtures/flights/{name}")))
        .unwrap()
}

/// A flight recorded by Sky, with a takeoff.
fn sky_igc() -> Vec<u8> {
    fixture("sky.igc")
}

/// A flight of another vario.
fn gaggle() -> Vec<u8> {
    fixture("gaggle.igc")
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&sha256(igc))
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sky-sync-rounds-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// A server with the account `alex`, whose password is set.
struct World {
    dir: PathBuf,
    server: RunningServer,
    alex: Uuid,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn server_in(dir: &Path) -> RunningServer {
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.join("data")),
        public_url: None,
        apple: None,
        calls: None,
    };
    spawn(config).unwrap()
}

/// Adds `login` with the password [`PASSWORD`], through a device of its
/// own; its id and the access of that device.
fn add_user(server: &RunningServer, login: &str) -> (Uuid, String) {
    let code = server
        .accounts()
        .unwrap()
        .add_user(login, login, now_ms())
        .unwrap();
    let client = AccountClient::new(&server.url).unwrap();
    let session = client
        .redeem_invite(&RedeemInvite {
            code,
            password: PASSWORD.into(),
            device: NewDevice {
                name: "Setup".into(),
                app: AppKind::Base,
            },
        })
        .unwrap();
    (session.user.id, session.token)
}

impl World {
    fn new(name: &str) -> World {
        let dir = temp_dir(name);
        let server = server_in(&dir.join("server"));
        let (alex, _) = add_user(&server, "alex");
        World { dir, server, alex }
    }

    /// A Sky that is not signed in, with `flights` in its folder.
    fn sky(&self, side: &str, flights: &[(&str, &[u8])]) -> Sky {
        let root = self.dir.join(side);
        let flights_dir = root.join("flights");
        fs::create_dir_all(&flights_dir).unwrap();
        for (name, bytes) in flights {
            fs::write(flights_dir.join(name), bytes).unwrap();
        }
        Sky {
            sync: SkySync::open(&root.join("sync"), &flights_dir),
            sync_dir: root.join("sync"),
            flights_dir,
        }
    }

    /// A Sky signed in as `alex`.
    fn signed_in(&self, side: &str, flights: &[(&str, &[u8])]) -> Sky {
        let sky = self.sky(side, flights);
        sky.sign_in(&self.server.url, "alex");
        sky
    }

    fn lines(&self) -> usize {
        self.server.log_lines().len()
    }

    fn requests_since(&self, start: usize) -> Vec<String> {
        self.server.log_lines()[start..].to_vec()
    }
}

struct Sky {
    sync: SkySync,
    sync_dir: PathBuf,
    flights_dir: PathBuf,
}

impl Sky {
    fn sign_in(&self, server: &str, login: &str) {
        let way = SignIn::Password {
            login: login.into(),
            password: PASSWORD.into(),
        };
        self.sync.sign_in(server, "iPhone", way).unwrap();
    }

    /// A forced round; what it did.
    fn round(&self) -> Report {
        let cancel = AtomicBool::new(false);
        self.sync.round(true, &cancel).unwrap();
        self.sync.last_report().unwrap_or_default()
    }

    /// The device token, as `account.json` holds it.
    fn token(&self) -> String {
        let text = fs::read_to_string(self.sync_dir.join("account.json")).unwrap();
        let value: serde_json::Value = serde_json::from_str(&text).unwrap();
        value["token"].as_str().unwrap().to_owned()
    }

    fn client(&self, server: &str) -> SyncClient {
        SyncClient::new(server, &self.token()).unwrap()
    }

    /// The names of the files in the flights folder, sorted.
    fn files(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.flights_dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.flights_dir.join(name)).unwrap()
    }

    fn part(&self, igc: &[u8]) -> PathBuf {
        self.sync_dir.join("parts").join(sha_hex(&sha256(igc)))
    }

    /// The same folders opened anew, as after a restart of the app.
    fn reopened(self, world: &World, side: &str) -> Sky {
        drop(self);
        world.sky(side, &[])
    }

    /// Points the stored account at another address, keeping its access.
    fn set_server(&self, server: &str) {
        let path = self.sync_dir.join("account.json");
        let mut value: serde_json::Value =
            serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
        value["server"] = server.into();
        fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
    }
}

fn server_items(client: &SyncClient) -> Vec<Item> {
    let changes = client.changes(0).unwrap();
    assert!(!changes.more);
    changes
        .items
        .into_iter()
        .map(|i: ServerItem| i.item)
        .collect()
}

fn server_item(client: &SyncClient, id: Uuid) -> Option<Item> {
    server_items(client).into_iter().find(|i| i.id == id)
}

fn quiet() -> Report {
    Report::default()
}

fn file_requests(lines: &[String]) -> usize {
    lines.iter().filter(|l| l.contains("/api/v1/files")).count()
}

/// The entry of a recording as Sky or Base sends it.
fn entry_of(id: Uuid, igc: &[u8]) -> Item {
    let (first_ms, last_ms) = match FlightRecording::read(igc) {
        Ok(read) => (
            read.points[0].time_ms,
            read.points[read.points.len() - 1].time_ms,
        ),
        Err(_) => (1, 2),
    };
    let data = RecordingData {
        file_name: "2026-11-14-flug.igc".into(),
        device: None,
        first_ms,
        last_ms,
    };
    Item {
        kind: KIND_RECORDING.into(),
        id,
        parent: None,
        updated_at_ms: last_ms,
        deleted: false,
        format: 1,
        data: serde_json::to_value(data).unwrap(),
        files: vec![FileRef {
            role: ROLE_IGC.into(),
            sha256: sha_hex(&sha256(igc)),
            size: igc.len() as u64,
            present: false,
        }],
    }
}

/// Sends an entry with its file, as another device would.
fn send(client: &SyncClient, item: Item, igc: &[u8]) {
    let outcomes = client.push(&[item]).unwrap();
    assert!(
        matches!(outcomes[..], [PushOutcome::Accepted { .. }]),
        "{outcomes:?}"
    );
    let cancel = AtomicBool::new(false);
    let mut source = io::Cursor::new(igc);
    client
        .upload(
            &sha256(igc),
            igc.len() as u64,
            &mut source,
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
}

#[test]
fn new_flight_goes_up() {
    let world = World::new("up");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    let report = a.round();
    assert_eq!((report.pushed, report.uploaded), (1, 1), "{report:?}");

    let client = a.client(&world.server.url);
    let item = server_item(&client, id_of(&sky_igc())).unwrap();
    assert!(!item.deleted);
    let data: RecordingData = serde_json::from_value(item.data).unwrap();
    assert_eq!(data.file_name, NAME);
    let read = FlightRecording::read(&sky_igc()).unwrap();
    assert_eq!(data.first_ms, read.points[0].time_ms);
    assert_eq!(item.updated_at_ms, data.last_ms);
    assert!(item.files[0].present);
    let states = a.sync.flight_states().unwrap();
    assert_eq!(states[NAME], FlightSync::Synced);
    let info = a.sync.info();
    assert_eq!((info.waiting, info.problems), (0, 0), "{info:?}");
    assert!(info.last_sync_at_ms.is_some() && info.problem.is_none());
    assert_eq!(a.files(), [NAME]);
}

#[test]
fn empty_phone_fills() {
    let world = World::new("fills");
    let a = world.signed_in("a", &[(NAME, &sky_igc()), (OTHER_NAME, &gaggle())]);
    a.round();
    let b = world.signed_in("b", &[]);
    let report = b.round();
    assert_eq!(report.downloaded, 2, "{report:?}");
    assert_eq!(b.files(), [NAME, OTHER_NAME]);
    assert_eq!(b.read(NAME), sky_igc());
    assert_eq!(b.read(OTHER_NAME), gaggle());
    let states = b.sync.flight_states().unwrap();
    assert!(
        states.values().all(|s| *s == FlightSync::Synced),
        "{states:?}"
    );
    // Nothing goes back up.
    let start = world.lines();
    let report = b.round();
    assert_eq!(
        (report.pushed, report.uploaded, report.downloaded),
        (0, 0, 0)
    );
    assert_eq!(file_requests(&world.requests_since(start)), 0);
}

#[test]
fn name_collision_gets_a_suffix() {
    let world = World::new("collision");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    a.round();
    let b = world.signed_in("b", &[(NAME, &gaggle())]);
    b.round();
    let suffixed = NAME.replace(".igc", "-2.igc");
    assert_eq!(b.files(), [suffixed.clone(), NAME.to_owned()]);
    assert_eq!(b.read(NAME), gaggle());
    assert_eq!(b.read(&suffixed), sky_igc());

    a.round();
    assert_eq!(a.read(NAME), sky_igc());
    assert_eq!(a.read(&suffixed), gaggle());
}

#[test]
fn delete_goes_everywhere() {
    let world = World::new("delete");
    let a = world.signed_in("a", &[(NAME, &sky_igc()), (OTHER_NAME, &gaggle())]);
    a.round();
    let b = world.signed_in("b", &[]);
    b.round();
    assert_eq!(b.files().len(), 2);

    a.sync.delete_flight(NAME).unwrap();
    assert_eq!(a.files(), [OTHER_NAME]);
    let report = a.round();
    assert_eq!(report.pushed, 1, "{report:?}");
    b.round();
    assert_eq!(b.files(), [OTHER_NAME]);
    let client = a.client(&world.server.url);
    assert!(server_item(&client, id_of(&sky_igc())).unwrap().deleted);
    assert!(!server_item(&client, id_of(&gaggle())).unwrap().deleted);
    // It stays gone.
    a.round();
    b.round();
    assert_eq!(
        (a.files(), b.files()),
        (vec![OTHER_NAME.to_owned()], vec![OTHER_NAME.to_owned()])
    );
}

#[test]
fn vanished_file_comes_back() {
    let world = World::new("vanished");
    let a = world.signed_in("a", &[(NAME, &sky_igc()), (OTHER_NAME, &gaggle())]);
    a.round();
    // Gone through the Files app: the state still knows them.
    fs::remove_file(a.flights_dir.join(NAME)).unwrap();
    fs::remove_file(a.flights_dir.join(OTHER_NAME)).unwrap();
    let states = a.sync.flight_states().unwrap();
    assert!(states.is_empty());

    let report = a.round();
    assert_eq!(report.pushed, 0, "{report:?}");
    assert_eq!(report.downloaded, 2, "{report:?}");
    assert_eq!(a.files(), [NAME, OTHER_NAME]);
    assert_eq!(a.read(NAME), sky_igc());
    let client = a.client(&world.server.url);
    let items = server_items(&client);
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| !i.deleted));
    assert_eq!(a.round().pushed, 0);
}

#[test]
fn restored_folder_without_state() {
    let world = World::new("restored");
    let a = world.signed_in("a", &[(NAME, &sky_igc()), (OTHER_NAME, &gaggle())]);
    a.round();
    // A restored backup: the folder `sync` is not in it, one of the flights is.
    let root = world.dir.join("a");
    drop(a);
    fs::remove_dir_all(&root).unwrap();
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    assert_eq!(a.sync.info().waiting, 0);

    let report = a.round();
    assert_eq!((report.uploaded, report.downloaded), (0, 1), "{report:?}");
    assert_eq!(a.files(), [NAME, OTHER_NAME]);
    assert_eq!(a.read(OTHER_NAME), gaggle());
    let client = a.client(&world.server.url);
    let items = server_items(&client);
    assert_eq!(items.len(), 2, "{items:?}");
    assert!(items.iter().all(|i| !i.deleted));
    let states = a.sync.flight_states().unwrap();
    assert!(
        states.values().all(|s| *s == FlightSync::Synced),
        "{states:?}"
    );
}

#[test]
fn no_takeoff_and_unreadable_stay_home() {
    let world = World::new("stay-home");
    let junk = b"this is not an IGC file\r\n".to_vec();
    let flights: &[(&str, &[u8])] = &[
        ("2026-11-14-090000.igc", &fixture("sky-no-takeoff.igc")),
        ("2026-11-14-080000.igc", &junk),
        (NAME, &sky_igc()),
    ];
    let a = world.sky("a", flights);
    assert_eq!(a.sync.flights_to_claim().unwrap(), 1);
    a.sign_in(&world.server.url, "alex");
    let states = a.sync.flight_states().unwrap();
    assert_eq!(states["2026-11-14-090000.igc"], FlightSync::NotSynced);
    assert_eq!(states["2026-11-14-080000.igc"], FlightSync::NotSynced);
    assert_eq!(states[NAME], FlightSync::Waiting);

    let report = a.round();
    assert_eq!(report.pushed, 1, "{report:?}");
    let client = a.client(&world.server.url);
    assert_eq!(server_items(&client).len(), 1);
    let states = a.sync.flight_states().unwrap();
    assert_eq!(states["2026-11-14-090000.igc"], FlightSync::NotSynced);
    assert_eq!(states[NAME], FlightSync::Synced);
    assert_eq!(a.files().len(), 3);
    assert_eq!(a.read("2026-11-14-080000.igc"), junk);
}

#[test]
fn bad_file_from_server_is_a_problem() {
    let world = World::new("bad-file");
    let a = world.signed_in("a", &[]);
    let client = a.client(&world.server.url);
    // A file whose SHA fits its id, but that is no flight.
    let junk = b"this is not an IGC file\r\n".to_vec();
    send(&client, entry_of(id_of(&junk), &junk), &junk);
    // An entry whose id is not that of its file.
    send(&client, entry_of(Uuid::now_v7(), &gaggle()), &gaggle());

    a.round();
    assert!(a.files().is_empty());
    assert!(
        !a.sync_dir
            .join("parts")
            .join(sha_hex(&sha256(&junk)))
            .exists()
    );
    let info = a.sync.info();
    assert_eq!(info.problems, 2, "{info:?}");

    // No loop of fetching and dropping: a round that is not forced does not
    // fetch it again (the first one after opening is due at once).
    let a = a.reopened(&world, "a");
    let start = world.lines();
    a.sync.round(false, &AtomicBool::new(false)).unwrap();
    assert!(!world.requests_since(start).is_empty());
    assert_eq!(a.sync.last_report().unwrap(), quiet());
    assert_eq!(file_requests(&world.requests_since(start)), 0);
    assert_eq!(a.sync.info().problems, 2);
    assert!(a.files().is_empty());
}

#[test]
fn forced_round_retries_a_failed_download() {
    let world = World::new("retry-download");
    let a = world.signed_in("a", &[]);
    let client = a.client(&world.server.url);
    let junk = b"this is not an IGC file\r\n".to_vec();
    send(&client, entry_of(id_of(&junk), &junk), &junk);
    a.round();
    assert_eq!(a.sync.info().problems, 1);

    // "Jetzt abgleichen" tries it once more; it is a problem again.
    let start = world.lines();
    a.round();
    let fetched = world
        .requests_since(start)
        .iter()
        .filter(|l| l.contains("GET /api/v1/files/"))
        .count();
    assert_eq!(fetched, 1);
    assert_eq!(a.sync.info().problems, 1);
    assert!(a.files().is_empty());
}

#[test]
fn forced_round_retries_a_missing_file() {
    use std::os::unix::fs::PermissionsExt;

    let world = World::new("retry-missing");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    // A round that reads the folder but cannot reach the server.
    a.set_server("http://127.0.0.1:1/");
    a.round();
    a.set_server(&world.server.url);
    // For one moment the file cannot be read: a problem, its time unchanged.
    let path = a.flights_dir.join(NAME);
    fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();
    let report = a.round();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(report.pushed, 0, "{report:?}");
    assert_eq!(a.sync.info().problems, 1);

    // A round that is not forced leaves it.
    let a = a.reopened(&world, "a");
    a.sync.round(false, &AtomicBool::new(false)).unwrap();
    assert_eq!(a.sync.last_report().unwrap().pushed, 0);
    assert_eq!(a.sync.info().problems, 1);

    // "Jetzt abgleichen" tries it again.
    let report = a.round();
    assert_eq!((report.pushed, report.uploaded), (1, 1), "{report:?}");
    assert_eq!(a.sync.info().problems, 0);
    assert_eq!(a.sync.flight_states().unwrap()[NAME], FlightSync::Synced);
}

#[test]
fn no_takeoff_file_known_to_the_account_is_not_fetched_again() {
    let world = World::new("no-takeoff-known");
    let igc = fixture("sky-no-takeoff.igc");
    let name = "2026-11-14-090000.igc";
    // Sent to Base one by one before; Base put it on the server.
    let base = world.signed_in("base", &[]);
    send(
        &base.client(&world.server.url),
        entry_of(id_of(&igc), &igc),
        &igc,
    );
    let a = world.signed_in("a", &[(name, &igc)]);
    let check = |a: &Sky| {
        let start = world.lines();
        a.round();
        a.round();
        let lines = world.requests_since(start);
        assert!(
            !lines.iter().any(|l| l.contains("GET /api/v1/files/")),
            "{lines:?}"
        );
        assert_eq!(a.files(), [name]);
        assert_eq!(a.sync.flight_states().unwrap()[name], FlightSync::Synced);
        let info = a.sync.info();
        assert_eq!((info.waiting, info.problems), (0, 0), "{info:?}");
    };
    check(&a);
    a.sync.sign_out();
    a.sign_in(&world.server.url, "alex");
    check(&a);
    let items = server_items(&a.client(&world.server.url));
    assert_eq!(items.len(), 1);
    assert!(!items[0].deleted);
}

#[test]
fn copy_under_a_second_name_shows_the_state_of_its_entry() {
    let world = World::new("copy");
    let a = world.signed_in("a", &[(NAME, &sky_igc()), ("kopie.igc", &sky_igc())]);
    let report = a.round();
    assert_eq!(report.pushed, 1, "{report:?}");
    let states = a.sync.flight_states().unwrap();
    assert_eq!(states[NAME], FlightSync::Synced, "{states:?}");
    assert_eq!(states["kopie.igc"], FlightSync::Synced, "{states:?}");
    // Its own entry comes back once (see `second_round_transfers_nothing`).
    let start = world.lines();
    let report = a.round();
    assert_eq!((report.pushed, report.downloaded), (0, 0), "{report:?}");
    assert_eq!(a.round(), quiet());
    assert_eq!(file_requests(&world.requests_since(start)), 0);
    assert_eq!(a.files(), [NAME, "kopie.igc"]);
}

#[test]
fn unplaceable_name_is_a_problem_of_its_entry() {
    let world = World::new("unplaceable");
    let a = world.signed_in("a", &[]);
    let client = a.client(&world.server.url);
    // A name the file system refuses (too long), next to a good one.
    let mut item = entry_of(id_of(&gaggle()), &gaggle());
    let mut data: RecordingData = serde_json::from_value(item.data).unwrap();
    data.file_name = format!("{}.igc", "x".repeat(300));
    item.data = serde_json::to_value(data).unwrap();
    send(&client, item, &gaggle());
    send(&client, entry_of(id_of(&sky_igc()), &sky_igc()), &sky_igc());

    a.round();
    let info = a.sync.info();
    assert_eq!(info.problem, None, "{info:?}");
    assert_eq!(info.problems, 1, "{info:?}");
    assert_eq!(a.files(), ["2026-11-14-flug.igc"]);
    assert_eq!(a.read("2026-11-14-flug.igc"), sky_igc());
}

#[test]
fn sky_skips_messages() {
    let world = World::new("messages");
    let a = world.signed_in("a", &[]);
    a.round();
    // kim writes to alex, and alex's Base read it.
    let (kim, token) = add_user(&world.server, "kim");
    let chat = chat_id(kim, world.alex);
    let message = MessageData {
        chat,
        from: kim,
        peer: Some(world.alex),
        sent_at_ms: now_ms(),
        server_at_ms: None,
        text: "Hallo".into(),
        attachment: None,
    };
    let state = ChatStateData {
        chat,
        read_until_ms: now_ms(),
    };
    let item = |kind: &str, id: Uuid, data: serde_json::Value| Item {
        kind: kind.into(),
        id,
        parent: None,
        updated_at_ms: message.sent_at_ms,
        deleted: false,
        format: 1,
        data,
        files: Vec::new(),
    };
    let kims = SyncClient::new(&world.server.url, &token).unwrap();
    let message = item(
        KIND_MESSAGE,
        Uuid::now_v7(),
        serde_json::to_value(&message).unwrap(),
    );
    let state = item(
        KIND_CHAT_STATE,
        chat_state_id(world.alex, chat),
        serde_json::to_value(&state).unwrap(),
    );
    for (client, item) in [(&kims, message), (&a.client(&world.server.url), state)] {
        let outcomes = client.push(&[item]).unwrap();
        assert!(matches!(outcomes[..], [PushOutcome::Accepted { .. }]));
    }
    let alexs = server_items(&a.client(&world.server.url));
    assert_eq!(alexs.len(), 2);

    assert_eq!(a.round(), quiet());
    // The cursor moved past both.
    let start = world.lines();
    assert_eq!(a.round(), quiet());
    let requests = world.requests_since(start);
    let changes: Vec<&String> = requests
        .iter()
        .filter(|l| l.contains("/api/v1/sync/changes"))
        .collect();
    assert!(!changes.is_empty());
    assert!(
        changes.iter().all(|l| !l.contains("since=0")),
        "{changes:?}"
    );
    assert!(a.files().is_empty());
}

#[test]
fn second_round_transfers_nothing() {
    let world = World::new("second");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    a.round();
    // Only its own file, now complete at the server, comes back once.
    let start = world.lines();
    let report = a.round();
    assert_eq!(
        (report.pushed, report.uploaded, report.downloaded),
        (0, 0, 0),
        "{report:?}"
    );
    assert_eq!(file_requests(&world.requests_since(start)), 0);
    assert_eq!(a.round(), quiet());

    // Also when the server had the file before.
    let b = world.signed_in("b", &[(NAME, &sky_igc())]);
    let start = world.lines();
    let report = b.round();
    assert_eq!((report.uploaded, report.downloaded), (0, 0), "{report:?}");
    assert_eq!(file_requests(&world.requests_since(start)), 0);
    assert_eq!(b.round(), quiet());
    assert_eq!(b.files(), [NAME]);
}

#[test]
fn signed_out_by_server() {
    let world = World::new("signed-out");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    a.round();
    let account = AccountClient::new(&world.server.url).unwrap();
    let me = account.me(&a.token()).unwrap();
    account.remove_device(&a.token(), me.device.id).unwrap();

    a.round();
    let info = a.sync.info();
    assert_eq!(info.problem.as_deref(), Some("signed_out"));
    assert_eq!(info.account.unwrap().login, "alex");
    assert_eq!(a.files(), [NAME]);
    // No more requests.
    let start = world.lines();
    a.round();
    assert!(world.requests_since(start).is_empty());

    // Signed in again, it goes on.
    a.sign_in(&world.server.url, "alex");
    assert_eq!(a.sync.info().problem, None);
    a.round();
    assert_eq!(a.sync.flight_states().unwrap()[NAME], FlightSync::Synced);
}

#[test]
fn sign_out_keeps_flights() {
    let world = World::new("sign-out");
    let a = world.signed_in("a", &[(NAME, &sky_igc()), (OTHER_NAME, &gaggle())]);
    a.round();
    let start = world.lines();
    a.sync.sign_out();
    let lines = world.requests_since(start);
    assert!(
        lines.iter().any(|l| l.contains("DELETE /api/v1/devices/")),
        "{lines:?}"
    );
    let info = a.sync.info();
    assert_eq!(info.account, None);
    assert!(a.sync.flight_states().unwrap().is_empty());
    assert_eq!(a.files(), [NAME, OTHER_NAME]);
    assert!(!a.sync_dir.join("account.json").exists());
    assert!(!a.sync_dir.join("state.json").exists());

    // Another account: the flights are its own now.
    add_user(&world.server, "kim");
    a.sign_in(&world.server.url, "kim");
    let report = a.round();
    assert_eq!((report.pushed, report.uploaded), (2, 2), "{report:?}");
    assert_eq!(server_items(&a.client(&world.server.url)).len(), 2);
}

#[test]
fn server_changed_forgets_the_token() {
    let world = World::new("server-changed");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    a.round();
    let other = server_in(&world.dir.join("other"));

    let start = world.lines();
    a.sync.server_changed(&other.url);
    assert_eq!(a.sync.info().account, None);
    assert!(!a.sync_dir.join("account.json").exists());
    a.round();
    // Not a word to the old address, and nothing to the new one.
    assert!(world.requests_since(start).is_empty());
    assert!(other.log_lines().is_empty());
    assert_eq!(a.files(), [NAME]);

    // The same address in another spelling changes nothing.
    let b = world.signed_in("b", &[]);
    b.sync
        .server_changed(&world.server.url.to_uppercase().replace("HTTP", "http"));
    assert!(b.sync.info().account.is_some());
}

#[test]
fn unforced_round_waits_until_due() {
    let world = World::new("unforced");
    let a = world.signed_in("a", &[(NAME, &sky_igc())]);
    let cancel = AtomicBool::new(false);
    // The first round after opening is due at once.
    let start = world.lines();
    a.sync.round(false, &cancel).unwrap();
    assert!(!world.requests_since(start).is_empty());
    let start = world.lines();
    a.sync.round(false, &cancel).unwrap();
    assert!(world.requests_since(start).is_empty());
    a.sync.round(true, &cancel).unwrap();
    assert!(!world.requests_since(start).is_empty());
}

/// Lets the answer to the first request for a file stop after its first
/// bytes until [`Gate::open`].
struct Gate {
    armed: AtomicBool,
    open: Mutex<bool>,
    opened: Condvar,
}

impl Gate {
    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
    }

    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.opened.notify_all();
    }
}

/// A proxy in front of `upstream` that holds back the answer to the first
/// file request (see [`Gate`]). Returns its address.
fn proxy(upstream: SocketAddr, gate: Arc<Gate>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        for client in listener.incoming() {
            let Ok(client) = client else { return };
            let gate = Arc::clone(&gate);
            thread::spawn(move || {
                let _ = relay(client, upstream, &gate);
            });
        }
    });
    format!("http://{address}/")
}

fn relay(mut client: TcpStream, upstream: SocketAddr, gate: &Gate) -> io::Result<()> {
    let mut server = TcpStream::connect(upstream)?;
    let mut head = vec![0u8; 64 << 10];
    let n = client.read(&mut head)?;
    let held =
        head[..n].starts_with(b"GET /api/v1/files/") && gate.armed.swap(false, Ordering::SeqCst);
    server.write_all(&head[..n])?;
    let (mut from_client, mut to_server) = (client.try_clone()?, server.try_clone()?);
    thread::spawn(move || {
        let _ = io::copy(&mut from_client, &mut to_server);
        let _ = to_server.shutdown(std::net::Shutdown::Write);
    });
    if held {
        let mut first = vec![0u8; 8 << 10];
        server.read_exact(&mut first)?;
        client.write_all(&first)?;
        gate.wait();
        let mut piece = [0u8; 256];
        loop {
            let n = server.read(&mut piece)?;
            if n == 0 {
                break;
            }
            client.write_all(&piece[..n])?;
            thread::sleep(Duration::from_millis(5));
        }
    } else {
        io::copy(&mut server, &mut client)?;
    }
    client.shutdown(std::net::Shutdown::Both)
}

#[test]
fn cancel_leaves_no_half_file() {
    let world = World::new("cancel");
    let a = world.signed_in("a", &[(NAME, &gaggle())]);
    a.round();
    let gate = Arc::new(Gate {
        armed: AtomicBool::new(true),
        open: Mutex::new(false),
        opened: Condvar::new(),
    });
    let upstream: SocketAddr = world
        .server
        .url
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .parse()
        .unwrap();
    let address = proxy(upstream, Arc::clone(&gate));
    let b = Arc::new(world.sky("b", &[]));
    b.sign_in(&address, "alex");

    // "Start" in the middle of the file.
    let cancel = Arc::new(AtomicBool::new(false));
    let running = {
        let (b, cancel) = (Arc::clone(&b), Arc::clone(&cancel));
        thread::spawn(move || b.sync.round(true, &cancel).unwrap())
    };
    let part = b.part(&gaggle());
    let since = Instant::now();
    while fs::metadata(&part).map_or(0, |m| m.len()) == 0 {
        assert!(
            since.elapsed() < Duration::from_secs(20),
            "no download began"
        );
        thread::sleep(Duration::from_millis(5));
    }
    cancel.store(true, Ordering::SeqCst);
    gate.open();
    let info = running.join().unwrap();
    assert!(!info.running);
    assert!(b.files().is_empty(), "{:?}", b.files());
    let fetched = fs::metadata(&part).unwrap().len();
    assert!(fetched > 0 && fetched < gaggle().len() as u64, "{fetched}");

    // The next round goes on where it stopped.
    let start = world.lines();
    let report = b.round();
    assert_eq!(report.downloaded, 1, "{report:?}");
    let lines = world.requests_since(start);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("GET /api/v1/files/") && l.contains(" 206 ")),
        "{lines:?}"
    );
    assert_eq!(b.files(), [NAME]);
    assert_eq!(b.read(NAME), gaggle());
    assert!(!part.exists());
}
