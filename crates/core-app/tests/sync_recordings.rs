//! Flight recordings in the store of a sync round: a Base (`b`) and, as the
//! other side, a bare client with the access of the Trail (`a`) of the same
//! user that sends entries and IGC files as Sky does; a real test server,
//! rounds run by hand.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};

use common::sync::{Unsigned, World, now_ms, quiet, upload};
use core_app::{
    App, FLIGHTS_DIR, FlightChange, FlightEntry, FlightImport, FlightMode, flight_id_of,
    recording_id,
};
use core_storage::{HandTime, SyncKind};
use core_sync::content::{LogbookData, MediaData, RecordingData};
use core_sync::items::{
    FileRef, Item, KIND_FLIGHT, KIND_MEDIA, KIND_RECORDING, PushOutcome, ROLE_IGC, sha_hex,
};
use flight_core::flight_recording::FlightRecording;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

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

fn sha_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&sha_of(igc))
}

fn original(dir: &Path, igc: &[u8]) -> PathBuf {
    dir.join(FLIGHTS_DIR).join(format!("{}.igc", id_of(igc)))
}

/// The names in the folder of the originals of `dir`.
fn originals(dir: &Path) -> Vec<String> {
    let Ok(files) = fs::read_dir(dir.join(FLIGHTS_DIR)) else {
        return Vec::new();
    };
    files
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect()
}

fn igc_ref(bytes: &[u8]) -> FileRef {
    FileRef {
        role: ROLE_IGC.into(),
        sha256: sha_hex(&sha_of(bytes)),
        size: bytes.len() as u64,
        present: false,
    }
}

/// The entry of a recording as Sky sends it: its time is its end.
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
        device: Some("Sky".into()),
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
        files: vec![igc_ref(igc)],
    }
}

/// Pushes `items` to the server as another device would.
fn push(world: &World, items: Vec<Item>) {
    let outcomes = world.client().push(&items).unwrap();
    let accepted = outcomes
        .iter()
        .all(|o| matches!(o, PushOutcome::Accepted { .. }));
    assert!(accepted, "{outcomes:?}");
}

/// Sends the recording `igc` with its file, as Sky does. Returns its id.
fn send(world: &World, igc: &[u8]) -> Uuid {
    let id = id_of(igc);
    push(world, vec![entry_of(id, igc)]);
    upload(world, &sha_of(igc), igc);
    id
}

/// Deletes the recording `id` at the server, as "Löschen" in Sky does.
fn delete_at_the_server(world: &World, id: Uuid) {
    let mut item = world.server_item(id).unwrap();
    item.deleted = true;
    item.data = serde_json::Value::Null;
    item.files = Vec::new();
    item.updated_at_ms = now_ms();
    push(world, vec![item]);
}

fn flights(app: &App) -> Vec<FlightEntry> {
    app.tours_overview().unwrap().flights
}

/// How many files were fetched since `start` of the server's log.
fn fetched_files(world: &World, start: usize) -> usize {
    let requests = world.requests_since(start);
    let files = requests.iter().filter(|l| l.contains("GET /api/v1/files/"));
    files.count()
}

fn imported(app: &App, igc: &[u8]) -> Uuid {
    match app
        .import_flight_bytes(igc, "x.igc", FlightMode::Default)
        .unwrap()
    {
        FlightImport::Imported { flight } => flight,
        other => panic!("{other:?}"),
    }
}

/// Whether the recording `id` counts as synchronised in Base.
fn synced(world: &World, id: Uuid) -> bool {
    let mark = world.b_storage().sync_mark(SyncKind::Recording, id);
    mark.unwrap()
        .is_some_and(|mark| mark.rev == mark.synced_rev)
}

fn problems(app: &App) -> u64 {
    app.sync_status().unwrap().backlog.problems
}

#[test]
fn recording_from_server_becomes_a_flight() {
    let world = World::new("recording-arrives");
    let id = send(&world, &gaggle());
    world.round(&world.b);
    world.round(&world.b);

    let list = flights(&world.b);
    assert_eq!(list.len(), 1, "{list:?}");
    assert!(list[0].confirmed && list[0].has_track, "{list:?}");
    assert_eq!(list[0].id, flight_id_of(id));
    assert!(world.b.tours_overview().unwrap().questions.is_empty());
    assert_eq!(
        fs::read(original(&world.b_dir, &gaggle())).unwrap(),
        gaggle()
    );
    let detail = world.b.track_detail(list[0].id).unwrap().flight.unwrap();
    assert_eq!(detail.recordings.len(), 1);
    // The name of the file as the server's entry gives it.
    let row = world.b_storage().sync_recording(id).unwrap();
    assert_eq!(row.file_name, "2026-11-14-flug.igc");
    assert!(synced(&world, id));

    // Its flight went up with the second round and comes back once.
    let report = world.round(&world.b);
    assert_eq!((report.taken, report.pushed), (1, 0), "{report:?}");
    let start = world.server.log_lines().len();
    assert_eq!(world.round(&world.b), quiet());
    assert_eq!(fetched_files(&world, start), 0);
    let item = world.server_item(id).unwrap();
    assert!(!item.deleted);
    assert_eq!(item.files.len(), 1);
    assert!(world.server_item(flight_id_of(id)).is_some());
}

#[test]
fn same_file_on_both_sides_is_one_entry() {
    let world = World::new("recording-same");
    let flight = imported(&world.b, &gaggle());
    let before = world.b.tours_overview().unwrap();
    let start = world.server.log_lines().len();
    let id = send(&world, &gaggle());
    world.round(&world.b);
    world.round(&world.b);

    assert_eq!(world.b.tours_overview().unwrap(), before);
    assert!(before.questions.is_empty());
    assert_eq!(before.flights.len(), 1);
    assert_eq!(before.flights[0].id, flight);
    assert_eq!(fetched_files(&world, start), 0);
    assert!(synced(&world, id));
    let entries = world.server_items();
    let recordings = entries.iter().filter(|i| i.item.kind == KIND_RECORDING);
    assert_eq!(recordings.count(), 1);
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn imported_recording_goes_up_with_its_file() {
    let world = World::new("recording-up");
    imported(&world.b, &gaggle());
    let id = id_of(&gaggle());
    let report = world.round(&world.b);
    assert_eq!(report.uploaded, 1, "{report:?}");

    let item = world.server_item(id).unwrap();
    assert_eq!(item.kind, KIND_RECORDING);
    let data: RecordingData = serde_json::from_value(item.data).unwrap();
    assert_eq!(data.file_name, "x.igc");
    assert_eq!(item.updated_at_ms, data.last_ms);
    assert_eq!(
        item.files,
        [FileRef {
            present: true,
            ..igc_ref(&gaggle())
        }]
    );
    assert_eq!(fs::read(world.stored(&item.files[0])).unwrap(), gaggle());
    assert!(synced(&world, id));
    // It takes its own entry back once, then all is quiet.
    let report = world.round(&world.b);
    assert_eq!((report.pushed, report.uploaded), (0, 0), "{report:?}");
    assert_eq!(world.round(&world.b), quiet());
    assert!(synced(&world, id));
}

#[test]
fn overlapping_recording_asks() {
    let world = World::new("recording-asks");
    let flight = imported(&world.b, &gaggle());
    let id = send(&world, &second());
    world.round(&world.b);

    let overview = world.b.tours_overview().unwrap();
    assert_eq!(overview.questions.len(), 1, "{overview:?}");
    assert_eq!(overview.questions[0].recording, id);
    assert_eq!(overview.questions[0].flight, flight);
    let confirmed = overview.flights.iter().filter(|f| f.confirmed);
    assert_eq!(confirmed.count(), 1);
    assert!(synced(&world, id));
}

#[test]
fn deletion_from_server_takes_the_flight() {
    let world = World::new("recording-deleted");
    let id = send(&world, &gaggle());
    world.round(&world.b);
    let flight = flights(&world.b)[0].id;
    world
        .b
        .change_flight(flight, FlightChange::TakeoffSite("Hang".into()))
        .unwrap();

    delete_at_the_server(&world, id);
    world.round(&world.b);
    assert!(flights(&world.b).is_empty());
    assert!(originals(&world.b_dir).is_empty());
    assert!(synced(&world, id));
    assert!(world.b_storage().sync_recording(id).unwrap().deleted);
    // Its deletion is a change of the flight here, sent in the same round.
    let mark = world.b_storage().sync_mark(SyncKind::Flight, flight);
    let mark = mark.unwrap().unwrap();
    assert!(mark.deleted && mark.rev == mark.synced_rev);
    assert!(world.server_item(flight).unwrap().deleted);
    assert!(world.server_item(id).unwrap().deleted);
}

#[test]
fn deletion_from_server_keeps_a_flight_with_another_recording() {
    let world = World::new("recording-deleted-other");
    let first = send(&world, &gaggle());
    world.round(&world.b);
    let flight = flights(&world.b)[0].id;
    let second_id = send(&world, &second());
    world.round(&world.b);
    let joined = world
        .b
        .answer_flight_question(second_id, flight, true)
        .unwrap();
    assert_eq!(joined, flight);
    let detail = world.b.track_detail(flight).unwrap().flight.unwrap();
    assert!(detail.recordings.iter().any(|r| r.id == first && r.active));

    delete_at_the_server(&world, first);
    world.round(&world.b);
    let list = flights(&world.b);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, flight);
    assert!(list[0].has_track);
    let detail = world.b.track_detail(flight).unwrap().flight.unwrap();
    assert_eq!(detail.recordings.len(), 1);
    assert!(detail.recordings[0].id == second_id && detail.recordings[0].active);
    assert!(!original(&world.b_dir, &gaggle()).exists());
    assert!(original(&world.b_dir, &second()).exists());
    // A change of the flight here, sent in the same round.
    let mark = world.b_storage().sync_mark(SyncKind::Flight, flight);
    let mark = mark.unwrap().unwrap();
    assert!(!mark.deleted && mark.rev == mark.synced_rev);
    let item = world.server_item(flight).unwrap();
    let data: LogbookData = serde_json::from_value(item.data).unwrap();
    let named: Vec<Uuid> = data.recordings.iter().map(|r| r.id).collect();
    assert_eq!((named, data.active), (vec![second_id], Some(second_id)));
}

#[test]
fn deletion_from_server_keeps_a_hand_flight() {
    let world = World::new("recording-deleted-hand");
    let read = FlightRecording::read(&gaggle()).unwrap();
    let start_ms = read.points[0].time_ms;
    let hand = world
        .b
        .add_flight(HandTime {
            date: "2026-11-14".into(),
            start_ms: Some(start_ms),
            duration_s: Some(760),
        })
        .unwrap();
    let id = send(&world, &gaggle());
    world.round(&world.b);
    let questions = world.b.tours_overview().unwrap().questions;
    assert_eq!(questions.len(), 1, "{questions:?}");
    world.b.answer_flight_question(id, hand, true).unwrap();
    assert!(flights(&world.b)[0].has_track);

    delete_at_the_server(&world, id);
    world.round(&world.b);
    let list = flights(&world.b);
    assert_eq!(list.len(), 1);
    assert_eq!(list[0].id, hand);
    assert!(!list[0].has_track);
    let detail = world.b.track_detail(hand).unwrap().flight.unwrap();
    assert!(detail.by_hand && detail.recordings.is_empty());
}

#[test]
fn deleting_in_base_deletes_at_the_server() {
    let world = World::new("recording-delete-here");
    let id = send(&world, &gaggle());
    world.round(&world.b);
    let flight = flights(&world.b)[0].id;
    world.b.delete_track(flight).unwrap();
    world.round(&world.b);
    assert!(world.server_item(id).unwrap().deleted);
    assert!(synced(&world, id));
    assert!(flights(&world.b).is_empty());
}

#[test]
fn imported_again_after_deleted_everywhere_comes_back() {
    let world = World::new("recording-recreated");
    let first = imported(&world.b, &gaggle());
    let id = id_of(&gaggle());
    world.round(&world.b);
    world.b.delete_track(first).unwrap();
    world.round(&world.b);
    assert!(world.server_item(id).unwrap().deleted);

    // Imported once more: Base asks; "Neu anlegen" makes it a flight again.
    let asked = world
        .b
        .import_flight_bytes(&gaggle(), "x.igc", FlightMode::Default)
        .unwrap();
    assert!(
        matches!(asked, FlightImport::Deleted { recording, .. } if recording == id),
        "{asked:?}"
    );
    let again = world
        .b
        .import_flight_bytes(&gaggle(), "x.igc", FlightMode::Recreate)
        .unwrap();
    assert!(matches!(again, FlightImport::Imported { .. }), "{again:?}");
    let list = flights(&world.b);
    assert_eq!(list.len(), 1, "{list:?}");
    assert!(list[0].has_track);

    // It lives again at the server, with its file, for Sky to fetch.
    world.round(&world.b);
    let item = world.server_item(id).unwrap();
    assert!(!item.deleted, "{item:?}");
    assert!(item.files.iter().all(|f| f.present), "{item:?}");
    assert!(!world.server_item(list[0].id).unwrap().deleted);
    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn old_deletion_does_not_delete_elsewhere() {
    let unsigned = Unsigned::new("recording-old-deletion");
    let flight = imported(&unsigned.b, &gaggle());
    unsigned.b.delete_track(flight).unwrap();
    let world = unsigned.sign_in();
    let id = send(&world, &gaggle());
    world.round(&world.b);
    world.round(&world.b);

    assert!(!world.server_item(id).unwrap().deleted);
    let list = flights(&world.b);
    assert_eq!(list.len(), 1, "{list:?}");
    assert!(list[0].confirmed && list[0].has_track);
    assert_ne!(list[0].id, flight);
    assert!(synced(&world, id));
    assert_eq!(
        fs::read(original(&world.b_dir, &gaggle())).unwrap(),
        gaggle()
    );

    // Deleted once more, it is gone everywhere.
    world.b.delete_track(list[0].id).unwrap();
    world.round(&world.b);
    assert!(world.server_item(id).unwrap().deleted);
}

#[test]
fn bad_file_is_a_problem_not_a_loop() {
    let world = World::new("recording-bad");
    // A file whose SHA fits its id, but that is no flight.
    let junk = b"this is not an IGC file\r\n".to_vec();
    send(&world, &junk);
    // An entry whose id is not that of its file.
    let foreign = Uuid::now_v7();
    push(&world, vec![entry_of(foreign, &gaggle())]);
    upload(&world, &sha_of(&gaggle()), &gaggle());
    world.round(&world.b);

    assert!(originals(&world.b_dir).is_empty());
    assert!(flights(&world.b).is_empty());
    let storage = world.b_storage();
    assert!(storage.sync_recording(id_of(&junk)).is_err());
    assert!(storage.sync_recording(foreign).is_err());
    assert_eq!(problems(&world.b), 2);

    let start = world.server.log_lines().len();
    assert_eq!(world.round(&world.b), quiet());
    assert_eq!(fetched_files(&world, start), 0);
    assert_eq!(problems(&world.b), 2);
}

#[test]
fn missing_original_is_a_problem() {
    let world = World::new("recording-missing");
    imported(&world.b, &gaggle());
    fs::remove_file(original(&world.b_dir, &gaggle())).unwrap();
    world.round(&world.b);
    assert!(world.server_item(id_of(&gaggle())).is_none());
    assert_eq!(problems(&world.b), 1);
    // Not sent again until it changes.
    let start = world.server.log_lines().len();
    world.round(&world.b);
    let pushes = world.requests_since(start);
    assert!(!pushes.iter().any(|l| l.contains("POST /api/v1/sync/push")));
}

#[test]
fn trail_ignores_flights() {
    let world = World::new("recording-trail");
    let id = send(&world, &gaggle());
    let flight = Uuid::now_v7();
    let logbook = json!({"created_at_ms": 1, "name": "", "by_hand": true, "confirmed": true});
    let entry = |kind: &str, id: Uuid, parent: Option<Uuid>, data| Item {
        kind: kind.into(),
        id,
        parent,
        updated_at_ms: now_ms(),
        deleted: false,
        format: 1,
        data,
        files: Vec::new(),
    };
    push(&world, vec![entry(KIND_FLIGHT, flight, None, logbook)]);
    let note = MediaData {
        kind: "text".into(),
        source: "typed".into(),
        time_ms: None,
        lat: None,
        lon: None,
        section_id: None,
        text: Some("Gelandet".into()),
        transcribed: false,
        original_name: None,
        created_at_ms: now_ms(),
        ext: None,
    };
    let note = serde_json::to_value(note).unwrap();
    push(
        &world,
        vec![entry(KIND_MEDIA, Uuid::now_v7(), Some(flight), note)],
    );

    let start = world.server.log_lines().len();
    let report = world.round(&world.a);
    assert_eq!((report.taken, report.downloaded), (0, 0), "{report:?}");
    assert_eq!(fetched_files(&world, start), 0);
    assert!(originals(&world.a_dir()).is_empty());
    let storage = world.a_storage();
    assert!(storage.sync_recording(id).is_err());
    assert!(storage.awaited_recording(id).unwrap().is_none());
    assert_eq!(problems(&world.a), 0);
    assert_eq!(world.round(&world.a), quiet());
}

#[test]
fn interrupted_download_resumes() {
    let world = World::new("recording-resume");
    let igc = gaggle();
    let id = send(&world, &igc);
    // What an earlier round fetched before it was cancelled.
    let part = world
        .b_dir
        .join("sync")
        .join(format!("{}.part", sha_hex(&sha_of(&igc))));
    fs::create_dir_all(part.parent().unwrap()).unwrap();
    fs::write(&part, &igc[..igc.len() / 2]).unwrap();

    let start = world.server.log_lines().len();
    let report = world.round(&world.b);
    assert_eq!(report.downloaded, 1, "{report:?}");
    let lines = world.requests_since(start);
    assert!(
        lines
            .iter()
            .any(|l| l.contains("GET /api/v1/files/") && l.contains(" 206 ")),
        "{lines:?}"
    );
    assert!(!part.exists());
    assert_eq!(fs::read(original(&world.b_dir, &igc)).unwrap(), igc);
    assert_eq!(flights(&world.b)[0].id, flight_id_of(id));
}

/// An original replaced by `damaged` before its first round: never sent,
/// one problem, no traffic; imported again, it goes up and the problem ends.
fn damaged_original(name: &str, damaged: &[u8]) {
    let world = World::new(name);
    imported(&world.b, &gaggle());
    let id = id_of(&gaggle());
    fs::write(original(&world.b_dir, &gaggle()), damaged).unwrap();
    world.round(&world.b);
    assert!(world.server_item(id).is_none(), "{name}");
    assert_eq!(problems(&world.b), 1, "{name}");
    for _ in 0..2 {
        let start = world.server.log_lines().len();
        let report = world.round(&world.b);
        assert_eq!(
            (report.pushed, report.uploaded, report.downloaded),
            (0, 0, 0),
            "{name}: {report:?}"
        );
        let requests = world.requests_since(start);
        let moved = requests
            .iter()
            .filter(|l| l.contains("POST /api/v1/sync/push") || l.contains("/api/v1/files/"));
        assert_eq!(moved.count(), 0, "{name}: {requests:?}");
        assert_eq!(problems(&world.b), 1, "{name}");
    }

    // The right file again.
    let again = world
        .b
        .import_flight_bytes(&gaggle(), "x.igc", FlightMode::Default)
        .unwrap();
    assert!(matches!(again, FlightImport::Known { .. }), "{again:?}");
    let report = world.round(&world.b);
    assert_eq!(
        (report.pushed, report.uploaded),
        (1, 1),
        "{name}: {report:?}"
    );
    assert_eq!(problems(&world.b), 0, "{name}");
    let item = world.server_item(id).unwrap();
    assert_eq!(
        item.files,
        [FileRef {
            present: true,
            ..igc_ref(&gaggle())
        }]
    );
    assert_eq!(fs::read(world.stored(&item.files[0])).unwrap(), gaggle());
    assert!(synced(&world, id));
}

#[test]
fn damaged_original_is_a_problem_until_imported_again() {
    let same_length: Vec<u8> = gaggle().iter().map(|b| b ^ 1).collect();
    damaged_original("recording-damaged-same", &same_length);
    let gaggle = gaggle();
    damaged_original("recording-damaged-short", &gaggle[..gaggle.len() / 2]);
}
