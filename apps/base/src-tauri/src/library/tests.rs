use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::json;
use tempfile::TempDir;

use super::job::{Told, Work, run};
use super::*;
use crate::account::tests::ALEX;
use crate::account::{Accounts, ask_for_folders};
use crate::account::{Viewer, remove_account, switch_with_books};
use crate::books::tests::{KIM, PASSWORD, Place, code, json_of};
use crate::media::ffmpeg_available;
use crate::media::tests::fixture;

const MINE: Scope = Scope::Unowned;
const OF_ALEX: Scope = Scope::Owner(ALEX);
/// Longer than between two events.
const BETWEEN: Duration = Duration::from_millis(600);
const WAIT: Duration = Duration::from_secs(20);

fn accounts_of(app: &App) -> Accounts {
    let viewer = Arc::new(Viewer::new());
    viewer.refresh(app);
    Accounts::new(viewer)
}

/// Photo folders outside of the data of Base.
struct Folders(TempDir);

impl Folders {
    fn new() -> Self {
        Folders(tempfile::tempdir().unwrap())
    }

    /// A folder with these drawn photos of the fixtures.
    fn with(&self, name: &str, photos: &[&str]) -> PathBuf {
        let folder = self.0.path().join(name);
        fs::create_dir_all(&folder).unwrap();
        for photo in photos {
            fs::copy(fixture(photo), folder.join(photo)).unwrap();
        }
        folder
    }
}

/// Runs what was started and returns all that was told.
fn go(place: &Place, accounts: &Accounts, started: &Started) -> Vec<Told> {
    let told = Mutex::new(Vec::new());
    go_telling(place, accounts, started, &|what| {
        told.lock().unwrap().push(what);
    });
    told.into_inner().unwrap()
}

fn go_telling(place: &Place, accounts: &Accounts, started: &Started, tell: &(dyn Fn(Told) + Sync)) {
    run(&Work {
        photos: &place.photos,
        accounts,
        started,
        tell,
    });
}

/// Adds the folder and has it read, as the command does.
fn add(place: &Place, scope: Scope, path: &Path) -> (Uuid, Option<Started>) {
    let folder = place.photos.add(scope, path).unwrap();
    (folder, place.photos.begin(scope, Some(folder)).unwrap())
}

fn add_and_read(place: &Place, accounts: &Accounts, path: &Path) -> Uuid {
    let (folder, started) = add(place, accounts.scope(), path);
    go(place, accounts, &started.unwrap());
    folder
}

fn views(place: &Place, scope: Scope) -> Vec<FolderView> {
    place.photos.folders(scope).unwrap()
}

/// How many photos each folder has.
fn photos(place: &Place, scope: Scope) -> Vec<usize> {
    views(place, scope).iter().map(|view| view.photos).collect()
}

fn overs(told: &[Told]) -> Vec<Uuid> {
    let over = |told: &Told| match told {
        Told::Over { folder, .. } => Some(*folder),
        Told::Reading { .. } => None,
    };
    told.iter().filter_map(over).collect()
}

fn switch<T>(
    place: &Place,
    accounts: &Accounts,
    change: impl FnOnce(&App) -> Result<T, core_app::AppError>,
) -> CommandResult<T> {
    let (books, labels, photos) = (&place.books, &place.labels, &place.photos);
    // It is not kept waiting by a reading.
    let wait = Duration::ZERO;
    switch_with_books(accounts, &place.app, books, labels, photos, wait, change).0
}

/// All files below the folder of the previews.
fn previews(place: &Place) -> usize {
    let mut open = vec![place.dir.join("photo-previews")];
    let mut files = 0;
    while let Some(dir) = open.pop() {
        for entry in fs::read_dir(dir).into_iter().flatten() {
            match entry.unwrap().path() {
                path if path.is_dir() => open.push(path),
                _ => files += 1,
            }
        }
    }
    files
}

/// Has `during` done while the first folder of the run is at its photos: the
/// reading goes on only after that. Returns what was told after `during`.
fn during_a_reading(
    place: &Place,
    accounts: &Accounts,
    started: &Started,
    during: impl FnOnce(),
) -> Vec<Told> {
    let told = Mutex::new(Vec::new());
    let (reached, is_there) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let (reached, may_go_on) = (Mutex::new(Some(reached)), Mutex::new(may_go_on));
    let began = AtomicBool::new(false);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            go_telling(place, accounts, started, &|what| {
                // The first is told before the library is asked. Late enough, the
                // next comes from there, when it knows the place of the folder.
                if !began.swap(true, Ordering::SeqCst) {
                    return std::thread::sleep(BETWEEN);
                }
                if let Some(reached) = reached.lock().unwrap().take() {
                    reached.send(()).unwrap();
                    let _ = may_go_on.lock().unwrap().recv_timeout(WAIT);
                    return;
                }
                told.lock().unwrap().push(what);
            });
        });
        is_there.recv_timeout(WAIT).unwrap();
        during();
        drop(go_on);
    });
    told.into_inner().unwrap()
}

#[test]
fn a_new_folder_is_read_by_itself() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (folder, started) = add(&place, MINE, &folders.with("a", &["a.jpg", "b.jpg"]));
    let view = json_of(&views(&place, MINE)[0]);
    assert_eq!(view["reading"], json!({ "done": 0, "total": 0 }));
    assert_eq!(view["read_at_ms"], json!(null));

    let told = go(&place, &accounts, &started.unwrap());
    assert_eq!(
        json_of(&told[0]),
        json!({ "folder": folder, "done": 0, "total": 0 })
    );
    assert_eq!(
        json_of(told.last()),
        json!({ "folder": folder, "over": true })
    );
    let view = json_of(&views(&place, MINE)[0]);
    assert!(view["read_at_ms"].is_i64());
    for (key, wanted) in [
        ("id", json!(folder)),
        ("photos", json!(2)),
        ("missing", json!(0)),
        ("away", json!(false)),
        ("reading", json!(null)),
        (
            "left_out",
            json!({ "videos": 0, "raw": 0, "links": 0, "unreadable": 0 }),
        ),
    ] {
        assert_eq!(view[key], wanted, "{key}");
    }
}

#[test]
fn folders_are_read_one_after_the_other() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let ids: Vec<Uuid> = ["a.jpg", "b.jpg", "c.jpg"]
        .iter()
        .map(|photo| {
            place
                .photos
                .add(MINE, &folders.with(photo, &[photo]))
                .unwrap()
        })
        .collect();
    let started = place.photos.begin(MINE, None).unwrap().unwrap();
    // The run there is takes on what else is wanted; a single one is next.
    let more = during_a_reading(&place, &accounts, &started, || {
        for wanted in [None, Some(ids[0]), Some(ids[2])] {
            assert!(place.photos.begin(MINE, wanted).unwrap().is_none());
        }
        assert!(
            views(&place, MINE)
                .iter()
                .all(|view| view.reading.is_some())
        );
    });
    assert_eq!(overs(&more), [ids[0], ids[2], ids[1]]);
    // None begins before the last one is over.
    let folder_of = |told: &Told| match told {
        Told::Over { folder, .. } | Told::Reading { folder, .. } => *folder,
    };
    let mut order: Vec<Uuid> = more.iter().map(folder_of).collect();
    order.dedup();
    assert_eq!(order, overs(&more));
    assert_eq!(photos(&place, MINE), [1, 1, 1]);
    // Nothing is left of the run.
    assert!(place.photos.begin(MINE, None).unwrap().is_some());
}

#[test]
fn two_runs_never_read_at_once() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (_, first) = add(&place, MINE, &folders.with("a", &["a.jpg"]));
    let (began, has_begun) = mpsc::channel();
    std::thread::scope(|threads| {
        let (place, accounts) = (&place, &accounts);
        let more = during_a_reading(place, accounts, &first.unwrap(), move || {
            place.photos.stop();
            let second = place.photos.begin(MINE, None).unwrap().unwrap();
            threads.spawn(move || {
                go_telling(place, accounts, &second, &|_| {
                    let _ = began.send(());
                });
            });
            let early = has_begun.recv_timeout(Duration::from_millis(300));
            assert!(early.is_err());
        });
        assert!(more.is_empty(), "{more:?}");
    });
    assert_eq!(photos(&place, MINE), [1]);
}

#[test]
fn progress_is_told_at_most_twice_a_second() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let path = folders.with("a", &[]);
    // No photos, but tried all the same.
    for n in 0..200 {
        fs::write(path.join(format!("{n}.jpg")), b"x").unwrap();
    }
    let (_, started) = add(&place, MINE, &path);
    let began = Instant::now();
    let told = go(&place, &accounts, &started.unwrap());
    let most = 2 + began.elapsed().as_millis() / 500;
    assert!(told.len() as u128 <= most, "{} of {most}", told.len());
    assert_eq!(views(&place, MINE)[0].left_out.unreadable, 200);
}

#[test]
fn another_account_stops_the_reading() {
    let (place, accounts) = Place::signed_in("library-switch");
    let folders = Folders::new();
    let (_, started) = add(&place, OF_ALEX, &folders.with("a", &["a.jpg", "b.jpg"]));
    place
        .photos
        .add(OF_ALEX, &folders.with("b", &["c.jpg"]))
        .unwrap();
    assert!(place.photos.begin(OF_ALEX, None).unwrap().is_none());
    let more = during_a_reading(&place, &accounts, &started.unwrap(), || {
        let wrong = switch(&place, &accounts, |app| app.unlock(ALEX, "wrong battery"));
        assert_eq!(code(wrong.map(drop)), "wrong_password");
        assert!(views(&place, OF_ALEX)[0].reading.is_some());
        switch(&place, &accounts, App::lock).unwrap();
        assert_eq!(
            code(place.photos.folders(accounts.scope())),
            "not_signed_in"
        );
        assert_eq!(code(place.photos.count(accounts.scope())), "not_signed_in");
    });
    assert!(more.is_empty(), "{more:?}");
    assert!(views(&place, KIM).is_empty());
    let left = views(&place, OF_ALEX);
    assert!(
        left.iter()
            .all(|v| v.reading.is_none() && v.read_at_ms.is_none())
    );

    // Also if nobody stopped the run.
    let started = place.photos.begin(OF_ALEX, None).unwrap().unwrap();
    assert!(go(&place, &accounts, &started).is_empty());
    let left = views(&place, OF_ALEX);
    assert!(
        left.iter()
            .all(|v| v.reading.is_none() && v.read_at_ms.is_none())
    );
    // Back again, it goes on.
    switch(&place, &accounts, |app| app.unlock(ALEX, PASSWORD)).unwrap();
    let started = place.photos.begin(OF_ALEX, None).unwrap().unwrap();
    go(&place, &accounts, &started);
    assert_eq!(photos(&place, OF_ALEX), [2, 1]);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn signing_in_takes_over_the_folders() {
    let (place, _) = Place::signed_in("library-claim");
    place.app.lock().unwrap();
    let folders = Folders::new();
    // As before the first account.
    let accounts = accounts_of(&Place::new().app);
    let (_, started) = add(&place, MINE, &folders.with("a", &["a.jpg", "b.jpg"]));
    let more = during_a_reading(&place, &accounts, &started.unwrap(), || {
        switch(&place, &accounts, |app| app.unlock(ALEX, PASSWORD)).unwrap();
        assert_eq!(views(&place, OF_ALEX).len(), 1);
        assert!(views(&place, MINE).is_empty());
    });
    assert!(more.is_empty(), "{more:?}");
    let started = place.photos.begin(OF_ALEX, None).unwrap().unwrap();
    go(&place, &accounts, &started);
    assert_eq!(photos(&place, OF_ALEX), [2]);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_sign_in_asks_before_it_takes_folders_over() {
    let (place, folders) = (Place::new(), Folders::new());
    let ask = |claim| ask_for_folders(&place.app, &place.photos, claim);
    place.app.set_account_server("http://base.invalid").unwrap();
    // The core asks for the tour.
    ask(false).unwrap();
    place.photos.add(MINE, &folders.with("a", &[])).unwrap();
    let asked = json_of(ask(false).unwrap_err());
    assert_eq!(asked["code"], "claim_needed");
    assert_eq!(
        asked["claim"],
        json!({ "tours": 1, "routes": 0, "flights": 0, "gear": 0, "modules": 0, "folders": 1 })
    );
    ask(true).unwrap();
}

#[test]
fn removing_the_account_removes_its_photos() {
    let (place, accounts) = Place::signed_in("library-remove");
    let folders = Folders::new();
    let mine = folders.with("a", &["a.jpg", "b.jpg"]);
    add_and_read(&place, &accounts, &mine);
    // Somebody else has one of the two as well.
    let library = place.photos.library().unwrap();
    let Scope::Owner(kim) = KIM else {
        unreachable!()
    };
    let theirs = library.add_folder(Some(kim), &folders.with("b", &["a.jpg"]));
    let read = |folder| {
        let stop = AtomicBool::new(false);
        library.read_folder(Some(kim), folder, &[], &stop, &|_| {})
    };
    read(theirs.unwrap()).unwrap();
    if ffmpeg_available() {
        assert_eq!(previews(&place), 2);
    }

    let remove = |password: &str| {
        let remove = |app: &App| remove_account(app, &place.photos, password);
        place.photos.forget(switch(&place, &accounts, remove)?)
    };
    assert_eq!(code(remove("wrong horse battery")), "wrong_password");
    assert_eq!(photos(&place, OF_ALEX), [2]);
    // A reading that goes on for a moment brings nothing back.
    fs::copy(fixture("c.jpg"), mine.join("c.jpg")).unwrap();
    let started = place.photos.begin(OF_ALEX, None).unwrap().unwrap();
    let more = during_a_reading(&place, &accounts, &started, || remove(PASSWORD).unwrap());
    assert!(more.is_empty(), "{more:?}");
    assert!(views(&place, OF_ALEX).is_empty());
    assert_eq!(photos(&place, KIM), [1]);
    if ffmpeg_available() {
        assert_eq!(previews(&place), 1);
    }
    assert!(place.photos.removed().is_empty());
    // The photos themselves stay.
    assert_eq!(fs::read_dir(&mine).unwrap().count(), 3);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_removal_that_was_cut_off_is_finished_at_the_next_start() {
    let (place, accounts) = Place::signed_in("library-cut");
    let folders = Folders::new();
    add_and_read(&place, &accounts, &folders.with("a", &["a.jpg"]));
    // Base ended before anything was removed: the account is still there.
    place.photos.will_forget(ALEX);
    place.photos.finish_removals(&place.app);
    assert_eq!(photos(&place, OF_ALEX), [1]);
    assert!(place.photos.removed().is_empty());
    // And after the account was.
    remove_account(&place.app, &place.photos, PASSWORD).unwrap();
    assert_eq!(photos(&place, OF_ALEX), [1]);
    place.photos.finish_removals(&place.app);
    assert!(views(&place, OF_ALEX).is_empty());
    assert!(place.photos.removed().is_empty());
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_broken_database_does_not_keep_base_from_starting() {
    let (place, accounts) = Place::signed_in("library-broken");
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("photos.sqlite");
    let newer = {
        drop(Photos::open(dir.path()));
        let conn = rusqlite::Connection::open(&file).unwrap();
        conn.pragma_update(None, "user_version", 99).unwrap();
        drop(conn);
        fs::read(&file).unwrap()
    };
    for (bytes, wanted) in [
        (b"no database at all".repeat(100), "library_broken"),
        (newer, "library_newer"),
    ] {
        fs::write(&file, &bytes).unwrap();
        let photos = Photos::open(dir.path());
        // All that Base does by itself.
        photos.will_forget(Uuid::from_u128(0xc3));
        photos.finish_removals(&place.app);
        photos.claim(accounts.scope());
        assert!(photos.stop().is_empty());
        assert_eq!(code(photos.folders(OF_ALEX)), wanted);
        assert_eq!(code(photos.add(OF_ALEX, dir.path())), wanted);
        assert_eq!(code(photos.begin(OF_ALEX, None).map(drop)), wanted);
        assert_eq!(code(photos.tidy(OF_ALEX)), wanted);
        assert_eq!(code(photos.forget(ALEX)), "library_left");
        ask_for_folders(&place.app, &photos, false).unwrap();
        // What could not be removed waits.
        assert_eq!(photos.removed(), [Uuid::from_u128(0xc3)]);
        drop(photos);
        assert!(fs::read(&file).unwrap() == bytes);
    }
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn closing_does_not_wait_for_the_reading() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (first, started) = add(&place, MINE, &folders.with("a", &["a.jpg"]));
    let second = place.photos.add(MINE, &folders.with("b", &[])).unwrap();
    place.photos.begin(MINE, Some(second)).unwrap();
    let more = during_a_reading(&place, &accounts, &started.unwrap(), || {
        let began = Instant::now();
        assert_eq!(place.photos.stop(), [second, first]);
        assert!(began.elapsed() < Duration::from_secs(1));
        // It is over for everybody else, too.
        assert!(views(&place, MINE).iter().all(|v| v.reading.is_none()));
        assert_eq!(place.photos.tidy(MINE).unwrap(), 0);
        assert!(place.photos.stop().is_empty());
        // Its next photo would be told of by now.
        std::thread::sleep(BETWEEN);
    });
    assert!(more.is_empty(), "{more:?}");
}

#[test]
fn a_stopped_reading_tells_nothing_of_the_photos_at_work() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let path = folders.with("a", &[]);
    for n in 0..20 {
        fs::write(path.join(format!("{n}.jpg")), b"x").unwrap();
    }
    let (_, started) = add(&place, MINE, &path);
    let told = Mutex::new(0);
    go_telling(&place, &accounts, &started.unwrap(), &|_| {
        let mut told = told.lock().unwrap();
        *told += 1;
        // The third is of a photo, with others at work behind it.
        if *told == 3 {
            place.photos.stop();
        }
        std::thread::sleep(BETWEEN);
    });
    assert_eq!(told.into_inner().unwrap(), 3);
}

#[test]
fn a_folder_that_is_moved_while_it_is_read_is_read_there() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (folder, started) = add(&place, MINE, &folders.with("a", &["a.jpg"]));
    let there = folders.with("b", &["a.jpg", "b.jpg"]);
    let more = during_a_reading(&place, &accounts, &started.unwrap(), || {
        assert!(place.photos.move_to(MINE, folder, &there).unwrap());
        assert!(place.photos.begin(MINE, Some(folder)).unwrap().is_none());
        assert!(views(&place, MINE)[0].reading.is_some());
    });
    // Only the new place is told of.
    assert_eq!(overs(&more), [folder]);
    let view = &views(&place, MINE)[0];
    assert_eq!(
        (view.photos, view.path.as_str()),
        (2, there.to_str().unwrap())
    );
}

#[test]
fn a_folder_that_is_removed_while_it_is_read_ends_quietly() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (folder, started) = add(&place, MINE, &folders.with("a", &["a.jpg"]));
    let other = place
        .photos
        .add(MINE, &folders.with("b", &["b.jpg"]))
        .unwrap();
    let more = during_a_reading(&place, &accounts, &started.unwrap(), || {
        place.photos.begin(MINE, None).unwrap();
        assert!(place.photos.remove(MINE, folder).unwrap());
        assert_eq!(code(place.photos.remove(MINE, folder)), "not_found");
    });
    // The others are read all the same.
    assert_eq!(overs(&more), [other]);
    assert_eq!(photos(&place, MINE), [1]);
    assert_eq!(
        code(place.photos.begin(MINE, Some(folder)).map(drop)),
        "not_found"
    );
}

#[test]
fn nothing_is_tidied_while_a_folder_is_read() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let path = folders.with("a", &["a.jpg", "b.jpg"]);
    let folder = add_and_read(&place, &accounts, &path);
    fs::remove_file(path.join("a.jpg")).unwrap();
    let started = place.photos.begin(MINE, None).unwrap().unwrap();
    // Also while it waits for its turn.
    assert_eq!(code(place.photos.tidy(MINE)), "library_reading");
    let more = during_a_reading(&place, &accounts, &started, || {
        assert_eq!(code(place.photos.tidy(MINE)), "library_reading");
    });
    assert_eq!(overs(&more), [folder]);
    let view = &views(&place, MINE)[0];
    assert_eq!((view.photos, view.missing), (1, 1));
    assert_eq!(place.photos.tidy(MINE).unwrap(), 1);
    assert_eq!(views(&place, MINE)[0].missing, 0);
}

#[test]
fn a_folder_that_is_away_says_so() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let path = folders.with("a", &["a.jpg"]);
    let folder = add_and_read(&place, &accounts, &path);
    fs::remove_dir_all(&path).unwrap();
    let started = place.photos.begin(MINE, None).unwrap().unwrap();
    let told = go(&place, &accounts, &started);
    assert_eq!(told.last(), Some(&Told::over(folder, None)));
    let view = &views(&place, MINE)[0];
    assert!(view.away);
    assert_eq!((view.photos, view.missing), (1, 0));
}

#[test]
fn a_folder_that_is_refused_has_a_code() {
    let (place, folders) = (Place::new(), Folders::new());
    let add = |path: &Path| place.photos.add(MINE, path);
    let known = folders.with("a", &["a.jpg"]);
    let folder = add(&known).unwrap();
    assert_eq!(code(add(&known)), "folder_nested");
    assert_eq!(code(add(folders.0.path())), "folder_nested");
    assert_eq!(code(add(&known.join("a.jpg"))), "folder_missing");
    assert_eq!(code(add(&folders.0.path().join("none"))), "folder_missing");
    assert_eq!(code(add(&place.dir)), "in_data_folder");
    assert_eq!(
        code(place.photos.move_to(MINE, folder, &place.dir)),
        "in_data_folder"
    );
    let shut = folders.with("shut", &[]);
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).unwrap();
    // Root may read it all the same.
    if fs::read_dir(&shut).is_err() {
        assert_eq!(code(add(&shut)), "folder_unreadable");
    }
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o700)).unwrap();
}

#[test]
fn the_data_of_base_is_not_read() {
    let folders = Folders::new();
    let data = folders.with("data", &["a.jpg"]);
    folders.with("mine", &["b.jpg"]);
    let mut place = Place::new();
    place.photos = Photos::open(&data);
    let accounts = accounts_of(&place.app);
    add_and_read(&place, &accounts, folders.0.path());
    assert_eq!(photos(&place, MINE), [1]);
}

#[test]
fn errors_of_the_library_have_codes() {
    let code = |e: LibraryError| CommandError::from(e).code;
    assert_eq!(code(LibraryError::Moved), "folder_moved");
    assert_eq!(code(LibraryError::Foreign), "library_broken");
    assert_eq!(code(LibraryError::Database { code: Some(13) }), "storage");
}
