//! Failures on the way that only a test inside the crate can cause.

use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use core_storage::{MediaKind, MediaSource, Storage, StorageError};
use flight_core::flight_recording::FlightRecording;
use uuid::Uuid;

use super::files::{self, FLIGHTS_DIR};
use super::import::{FlightImport, FlightMode, apply_recording};
use crate::app::now_ms;
use crate::{App, AppError, MediaInput};
use core_transfer::recording_id;

const GAGGLE: &[u8] = include_bytes!("../../../../fixtures/flights/gaggle.igc");
const SECOND: &[u8] = include_bytes!("../../../../fixtures/flights/second.igc");

struct Quiet;

impl crate::AppListener for Quiet {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &crate::RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn open(dir: &Path) -> App {
    App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap()
}

fn new(name: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("core-app-igc-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    (open(&dir), dir)
}

fn raw(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("app.sqlite")).unwrap()
}

fn import(app: &App, mode: FlightMode) -> Result<FlightImport, AppError> {
    app.import_flight_bytes(GAGGLE, "gaggle.igc", mode)
}

fn imported(app: &App) -> Uuid {
    match import(app, FlightMode::Default).unwrap() {
        FlightImport::Imported { flight } => flight,
        other => panic!("{other:?}"),
    }
}

fn id() -> Uuid {
    recording_id(&crate::wire::sha256(GAGGLE))
}

fn original(dir: &Path) -> PathBuf {
    dir.join(FLIGHTS_DIR).join(format!("{}.igc", id()))
}

fn count_files(dir: &Path) -> usize {
    fs::read_dir(dir.join(FLIGHTS_DIR)).map_or(0, |files| files.count())
}

fn before_commit(app: &App, hook: impl FnOnce(&mut Storage) + Send + 'static) {
    *app.shared.before_commit.lock().unwrap() = Some(Box::new(hook));
}

/// Makes the next COMMIT fail, with the transaction still open.
fn fail_commit(app: &App, dir: &Path) {
    raw(dir)
        .execute_batch(
            "CREATE TABLE IF NOT EXISTS parents (id INTEGER PRIMARY KEY);
             CREATE TABLE IF NOT EXISTS children (
                 id INTEGER REFERENCES parents (id) DEFERRABLE INITIALLY DEFERRED);
             CREATE TRIGGER IF NOT EXISTS fails AFTER INSERT ON transfer_declined
             BEGIN INSERT INTO children VALUES (1); END",
        )
        .unwrap();
    before_commit(app, |storage| {
        storage.save_transfer_declined(Uuid::nil(), "").unwrap();
    });
}

fn assert_nothing_stored(app: &App) {
    assert!(app.tours_overview().unwrap().tracks.is_empty());
    let storage = &app.shared.inner().storage;
    assert!(storage.flights().unwrap().is_empty());
    assert_eq!(storage.recording(id()).unwrap(), None);
}

#[cfg(unix)]
fn allow(dir: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(dir, fs::Permissions::from_mode(mode)).unwrap();
}

/// Whether permissions do not apply, as for root.
#[cfg(unix)]
fn for_all(dir: &Path) -> bool {
    allow(dir, 0o300);
    let for_all = fs::File::open(dir).is_ok();
    allow(dir, 0o700);
    for_all
}

#[test]
fn nothing_is_left_after_a_failed_commit() {
    let (app, dir) = new("commit");
    fail_commit(&app, &dir);
    let failed = import(&app, FlightMode::Default).unwrap_err();
    assert_eq!(failed.code(), "storage");
    assert_nothing_stored(&app);
    assert_eq!(count_files(&dir), 0);
    let flight = imported(&app);
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);

    // A deleted one stays deleted.
    app.delete_track(flight).unwrap();
    let recording = || app.shared.inner().storage.recording(id()).unwrap();
    let before = recording();
    assert!(before.as_ref().unwrap().deleted);
    fail_commit(&app, &dir);
    let failed = import(&app, FlightMode::Recreate).unwrap_err();
    assert_eq!(failed.code(), "storage");
    assert_eq!((recording(), count_files(&dir)), (before, 0));
    assert!(app.list_tracks().unwrap().is_empty());
    import(&app, FlightMode::Recreate).unwrap();
    assert_eq!(app.list_tracks().unwrap().len(), 1);
    fs::remove_dir_all(&dir).unwrap();
}

/// Its flight may be in a database that is restored later.
#[test]
fn an_original_without_a_row_outlives_failed_imports() {
    let (app, dir) = new("kept");
    let folder = dir.join(FLIGHTS_DIR);
    fs::create_dir(&folder).unwrap();
    fs::write(original(&dir), GAGGLE).unwrap();
    let assert_kept = || {
        assert_nothing_stored(&app);
        assert_eq!(count_files(&dir), 1);
        assert_eq!(fs::read(original(&dir)).unwrap(), GAGGLE);
    };
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        fail_commit(&app, &dir);
        assert_eq!(import(&app, mode).unwrap_err().code(), "storage");
        assert_kept();
    }
    #[cfg(unix)]
    if !for_all(&folder) {
        // Neither can be written: the new file, or its name for certain.
        for mode in [0o500, 0o300] {
            allow(&folder, mode);
            let failed = import(&app, FlightMode::Default);
            allow(&folder, 0o700);
            assert_eq!(failed.unwrap_err().code(), "flight_file");
            assert_kept();
        }
    }
    drop(open(&dir));
    assert_kept();
    let flight = imported(&app);
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    fs::remove_dir_all(&dir).unwrap();
}

/// Like a full disk.
#[test]
fn nothing_is_stored_without_the_file() {
    let (app, dir) = new("no-folder");
    fs::write(dir.join(FLIGHTS_DIR), b"x").unwrap();
    let failed = import(&app, FlightMode::Default).unwrap_err();
    assert_eq!(failed.code(), "flight_file");
    assert_nothing_stored(&app);
    assert_eq!(fs::read(dir.join(FLIGHTS_DIR)).unwrap(), b"x");
    // This does not keep the app from opening either.
    drop(app);
    let app = open(&dir);
    fs::remove_file(dir.join(FLIGHTS_DIR)).unwrap();

    // Nothing unfinished stays if the original cannot get its name.
    fs::create_dir_all(original(&dir).join("x")).unwrap();
    let failed = import(&app, FlightMode::Default).unwrap_err();
    assert_eq!(failed.code(), "flight_file");
    assert_nothing_stored(&app);
    assert_eq!(count_files(&dir), 1);
    fs::remove_dir_all(original(&dir)).unwrap();

    // It is gone again when everything is to be stored.
    let path = original(&dir);
    before_commit(&app, move |_| fs::remove_file(path).unwrap());
    let failed = import(&app, FlightMode::Default).unwrap_err();
    assert_eq!(failed.code(), "flight_file");
    assert_nothing_stored(&app);
    imported(&app);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[cfg(unix)]
fn a_file_that_may_not_last_counts_as_not_written() {
    let (app, dir) = new("sync");
    let folder = dir.join(FLIGHTS_DIR);
    fs::create_dir(&folder).unwrap();
    if for_all(&folder) {
        return;
    }
    // It can be written to but not opened to sync it.
    allow(&folder, 0o300);
    let failed = import(&app, FlightMode::Default);
    allow(&folder, 0o700);
    assert_eq!(failed.unwrap_err().code(), "flight_file");
    assert_nothing_stored(&app);
    assert_eq!(count_files(&dir), 0);

    // If it cannot be repaired, it stays as it is.
    let flight = imported(&app);
    let before = app.track_detail(flight).unwrap();
    fs::write(original(&dir), b"changed").unwrap();
    allow(&folder, 0o500);
    let failed = import(&app, FlightMode::Default);
    allow(&folder, 0o700);
    assert_eq!(failed.unwrap_err().code(), "flight_file");
    assert_eq!(fs::read(original(&dir)).unwrap(), b"changed");
    assert_eq!(app.track_detail(flight).unwrap(), before);

    // A repair that may not last is an error, but nothing is deleted.
    allow(&folder, 0o300);
    let failed = import(&app, FlightMode::Default);
    allow(&folder, 0o700);
    assert_eq!(failed.unwrap_err().code(), "flight_file");
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_file_stays_if_the_outcome_is_unclear() {
    let (app, dir) = new("unclear");
    // SQLite ends the transaction before its COMMIT, which then fails.
    let db = raw(&dir);
    db.execute_batch(
        "CREATE TRIGGER ends BEFORE INSERT ON transfer_declined
         BEGIN SELECT RAISE(ROLLBACK, 'expected in this test'); END",
    )
    .unwrap();
    before_commit(&app, |storage| {
        storage.save_transfer_declined(Uuid::nil(), "").unwrap_err();
    });
    let failed = import(&app, FlightMode::Default).unwrap_err();
    assert_eq!(failed.code(), "storage");
    assert_nothing_stored(&app);
    assert_eq!(fs::read(original(&dir)).unwrap(), GAGGLE);

    // Also if the next import fails for certain: the first may have worked.
    db.execute_batch("DROP TRIGGER ends").unwrap();
    fail_commit(&app, &dir);
    import(&app, FlightMode::Default).unwrap_err();
    assert_nothing_stored(&app);
    assert_eq!(fs::read(original(&dir)).unwrap(), GAGGLE);

    // It is in nobody's way.
    let flight = imported(&app);
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_panic_stores_nothing_and_blocks_nothing() {
    let (app, dir) = new("panic");
    before_commit(&app, |_| panic!("expected in this test"));
    let panicked = catch_unwind(AssertUnwindSafe(|| import(&app, FlightMode::Default)));
    assert!(panicked.is_err());
    assert_nothing_stored(&app);
    assert_eq!(count_files(&dir), 1);
    // Nothing says that it was deleted.
    drop(app);
    let app = open(&dir);
    assert_eq!(fs::read(original(&dir)).unwrap(), GAGGLE);

    before_commit(&app, |_| panic!("expected in this test"));
    let panicked = catch_unwind(AssertUnwindSafe(|| import(&app, FlightMode::Default)));
    assert!(panicked.is_err());
    let flight = imported(&app);
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    app.delete_track(flight).unwrap();
    assert_eq!(count_files(&dir), 0);
    fs::remove_dir_all(&dir).unwrap();
}

/// Base can be started twice.
#[test]
fn another_app_spares_what_is_being_imported() {
    let (app, dir) = new("two-apps");
    // While it is made anew, its row still says that it was deleted.
    let deleted = imported(&app);
    app.delete_track(deleted).unwrap();
    let (send, receive) = mpsc::channel();
    let folder = dir.clone();
    before_commit(&app, move |_| {
        let opening = std::thread::spawn(move || drop(open(&folder)));
        // Enough to delete the file, if it did not wait for the import.
        std::thread::sleep(Duration::from_millis(500));
        send.send(opening).unwrap();
    });
    let FlightImport::Imported { flight } = import(&app, FlightMode::Recreate).unwrap() else {
        panic!("not recreated");
    };
    receive.recv().unwrap().join().unwrap();
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    fs::remove_dir_all(&dir).unwrap();
}

/// Lets another app with the same folder do something after `app` has looked
/// for the recording, but before its transaction. Both then import the file.
fn import_after(
    app: &App,
    dir: &Path,
    mode: FlightMode,
    other: impl FnOnce(&App) + Send + 'static,
) -> Result<FlightImport, AppError> {
    let dir = dir.to_path_buf();
    *app.shared.before_flight.lock().unwrap() = Some(Box::new(move || other(&open(&dir))));
    let import = app.import_flight_bytes(GAGGLE, "late.igc", mode);
    assert!(app.shared.before_flight.lock().unwrap().is_none());
    import
}

#[test]
fn another_app_that_is_faster_makes_the_only_flight() {
    for (mode, was_deleted) in [
        (FlightMode::Recreate, true),
        (FlightMode::Recreate, false),
        (FlightMode::Default, false),
    ] {
        let (app, dir) = new("faster");
        if was_deleted {
            app.delete_track(imported(&app)).unwrap();
        }
        let (send, receive) = mpsc::channel();
        let late = import_after(&app, &dir, mode, move |other| {
            let first = import(other, mode).unwrap();
            let FlightImport::Imported { flight } = first else {
                panic!("{first:?}");
            };
            let recording = other.shared.inner().storage.recording(id()).unwrap();
            let before = (other.track_detail(flight).unwrap(), recording);
            send.send((flight, before)).unwrap();
        });
        let (flight, before) = receive.recv().unwrap();
        let what = format!("{mode:?} {was_deleted}");
        let known = FlightImport::Known {
            flight: Some(flight),
        };
        assert_eq!(late.expect(&what), known, "{what}");
        assert_eq!(app.list_tracks().unwrap().len(), 1, "{what}");
        let recording = app.shared.inner().storage.recording(id()).unwrap();
        let after = (app.track_detail(flight).unwrap(), recording);
        assert_eq!(after, before, "{what}");
        assert_eq!(app.export_igc(flight).unwrap(), GAGGLE, "{what}");
        assert_eq!(count_files(&dir), 1, "{what}");
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn a_flight_another_app_just_deleted_stays_deleted() {
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        let (app, dir) = new("just-deleted");
        let late = import_after(&app, &dir, mode, |other| {
            other.delete_track(imported(other)).unwrap();
            // As if the late one had written its file only now.
            files::store(&other.shared.data_dir, id(), GAGGLE).unwrap();
        });
        let recording = app.shared.inner().storage.recording(id()).unwrap();
        let recording = recording.unwrap();
        let deleted = FlightImport::Deleted {
            recording: id(),
            start_ms: recording.times().0,
        };
        assert_eq!(late.unwrap(), deleted, "{mode:?}");
        assert!(recording.deleted && recording.file_name == "gaggle.igc");
        assert!(app.list_tracks().unwrap().is_empty());
        assert_eq!(count_files(&dir), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn another_hash_by_then_is_refused() {
    for (mode, live) in [(FlightMode::Recreate, false), (FlightMode::Default, true)] {
        let (app, dir) = new("late-hash");
        if !live {
            app.delete_track(imported(&app)).unwrap();
        }
        let folder = dir.clone();
        let late = import_after(&app, &dir, mode, move |other| {
            if live {
                imported(other);
            }
            let sql = "UPDATE flight_recordings SET sha256 = zeroblob(32)";
            assert_eq!(raw(&folder).execute(sql, []).unwrap(), 1);
            // Opening the other app may have swept it.
            files::store(&folder, id(), GAGGLE).unwrap();
        });
        assert_eq!(late.unwrap_err().code(), "flight_file");
        let recording = app.shared.inner().storage.recording(id()).unwrap();
        let recording = recording.unwrap();
        assert_eq!((recording.deleted, recording.sha256), (!live, [0; 32]));
        // The file of a live recording stays, whoever wrote it.
        let left = usize::from(live);
        assert_eq!(app.list_tracks().unwrap().len(), left);
        assert_eq!(count_files(&dir), left);
        fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn originals_go_only_once_their_flight_is_deleted() {
    let (app, dir) = new("delete");
    let flight = imported(&app);
    let db = raw(&dir);
    db.execute_batch(
        "CREATE TRIGGER refuses BEFORE UPDATE ON flight_recordings
         BEGIN SELECT RAISE(ABORT, 'expected in this test'); END",
    )
    .unwrap();
    assert_eq!(app.delete_track(flight).unwrap_err().code(), "storage");
    assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    db.execute_batch("DROP TRIGGER refuses").unwrap();

    // One that is left over then goes when the app is opened again.
    #[cfg(unix)]
    {
        let folder = dir.join(FLIGHTS_DIR);
        if !for_all(&folder) {
            allow(&folder, 0o500);
            app.delete_track(flight).unwrap();
            // Opening works even if that fails once more.
            drop(open(&dir));
            allow(&folder, 0o700);
            assert!(app.list_tracks().unwrap().is_empty());
            assert_eq!(count_files(&dir), 1);
            drop(open(&dir));
            assert_eq!(count_files(&dir), 0);
        }
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn only_the_own_recording_is_exported() {
    let (app, dir) = new("export");
    let flight = imported(&app);
    let db = raw(&dir);
    for (damage, repair) in [
        ("deleted = 1", "deleted = 0"),
        ("track_id = zeroblob(16)", "track_id = ?1"),
        ("id = zeroblob(16)", "id = ?1"),
    ] {
        let update = |set| format!("UPDATE flight_recordings SET {set}");
        db.execute(&update(damage), []).unwrap();
        let error = app.export_igc(flight).unwrap_err();
        assert_eq!(error.code(), "storage", "{damage}");
        let value = if repair == "id = ?1" { id() } else { flight };
        let value = repair.contains('?').then_some(value);
        db.execute(&update(repair), rusqlite::params_from_iter(value))
            .unwrap();
        assert_eq!(app.export_igc(flight).unwrap(), GAGGLE);
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn problems_while_sweeping_are_reported() {
    let (app, dir) = new("report");
    imported(&app);
    let storage = &app.shared.inner().storage;
    files::sweep(&dir, storage).unwrap();
    raw(&dir)
        .execute("UPDATE flight_recordings SET deleted = 2", [])
        .unwrap();
    let error = files::sweep(&dir, storage).unwrap_err();
    assert!(matches!(error, AppError::Storage(StorageError::Corrupt(_))));
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn another_recording_replaces_only_the_track() {
    let (app, dir) = new("apply");
    let flight = imported(&app);
    app.rename_track(flight, "Abgleiter").unwrap();
    fs::write(app.media_dir().join("a.jpg"), b"x").unwrap();
    let photo = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        file: Some("media/a.jpg".into()),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    app.add_track_media(flight, Some(0), photo).unwrap();
    let before = app.track_detail(flight).unwrap();
    let recording = FlightRecording::read(SECOND).unwrap();
    let row = || {
        let row = app.shared.inner().storage.recording(id()).unwrap();
        row.unwrap()
    };
    let apply = |times, recording: Option<&FlightRecording>| {
        let row = core_storage::RecordingRow {
            corrected: times,
            ..row()
        };
        let storage = &mut app.shared.inner().storage;
        let applied = storage.transaction(|storage| {
            let chosen = recording.map(|recording| (&row, recording));
            apply_recording(storage, flight, chosen, now_ms())
        });
        applied.map_err(|aborted| aborted.error)
    };
    let first = recording.points[0].time_ms;

    // The corrected times count; with too few points, nothing changes.
    for times in [(first, first), (first + 1000, first), (0, 1)] {
        let error = apply(Some(times), Some(&recording)).unwrap_err();
        assert_eq!(error.code(), "flight_invalid");
        assert_eq!(app.track_detail(flight).unwrap(), before);
    }
    apply(Some((first, first + 9000)), Some(&recording)).unwrap();
    let after = app.track_detail(flight).unwrap();
    assert_eq!((after.line.len(), after.line[0].len()), (1, 10));
    assert_eq!(after.record.name, before.record.name);
    // The photo stays at the section, too.
    assert_eq!(after.media, before.media);
    assert_eq!(after.media[0].section, Some(0));
    let info = after.flight.unwrap();
    assert_eq!(info.fields, before.flight.unwrap().fields);
    assert_eq!(info.data.unwrap().duration_s, 9.0);

    apply(None, None).unwrap();
    let none = app.track_detail(flight).unwrap();
    assert!(none.line.is_empty());
    assert_eq!((none.media.len(), none.record.started_at_ms), (1, None));
    assert_eq!(none.record.name, before.record.name);
    let info = none.flight.unwrap();
    assert!(info.data.is_none() && !info.entry.has_track);

    apply(None, Some(&FlightRecording::read(GAGGLE).unwrap())).unwrap();
    assert_eq!(app.track_detail(flight).unwrap().line, before.line);
    fs::remove_dir_all(&dir).unwrap();
}

/// Otherwise it could wait for a lock that waits for it.
#[test]
fn what_may_settle_takes_the_files_first() {
    let (app, dir) = new("locks");
    let (a, b) = (imported(&app), recording_id(&crate::wire::sha256(SECOND)));
    let hand = || core_storage::HandTime {
        date: "2026-11-08".into(),
        start_ms: None,
        duration_s: None,
    };
    let by_hand = app.add_flight(hand()).unwrap();
    let change = || crate::FlightChange::Hand(hand());
    let nothing = |_| ();
    let calls: [&(dyn Fn() + Sync); 9] = [
        &|| nothing(app.add_flight(hand()).is_ok()),
        &|| nothing(app.change_flight(by_hand, change()).is_ok()),
        &|| nothing(app.delete_track(by_hand).is_ok()),
        &|| nothing(app.answer_flight_question(b, a, true).is_ok()),
        &|| nothing(app.choose_recording(a, b).is_ok()),
        &|| nothing(app.detach_recording(a, b).is_ok()),
        &|| nothing(app.set_recording_times(a, b, None).is_ok()),
        &|| nothing(app.confirm_flight(a).is_ok()),
        &|| app.shared.settle_flights(),
    ];
    for (n, call) in calls.into_iter().enumerate() {
        std::thread::scope(|scope| {
            let files = app.shared.flight_files();
            let running = scope.spawn(call);
            std::thread::sleep(Duration::from_millis(50));
            let waits = !running.is_finished();
            // It must not hold the other lock yet.
            let other = scope.spawn(|| drop(app.shared.inner()));
            std::thread::sleep(Duration::from_millis(50));
            let is_free = other.is_finished();
            drop(files);
            assert!(waits && is_free, "{n}");
        });
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn known_needs_a_lasting_file() {
    let (app, dir) = new("lasting");
    let flight = imported(&app);
    *app.shared.instead_of_lasting.lock().unwrap() = Some(Box::new(|| {
        Err(AppError::FlightFile("expected in this test".into()))
    }));
    for mode in [FlightMode::Default, FlightMode::Recreate] {
        let error = import(&app, mode).unwrap_err();
        assert_eq!(error.code(), "flight_file");
        // The next time it lasts.
        let known = import(&app, mode).unwrap();
        assert_eq!(
            known,
            FlightImport::Known {
                flight: Some(flight)
            }
        );
        *app.shared.instead_of_lasting.lock().unwrap() = Some(Box::new(|| {
            Err(AppError::FlightFile("expected in this test".into()))
        }));
    }
    fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn the_same_file_in_a_second_account_is_refused_and_kept() {
    let (app, dir) = new("second-account");
    let alex = core_storage::Scope::Owner(Uuid::from_u128(0xa1));
    let kim = core_storage::Scope::Owner(Uuid::from_u128(0xb2));
    app.shared.inner().storage.set_scope(alex);
    let flight = imported(&app);
    app.shared.inner().storage.set_scope(kim);
    for missing in [false, true] {
        if missing {
            // Even if the file is gone, the one of the first account stays.
            fs::remove_file(original(&dir)).unwrap();
        }
        let refused = import(&app, FlightMode::Default).unwrap_err();
        assert_eq!(refused.code(), "other_account_entry", "{refused}");
        assert!(original(&dir).exists());
        assert!(app.tours_overview().unwrap().flights.is_empty());
    }
    app.shared.inner().storage.set_scope(alex);
    let row = app.shared.inner().storage.recording(id()).unwrap().unwrap();
    assert_eq!(row.flight, Some(flight));
    assert_eq!(fs::read(original(&dir)).unwrap(), GAGGLE);
    app.export_igc(flight).unwrap();
    drop(app);
    fs::remove_dir_all(&dir).unwrap();
}
