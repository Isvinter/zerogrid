//! How a run ends.

use super::*;

#[test]
fn a_computer_that_fails_ends_the_run_but_not_at_once() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2, 3, 4, 5, 6]);
    let failing = |good: &'static [u8]| {
        setup.search_with(move |photo| match good.contains(&photo) {
            true => Ok(Vec::new()),
            false => Err(ModelError::Failed),
        })
    };
    assert_eq!(failing(&[]), [6, 5, 4]);
    assert_eq!(setup.problem(), Some("faces_failed"));
    assert_eq!(setup.unsearched(), 6);
    // Those that failed come last now. Not in a row, and the last one worked.
    assert_eq!(failing(&[1, 4]), [3, 2, 1, 6, 5, 4]);
    assert_eq!(setup.problem(), None);
    // Fewer than end a run are told too.
    assert_eq!(failing(&[6, 5]), [6, 5, 3, 2]);
    assert_eq!(setup.problem(), Some("faces_failed"));
}

#[test]
fn photos_that_always_fail_do_not_block_the_others() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2, 7, 8, 9]);
    let search = || {
        setup.search_with(|photo| match photo > 6 {
            true => Err(ModelError::Failed),
            false => Ok(Vec::new()),
        })
    };
    assert_eq!(search(), [9, 8, 7]);
    assert_eq!(search(), [2, 1, 9, 8, 7]);
    assert_eq!(
        (setup.unsearched(), setup.problem()),
        (3, Some("faces_failed"))
    );
    // One that works again is nothing special.
    assert_eq!(setup.search(), [9, 8, 7]);
    assert!(setup.faces().state().failed.is_empty());
}

#[test]
fn a_model_that_is_none_is_said_to_be_broken() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.in_tour(1);
    setup.go(&setup.begin().unwrap(), &|_| Err(ModelError::Broken));
    let state = setup.state();
    assert_eq!(
        (state.model, state.problem),
        ("broken", Some("faces_model_broken"))
    );
    assert!(setup.by_itself().is_none());
    // One that cannot be read can be loaded anew too.
    fs::write(setup.faces().model.path(), b"pleyad").unwrap();
    let denied = ModelError::Unreadable(std::io::ErrorKind::PermissionDenied);
    setup.go(&setup.begin().unwrap(), &|_| Err(denied));
    let state = setup.state();
    let wanted = ("broken", Some("faces_model_unreadable"));
    assert_eq!((state.model, state.problem), wanted);
    assert!(setup.faces().model.begin().is_some());
}

#[test]
fn nothing_is_lost_that_comes_as_the_run_ends() {
    let setup = Setup::new();
    let started = setup.begin().unwrap();
    let faces = setup.faces();
    // The run has just seen that nothing is left.
    assert!(setup.begin().is_none());
    assert!(!faces.finish(&started, None));
    assert!(faces.takes_look(&started) && !faces.takes_look(&started));
    assert!(faces.finish(&started, None));
    assert_eq!(setup.state().running, None);
}

#[test]
fn if_one_thread_panics_the_others_end_too() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let photos: Vec<u8> = (1..=20).collect();
    setup.folder("a", &photos);
    let asked = Arc::new(AtomicUsize::new(0));
    let started = setup.begin().unwrap();
    let run = std::panic::AssertUnwindSafe(|| {
        setup.go_telling(&started, 2, &|| {}, &|_| {
            let asked = Arc::clone(&asked);
            played(move |_| {
                if asked.fetch_add(1, Ordering::SeqCst) == 0 {
                    panic!("as wanted");
                }
                Ok(Vec::new())
            })
        });
    });
    assert!(std::panic::catch_unwind(run).is_err());
    assert!(asked.load(Ordering::SeqCst) < 10);
}

#[test]
fn the_model_leaves_the_memory_at_the_end() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2]);
    let (model, opened) = (Arc::new(()), AtomicUsize::new(0));
    setup.go(&setup.begin().unwrap(), &|_| {
        opened.fetch_add(1, Ordering::SeqCst);
        let model = Arc::clone(&model);
        played(move |_| {
            assert_eq!(Arc::strong_count(&model), 2);
            Ok(Vec::new())
        })
    });
    assert_eq!((Arc::strong_count(&model), opened.into_inner()), (1, 1));
}

#[test]
fn a_run_that_panics_is_over() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2, 3]);
    let started = setup.begin().unwrap();
    let asked = Arc::new(AtomicUsize::new(0));
    let run = std::panic::AssertUnwindSafe(|| {
        setup.go(&started, &|_| {
            let asked = Arc::clone(&asked);
            played(move |_| {
                asked.fetch_add(1, Ordering::SeqCst);
                panic!("as wanted")
            })
        });
    });
    assert!(std::panic::catch_unwind(run).is_err());
    assert_eq!(
        (setup.problem(), asked.load(Ordering::SeqCst)),
        (Some("unknown"), 1)
    );
    assert_eq!(setup.search(), [3, 2, 1]);
}

#[test]
fn several_threads_share_the_photos() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let photos: Vec<u8> = (1..=20).collect();
    setup.folder("a", &photos);
    let seen: Arc<Mutex<Vec<(u8, String)>>> = Arc::default();
    let (now, most) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    setup.go_telling(&setup.begin().unwrap(), 3, &|| {}, &|_| {
        let (seen, now, most) = (Arc::clone(&seen), Arc::clone(&now), Arc::clone(&most));
        played(move |photo| {
            most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(30));
            now.fetch_sub(1, Ordering::SeqCst);
            let thread = std::thread::current().name().unwrap().to_owned();
            seen.lock().unwrap().push((photo, thread));
            Ok(vec![face(1)])
        })
    });
    let seen = seen.lock().unwrap();
    let each: HashSet<u8> = seen.iter().map(|(photo, _)| *photo).collect();
    assert_eq!((seen.len(), each.len()), (20, 20));
    assert!(seen.iter().all(|(_, thread)| thread.starts_with("faces-")));
    assert!((2..=3).contains(&most.load(Ordering::SeqCst)));
    assert_eq!(setup.found().len(), 20);
    assert!((1..=8).contains(&threads()));
}

#[test]
fn turned_off_during_the_run_nothing_more_is_kept() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2]);
    let more = setup.during(|| {
        setup.faces().set_on(setup.library(), MINE, false).unwrap();
    });
    assert!(more.is_empty() && setup.found().is_empty());
    let state = setup.state();
    assert_eq!(
        (state.on, state.running, state.problem),
        (false, None, None)
    );
}

#[test]
fn after_a_change_of_the_account_nothing_is_stored() {
    needs_ffmpeg!();
    let (place, _) = Place::signed_in("faces-change");
    let setup = Setup::of(place);
    setup.read_tours();
    assert_eq!(setup.unsearched(), 2);
    let faces = setup.faces();
    faces
        .who
        .lay_over(&setup.accounts, setup.library())
        .unwrap();
    assert!(faces.who(Some(ALEX)).is_some());
    let more = setup.during(|| setup.switch(App::lock));
    assert!(more.is_empty());
    assert!(faces.who(Some(ALEX)).is_none());
    assert!(faces.state().running.is_none());
    let unlock = |app: &App| app.unlock(ALEX, PASSWORD).map(drop);
    setup.switch(unlock);
    assert_eq!((setup.found().len(), setup.unsearched()), (0, 2));
    // Also if the account is open again before the photo is done.
    let more = setup.during(|| {
        setup.switch(App::lock);
        setup.switch(unlock);
    });
    assert!(more.is_empty());
    assert_eq!((setup.found().len(), setup.unsearched()), (0, 2));
    // And if nobody stopped the run.
    setup.folder("a", &[1]);
    let started = setup.begin().unwrap();
    setup.place.app.lock().unwrap();
    let nobody = Setup {
        accounts: accounts_of(&setup.place.app),
        ..setup
    };
    let told = AtomicUsize::new(0);
    let tell = || {
        told.fetch_add(1, Ordering::SeqCst);
    };
    nobody.go_telling(&started, 1, &tell, &|_| panic!("opened"));
    assert_eq!(told.into_inner(), 0);
    fs::remove_dir_all(&nobody.place.dir).unwrap();
}

#[test]
fn it_is_known_anew_who_is_who_now_and_then_and_at_the_end() {
    needs_ffmpeg!();
    let setup = Setup::new();
    setup.folder("a", &[1, 2, 3]);
    let renewed = AtomicUsize::new(0);
    let go = |renew_every| {
        run(&Work {
            app: &setup.place.app,
            accounts: &setup.accounts,
            photos: &setup.place.photos,
            started: &setup.begin().unwrap(),
            threads: 1,
            open: &|_| played(|photo| Ok(vec![face(1); usize::from(photo != 2)])),
            tell: &|| {},
            renew: &|| {
                renewed.fetch_add(1, Ordering::SeqCst);
            },
            renew_every,
        });
        renewed.swap(0, Ordering::SeqCst)
    };
    // One photo has no face.
    assert_eq!(go(Duration::ZERO), 2 + 1);
    setup.folder("b", &[4, 5, 6]);
    assert_eq!(go(WAIT), 1);
}
