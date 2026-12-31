use core_app::App;
use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use serde_json::json;
use tempfile::TempDir;

use super::job::{Told, Work, run};
use super::*;
use crate::account::tests::ALEX;
use crate::account::{Accounts, Belongings, ask_to_take_over};
use crate::account::{Viewer, remove_account, switch_with_books};
use crate::books::tests::{KIM, PASSWORD, Place, code, json_of};
use crate::media::ffmpeg_available;
use crate::media::tests::fixture;
use crate::photo_labels::read_tours;

const MINE: Scope = Scope::Unowned;
const OF_ALEX: Scope = Scope::Owner(ALEX);
/// Longer than between two events.
const BETWEEN: Duration = Duration::from_millis(600);
const WAIT: Duration = Duration::from_secs(20);

pub(crate) fn accounts_of(app: &App) -> Accounts {
    let viewer = Arc::new(Viewer::new());
    viewer.refresh(app);
    Accounts::new(viewer)
}

/// Photo folders outside of the data of Base.
pub(crate) struct Folders(TempDir);

impl Folders {
    pub fn new() -> Self {
        Folders(tempfile::tempdir().unwrap())
    }

    /// A folder with these drawn photos of the fixtures.
    pub fn with(&self, name: &str, photos: &[&str]) -> PathBuf {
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
    go_holding(place, accounts, started, tell, &|| {});
}

fn go_holding(
    place: &Place,
    accounts: &Accounts,
    started: &Started,
    tell: &(dyn Fn(Told) + Sync),
    hold: &(dyn Fn() + Sync),
) {
    run(&Work {
        read_tours: &|| read_tours(&place.app, accounts, &place.photos),
        photos: &place.photos,
        accounts,
        started,
        tell,
        hold,
    });
}

/// Adds the folder and has it read, as the command does.
fn add(place: &Place, scope: Scope, path: &Path) -> (Uuid, Option<Started>) {
    let folder = place.photos.add(scope, path).unwrap();
    (folder, place.photos.begin(scope, Some(folder)).unwrap())
}

pub(crate) fn add_and_read(place: &Place, accounts: &Accounts, path: &Path) -> Uuid {
    let (folder, started) = add(place, accounts.scope(), path);
    go(place, accounts, &started.unwrap());
    folder
}

/// The folder waits to be read until the run is stopped.
pub(crate) fn add_to_wait(place: &Place, accounts: &Accounts, path: &Path) {
    assert!(add(place, accounts.scope(), path).1.is_some());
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
    // It is not kept waiting by a reading.
    let wait = Duration::ZERO;
    switch_with_books(accounts, &place.app, place.belongings(), wait, change).0
}

/// Looks for new photos in all folders.
pub(crate) fn read_all(place: &Place, accounts: &Accounts) {
    let started = place.photos.begin(accounts.scope(), None).unwrap();
    go(place, accounts, &started.unwrap());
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
    let (told, steps) = (Mutex::new(Vec::new()), AtomicUsize::new(0));
    let (reached, is_there) = mpsc::channel();
    let (go_on, may_go_on) = mpsc::channel::<()>();
    let (reached, may_go_on) = (Mutex::new(reached), Mutex::new(may_go_on));
    std::thread::scope(|threads| {
        threads.spawn(|| {
            let tell = |what| told.lock().unwrap().push(what);
            // The first step is before the library is asked. The second comes
            // from there, when it knows the place of the folder.
            go_holding(place, accounts, started, &tell, &|| {
                if steps.fetch_add(1, Ordering::SeqCst) == 1 {
                    reached.lock().unwrap().send(()).unwrap();
                    let _ = may_go_on.lock().unwrap().recv_timeout(WAIT);
                }
            });
        });
        is_there.recv_timeout(WAIT).unwrap();
        told.lock().unwrap().clear();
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
    let most = 3 + began.elapsed().as_millis() / 500;
    assert!(told.len() as u128 <= most, "{} of {most}", told.len());
    // How many there are is told as soon as it is known.
    assert!(
        matches!(
            told[1],
            Told::Reading {
                done: 0,
                total: 200,
                ..
            }
        ),
        "{:?}",
        told[1]
    );
    assert_eq!(views(&place, MINE)[0].left_out.unreadable, 200);
}

#[test]
fn the_page_hears_which_files_cannot_be_read() {
    use std::ffi::OsStr;
    use std::os::unix::ffi::OsStrExt;
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let path = folders.with("a", &["a.jpg"]);
    fs::create_dir(path.join("b")).unwrap();
    fs::write(path.join("b/half.jpg"), b"x").unwrap();
    // No text in any encoding Base knows.
    fs::write(path.join(OsStr::from_bytes(b"c\xff.jpg")), b"x").unwrap();
    let folder = add_and_read(&place, &accounts, &path);
    let files = |scope| place.photos.unreadable(scope, folder);
    assert_eq!(files(MINE).unwrap(), ["b/half.jpg", "c\u{fffd}.jpg"]);
    assert_eq!(code(files(KIM)), "not_found");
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
    let ask = |claim| ask_to_take_over(&place.app, place.belongings(), claim);
    place.app.set_account_server("http://base.invalid").unwrap();
    // The core asks for the tour.
    ask(false).unwrap();
    place.photos.add(MINE, &folders.with("a", &[])).unwrap();
    let asked = json_of(ask(false).unwrap_err());
    assert_eq!(asked["code"], "claim_needed");
    assert_eq!(
        asked["claim"],
        json!({
            "tours": 1, "routes": 0, "flights": 0, "gear": 0, "modules": 0,
            "folders": 1, "persons": 0, "calendars": 0, "own_days": 0, "days_unread": false,
            "reviews": 0,
        })
    );
    ask(true).unwrap();
}

#[test]
fn a_sign_in_asks_before_it_takes_persons_over() {
    let place = Place::new();
    let ask = |claim| ask_to_take_over(&place.app, place.belongings(), claim);
    place.app.set_account_server("http://base.invalid").unwrap();
    let library = place.photos.library().unwrap();
    // Those who do not matter are nobody to be told of, nor are those of others.
    library.person_ignored(None).unwrap();
    library.person_named(Some(ALEX), "Opa").unwrap();
    ask(false).unwrap();
    library.person_named(None, "Emma").unwrap();
    library.person_named(None, "Oma").unwrap();
    let asked = json_of(ask(false).unwrap_err());
    assert_eq!(asked["code"], "claim_needed");
    assert_eq!(
        (&asked["claim"]["folders"], &asked["claim"]["persons"]),
        (&json!(0), &json!(2))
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
        let remove = |app: &App| remove_account(app, place.belongings(), password);
        switch(&place, &accounts, remove)?.folders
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
    assert!(place.photos.notes.read() == notes::Pending::default());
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
    place.photos.finish_pending(&place.app, &accounts);
    assert_eq!(photos(&place, OF_ALEX), [1]);
    assert!(place.photos.notes.read() == notes::Pending::default());
    // And after the account was.
    place.photos.will_forget(ALEX);
    place.app.remove_account_from_device().unwrap();
    place.photos.finish_pending(&place.app, &accounts);
    assert!(views(&place, OF_ALEX).is_empty());
    assert!(place.photos.notes.read() == notes::Pending::default());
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
        photos.finish_pending(&place.app, &accounts);
        assert!(photos.stop().is_empty());
        assert_eq!(code(photos.folders(OF_ALEX)), wanted);
        assert_eq!(code(photos.add(OF_ALEX, dir.path())), wanted);
        assert_eq!(code(photos.begin(OF_ALEX, None).map(drop)), wanted);
        assert_eq!(code(photos.tidy(OF_ALEX)), wanted);
        assert_eq!(code(photos.forget(ALEX)), "library_left");
        let with = Belongings {
            photos: &photos,
            ..place.belongings()
        };
        ask_to_take_over(&place.app, with, false).unwrap();
        // What could not be removed waits.
        assert_eq!(photos.notes.read().removed, [Uuid::from_u128(0xc3)]);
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
    let (told, steps) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let tell = |_| {
        told.fetch_add(1, Ordering::SeqCst);
    };
    go_holding(&place, &accounts, &started.unwrap(), &tell, &|| {
        // Each of the first is late enough to be told.
        if steps.load(Ordering::SeqCst) < 3 {
            std::thread::sleep(BETWEEN);
        }
        // The third is of a photo, with others at work behind it.
        if steps.fetch_add(1, Ordering::SeqCst) == 2 {
            place.photos.stop();
        }
    });
    assert_eq!(told.into_inner(), 2);
    assert!(steps.into_inner() > 3);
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
        assert!(place.photos.remove(MINE, folder).unwrap());
        assert_eq!(code(place.photos.remove(MINE, folder)), "not_found");
        assert!(place.photos.begin(MINE, None).unwrap().is_none());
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
fn a_photo_moved_to_a_new_folder_keeps_its_label() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (from, to) = (folders.with("a", &["a.jpg"]), folders.with("b", &["b.jpg"]));
    let old = add_and_read(&place, &accounts, &from);
    let library = place.photos.library().unwrap();
    let label = photo_library::Label {
        kind: "landscape".into(),
        people: 0,
        words: Vec::new(),
        sentence: "Ein Berg.".into(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 1,
    };
    let photo = library.photos(None).unwrap()[0].id;
    library.set_label(None, photo, &label).unwrap();
    fs::rename(from.join("a.jpg"), to.join("a.jpg")).unwrap();

    // The new folder waits, and is then read: what is in it is not known yet.
    let (new, started) = add(&place, MINE, &to);
    assert_eq!(code(place.photos.remove(MINE, old)), "library_reading");
    during_a_reading(&place, &accounts, &started.unwrap(), || {
        assert_eq!(code(place.photos.remove(MINE, old)), "library_reading");
        assert_eq!(views(&place, MINE).len(), 2);
    });
    assert!(!place.photos.remove(MINE, old).unwrap());
    let labels = library.photos(None).unwrap().into_iter();
    assert_eq!(labels.filter_map(|photo| photo.label).count(), 1);

    // The one that is read itself may go, if no other waits.
    let (_, started) = add(&place, MINE, &folders.with("c", &["c.jpg"]));
    during_a_reading(&place, &accounts, &started.unwrap(), || {
        let read = views(&place, MINE).pop().unwrap().id;
        assert!(place.photos.begin(MINE, Some(new)).unwrap().is_none());
        assert_eq!(code(place.photos.remove(MINE, read)), "library_reading");
        assert!(place.photos.drop_folder(new));
        assert!(place.photos.remove(MINE, read).unwrap());
    });
}

#[test]
fn only_by_hand_broken_files_are_tried_again() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let path = folders.with("a", &["a.jpg"]);
    fs::write(path.join("b.jpg"), b"no picture").unwrap();
    let folder = add_and_read(&place, &accounts, &path);
    let other = add_and_read(&place, &accounts, &folders.with("b", &["c.jpg"]));
    let begin = || place.photos.begin_by_itself(MINE).unwrap();
    let next = |started: &Started| {
        let next = place.photos.next(started);
        next.map(|next| (next.folder, next.by_hand))
    };
    let started = begin().unwrap();
    assert_eq!(next(&started), Some((folder, false)));
    // One that waits already is read by hand after all.
    assert!(place.photos.begin(MINE, Some(other)).unwrap().is_none());
    assert_eq!(next(&started), Some((other, true)));
    assert_eq!(next(&started), None);
    let started = place.photos.begin(MINE, None).unwrap().unwrap();
    assert!(begin().is_none());
    assert_eq!(next(&started), Some((folder, true)));
    assert_eq!(next(&started), Some((other, true)));
    assert_eq!(next(&started), None);

    // The reading does as it is told: `total` is what it had to read.
    let totals = |started: Option<Started>| {
        let totals = Mutex::new(Vec::new());
        let hold = || {
            let read = views(&place, MINE).remove(0).reading;
            totals.lock().unwrap().extend(read.map(|read| read.total));
        };
        go_holding(&place, &accounts, &started.unwrap(), &|_| {}, &hold);
        totals.into_inner().unwrap().into_iter().max()
    };
    assert_eq!(totals(begin()), Some(0));
    assert_eq!(
        totals(place.photos.begin(MINE, Some(folder)).unwrap()),
        Some(1)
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

/// A second connection to the photo database.
fn database(place: &Place) -> rusqlite::Connection {
    rusqlite::Connection::open(place.dir.join("photos.sqlite")).unwrap()
}

#[test]
fn closing_does_not_wait_for_tidying() {
    let place = Place::new();
    let (began, has_begun) = mpsc::channel();
    let db = database(&place);
    std::thread::scope(|threads| {
        // Tidying has to wait for this.
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        let tidy = threads.spawn(|| {
            began.send(()).unwrap();
            place.photos.tidy(MINE)
        });
        has_begun.recv_timeout(WAIT).unwrap();
        std::thread::sleep(Duration::from_millis(300));
        let asked = Instant::now();
        place.photos.stop();
        let took = asked.elapsed();
        db.execute_batch("COMMIT").unwrap();
        assert_eq!(tidy.join().unwrap().unwrap(), 0);
        assert!(took < Duration::from_millis(200), "{took:?}");
    });
}

#[test]
fn no_folder_is_read_while_somebody_tidies() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    place.photos.tidying.fetch_add(1, Ordering::SeqCst);
    let tidying = Tidying(&place.photos);
    let (folder, started) = add(&place, MINE, &folders.with("a", &["a.jpg"]));
    let (tell, told) = mpsc::channel();
    std::thread::scope(|threads| {
        threads.spawn(|| {
            go_telling(&place, &accounts, &started.unwrap(), &|what| {
                tell.send(what).unwrap();
            });
        });
        assert!(told.recv_timeout(Duration::from_millis(300)).is_err());
        // It counts as begun, and nobody else has to wait.
        assert!(views(&place, MINE)[0].reading.is_some());
        drop(tidying);
        told.recv_timeout(WAIT).unwrap();
    });
    assert_eq!(told.try_iter().last(), Some(Told::over(folder, None)));
}

#[test]
fn tours_are_looked_at_once_after_the_last_folder() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    add(&place, MINE, &folders.with("a", &["a.jpg"])).1.unwrap();
    place.photos.stop();
    add(&place, MINE, &folders.with("b", &["b.jpg"])).1.unwrap();
    place.photos.stop();
    let looked = Mutex::new(Vec::new());
    let go = || {
        run(&Work {
            photos: &place.photos,
            accounts: &accounts,
            started: &place.photos.begin(MINE, None).unwrap().unwrap(),
            read_tours: &|| {
                let read = views(&place, MINE).into_iter();
                looked
                    .lock()
                    .unwrap()
                    .push(read.map(|v| v.photos).sum::<usize>());
            },
            tell: &|_| {},
            hold: &|| {},
        });
    };
    go();
    assert_eq!(*looked.lock().unwrap(), [2]);
    // Not for folders that are not connected.
    for name in ["a", "b"] {
        fs::rename(
            folders.0.path().join(name),
            folders.0.path().join(format!("{name}2")),
        )
        .unwrap();
    }
    go();
    assert_eq!(looked.lock().unwrap().len(), 1);
}

#[test]
fn an_event_and_a_stop_cannot_cross() {
    let (place, folders) = (Place::new(), Folders::new());
    let accounts = accounts_of(&place.app);
    let (_, started) = add(&place, MINE, &folders.with("a", &["a.jpg"]));
    let free = AtomicBool::new(false);
    go_telling(&place, &accounts, &started.unwrap(), &|_| {
        // Whoever stops the reading has to wait for this.
        free.fetch_or(place.photos.run.try_lock().is_ok(), Ordering::SeqCst);
    });
    assert!(!free.into_inner());
}

#[test]
fn an_account_that_could_not_be_removed_is_not_noted() {
    let (place, accounts) = Place::signed_in("library-stays");
    let folders = Folders::new();
    add_and_read(&place, &accounts, &folders.with("a", &["a.jpg"]));
    let db = rusqlite::Connection::open(place.dir.join("outdoor.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER stays BEFORE DELETE ON accounts BEGIN SELECT RAISE(ABORT, 'no'); END",
    )
    .unwrap();
    let removed = switch(&place, &accounts, |app| {
        remove_account(app, place.belongings(), PASSWORD)
    });
    assert_eq!(code(removed.map(drop)), "storage");
    let notes = fs::read_dir(&place.dir).unwrap();
    let noted = notes.filter(|e| {
        let name = e.as_ref().unwrap().file_name();
        name.to_string_lossy().ends_with(".json")
    });
    assert_eq!(noted.count(), 0);
    assert_eq!(photos(&place, OF_ALEX), [1]);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_removal_is_whole_before_another_account_can_open() {
    let (place, accounts) = Place::signed_in("library-gate");
    let folders = Folders::new();
    add_and_read(&place, &accounts, &folders.with("a", &["a.jpg"]));
    switch(&place, &accounts, |app| {
        let removed = remove_account(app, place.belongings(), PASSWORD);
        // Still within the change.
        assert!(views(&place, OF_ALEX).is_empty());
        removed
    })
    .unwrap()
    .folders
    .unwrap();
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn folders_go_to_whom_they_were_meant_for() {
    let (place, _) = Place::signed_in("library-meant");
    let folders = Folders::new();
    place
        .photos
        .add(MINE, &folders.with("a", &["a.jpg"]))
        .unwrap();
    let db = database(&place);
    db.execute_batch(
        "CREATE TRIGGER no BEFORE UPDATE ON folders BEGIN SELECT RAISE(ABORT, 'no'); END",
    )
    .unwrap();
    place.photos.claim(OF_ALEX);
    assert_eq!(views(&place, MINE).len(), 1);
    db.execute_batch("DROP TRIGGER no").unwrap();
    // The next time somebody else is the first.
    place.photos.claim(KIM);
    assert!(views(&place, KIM).is_empty() && views(&place, MINE).is_empty());
    assert_eq!(views(&place, OF_ALEX).len(), 1);
    // That was once.
    place.photos.add(MINE, &folders.with("b", &[])).unwrap();
    place.photos.claim(KIM);
    assert_eq!(views(&place, KIM).len(), 1);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn folders_meant_for_an_account_are_not_promised_to_another() {
    let (place, folders) = (Place::new(), Folders::new());
    place.app.set_account_server("http://base.invalid").unwrap();
    place.photos.add(MINE, &folders.with("a", &[])).unwrap();
    let ask = || ask_to_take_over(&place.app, place.belongings(), false);
    assert_eq!(code(ask()), "claim_needed");
    let meant = |pending: &mut notes::Pending| pending.claim_for = Some(ALEX);
    place.photos.notes.change(meant);
    ask().unwrap();
}

#[test]
fn a_removed_account_gets_no_folders_that_come_later() {
    let (place, _) = Place::signed_in("library-later");
    let folders = Folders::new();
    let meant = |pending: &mut notes::Pending| pending.claim_for = Some(ALEX);
    // What was meant for it before goes with it.
    place.photos.add(MINE, &folders.with("a", &[])).unwrap();
    place.photos.notes.change(meant);
    place.photos.will_forget(ALEX);
    assert_eq!(place.photos.notes.read().claim_for, None);
    assert!(views(&place, MINE).is_empty());
    assert_eq!(views(&place, OF_ALEX).len(), 1);
    place.app.remove_account_from_device().unwrap();
    // Base ended here; what comes now is of nobody.
    place.photos.add(MINE, &folders.with("b", &[])).unwrap();
    let accounts = accounts_of(&place.app);
    place.photos.finish_pending(&place.app, &accounts);
    assert!(views(&place, OF_ALEX).is_empty());
    assert_eq!(views(&place, MINE).len(), 1);
    fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_sign_in_does_not_pass_over_folders_it_cannot_count() {
    let place = Place::new();
    place.app.set_account_server("http://base.invalid").unwrap();
    let db = database(&place);
    db.execute_batch("ALTER TABLE folders RENAME TO away")
        .unwrap();
    let asked = ask_to_take_over(&place.app, place.belongings(), false);
    assert_eq!(code(asked), "storage");
}

#[test]
fn a_healthy_file_is_not_called_broken() {
    // Not even a file: it cannot be opened.
    let dir = tempfile::tempdir().unwrap();
    fs::create_dir(dir.path().join("photos.sqlite")).unwrap();
    let code_of = |dir: &Path| code(Photos::open(dir).folders(MINE));
    assert_eq!(code_of(dir.path()), "library_unavailable");
    // One of something else is.
    let dir = tempfile::tempdir().unwrap();
    let db = rusqlite::Connection::open(dir.path().join("photos.sqlite")).unwrap();
    db.execute_batch("CREATE TABLE other (id)").unwrap();
    assert_eq!(code_of(dir.path()), "library_broken");
}

#[test]
fn errors_of_the_library_have_codes() {
    let code = |e: LibraryError| CommandError::from(e).code;
    assert_eq!(code(LibraryError::Moved), "folder_moved");
    assert_eq!(code(LibraryError::Foreign), "library_broken");
    assert_eq!(code(LibraryError::BadName), "person_name");
    assert_eq!(code(LibraryError::FacesOff), "faces_off");
    assert_eq!(code(LibraryError::Database { code: Some(13) }), "storage");
    // Also with the extended codes, such as SQLITE_CORRUPT_INDEX.
    for broken in [11, 26, 779] {
        let e = LibraryError::Database { code: Some(broken) };
        assert_eq!(code(e), "library_broken");
    }
}

#[test]
fn persons_without_a_folder_go_to_whom_they_were_meant_for() {
    let (place, _) = Place::signed_in("library-persons");
    let library = place.photos.library().unwrap();
    library.person_named(None, "Emma").unwrap();
    let db = database(&place);
    // It is noted before it is tried, should Base end in the middle.
    db.execute_batch("BEGIN IMMEDIATE").unwrap();
    std::thread::scope(|threads| {
        threads.spawn(|| place.photos.claim(OF_ALEX));
        let until = Instant::now() + Duration::from_secs(2);
        while !place.photos.are_meant_for_somebody() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(5));
        }
        let is_noted = place.photos.are_meant_for_somebody();
        db.execute_batch("ROLLBACK").unwrap();
        assert!(is_noted);
    });
    assert!(!place.photos.are_meant_for_somebody());
    assert_eq!(library.persons(Some(ALEX)).unwrap().len(), 1);
    fs::remove_dir_all(&place.dir).unwrap();
}
