//! Adding a person with drawn photos, and a played finder.

use std::cell::Cell;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use core_app::App;
use face_prints::{Area, Face};
use photo_library::{Answer, Standing, Verdict, Whom, print_of};

use super::*;
use crate::account::tests::ALEX;
use crate::books::tests::{PASSWORD, Place, code};
use crate::faces::people::tests::like;
use crate::faces::tests::{Setup, draw, played};
use crate::faces::who_tests::new_face;
use crate::media::ffmpeg_available;

const WAIT: Duration = Duration::from_secs(20);

macro_rules! needs_ffmpeg {
    () => {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}

/// A face at this place from the left, of somebody.
fn face(x: f32, somebody: usize, own: usize) -> Face {
    Face {
        area: Area {
            x,
            y: 0.2,
            w: 0.2,
            h: 0.3,
        },
        width_px: 90,
        score: 0.9,
        print: like(somebody, 0.8, own),
    }
}

/// On photo 1 there are two, on 2 there is nobody, on all others there is one.
fn faces_on(photo: u8) -> Vec<Face> {
    let own = usize::from(photo);
    match photo {
        1 => vec![face(0.6, 1, own), face(0.1, 2, own)],
        2 => Vec::new(),
        _ => vec![face(0.3, 1, own)],
    }
}

fn open(_: &Path) -> Opened {
    played(|photo| Ok(faces_on(photo)))
}

impl Setup {
    fn look_with(
        &self,
        path: &Path,
        open: &dyn Fn(&Path) -> Opened,
    ) -> CommandResult<Vec<FaceView>> {
        let photos = &self.place.photos;
        photos.look(&self.accounts, path, open, &|| {})
    }

    fn look(&self, path: &Path) -> CommandResult<Vec<FaceView>> {
        self.look_with(path, &open)
    }

    fn refused(&self, path: &Path) -> &'static str {
        code(self.look(path).map(drop))
    }

    fn add(&self, name: &str, chosen: &[(&Path, usize)]) -> CommandResult<Uuid> {
        let chosen = chosen.iter().map(|(path, index)| Chosen {
            path: path.to_path_buf(),
            index: *index,
        });
        let chosen: Vec<Chosen> = chosen.collect();
        let photos = &self.place.photos;
        photos.add_person(&self.accounts, name, &chosen)
    }

    /// Has the background search find the same as [`open`].
    fn search_all(&self) {
        self.search_with(|photo| Ok(faces_on(photo)));
    }
}

#[test]
fn a_person_is_added_with_photos_from_anywhere_and_found_then() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let (first, second) = (draw(there.path(), 1), draw(there.path(), 3));
    let read = || [&first, &second].map(|file| fs::read(file).unwrap());
    let before = read();
    // Somebody like her is on a photo of a folder.
    setup.folder("a", &[4]);
    setup.search_all();
    setup.renew();

    let seen = setup.look(&first).unwrap();
    let places: Vec<_> = seen.iter().map(|face| (face.index, face.area[0])).collect();
    assert_eq!(places, [(0, 0.6), (1, 0.1)]);
    let picture = seen[1].picture.strip_prefix("data:image/jpeg;base64,");
    let picture = STANDARD.decode(picture.unwrap()).unwrap();
    assert!(image::load_from_memory(&picture).unwrap().to_rgb8().width() > 9);
    assert_eq!(setup.look(&second).unwrap().len(), 1);
    // Nothing is stored before the user says so.
    assert_eq!(setup.found().len(), 1);

    let emma = setup.add(" Emma ", &[(&first, 0), (&second, 0)]).unwrap();
    setup.renew();
    let who = setup.who();
    assert_eq!((who.faces.len(), who.people.named.len()), (3, 3));
    assert!(who.people.named.values().all(|named| named.person == emma));
    let count = |standing| {
        let named = who.people.named.values();
        named.filter(|named| named.standing == standing).count()
    };
    assert_eq!((count(Standing::Confirmed), count(Standing::Sure)), (2, 1));
    let library = setup.library();
    let kept = library
        .faces_with(None, &print_of(&first).unwrap())
        .unwrap();
    assert_eq!((kept.len(), kept[0].area[0]), (1, 0.6));
    assert!(library.face_picture(None, kept[0].id).unwrap().is_some());
    // The photos are as they were, and nothing is left in memory.
    assert_eq!(read(), before);
    assert_eq!(fs::read_dir(there.path()).unwrap().count(), 2);
    assert_eq!(code(setup.add("Emma", &[(&first, 0)])), "look_again");
}

#[test]
fn a_photo_that_base_knows_has_no_second_face() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let folder = setup.folder("a", &[1]);
    setup.search_all();
    let before = setup.found();
    assert_eq!(before.len(), 2);
    let elsewhere = tempfile::tempdir().unwrap();
    let copy = elsewhere.path().join("copy.jpg");
    fs::copy(draw(&folder, 1), &copy).unwrap();
    setup.look(&copy).unwrap();
    let emma = setup.add("Emma", &[(&copy, 1)]).unwrap();
    assert_eq!(setup.found().len(), 2);
    let said = setup.library().verdicts(None).unwrap();
    let left = before.iter().find(|face| face.area[0] < 0.2).unwrap();
    assert_eq!(said.len(), 1);
    assert_eq!(said[&left.id], [Verdict::Is(emma)]);
}

#[test]
fn what_is_no_photo_with_a_face_is_told() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let path = |name: &str| there.path().join(name);
    assert_eq!(setup.refused(&draw(there.path(), 2)), "no_face");
    fs::write(path("text.jpg"), "no picture").unwrap();
    assert_eq!(setup.refused(&path("text.jpg")), "no_picture");
    fs::write(path("half.jpg"), [0xFF, 0xD8, 0xFF, 0]).unwrap();
    assert_eq!(setup.refused(&path("half.jpg")), "no_picture");
    assert_eq!(setup.refused(&path("gone.jpg")), "file_away");
    assert_eq!(setup.refused(there.path()), "no_picture");
    // It has no end.
    assert_eq!(setup.refused(Path::new("/dev/zero")), "no_picture");
    let large = fs::File::create(path("large.jpg")).unwrap();
    large.set_len(MOST_BYTES + 1).unwrap();
    assert_eq!(setup.refused(&path("large.jpg")), "photo_large");
    // Whatever its name is.
    fs::rename(draw(there.path(), 3), path("-i.txt")).unwrap();
    assert_eq!(setup.look(&path("-i.txt")).unwrap().len(), 1);
}

#[test]
fn without_the_model_or_the_search_nothing_is_looked_at() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photo = draw(there.path(), 3);
    let told = Cell::new(0);
    let tell = || told.set(told.get() + 1);
    let look = |open: &dyn Fn(&Path) -> Opened| {
        let photos = &setup.place.photos;
        code(photos.look(&setup.accounts, &photo, open, &tell).map(drop))
    };
    assert_eq!(look(&|_| Err(ModelError::Failed)), "faces_failed");
    let failing = |_: &Path| played(|_| Err(ModelError::Failed));
    assert_eq!(look(&failing), "faces_failed");
    assert_eq!(told.get(), 0);
    assert_eq!(look(&|_| Err(ModelError::Broken)), "faces_model_broken");
    // The page has to offer that.
    assert_eq!(told.get(), 1);
    // It can be loaded anew.
    let never = |_: &Path| panic!("opened");
    assert_eq!(look(&never), "faces_model_broken");
    let faces = setup.faces();
    fs::remove_file(faces.model.path()).unwrap();
    assert_eq!(look(&never), "faces_model_missing");
    faces.set_on(setup.library(), setup.scope(), false).unwrap();
    assert_eq!(look(&never), "faces_off");
}

#[test]
fn nobody_is_added_unless_all_is_well() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photos = [3, 4].map(|photo| draw(there.path(), photo));
    let [a, b] = photos.each_ref().map(PathBuf::as_path);
    let add = |name, chosen: &[_]| code(setup.add(name, chosen));
    assert_eq!(add("Emma", &[]), "not_found");
    setup.look(a).unwrap();
    assert_eq!(add("Emma", &[(a, 0), (b, 0)]), "look_again");
    assert_eq!(add("Emma", &[(a, 1)]), "look_again");
    assert_eq!(add("  ", &[(a, 0)]), "person_name");
    assert_eq!(add("Emma", &[(a, 0); MOST_CHOSEN + 1]), "too_many_photos");
    let faces = setup.faces();
    let set_on = |on| faces.set_on(setup.library(), setup.scope(), on).unwrap();
    set_on(false);
    assert_eq!(add("Emma", &[(a, 0)]), "faces_off");
    set_on(true);
    assert!(setup.library().persons(None).unwrap().is_empty());
    assert!(setup.found().is_empty());
    // None of that forgot what was looked at.
    setup.add("Emma", &[(a, 0), (a, 0)]).unwrap();
    assert_eq!(setup.found().len(), 1);
}

#[test]
fn the_face_that_was_seen_counts_though_the_file_changed() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photo = draw(there.path(), 3);
    let content = print_of(&photo).unwrap();
    setup.look(&photo).unwrap();
    fs::rename(draw(there.path(), 1), &photo).unwrap();
    setup.add("Emma", &[(&photo, 0)]).unwrap();
    let found = setup.found();
    assert_eq!((found.len(), found[0].photo), (1, content));
    // Looked at again it is what the file is now.
    setup.look(&photo).unwrap();
    fs::rename(draw(there.path(), 3), &photo).unwrap();
    setup.look(&photo).unwrap();
    assert_eq!(setup.faces().adding.seen().photos.len(), 1);
    assert_eq!(code(setup.add("Emma", &[(&photo, 1)])), "look_again");
}

#[test]
fn a_photo_that_changes_while_it_is_looked_at_does_not_count() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photo = draw(there.path(), 3);
    let seen = setup.look_with(&photo, &|_| {
        let photo = photo.clone();
        played(move |number| {
            fs::write(&photo, "another").unwrap();
            Ok(faces_on(number))
        })
    });
    assert_eq!(code(seen.map(drop)), "file_away");
    assert_eq!(code(setup.add("Emma", &[(&photo, 0)])), "look_again");
}

#[test]
fn one_photo_is_looked_at_after_the_other_with_one_model() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photos = [3, 4, 5].map(|photo| draw(there.path(), photo));
    let (model, opened) = (Arc::new(()), AtomicUsize::new(0));
    let is_busy = Arc::new(AtomicBool::new(false));
    let slow = |_: &Path| {
        opened.fetch_add(1, Ordering::SeqCst);
        let (model, is_busy) = (Arc::clone(&model), Arc::clone(&is_busy));
        played(move |photo| {
            let _model = &model;
            assert!(!is_busy.swap(true, Ordering::SeqCst));
            std::thread::sleep(Duration::from_millis(50));
            is_busy.store(false, Ordering::SeqCst);
            Ok(faces_on(photo))
        })
    };
    // `Fn(&Path)` that several threads call.
    let slow: &(dyn Fn(&Path) -> Opened + Sync) = &slow;
    let adding = &setup.faces().adding;
    std::thread::scope(|threads| {
        // Nobody begins before all of them wait.
        let _turn = adding.model.lock().unwrap();
        let setup = &setup;
        for photo in &photos {
            threads.spawn(move || {
                let seen = setup.look_with(photo, &|file| slow(file));
                assert_eq!(seen.unwrap().len(), 1);
            });
        }
        let until = Instant::now() + WAIT;
        while adding.wanted.load(Ordering::SeqCst) < 3 {
            assert!(Instant::now() < until);
            std::thread::sleep(Duration::from_millis(5));
        }
    });
    // It left the memory.
    assert_eq!((opened.into_inner(), Arc::strong_count(&model)), (1, 1));
    assert_eq!(adding.seen().photos.len(), 3);
}

#[test]
fn only_the_last_photos_are_kept_in_memory() {
    let setup = Setup::new();
    let adding = &setup.faces().adding;
    for n in 0..MOST_SEEN + 5 {
        adding.seen().keep(Looked {
            owner: None,
            path: PathBuf::from(format!("/{n}")),
            content: [0; 32],
            faces: Vec::new(),
        });
    }
    assert_eq!(adding.seen().photos.len(), MOST_SEEN);
    assert_eq!(adding.seen().photos[0].path, Path::new("/5"));
    adding.forget();
    assert!(adding.seen().photos.is_empty());
}

#[test]
fn another_account_ends_all_that_was_begun() {
    needs_ffmpeg!();
    let (place, _) = Place::signed_in("people-add");
    let setup = Setup::of(place);
    let there = tempfile::tempdir().unwrap();
    let photo = draw(there.path(), 3);
    let unlock = |app: &App| app.unlock(ALEX, PASSWORD).map(drop);
    // Also if it is open again before the photo is done.
    for is_back in [true, false] {
        let (reached, is_there) = mpsc::channel();
        let (go_on, may_go_on) = mpsc::channel::<()>();
        let ends = Mutex::new(Some((reached, may_go_on)));
        let seen = std::thread::scope(|threads| {
            let look = threads.spawn(|| {
                let seen = setup.look_with(&photo, &|_| {
                    let (reached, may_go_on) = ends.lock().unwrap().take().unwrap();
                    let may_go_on = Mutex::new(may_go_on);
                    played(move |photo| {
                        reached.send(()).unwrap();
                        let _ = may_go_on.lock().unwrap().recv_timeout(WAIT);
                        Ok(faces_on(photo))
                    })
                });
                code(seen.map(drop))
            });
            is_there.recv_timeout(WAIT).unwrap();
            // It does not wait for the photo.
            setup.switch(App::lock);
            if is_back {
                setup.switch(unlock);
            }
            drop(go_on);
            look.join().unwrap()
        });
        assert_eq!(seen, "busy");
        assert!(setup.faces().adding.seen().photos.is_empty());
        if !is_back {
            assert_eq!(setup.refused(&photo), "not_signed_in");
            setup.switch(unlock);
        }
    }
    setup.look(&photo).unwrap();
    setup.switch(App::lock);
    let add = || code(setup.add("Emma", &[(&photo, 0)]));
    assert_eq!(add(), "not_signed_in");
    setup.switch(unlock);
    assert_eq!(add(), "look_again");
    assert!(setup.found().is_empty());
    fs::remove_dir_all(&setup.place.dir).unwrap();
}

#[test]
fn a_dialog_that_ends_leaves_nothing() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photo = draw(there.path(), 3);
    setup.look(&photo).unwrap();
    setup.faces().adding.forget();
    assert_eq!(code(setup.add("Emma", &[(&photo, 0)])), "look_again");
    let seen = setup.look_with(&photo, &|file| {
        setup.faces().adding.forget();
        open(file)
    });
    assert_eq!(code(seen.map(drop)), "busy");
}

#[test]
fn who_was_added_can_be_taken_back() {
    needs_ffmpeg!();
    let setup = Setup::new();
    let there = tempfile::tempdir().unwrap();
    let photo = draw(there.path(), 3);
    setup.look(&photo).unwrap();
    let kept = setup.library().add_face(None, &[9; 32], &new_face(1, 0.1));
    let kept = kept.unwrap();
    let said = Answer {
        whom: Whom::Named("Emma"),
        faces: &[kept],
        others: &[],
        instead_of: None,
    };
    let photos = &setup.place.photos;
    photos.answer(&setup.accounts, &said).unwrap();
    let before = setup.library().verdicts(None).unwrap();
    let oma = setup.add("Oma", &[(&photo, 0)]).unwrap();
    let library = setup.library();
    let content = print_of(&photo).unwrap();
    let added = library.faces_with(None, &content).unwrap()[0].id;
    let picture = library.face_picture(None, added).unwrap().unwrap();
    assert_eq!(library.verdicts(None).unwrap()[&added], [Verdict::Is(oma)]);
    photos.take_back(&setup.accounts).unwrap();
    // Nothing is left of it, and the answer before it stays.
    assert_eq!(library.verdicts(None).unwrap(), before);
    assert_eq!(library.persons(None).unwrap().len(), 1);
    assert_eq!(setup.found().len(), 1);
    assert!(!picture.exists());
    assert_eq!(code(photos.take_back(&setup.accounts)), "not_found");
}
