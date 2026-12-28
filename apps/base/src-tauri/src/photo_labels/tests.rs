use std::cell::Cell;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use core_app::App;
use core_book::{Describer, Description, ModelError, Shows};
use serde_json::json;

use super::job::{Opened, Work, run};
use super::*;
use crate::account::tests::ALEX;
use crate::account::{Accounts, Viewer, switch_with_books};
use crate::books::tests::{KIM, PASSWORD, PLAIN, Place, code, json_of};
use crate::media::ffmpeg_available;
use crate::media::tests::fixture;

const MINE: Scope = Scope::Unowned;
const WAIT: Duration = Duration::from_secs(20);

type Said = Result<Description, ModelError>;

/// A model that hears how often it was asked, this time included.
struct Played<F>(F, Cell<usize>);

impl<F: Fn(usize, &[u8]) -> Said> Describer for Played<F> {
    fn describe(&self, jpeg: &[u8]) -> Said {
        self.1.set(self.1.get() + 1);
        (self.0)(self.1.get(), jpeg)
    }

    fn model(&self) -> &str {
        "gespielt:1b"
    }
}

fn berg() -> Description {
    Description {
        shows: Shows::Landscape,
        people: 1,
        words: vec!["Berg".into(), "Himmel".into()],
        sentence: "Ein Berg unter blauem Himmel.".into(),
    }
}

fn accounts_of(app: &App) -> Accounts {
    let viewer = Arc::new(Viewer::new());
    viewer.refresh(app);
    Accounts::new(viewer)
}

/// Runs what was started and returns all that was told.
fn go(
    place: &Place,
    accounts: &Accounts,
    started: &Started,
    answer: impl Fn(usize, &[u8]) -> Said + 'static,
) -> Vec<Progress> {
    go_with(place, accounts, started, || {
        Ok(Box::new(Played(answer, Cell::new(0))))
    })
}

fn go_with(
    place: &Place,
    accounts: &Accounts,
    started: &Started,
    open: impl FnOnce() -> Opened,
) -> Vec<Progress> {
    let told = Mutex::new(Vec::new());
    let work = Work {
        app: &place.app,
        accounts,
        books: &place.books,
        labels: &place.labels,
        started,
        tell: &|progress| told.lock().unwrap().push(progress),
    };
    run(&work, open, |_| {});
    told.into_inner().unwrap()
}

fn begin(place: &Place, scope: Scope) -> Option<Started> {
    place.labels.begin(&place.app, scope, None, true).unwrap()
}

fn state(place: &Place, scope: Scope) -> LabelState {
    place.labels.told(&place.app, scope, None).unwrap()
}

fn progress(done: usize, total: usize) -> Progress {
    Progress { done, total }
}

fn labelled(place: &Place) -> usize {
    place
        .app
        .photos_by_label(PhotoRange::All)
        .unwrap()
        .labelled
        .len()
}

fn photos(place: &Place) -> Vec<Uuid> {
    place
        .app
        .photos_by_label(PhotoRange::All)
        .unwrap()
        .unlabelled
}

macro_rules! needs_ffmpeg {
    () => {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}

#[test]
fn only_what_is_missing_is_labelled() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let started = begin(&place, MINE).unwrap();
    let told = go(&place, &accounts, &started, |_, jpeg| {
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        // Nothing of what the camera wrote.
        assert!(!jpeg.windows(4).any(|part| part == b"Exif"));
        Ok(berg())
    });
    assert_eq!(told.first(), Some(&progress(0, 2)));
    assert_eq!(told.last(), Some(&progress(2, 2)));
    let whole = LabelState {
        labelled: 2,
        all: 2,
        missing_files: 0,
        running: None,
        problem: None,
    };
    assert_eq!(state(&place, MINE), whole);
    // No copy is left behind.
    let work = std::fs::read_dir(place.dir.join("picture-work"));
    assert_eq!(work.map_or(0, Iterator::count), 0);

    assert!(begin(&place, MINE).is_none());
    place
        .app
        .add_photo_file(place.tour, &fixture("a.jpg"), 0)
        .unwrap();
    let new = photos(&place)[0];
    let started = begin(&place, MINE).unwrap();
    let told = go(&place, &accounts, &started, |asked, _| {
        assert_eq!(asked, 1);
        Ok(berg())
    });
    assert_eq!(told, [progress(0, 1), progress(1, 1)]);
    let label = place.app.photo_label(new).unwrap().unwrap();
    assert_eq!((label.model.as_str(), label.version), ("gespielt:1b", 1));
    assert_eq!(
        json_of(find::LabelView::from(label)),
        json!({"shows": "landscape", "people": 1, "words": ["Berg", "Himmel"],
            "sentence": "Ein Berg unter blauem Himmel."})
    );
}

/// Lets a run ask for its first photo, does `then` and lets the answer come.
fn during_a_request(place: &Place, accounts: &Accounts, scope: Scope, then: impl FnOnce()) {
    let started = begin(place, scope).unwrap();
    let (asked, is_asked) = mpsc::channel();
    let (go_on, may_go) = mpsc::channel::<()>();
    std::thread::scope(|threads| {
        let run = threads.spawn(|| {
            go(place, accounts, &started, move |_, _| {
                asked.send(()).unwrap();
                let _ = may_go.recv_timeout(WAIT);
                Ok(berg())
            })
        });
        is_asked.recv_timeout(WAIT).unwrap();
        then();
        drop(go_on);
        run.join().unwrap();
        // How often more it asked.
        assert!(is_asked.try_iter().count() < 3);
    });
}

#[test]
fn a_stopped_run_is_over_at_once_and_stores_nothing_more() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    // As when Base is closed: nobody waits for the model.
    during_a_request(&place, &accounts, MINE, || {
        assert_eq!(state(&place, MINE).running, Some(progress(0, 2)));
        assert_eq!(place.labels.stop(), Some(progress(0, 2)));
        assert_eq!(state(&place, MINE).running, None);
    });
    assert_eq!((labelled(&place), photos(&place).len()), (0, 2));

    // What was done before the stop stays.
    let started = begin(&place, MINE).unwrap();
    let stop = Arc::clone(&started.stop);
    let told = go(&place, &accounts, &started, move |asked, _| {
        stop.store(asked == 2, Ordering::SeqCst);
        Ok(berg())
    });
    assert_eq!(labelled(&place), 1);
    assert_eq!(told.last(), Some(&progress(1, 2)));
    assert_eq!(state(&place, MINE).problem, None);
}

#[test]
fn a_new_run_after_a_stop_waits_for_the_last_answer() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    std::thread::scope(|threads| {
        let (second, is_second) = mpsc::channel();
        during_a_request(&place, &accounts, MINE, || {
            place.labels.stop();
            let started = begin(&place, MINE).unwrap();
            let (place, accounts) = (&place, &accounts);
            threads.spawn(move || {
                go(place, accounts, &started, move |_, _| {
                    let _ = second.send(());
                    Ok(berg())
                })
            });
            let early = is_second.recv_timeout(Duration::from_millis(1500));
            assert!(early.is_err(), "two requests at the same time");
        });
        is_second.recv_timeout(WAIT).unwrap();
    });
    assert_eq!(labelled(&place), 2);
}

#[test]
fn it_waits_while_a_book_is_made_or_a_text_written() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let writing = place.books.alone();
    assert!(writing.is_some() && place.books.alone().is_none());
    let making = place.begin(MINE);
    let started = begin(&place, MINE).unwrap();
    let (asked, is_asked) = mpsc::channel();
    let quiet = Duration::from_millis(600);
    std::thread::scope(|threads| {
        let run = threads.spawn(|| {
            go(&place, &accounts, &started, move |_, _| {
                asked.send(()).unwrap();
                Ok(berg())
            })
        });
        assert!(is_asked.recv_timeout(quiet).is_err());
        // The book goes on meanwhile, up to its end.
        place.run(&making, &PLAIN);
        assert!(place.books.is_busy());
        assert!(is_asked.recv_timeout(quiet).is_err());
        drop(writing);
        is_asked.recv_timeout(WAIT).unwrap();
        run.join().unwrap();
    });
    assert_eq!(labelled(&place), 2);
}

#[test]
fn it_can_be_stopped_while_it_waits() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let _writing = place.books.alone();
    let started = begin(&place, MINE).unwrap();
    std::thread::scope(|threads| {
        let run = threads.spawn(|| go(&place, &accounts, &started, |_, _| panic!("asked")));
        std::thread::sleep(Duration::from_millis(100));
        place.labels.stop();
        // Were it still waiting, this would never end.
        assert_eq!(run.join().unwrap(), [progress(0, 2)]);
    });
}

#[test]
fn a_model_that_is_gone_ends_it_after_one_request() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let started = begin(&place, MINE).unwrap();
    let told = go(&place, &accounts, &started, |asked, _| {
        assert_eq!(asked, 1);
        Err(ModelError::Gone("gone".into()))
    });
    assert_eq!(told, [progress(0, 2), progress(0, 2)]);
    let now = state(&place, MINE);
    assert_eq!((now.running, now.problem), (None, Some("model_gone")));
    // It does not hang on to the next one.
    begin(&place, MINE).unwrap();
    assert_eq!(state(&place, MINE).problem, None);
}

#[test]
fn useless_answers_and_unreadable_files_are_passed_over() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    for _ in 0..3 {
        place
            .app
            .add_photo_file(place.tour, &fixture("a.jpg"), 0)
            .unwrap();
    }
    let all = photos(&place);
    let file = |photo: Uuid| place.app.photo_file(photo).unwrap();
    std::fs::write(file(all[0]), b"no picture").unwrap();
    let started = begin(&place, MINE).unwrap();
    std::fs::remove_file(file(all[1])).unwrap();
    // Three photos are left, and two of them get nothing.
    let told = go(&place, &accounts, &started, |asked, _| match asked {
        3 => Ok(berg()),
        _ => Err(ModelError::Answer("useless".into())),
    });
    assert_eq!(told.last(), Some(&progress(5, 5)));
    let now = state(&place, MINE);
    assert_eq!((now.labelled, now.all, now.missing_files), (1, 4, 1));
    assert_eq!((now.running, now.problem), (None, None));
    // The next run tries them again.
    let started = begin(&place, MINE).unwrap();
    let told = go(&place, &accounts, &started, |_, _| Ok(berg()));
    assert_eq!(told.last(), Some(&progress(3, 3)));
    assert_eq!(labelled(&place), 3);
}

#[test]
fn three_useless_answers_in_a_row_do_not_end_it() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    for _ in 0..2 {
        place
            .app
            .add_photo_file(place.tour, &fixture("a.jpg"), 0)
            .unwrap();
    }
    let started = begin(&place, MINE).unwrap();
    go(&place, &accounts, &started, |asked, _| match asked {
        4 => Ok(berg()),
        _ => Err(ModelError::Answer("useless".into())),
    });
    assert_eq!(labelled(&place), 1);
    assert_eq!(state(&place, MINE).problem, None);
}

#[test]
fn a_computer_that_cannot_prepare_photos_ends_it_with_a_problem() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    place
        .app
        .add_photo_file(place.tour, &fixture("a.jpg"), 0)
        .unwrap();
    place
        .app
        .add_photo_file(place.tour, &fixture("a.jpg"), 0)
        .unwrap();
    // No folder can be made there.
    std::fs::write(place.dir.join("picture-work"), b"").unwrap();
    let started = begin(&place, MINE).unwrap();
    let told = go(&place, &accounts, &started, |_, _| panic!("asked"));
    assert_eq!(told.last(), Some(&progress(2, 4)));
    assert_eq!(state(&place, MINE).problem, Some("io"));
}

#[test]
fn a_photo_deleted_during_the_request_is_no_error() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let first = photos(&place)[0];
    during_a_request(&place, &accounts, MINE, || {
        place.app.delete_media(first).unwrap();
    });
    let now = state(&place, MINE);
    assert_eq!((now.labelled, now.all, now.problem), (1, 1, None));
}

#[test]
fn a_tour_deleted_during_the_request_is_no_error() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    during_a_request(&place, &accounts, MINE, || {
        crate::media::delete_tour(&place.app, place.tour).unwrap();
    });
    let now = state(&place, MINE);
    assert_eq!((now.all, now.running, now.problem), (0, None, None));
}

#[test]
fn after_a_change_of_the_account_nothing_is_stored() {
    needs_ffmpeg!();
    let (place, accounts) = Place::signed_in("labels-change");
    let mine = Scope::Owner(ALEX);
    let switch = |change: &dyn Fn(&App) -> Result<(), core_app::AppError>| {
        // It is not kept waiting by the request.
        let wait = Duration::ZERO;
        let (books, labels) = (&place.books, &place.labels);
        let (done, changed) = switch_with_books(&accounts, &place.app, books, labels, wait, change);
        assert!(done.is_ok() && changed);
    };
    let unlock = |app: &App| app.unlock(ALEX, PASSWORD).map(drop);
    during_a_request(&place, &accounts, mine, || switch(&|app| app.lock()));
    assert_eq!(state(&place, Scope::Nobody).running, None);
    switch(&unlock);
    assert_eq!((labelled(&place), photos(&place).len()), (0, 2));

    // Also if the account is open again when the answer comes.
    during_a_request(&place, &accounts, mine, || {
        switch(&|app| app.lock());
        switch(&unlock);
    });
    assert_eq!(labelled(&place), 0);
    // And if nobody stopped the run.
    let started = begin(&place, mine).unwrap();
    place.app.lock().unwrap();
    let nobody = accounts_of(&place.app);
    assert!(go(&place, &nobody, &started, |_, _| panic!("asked")).is_empty());
    assert_eq!(state(&place, mine).running, None);
    std::fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_wrong_password_leaves_the_run_alone() {
    let (place, accounts) = Place::signed_in("labels-password");
    let started = begin(&place, Scope::Owner(ALEX)).unwrap();
    let wrong = |app: &App| app.unlock(ALEX, "wrong horse battery");
    let (books, labels) = (&place.books, &place.labels);
    let (done, changed) =
        switch_with_books(&accounts, &place.app, books, labels, Duration::ZERO, wrong);
    assert!(done.is_err() && !changed);
    assert!(!started.stop.load(Ordering::SeqCst));
    std::fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn a_heic_photo_is_labelled() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let heic = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/heic/tiled.heic");
    let photo = place.app.add_photo_file(place.tour, &heic, 0).unwrap();
    let started = begin(&place, MINE).unwrap();
    go(&place, &accounts, &started, |_, jpeg| {
        assert!(jpeg.starts_with(&[0xFF, 0xD8]));
        Ok(berg())
    });
    assert!(place.app.photo_label(photo.record.id).unwrap().is_some());
}

#[test]
fn a_second_start_adds_to_the_run() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let tour = place
        .app
        .import_gpx(crate::books::tests::GPX, None)
        .unwrap()[0]
        .id;
    place
        .app
        .add_photo_file(tour, &fixture("b.jpg"), 0)
        .unwrap();
    let begin = |tours: Option<&[Uuid]>| {
        let begun = place.labels.begin(&place.app, MINE, tours, true);
        begun.unwrap()
    };
    let started = begin(Some(&[tour])).unwrap();
    let total = || state(&place, MINE).running.unwrap().total;
    assert_eq!(total(), 1);
    assert!(begin(Some(&[place.tour])).is_none());
    assert_eq!(total(), 3);
    // Those of the run are not taken twice.
    assert!(begin(None).is_none());
    assert_eq!(total(), 3);
    let told = go(&place, &accounts, &started, |_, _| Ok(berg()));
    assert_eq!(told.last(), Some(&progress(3, 3)));
    assert_eq!(labelled(&place), 3);
}

#[test]
fn without_a_model_only_who_asked_hears_of_it() {
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let refused = |by_user: bool, joined: bool| {
        let begin = |by_user| place.labels.begin(&place.app, MINE, None, by_user);
        let started = begin(by_user).unwrap().unwrap();
        if joined {
            assert!(begin(true).unwrap().is_none());
        }
        let told = go_with(&place, &accounts, &started, || Err("no_model"));
        assert_eq!(told, [progress(0, 2)]);
        let now = state(&place, MINE);
        assert_eq!(now.running, None);
        now.problem
    };
    assert_eq!(refused(true, false), Some("no_model"));
    assert_eq!(refused(false, false), None);
    assert_eq!(refused(false, true), Some("no_model"));
}

#[test]
fn a_run_that_panics_is_over() {
    needs_ffmpeg!();
    let place = Place::new();
    let accounts = accounts_of(&place.app);
    let started = begin(&place, MINE).unwrap();
    let run = std::panic::AssertUnwindSafe(|| {
        go(&place, &accounts, &started, |_, _| panic!("as wanted"));
    });
    assert!(std::panic::catch_unwind(run).is_err());
    let now = state(&place, MINE);
    assert_eq!((now.running, now.problem), (None, Some("unknown")));
    let started = begin(&place, MINE).unwrap();
    go(&place, &accounts, &started, |_, _| Ok(berg()));
    assert_eq!(labelled(&place), 2);
}

#[test]
fn only_its_owner_sees_the_run_and_nobody_starts_one_signed_out() {
    let place = Place::new();
    begin(&place, MINE).unwrap();
    assert_eq!(state(&place, KIM).running, None);
    let nobody = place.labels.begin(&place.app, Scope::Nobody, None, true);
    assert_eq!(code(nobody.map(drop)), "not_signed_in");
    assert!(state(&place, MINE).running.is_some());
}
