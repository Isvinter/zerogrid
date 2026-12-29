//! What is searched, and what is kept of it.

use super::*;

#[test]
fn the_newest_photos_come_first() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[3, 9, 5]);
    setup.folder("b", &[7, 9]);
    // The time of a photo that is only in a tour is not known.
    setup.in_tour(1);
    assert_eq!(setup.search(), [1, 9, 7, 5, 3]);
    assert_eq!((setup.found().len(), setup.unsearched()), (5, 0));
    assert_eq!(setup.problem(), None);
    // Nothing is left to do: not even the model is opened.
    setup.go(&setup.begin().unwrap(), &|_| panic!("opened"));
    assert_eq!(setup.problem(), None);
}

#[test]
fn a_face_is_kept_with_its_picture() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.in_tour(4);
    setup.search();
    let found = &setup.found()[0];
    assert_eq!((found.area, found.width_px), ([0.2, 0.2, 0.5, 0.5], 80));
    let picture = setup.library().face_picture(None, found.id).unwrap();
    let picture = image::open(picture.unwrap()).unwrap().to_rgb8();
    assert_eq!(picture.dimensions(), (48, 48));
    assert!(picture.get_pixel(20, 20)[0].abs_diff(40) < 5);
}

#[test]
fn it_is_told_how_far_the_run_is() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2, 3]);
    let told = Mutex::new(Vec::new());
    let tell = || {
        // The next one is due again.
        std::thread::sleep(Duration::from_millis(1));
        told.lock().unwrap().push(setup.state().running);
    };
    let slow = |_| {
        std::thread::sleep(TELL_EVERY);
        Ok(Vec::new())
    };
    setup.go_telling(&setup.begin().unwrap(), 1, &tell, &|_| played(slow));
    let wanted = [
        progress(0, 0),
        progress(0, 3),
        progress(1, 3),
        progress(2, 3),
        progress(3, 3),
        None,
    ];
    assert_eq!(told.into_inner().unwrap(), wanted);
    // Without a face they count as searched too.
    assert_eq!((setup.found().len(), setup.unsearched()), (0, 0));
}

#[test]
fn little_is_told_in_between() {
    let setup = Setup::new();
    let told = AtomicUsize::new(0);
    let tell = |at_once| {
        setup.faces().tell(at_once, || {
            told.fetch_add(1, Ordering::SeqCst);
        });
        told.load(Ordering::SeqCst)
    };
    assert_eq!(
        [tell(false), tell(false), tell(true), tell(false)],
        [1, 1, 2, 2]
    );
    std::thread::sleep(TELL_EVERY);
    assert_eq!([tell(false), tell(false)], [3, 3]);
}

#[test]
fn a_stopped_run_goes_on_where_it_was() {
    needs_ffmpeg!();
    let mut setup = Setup::new();
    setup.folder("a", &[1, 2, 3, 4]);
    setup.in_tour(5);
    // What it finds after the stop is not kept.
    let more = setup.during(|| setup.faces().pause());
    assert_eq!((more, setup.unsearched()), (vec![], 5));
    let state = setup.state();
    assert_eq!(
        (state.running, state.paused, state.problem),
        (None, true, None)
    );
    // It does not begin by itself, only if the user wants that, or after a new start.
    assert!(setup.by_itself().is_none());
    let started = setup.begin().unwrap();
    assert!(!setup.state().paused);
    let stop_after_two = || {
        if setup.found().len() == 2 {
            setup.faces().stop();
        }
    };
    let slow = |_| {
        std::thread::sleep(TELL_EVERY);
        Ok(vec![face(1)])
    };
    setup.go_telling(&started, 1, &stop_after_two, &|_| played(slow));
    let before = setup.found();
    assert_eq!((before.len(), setup.unsearched()), (2, 3));
    setup.faces().pause();
    reopen(&mut setup.place);
    assert!(!setup.state().paused);
    let started = setup.by_itself().unwrap();
    let seen = Arc::new(Mutex::new(Vec::new()));
    setup.go(&started, &|_| {
        let seen = Arc::clone(&seen);
        played(move |photo| {
            seen.lock().unwrap().push(photo);
            Ok(vec![face(1)])
        })
    });
    assert_eq!(*seen.lock().unwrap(), [3, 2, 1]);
    assert!(before.iter().all(|face| setup.found().contains(face)));
}

#[test]
fn what_cannot_be_read_is_skipped_once_in_a_run() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2]);
    let broken = setup.in_tour(9);
    fs::write(setup.place.app.photo_file(broken).unwrap(), "no picture").unwrap();
    setup.read_tours();
    // Also if the run looks once more.
    let more = setup.during(|| assert!(setup.begin().is_none()));
    assert_eq!(more, [1]);
    assert_eq!((setup.unsearched(), setup.problem()), (1, None));
    // Nor is the model opened for it.
    setup.go(&setup.begin().unwrap(), &|_| panic!("opened"));
    assert_eq!(setup.problem(), None);
}

#[test]
fn photos_that_come_during_the_run_are_searched_too() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2]);
    let more = setup.during(|| {
        setup.folder("b", &[8]);
        assert!(setup.by_itself().is_none());
    });
    assert_eq!(more, [8, 1]);
    assert_eq!((setup.unsearched(), setup.problem()), (0, None));
}

#[test]
fn a_folder_that_is_not_connected_is_left_out() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let away = setup.folder("away", &[7, 8, 9]);
    setup.folder("b", &[1, 2]);
    let elsewhere = away.with_file_name("elsewhere");
    // It goes during the run: the one that is searched is not kept, the others are
    // not tried.
    let more = setup.during(|| fs::rename(&away, &elsewhere).unwrap());
    assert_eq!(more, [2, 1]);
    assert_eq!(
        (setup.unsearched(), setup.problem()),
        (3, Some("folder_away"))
    );
    // From the beginning.
    setup.folder("c", &[3]);
    let told = Mutex::new(Vec::new());
    let tell = || told.lock().unwrap().push(setup.state().running);
    setup.go_telling(&setup.begin().unwrap(), 1, &tell, &|_| {
        played(|_| Ok(Vec::new()))
    });
    assert!(told.into_inner().unwrap().contains(&progress(0, 1)));
    assert_eq!(
        (setup.unsearched(), setup.problem()),
        (3, Some("folder_away"))
    );
    // Only what is away is left: the run is over at once.
    setup.go(&setup.begin().unwrap(), &|_| panic!("opened"));
    assert_eq!(setup.problem(), Some("folder_away"));
    fs::rename(&elsewhere, &away).unwrap();
    read_all(&setup.place, &setup.accounts);
    assert_eq!(setup.search(), [9, 8, 7]);
    assert_eq!(setup.problem(), None);
}

#[test]
fn a_photo_that_is_gone_is_no_problem() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let folder = setup.folder("a", &[1, 2, 3]);
    let more = setup.during(|| fs::remove_file(folder.join("IMG-20240502-WA0001.jpg")).unwrap());
    assert_eq!(more, [1]);
    assert_eq!((setup.unsearched(), setup.problem()), (1, None));
    // It is not counted as searched.
    let told = Mutex::new(Vec::new());
    let tell = || {
        std::thread::sleep(TELL_EVERY);
        told.lock().unwrap().push(setup.state().running);
    };
    setup.go_telling(&setup.begin().unwrap(), 1, &tell, &|_| {
        played(|_| panic!("asked"))
    });
    let wanted = [progress(0, 0), progress(0, 1), progress(0, 0), None];
    assert_eq!(told.into_inner().unwrap(), wanted);
}

#[test]
fn a_photo_that_changes_during_the_search_is_not_kept() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let photo = setup.in_tour(4);
    let file = setup.place.app.photo_file(photo).unwrap();
    setup.during(|| {
        let dir = tempfile::tempdir().unwrap();
        fs::copy(draw(dir.path(), 5), &file).unwrap();
    });
    assert!(setup.found().is_empty());
    setup.read_tours();
    assert_eq!(setup.search(), [5]);
}
