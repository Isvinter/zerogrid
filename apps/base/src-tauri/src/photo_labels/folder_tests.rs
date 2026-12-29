//! Runs over the photos of folders, alone and with those of tours.

use std::cell::Cell;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use core_book::{Description, ModelError};
use photo_library::LibraryPhoto;

use super::folders::LibraryLabelState;
use super::handover::Twins;
use super::tests::{
    accounts_of, berg, go, go_preparing, go_telling, labelled, photos, played, progress,
};
use super::*;
use crate::account::Accounts;
use crate::books::tests::{KIM, Place, code};
use crate::library::tests::{Folders, add_and_read, read_all};
use crate::media::ffmpeg_available;
use crate::media::tests::fixture;

const MINE: Scope = Scope::Unowned;
const ALL: Wanted = Wanted {
    tours: None,
    folders: true,
};
const FOLDERS: Wanted = Wanted {
    tours: Some(&[]),
    folders: true,
};
const TOURS: Wanted = Wanted {
    tours: None,
    folders: false,
};

macro_rules! needs_ffmpeg {
    () => {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}

fn label() -> core_storage::PhotoLabel {
    job::label_of(berg(), "gespielt:1b")
}

/// A tour with the photos a and b, and folders.
struct Setup {
    place: Place,
    accounts: Accounts,
    folders: Folders,
}

impl Setup {
    fn new() -> Self {
        let place = Place::new();
        Setup {
            accounts: accounts_of(&place.app),
            folders: Folders::new(),
            place,
        }
    }

    /// A folder that was read.
    fn folder(&self, name: &str, photos: &[&str]) -> PathBuf {
        let path = self.folders.with(name, photos);
        add_and_read(&self.place, &self.accounts, &path);
        path
    }

    /// A folder with these photos under other names, that was read.
    fn renamed(&self, name: &str, photos: &[(&str, &str)]) -> PathBuf {
        let path = self.folders.with(name, &[]);
        for (from, to) in photos {
            fs::copy(fixture(from), path.join(to)).unwrap();
        }
        add_and_read(&self.place, &self.accounts, &path);
        path
    }

    fn begin(&self, wanted: Wanted) -> Option<Started> {
        let place = &self.place;
        let begun = place
            .labels
            .begin_with(&place.app, &place.photos, MINE, wanted, true);
        begun.unwrap()
    }

    /// Has these labelled; returns how often the model was asked.
    fn label(&self, wanted: Wanted) -> usize {
        let started = self.begin(wanted).unwrap();
        self.run(&started, |_| Ok(berg())).0
    }

    fn run(
        &self,
        started: &Started,
        answer: impl Fn(usize) -> Result<Description, ModelError> + 'static,
    ) -> (usize, Vec<Progress>) {
        let asked = Rc::new(Cell::new(0));
        let count = Rc::clone(&asked);
        let told = go(&self.place, &self.accounts, started, move |n, _| {
            count.set(n);
            answer(n)
        });
        (asked.get(), told)
    }

    fn hand_over(&self) -> usize {
        let place = &self.place;
        hand_over(&place.app, &self.accounts, &place.photos, None, &|| true).unwrap()
    }

    fn in_folders(&self) -> Vec<LibraryPhoto> {
        self.place.photos.library().unwrap().photos(None).unwrap()
    }

    /// How many photos have a label, in tours and in folders.
    fn labelled(&self) -> (usize, usize) {
        let photos = self.in_folders().into_iter();
        let in_folders = photos.filter(|photo| photo.label.is_some()).count();
        (labelled(&self.place), in_folders)
    }

    fn state(&self) -> LibraryLabelState {
        let place = &self.place;
        let told = place
            .labels
            .told_of_library(&place.app, &place.photos, MINE);
        told.unwrap()
    }

    /// Labelled, all, away.
    fn counts(&self) -> (usize, usize, usize) {
        let state = self.state();
        (state.labelled, state.all, state.away)
    }

    fn add_to_tour(&self, name: &str) -> Uuid {
        let place = &self.place;
        let added = place.app.add_photo_file(place.tour, &fixture(name), 0);
        added.unwrap().record.id
    }

    /// The photos of the run in their order; ends it.
    fn order(&self, started: &Started) -> Vec<Target> {
        let mut order = Vec::new();
        while let Next::Photo(photo) = self.place.labels.next(started, false, None) {
            order.push(photo);
        }
        order
    }
}

#[test]
fn photos_of_tours_come_before_those_of_folders() {
    let setup = Setup::new();
    setup.renamed(
        "a",
        &[
            ("c.jpg", "IMG-20240512-WA0001.jpg"),
            ("d.jpg", "IMG-20250512-WA0001.jpg"),
        ],
    );
    let found: Vec<Uuid> = setup.in_folders().iter().map(|photo| photo.id).collect();
    let (newer, older) = (Target::Folder(found[0]), Target::Folder(found[1]));
    let tours: Vec<Target> = photos(&setup.place).into_iter().map(Target::Tour).collect();
    let labels = &setup.place.labels;

    let started = setup.begin(FOLDERS).unwrap();
    assert_eq!(labels.next(&started, false, None), Next::Photo(newer));
    // They come during the run, and one of them failed before.
    labels.failed(tours[0]);
    assert!(setup.begin(ALL).is_none());
    assert_eq!(setup.order(&started), [tours[1], tours[0], older]);
}

#[test]
fn the_photos_of_folders_are_labelled() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &["c.jpg", "d.jpg"]);
    // Nobody asked for those of tours.
    let started = setup.begin(FOLDERS).unwrap();
    let (asked, told) = setup.run(&started, |n| match n {
        1 => Err(ModelError::Answer("useless".into())),
        _ => Ok(berg()),
    });
    assert_eq!((asked, told.last()), (2, Some(&progress(2, 2))));
    assert_eq!(setup.labelled(), (0, 1));
    let found = setup.in_folders().into_iter().find_map(|photo| photo.label);
    let (found, wanted) = (found.unwrap(), label());
    assert_eq!((found.kind, found.people), (wanted.kind, wanted.people));
    assert_eq!(
        (found.words, found.sentence),
        (wanted.words, wanted.sentence)
    );
    assert_eq!((found.model, found.version), (wanted.model, wanted.version));
    // The next run takes only what is missing.
    assert_eq!(setup.label(FOLDERS), 1);
    assert!(setup.begin(FOLDERS).is_none());
}

#[test]
fn the_same_content_is_asked_about_once() {
    needs_ffmpeg!();
    // Also if those of the tour are not wanted.
    for wanted in [ALL, FOLDERS] {
        let setup = Setup::new();
        setup.folder("a", &["a.jpg", "b.jpg", "c.jpg"]);
        let started = setup.begin(wanted).unwrap();
        let (asked, told) = setup.run(&started, |_| Ok(berg()));
        // As many as `all` says.
        assert_eq!((asked, told.last()), (3, Some(&progress(3, 3))));
        assert_eq!(setup.labelled(), (2, 3));
    }
}

#[test]
fn a_tour_photo_that_goes_leaves_its_label_to_the_folder() {
    let setup = Setup::new();
    let app = &setup.place.app;
    let tours = photos(&setup.place);
    app.set_photo_label(tours[0], &label()).unwrap();
    // Each reading hands over what it finds.
    setup.folder("a", &["a.jpg", "b.jpg"]);
    assert_eq!(setup.labelled(), (1, 1));
    app.set_photo_label(tours[1], &label()).unwrap();
    assert_eq!((setup.hand_over(), setup.hand_over()), (1, 0));
    for photo in tours {
        app.delete_media(photo).unwrap();
    }
    assert_eq!(setup.hand_over(), 0);
    assert_eq!(setup.labelled(), (0, 2));
    let library = setup.place.photos.library().unwrap();
    assert!(library.tour_prints(None).unwrap().is_empty());
}

#[test]
fn a_tour_photo_that_goes_during_the_run_leaves_its_label_too() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &["a.jpg", "b.jpg"]);
    let started = setup.begin(ALL).unwrap();
    let app = &setup.place.app;
    let gone = Cell::new(false);
    // The first has its label when the model is asked for the second.
    let tell = |now: Progress| {
        if now.done == 1 && !gone.replace(true) {
            let first = app.photos_by_label(PhotoRange::All).unwrap().labelled;
            app.delete_media(first[0].media).unwrap();
        }
    };
    go_telling(&setup.place, &setup.accounts, &started, &tell, || {
        played(|n, _| {
            assert!(n < 3);
            Ok(berg())
        })
    });
    assert!(gone.get());
    assert_eq!(setup.labelled(), (1, 2));
}

#[test]
fn a_run_hands_over_before_its_first_photo_and_after_its_last() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &["a.jpg", "b.jpg"]);
    setup.add_to_tour("c.jpg");
    let app = &setup.place.app;
    let tours = photos(&setup.place);
    // Labels from elsewhere, as an import of a backup brings them.
    app.set_photo_label(tours[0], &label()).unwrap();
    let started = setup.begin(TOURS).unwrap();
    let seen = std::cell::RefCell::new(Vec::new());
    let tell = |now: Progress| {
        seen.borrow_mut().push(setup.labelled().1);
        if now.done == now.total {
            // The run is over by now.
            app.set_photo_label(tours[1], &label()).unwrap();
        }
    };
    // The second gets no answer, so that only what is set above labels it.
    go_telling(&setup.place, &setup.accounts, &started, &tell, || {
        played(|_, _| Err(ModelError::Answer("useless".into())))
    });
    let seen = seen.into_inner();
    assert_eq!((seen.first(), seen.last()), (Some(&1), Some(&1)));
    assert_eq!(setup.labelled().1, 2);
}

#[test]
fn a_photo_imported_into_a_tour_brings_its_label() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let path = setup.folder("a", &["c.jpg", "d.jpg"]);
    assert_eq!(setup.label(FOLDERS), 2);
    let first = setup.add_to_tour("c.jpg");
    // The file may have been moved out of its folder.
    fs::remove_file(path.join("c.jpg")).unwrap();
    read_all(&setup.place, &setup.accounts);
    let given = setup.place.app.photo_label(first).unwrap().unwrap();
    assert_eq!(
        (given.kind, given.sentence),
        (label().kind, label().sentence)
    );
    // A run asks only about a and b.
    let second = setup.add_to_tour("d.jpg");
    assert_eq!(setup.label(TOURS), 2);
    assert!(setup.place.app.photo_label(second).unwrap().is_some());
}

#[test]
fn a_photo_added_during_the_run_takes_its_label_from_the_folder() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &["c.jpg"]);
    assert_eq!(setup.label(FOLDERS), 1);
    let started = setup.begin(ALL).unwrap();
    let added = Cell::new(false);
    let tell = |now: Progress| {
        if now.done == 1 && !added.replace(true) {
            setup.add_to_tour("c.jpg");
            assert!(setup.begin(ALL).is_none());
        }
    };
    go_telling(&setup.place, &setup.accounts, &started, &tell, || {
        played(|n, _| {
            assert!(n < 3);
            Ok(berg())
        })
    });
    assert!(added.get());
    assert_eq!(setup.labelled(), (3, 1));
}

#[test]
fn files_of_tours_are_read_again_only_if_they_changed() {
    let setup = Setup::new();
    let library = setup.place.photos.library().unwrap();
    // Without a folder nothing is read at all.
    setup.hand_over();
    assert!(library.tour_prints(None).unwrap().is_empty());
    setup.folder("a", &["c.jpg"]);
    let before = library.tour_prints(None).unwrap();
    assert_eq!(before.len(), 2);

    let photo = photos(&setup.place)[0];
    let file = setup.place.app.photo_file(photo).unwrap();
    let was = fs::metadata(&file).unwrap().modified().unwrap();
    let mut bytes = fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&file, bytes).unwrap();
    let print_at = |time| {
        let file = fs::File::options().write(true).open(&file).unwrap();
        file.set_modified(time).unwrap();
        setup.hand_over();
        library.tour_prints(None).unwrap()[&photo].print
    };
    // Its state is as it was, so nobody looks.
    assert!(print_at(was) == before[&photo].print);
    assert!(print_at(was + Duration::from_secs(1)) != before[&photo].print);
}

#[test]
fn a_folder_that_goes_away_leaves_the_run_and_is_told() {
    needs_ffmpeg!();
    let setup = Setup::new();
    // With a day, so that they come first.
    let gone = setup.renamed(
        "gone",
        &[
            ("a.jpg", "IMG-20250511-WA0001.jpg"),
            ("b.jpg", "IMG-20250512-WA0001.jpg"),
            ("c.jpg", "IMG-20250513-WA0001.jpg"),
        ],
    );
    setup.folder("stays", &["d.jpg"]);
    let started = setup.begin(FOLDERS).unwrap();
    fs::remove_dir_all(&gone).unwrap();
    let (asked, told) = setup.run(&started, |_| Ok(berg()));
    // None of its photos counts as done.
    assert_eq!((asked, told.last()), (1, Some(&progress(1, 1))));
    let now = setup.state();
    assert_eq!((now.running, now.problem), (None, Some("folder_away")));
    assert_eq!(setup.labelled(), (0, 1));
    // The two of the tour are the same as two of them.
    assert_eq!(setup.counts(), (1, 3, 1));
    // The next run does not try them again; the reason stays to be seen.
    assert!(setup.begin(FOLDERS).is_none());
    assert_eq!(setup.state().problem, Some("folder_away"));
}

#[test]
fn a_folder_that_a_reading_finds_away_first_is_told_too() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let path = setup.folder("a", &["c.jpg", "d.jpg"]);
    let started = setup.begin(FOLDERS).unwrap();
    fs::remove_dir_all(&path).unwrap();
    read_all(&setup.place, &setup.accounts);
    let (asked, _) = setup.run(&started, |_| Ok(berg()));
    assert_eq!(asked, 0);
    assert_eq!(setup.state().problem, Some("folder_away"));
}

#[test]
fn a_disk_that_goes_after_the_first_photos_is_told() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let path = setup.folder("a", &["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
    let started = setup.begin(FOLDERS).unwrap();
    let off = path.with_extension("off");
    let told = std::cell::RefCell::new(Vec::new());
    go_telling(
        &setup.place,
        &setup.accounts,
        &started,
        &|now| told.borrow_mut().push(now),
        || {
            played(move |n, _| {
                assert!(n < 3);
                if n == 2 {
                    fs::rename(&path, &off).unwrap();
                }
                Ok(berg())
            })
        },
    );
    // The second was at the model already.
    assert_eq!(told.borrow().last(), Some(&progress(2, 2)));
    assert_eq!(setup.state().problem, Some("folder_away"));
    assert_eq!(setup.labelled().1, 2);
}

#[test]
fn a_deleted_file_is_no_folder_that_went() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let path = setup.folder("a", &["c.jpg", "d.jpg"]);
    let started = setup.begin(FOLDERS).unwrap();
    fs::remove_file(path.join("c.jpg")).unwrap();
    let (asked, told) = setup.run(&started, |_| Ok(berg()));
    assert_eq!((asked, told.last()), (1, Some(&progress(2, 2))));
    assert_eq!(setup.state().problem, None);
}

#[test]
fn photos_that_cannot_be_opened_do_not_end_the_run() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let names = ["a.jpg", "b.jpg", "c.jpg", "d.jpg"];
    let path = setup.folder("a", &names);
    let started = setup.begin(FOLDERS).unwrap();
    for name in names {
        let shut = fs::Permissions::from_mode(0o000);
        fs::set_permissions(path.join(name), shut).unwrap();
    }
    // Root may read them all the same.
    if fs::File::open(path.join("a.jpg")).is_ok() {
        return;
    }
    let (asked, told) = setup.run(&started, |_| Ok(berg()));
    assert_eq!((asked, told.last()), (0, Some(&progress(4, 4))));
    assert_eq!(setup.state().problem, None);
}

#[test]
fn a_computer_that_cannot_prepare_them_ends_it_with_a_problem() {
    let setup = Setup::new();
    setup.folder("a", &["a.jpg", "b.jpg", "c.jpg", "d.jpg"]);
    fs::write(setup.place.dir.join("picture-work"), b"").unwrap();
    let started = setup.begin(FOLDERS).unwrap();
    let (asked, told) = setup.run(&started, |_| panic!("asked"));
    assert_eq!((asked, told.last()), (0, Some(&progress(2, 4))));
    assert_eq!(setup.state().problem, Some("io"));
}

#[test]
fn each_content_counts_once() {
    let setup = Setup::new();
    assert_eq!(setup.counts(), (0, 2, 0));
    let away = setup.folder("away", &["b.jpg", "c.jpg", "d.jpg"]);
    setup.folder("here", &["a.jpg", "c.jpg"]);
    assert_eq!(setup.counts(), (0, 4, 0));
    let first = photos(&setup.place)[0];
    setup.place.app.set_photo_label(first, &label()).unwrap();
    assert_eq!(setup.counts(), (1, 4, 0));

    // Only d is nowhere else.
    fs::rename(&away, away.with_extension("off")).unwrap();
    read_all(&setup.place, &setup.accounts);
    assert_eq!(setup.counts(), (1, 3, 1));
    // The run leaves alone what is not connected: a has its label, c is here.
    let started = setup.begin(FOLDERS).unwrap();
    assert_eq!(setup.state().running, Some(progress(0, 1)));
    assert_eq!(setup.order(&started).len(), 1);
}

#[test]
fn the_time_of_a_photo_is_that_of_the_last_the_model_answered() {
    needs_ffmpeg!();
    let mut setup = Setup::new();
    let each = |setup: &Setup| setup.state().seconds_each;
    assert!((each(&setup) - 2.0).abs() < 0.001);
    setup.folder("a", &["c.jpg"]);
    let rest = Duration::from_secs(3);
    setup.place.books.rest_after_text(rest);
    drop(setup.place.books.alone());
    let started = setup.begin(ALL).unwrap();
    // Neither the rest after a text nor a useless answer counts.
    let (asked, _) = setup.run(&started, move |n| {
        let useless = n == 1;
        std::thread::sleep(if useless { rest } else { rest / 10 });
        match useless {
            true => Err(ModelError::Answer("useless".into())),
            false => Ok(berg()),
        }
    });
    assert_eq!(asked, 3);
    let took = each(&setup);
    assert!((0.3..1.5).contains(&took), "{took}");
    for _ in 0..20 {
        setup.place.labels.took(Duration::from_secs(7));
    }
    assert!((each(&setup) - 7.0).abs() < 0.001);
}

#[test]
fn nothing_is_handed_over_to_another_account() {
    let setup = Setup::new();
    let place = &setup.place;
    let first = photos(place)[0];
    place.app.set_photo_label(first, &label()).unwrap();
    let library = place.photos.library().unwrap();
    let kim = crate::books::owner_of(KIM).unwrap();
    let path = setup.folders.with("a", &["a.jpg"]);
    let folder = library.add_folder(kim, &path).unwrap();
    let stop = AtomicBool::new(false);
    let read = library.read_folder(kim, folder, &[], &stop, &|_| {});
    read.unwrap();
    // Not the account that is open.
    assert_eq!(
        hand_over(&place.app, &setup.accounts, &place.photos, kim, &|| true).unwrap(),
        0
    );
    assert!(library.photos(kim).unwrap()[0].label.is_none());
    assert!(library.tour_prints(kim).unwrap().is_empty());
}

#[test]
fn a_broken_library_leaves_the_photos_of_tours_alone() {
    needs_ffmpeg!();
    let mut setup = Setup::new();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("photos.sqlite"), b"no database".repeat(99)).unwrap();
    setup.place.photos = Photos::open(dir.path());
    let place = &setup.place;
    let begun = place
        .labels
        .begin_with(&place.app, &place.photos, MINE, ALL, true);
    assert_eq!(code(begun.map(drop)), "library_broken");
    assert_eq!(setup.label(TOURS), 2);
    assert_eq!(labelled(&setup.place), 2);
}

#[test]
fn a_run_does_not_wait_for_the_files_of_tours() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &["a.jpg"]);
    for name in ["c.jpg", "d.jpg"] {
        setup.add_to_tour(name);
    }
    let library = setup.place.photos.library().unwrap();
    let known = || library.tour_prints(None).unwrap().len();
    assert_eq!(known(), 2);
    let started = setup.begin(TOURS).unwrap();
    let (first, most) = (Cell::new(None), Cell::new(0));
    let tell = |now: Progress| {
        // At most those it is done with, and the next.
        most.set(most.get().max(known().saturating_sub(2 + now.done)));
        if first.get().is_none() {
            first.set(Some(known()));
        }
    };
    go_telling(&setup.place, &setup.accounts, &started, &tell, || {
        played(|_, _| Ok(berg()))
    });
    assert_eq!(first.get(), Some(2));
    assert!(most.get() <= 1, "{}", most.get());
    assert_eq!((setup.labelled().0, known()), (4, 4));
}

#[test]
fn a_file_somebody_else_read_is_not_read_again() {
    let setup = Setup::new();
    setup.folder("a", &["c.jpg"]);
    let place = &setup.place;
    let library = place.photos.library().unwrap();
    let last = *photos(place).last().unwrap();
    let old = library.tour_prints(None).unwrap()[&last];
    // Other content, of which the known print says nothing: its state is the same.
    let file = place.app.photo_file(last).unwrap();
    let was = fs::metadata(&file).unwrap().modified().unwrap();
    let mut bytes = fs::read(&file).unwrap();
    *bytes.last_mut().unwrap() ^= 1;
    fs::write(&file, bytes).unwrap();
    let to_time = fs::File::options().write(true).open(&file).unwrap();
    to_time.set_modified(was).unwrap();
    let known = library.tour_prints(None).unwrap().into_keys().collect();
    library.forget_tour_prints(None, &known).unwrap();
    // It is done by another thread, while this one is at the photos before.
    let asked = Cell::new(0);
    let go_on = || {
        asked.set(asked.get() + 1);
        if asked.get() == 2 {
            library.put_tour_print(None, last, &old).unwrap();
        }
        true
    };
    hand_over(&place.app, &setup.accounts, &place.photos, None, &go_on).unwrap();
    assert!(library.tour_prints(None).unwrap()[&last].print == old.print);
}

#[test]
fn reading_the_tours_ends_when_it_is_told_to() {
    let setup = Setup::new();
    setup.folder("a", &["c.jpg"]);
    let place = &setup.place;
    let library = place.photos.library().unwrap();
    let known = library.tour_prints(None).unwrap().into_keys().collect();
    library.forget_tour_prints(None, &known).unwrap();
    let go_on = || library.tour_prints(None).unwrap().is_empty();
    hand_over(&place.app, &setup.accounts, &place.photos, None, &go_on).unwrap();
    assert_eq!(library.tour_prints(None).unwrap().len(), 1);
}

#[test]
fn a_content_learned_during_the_run_takes_its_twin_out() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &["c.jpg", "d.jpg"]);
    // Not read before the run is at it.
    setup.add_to_tour("c.jpg");
    let started = setup.begin(ALL).unwrap();
    assert_eq!(setup.state().running, Some(progress(0, 5)));
    let (asked, told) = setup.run(&started, |_| Ok(berg()));
    assert_eq!((asked, told.last()), (4, Some(&progress(4, 4))));
    assert_eq!(setup.labelled(), (3, 2));
}

#[test]
fn a_file_that_changes_while_it_is_prepared_gets_no_label() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let path = setup.folder("a", &["c.jpg"]);
    let started = setup.begin(FOLDERS).unwrap();
    let change = || fs::write(path.join("c.jpg"), b"something else").unwrap();
    let place = &setup.place;
    go_preparing(place, &setup.accounts, &started, &|_| {}, &change, || {
        played(|_, _| panic!("asked"))
    });
    assert_eq!(setup.labelled(), (0, 0));
    assert_eq!(setup.state().problem, None);
}

#[test]
fn a_label_that_came_meanwhile_stays() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let place = &setup.place;
    let photo = photos(place)[0];
    let other = core_storage::PhotoLabel {
        sentence: "Schon da.".into(),
        ..label()
    };
    // From another connection, as the model answers in the thread of the run.
    let (asked, is_asked) = std::sync::mpsc::channel::<()>();
    let (go_on, may_go) = std::sync::mpsc::channel::<()>();
    let started = setup.begin(TOURS).unwrap();
    std::thread::scope(|threads| {
        threads.spawn(|| {
            go(place, &setup.accounts, &started, move |n, _| {
                if n == 1 {
                    asked.send(()).unwrap();
                    let _ = may_go.recv_timeout(Duration::from_secs(10));
                }
                Ok(berg())
            })
        });
        is_asked.recv_timeout(Duration::from_secs(10)).unwrap();
        for photo in photos(place) {
            place.app.set_photo_label(photo, &other).unwrap();
        }
        drop(go_on);
    });
    let kept = place.app.photo_label(photo).unwrap().unwrap();
    assert_eq!(kept.sentence, other.sentence);
}

#[test]
fn newer_photos_of_folders_go_before_older_ones_also_later() {
    let setup = Setup::new();
    let one = |folder: &str, from: &str, day: &str| {
        setup.renamed(folder, &[(from, &format!("IMG-{day}-WA0001.jpg"))]);
    };
    one("old", "a.jpg", "20230101");
    one("middle", "b.jpg", "20240101");
    let started = setup.begin(FOLDERS).unwrap();
    one("new", "c.jpg", "20250101");
    one("between", "d.jpg", "20230601");
    assert!(setup.begin(FOLDERS).is_none());
    let found = setup.in_folders().into_iter();
    let newest_first: Vec<Target> = found.map(|photo| Target::Folder(photo.id)).collect();
    assert_eq!(newest_first.len(), 4);
    assert_eq!(setup.order(&started), newest_first);
}

#[test]
fn what_is_wrong_with_the_library_is_said_once() {
    let setup = Setup::new();
    let place = &setup.place;
    let twins = Twins::of(&place.app, &setup.accounts, &place.photos, None, &|| true);
    let error = crate::error::CommandError::new("storage", "broken");
    assert!(twins.complain(&error));
    assert!(!twins.complain(&error));
}
