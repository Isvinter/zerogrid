//! Runs over drawn photos, with a played finder: how red a photo is says which it is.

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::AtomicUsize;
use std::sync::mpsc;

use core_app::App;
use core_storage::Scope;
use face_prints::{Area, DIM, Face, FaceFinder, ModelError, Print};
use image::{Rgb, RgbImage};
use photo_library::{FacePlace, Library};
use serde_json::json;

use super::job::{Opened, Work, run};
use super::*;
use crate::account::tests::ALEX;
use crate::account::{Accounts, switch_with_books};
use crate::books::tests::{PASSWORD, Place, code, json_of};
use crate::library::Photos;
use crate::library::tests::{Folders, accounts_of, add_and_read, read_all};
use crate::media::ffmpeg_available;
use crate::model_download::Known;
use crate::photo_labels::read_tours;

pub(super) const MINE: Scope = Scope::Unowned;
const WAIT: Duration = Duration::from_secs(20);
const MODEL: &[u8] = b"played";

macro_rules! needs_ffmpeg {
    () => {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}

mod ends;
mod search;

/// An invented print: all of its length in one number.
pub(crate) fn print(seed: usize) -> Print {
    let mut bytes = [0; 2 * DIM];
    bytes[2 * seed..2 * seed + 2].copy_from_slice(&i16::MAX.to_le_bytes());
    Print::from_bytes(&bytes).unwrap()
}

/// Works out who is who, as Base does in the background.
pub(crate) fn renew(place: &Place, accounts: &Accounts) {
    let (library, zone) = (place.photos.library().unwrap(), jiff::tz::TimeZone::UTC);
    let who = &place.photos.faces.who;
    who.renew(&place.app, accounts, library, &zone).unwrap();
}

/// What is done at once after the user said something.
pub(crate) fn lay_over(place: &Place, accounts: &Accounts) {
    let library = place.photos.library().unwrap();
    place.photos.faces.who.lay_over(accounts, library).unwrap();
}

pub(super) type Answer = Result<Vec<Face>, ModelError>;

/// Hears which photo it is.
struct Played<F>(F);

impl<F: Fn(u8) -> Answer + Send + Sync> FaceFinder for Played<F> {
    fn faces(&self, photo: &RgbImage) -> Answer {
        (self.0)((photo.get_pixel(9, 9)[0] + 5) / 10)
    }
}

pub(super) fn played(answer: impl Fn(u8) -> Answer + Send + Sync + 'static) -> Opened {
    Ok(Box::new(Played(answer)))
}

pub(super) fn face(seed: usize) -> Face {
    Face {
        area: Area {
            x: 0.2,
            y: 0.2,
            w: 0.5,
            h: 0.5,
        },
        width_px: 80,
        score: 0.9,
        print: print(seed),
    }
}

fn known() -> Known {
    crate::model_download::tests::known(MODEL)
}

/// The search is on and the model there; one thread, unless something else is said.
pub(super) struct Setup {
    pub place: Place,
    pub accounts: Accounts,
    folders: Folders,
}

impl Setup {
    /// Without photos.
    pub fn new() -> Setup {
        let place = Place::new();
        for (photo, _) in place.app.tour_photos().unwrap().photos {
            crate::media::delete_photo(&place.app, photo.media).unwrap();
        }
        Setup::of(place)
    }

    pub fn of(mut place: Place) -> Setup {
        fs::create_dir_all(place.dir.join("models")).unwrap();
        fs::write(place.dir.join("models/auraface-v1.onnx"), MODEL).unwrap();
        let accounts = accounts_of(&place.app);
        reopen(&mut place);
        let setup = Setup {
            accounts,
            folders: Folders::new(),
            place,
        };
        setup
            .faces()
            .set_on(setup.library(), setup.scope(), true)
            .unwrap();
        setup
    }

    pub fn faces(&self) -> &Faces {
        &self.place.photos.faces
    }

    pub fn library(&self) -> &Library {
        self.place.photos.library().unwrap()
    }

    pub fn scope(&self) -> Scope {
        self.accounts.scope()
    }

    fn owner(&self) -> Owner {
        owner_of(self.scope()).unwrap()
    }

    /// A folder with photos of these numbers, 1 to 20, each a day newer than the one
    /// before, that was read.
    pub fn folder(&self, name: &str, photos: &[u8]) -> PathBuf {
        let path = self.folders.with(name, &[]);
        for photo in photos {
            draw(&path, *photo);
        }
        add_and_read(&self.place, &self.accounts, &path);
        path
    }

    /// A photo with this number in the tour, which was read.
    pub fn in_tour(&self, photo: u8) -> uuid::Uuid {
        let dir = tempfile::tempdir().unwrap();
        let file = draw(dir.path(), photo);
        let place = &self.place;
        let added = place.app.add_photo_file(place.tour, &file, 0).unwrap();
        self.read_tours();
        added.record.id
    }

    pub fn read_tours(&self) {
        read_tours(&self.place.app, &self.accounts, &self.place.photos);
    }

    pub fn begin(&self) -> Option<Started> {
        self.faces().begin(self.library(), self.scope()).unwrap()
    }

    fn by_itself(&self) -> Option<Started> {
        let begun = self.faces().begin_by_itself(self.library(), self.scope());
        begun.unwrap()
    }

    pub fn state(&self) -> FacesState {
        self.faces().told(self.library(), self.scope()).unwrap()
    }

    fn problem(&self) -> Option<Code> {
        let state = self.state();
        assert_eq!(state.running, None);
        state.problem
    }

    /// Runs what was started.
    fn go(&self, started: &Started, open: &(dyn Fn(&Path) -> Opened + Sync)) {
        self.go_telling(started, 1, &|| {}, open);
    }

    fn go_telling(
        &self,
        started: &Started,
        threads: usize,
        tell: &(dyn Fn() + Sync),
        open: &(dyn Fn(&Path) -> Opened + Sync),
    ) {
        run(&Work {
            app: &self.place.app,
            accounts: &self.accounts,
            photos: &self.place.photos,
            started,
            threads,
            open,
            tell,
            renew: &|| {},
            renew_every: WAIT,
        });
    }

    /// Searches with a face on every photo; returns which were looked at, in their
    /// order.
    pub fn search(&self) -> Vec<u8> {
        self.search_with(|_| Ok(vec![face(1)]))
    }

    pub fn search_with(&self, answer: impl Fn(u8) -> Answer + Send + Sync + 'static) -> Vec<u8> {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let answer = Arc::new(answer);
        self.go(&self.begin().unwrap(), &|_| {
            let (seen, answer) = (Arc::clone(&seen), Arc::clone(&answer));
            played(move |photo| {
                seen.lock().unwrap().push(photo);
                answer(photo)
            })
        });
        std::mem::take(&mut *seen.lock().unwrap())
    }

    pub fn found(&self) -> Vec<FacePlace> {
        self.library().face_places(self.owner()).unwrap()
    }

    fn unsearched(&self) -> usize {
        self.library()
            .unsearched(self.owner(), VERSION)
            .unwrap()
            .len()
    }

    /// Has `during` done while the first photo is searched, and nothing before that
    /// is over. Returns which photos were looked at after it.
    pub fn during(&self, during: impl FnOnce()) -> Vec<u8> {
        let started = self.begin().unwrap();
        let (tell, seen) = mpsc::channel();
        let (go_on, may_go_on) = mpsc::channel::<()>();
        let may_go_on = Mutex::new(may_go_on);
        let finder = Mutex::new(Some(played(move |photo| {
            tell.send(photo).unwrap();
            let _ = may_go_on.lock().unwrap().recv_timeout(WAIT);
            Ok(vec![face(1)])
        })));
        std::thread::scope(|threads| {
            let run =
                threads.spawn(|| self.go(&started, &|_| finder.lock().unwrap().take().unwrap()));
            seen.recv_timeout(WAIT).unwrap();
            during();
            drop(go_on);
            run.join().unwrap();
        });
        seen.try_iter().collect()
    }

    pub fn switch(&self, change: impl FnOnce(&App) -> Result<(), core_app::AppError>) {
        let place = &self.place;
        let (books, labels, photos) = (&place.books, &place.labels, &place.photos);
        // It is not kept waiting by the search.
        let wait = Duration::ZERO;
        let (done, changed) = switch_with_books(
            &self.accounts,
            &place.app,
            books,
            labels,
            photos,
            wait,
            change,
        );
        assert!(done.is_ok() && changed);
    }
}

/// As after a new start of Base, with the model of the tests.
fn reopen(place: &mut Place) {
    // The old one first: there must be only one.
    place.photos = Photos::open(&place.dir.join("nowhere"));
    place.photos = Photos::open(&place.dir);
    let model = ModelFile::with(&place.dir, known(), Duration::from_secs(1));
    place.photos.faces = Faces::with(model);
}

pub(super) fn draw(dir: &Path, photo: u8) -> PathBuf {
    let path = dir.join(format!("IMG-202405{photo:02}-WA0001.jpg"));
    let drawn = RgbImage::from_pixel(64, 48, Rgb([photo * 10, 0, 0]));
    drawn.save(&path).unwrap();
    path
}

fn progress(done: usize, total: usize) -> Option<Progress> {
    Some(Progress { done, total })
}

#[test]
fn nothing_is_searched_unless_it_is_wanted_and_can_be() {
    let setup = Setup::new();
    let (faces, library) = (setup.faces(), setup.library());
    let begin = || code(faces.begin(library, MINE).map(drop));
    faces.set_on(library, MINE, false).unwrap();
    assert!(setup.by_itself().is_none());
    assert_eq!(begin(), "faces_off");
    faces.set_on(library, MINE, true).unwrap();
    fs::write(faces.model.path(), "half").unwrap();
    assert!(setup.by_itself().is_none());
    assert_eq!(
        (begin(), setup.state().model),
        ("faces_model_broken", "broken")
    );
    fs::remove_file(faces.model.path()).unwrap();
    assert!(setup.by_itself().is_none());
    assert_eq!(
        (begin(), setup.state().model),
        ("faces_model_missing", "missing")
    );
    assert_eq!(setup.state().running, None);
    fs::write(faces.model.path(), MODEL).unwrap();
    assert!(setup.by_itself().is_some());
    let nobody = faces.begin(library, Scope::Nobody);
    assert_eq!(code(nobody.map(drop)), "not_signed_in");
}

#[test]
fn the_page_sees_all_of_the_state() {
    let setup = Setup::new();
    let wanted = json!({
        "model": "ready", "fraction": null, "on": true, "paused": false,
        "running": null, "open": 0, "problem": null,
    });
    assert_eq!(json_of(setup.state()), wanted);
    let _started = setup.begin();
    let _loading = {
        fs::remove_file(setup.faces().model.path()).unwrap();
        setup.faces().model.begin()
    };
    let state = json_of(setup.state());
    assert_eq!(state["running"], json!({ "done": 0, "total": 0 }));
    assert_eq!(
        (&state["model"], &state["fraction"]),
        (&json!("loading"), &json!(0.0))
    );
    // Only its owner sees the run.
    let other = setup
        .faces()
        .told(setup.library(), Scope::Owner(ALEX))
        .unwrap();
    assert_eq!((other.running, other.on), (None, false));
}
