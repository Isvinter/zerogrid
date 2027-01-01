use std::os::unix::fs::PermissionsExt;
use std::time::Duration;

use core_app::{App, AppListener, MediaInput, MediaKind, MediaSource, RecordingStatus};
use core_book::{Amount, PHOTOS, Spread, Why};
use core_location::{Fix, SourceStatus};
use serde_json::{Value, json};

use super::commands::check;
use super::forms::wanted_maps;
use super::*;
use crate::account::tests::{ALEX, with_account};
use crate::account::{Accounts, Belongings, Viewer, remove_account, switch_with_books};
use crate::book_job::{self, Work};
use crate::calendars::Calendars;
use crate::library::Photos;
use crate::media::ffmpeg_available;
use crate::media::tests::fixture;
use crate::pdf_file::Target;
use crate::photo_labels::PhotoLabels;
use crate::reviews::Reviews;
use crate::whisper::{self, WhisperConfig};

pub(crate) const KIM: Scope = Scope::Owner(Uuid::from_u128(0xb2));
pub(crate) const PASSWORD: &str = "correct horse battery";
const NAME: &str = "Rund um den See";
pub(crate) const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk>
    <name>Rund um den See</name><type>hiking</type><trkseg>
    <trkpt lat="10.0" lon="20.0"><ele>500</ele><time>2027-01-15T08:00:00Z</time></trkpt>
    <trkpt lat="10.02" lon="20.0"><ele>600</ele><time>2027-01-15T09:00:00Z</time></trkpt>
    </trkseg></trk></gpx>"#;

pub(crate) struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// Base without a window: a tour with two photos.
pub(crate) struct Place {
    /// Kept for as long as the test runs.
    _temp: Option<tempfile::TempDir>,
    pub dir: PathBuf,
    pub app: App,
    pub books: Books,
    pub calendars: Calendars,
    pub reviews: Reviews,
    pub labels: PhotoLabels,
    pub photos: Photos,
    pub tour: Uuid,
}

/// How a run goes.
pub(crate) struct How<'a> {
    pub models: Option<&'a ModelSettings>,
    pub speech: Option<PathBuf>,
    /// Hears each step, before the next.
    pub tell: &'a (dyn Fn(&Place, &'static str, usize, usize) + Sync),
}

pub(crate) const PLAIN: How = How {
    models: None,
    speech: None,
    tell: &|_, _, _, _| {},
};

impl Place {
    pub fn new() -> Place {
        let temp = tempfile::tempdir().unwrap();
        let dir = temp.path().to_owned();
        let app = App::open(&dir.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
        Place::of(app, dir, Some(temp))
    }

    /// With the account of ALEX open; whoever makes it removes its folder.
    pub fn signed_in(name: &str) -> (Place, Accounts) {
        let (app, dir) = with_account(name, PASSWORD);
        app.unlock(ALEX, PASSWORD).unwrap();
        let viewer = Arc::new(Viewer::new());
        viewer.refresh(&app);
        (Place::of(app, dir, None), Accounts::new(viewer))
    }

    fn of(app: App, dir: PathBuf, temp: Option<tempfile::TempDir>) -> Place {
        let tour = app.import_gpx(GPX, None).unwrap()[0].id;
        for name in ["a.jpg", "b.jpg"] {
            app.add_photo_file(tour, &fixture(name), 0).unwrap();
        }
        let mut books = Books::new(&dir);
        books.rest_after_text(Duration::ZERO);
        Place {
            calendars: Calendars::new(&dir, books.making().clone()),
            reviews: Reviews::new(&dir, books.making().clone()),
            books,
            labels: PhotoLabels::default(),
            photos: Photos::open(&dir),
            _temp: temp,
            dir,
            app,
            tour,
        }
    }

    pub fn belongings(&self) -> Belongings<'_> {
        Belongings {
            books: &self.books,
            calendars: &self.calendars,
            reviews: &self.reviews,
            labels: &self.labels,
            photos: &self.photos,
        }
    }

    pub fn order(&self) -> Order {
        Order {
            tours: vec![self.tour],
            other_days: true,
            amount: Amount::Normal,
            title: None,
        }
    }

    pub fn begin(&self, scope: Scope) -> Started {
        self.books.begin(scope, self.order()).unwrap()
    }

    /// As the thread of a book does it.
    pub fn run(&self, started: &Started, how: &How) {
        self.with_work(started, how, book_job::run);
    }

    pub fn with_work(&self, started: &Started, how: &How, run: impl FnOnce(&Work)) {
        let config = WhisperConfig {
            program: how.speech.clone(),
            model: self.dir.join("model.bin"),
            language: "de".into(),
        };
        std::fs::write(&config.model, b"").unwrap();
        run(&Work {
            app: &self.app,
            store: &self.books.store,
            book: started.book,
            stop: &started.stop,
            transcribe: &|tour, note| whisper::transcribe_if_empty(&self.app, tour, note, &config),
            models: how.models,
            tell: &|stage, done, total| {
                self.books.progress(stage, done, total);
                (how.tell)(self, stage, done, total);
            },
        });
        self.books.end();
    }

    pub fn made(&self, scope: Scope) -> Uuid {
        let started = self.begin(scope);
        self.run(&started, &PLAIN);
        assert_eq!(self.stage(started.book), Progress::Finished);
        started.book
    }

    pub fn stage(&self, book: Uuid) -> Progress {
        self.books.store.state(book).unwrap().stage
    }

    pub fn remarks(&self, book: Uuid) -> Vec<String> {
        self.books.store.state(book).unwrap().remarks
    }

    pub fn add_voice(&self) -> Uuid {
        let file = format!("media/{}.m4a", Uuid::now_v7());
        std::fs::copy(fixture("voice.m4a"), self.dir.join(&file)).unwrap();
        let voice = MediaInput {
            kind: MediaKind::Voice,
            source: MediaSource::Spoken,
            file: Some(file),
            text: None,
            time_ms: None,
            lat: None,
            lon: None,
        };
        let added = self.app.add_track_media(self.tour, None, voice);
        added.unwrap().record.id
    }

    fn listed(&self, scope: Scope) -> Vec<Uuid> {
        let overview = self.books.overview(scope);
        overview.books.iter().map(|book| book.id).collect()
    }
}

pub(crate) fn json_of(value: impl Serialize) -> Value {
    serde_json::to_value(value).unwrap()
}

pub(crate) fn code<T: std::fmt::Debug>(result: CommandResult<T>) -> &'static str {
    result.unwrap_err().code
}

#[test]
fn only_one_book_at_a_time() {
    let place = Place::new();
    let first = place.begin(Scope::Unowned);
    assert_eq!(
        code(place.books.begin(Scope::Unowned, place.order())),
        "book_busy"
    );
    // No folder is left of the refused one.
    assert_eq!(place.listed(Scope::Unowned), [first.book]);
    assert_eq!(
        code(place.books.begin_again(Scope::Unowned, first.book)),
        "book_busy"
    );
    assert_eq!(
        code(place.books.delete(Scope::Unowned, first.book)),
        "book_busy"
    );
    place.books.end();
    place.begin(Scope::Unowned);
    place.books.delete(Scope::Unowned, first.book).unwrap();
    assert_eq!(place.listed(Scope::Unowned).len(), 1);
}

#[test]
fn only_its_owner_hears_of_the_book_that_is_made() {
    let place = Place::new();
    let started = place.begin(Scope::Owner(ALEX));
    place.books.progress("judge", 3, 24);
    assert_eq!(
        json_of(place.books.overview(Scope::Owner(ALEX)).running),
        json!({"book": started.book, "stage": "judge", "done": 3, "total": 24})
    );
    for scope in [KIM, Scope::Unowned, Scope::Nobody] {
        assert_eq!(place.books.overview(scope).running, None);
        assert!(place.listed(scope).is_empty());
        let _ = place.books.cancel(scope);
    }
    assert!(!started.stop.load(Ordering::SeqCst));
    assert_eq!(code(place.books.begin(KIM, place.order())), "book_busy");
    place.books.cancel(Scope::Owner(ALEX)).unwrap();
    assert!(started.stop.load(Ordering::SeqCst));
}

#[test]
fn with_nobody_signed_in_there_is_nothing() {
    let place = Place::new();
    let id = place.begin(Scope::Unowned).book;
    place.books.end();
    let books = &place.books;
    assert_eq!(books.count(Scope::Unowned), 1);
    assert_eq!(books.count(Scope::Nobody), 0);
    let nobody = Scope::Nobody;
    assert_eq!(code(books.begin(nobody, place.order())), "not_signed_in");
    assert_eq!(code(books.open(nobody, id)), "not_signed_in");
    assert_eq!(code(books.delete(nobody, id)), "not_signed_in");
    // Another account learns nothing of it.
    assert_eq!(code(books.open(KIM, id)), "not_found");
    assert_eq!(code(books.begin_again(KIM, id)), "not_found");
    assert_eq!(code(books.set_map(KIM, id, 0, None, b"")), "not_found");
    assert_eq!(
        code(books.save_pdf(KIM, id, false, Path::new("/x.pdf"))),
        "not_found"
    );
    assert_eq!(code(books.delete(KIM, id)), "not_found");
}

#[test]
fn a_change_of_the_account_stops_the_book() {
    if !ffmpeg_available() {
        return;
    }
    let (place, accounts) = Place::signed_in("books-lock");
    let mine = accounts.scope();
    let started = place.begin(mine);
    let lock = |place: &Place, stage: &str, done: usize, _| {
        // Just before the tours are read, which are not there any more then.
        if (stage, done) == ("photos", 0) {
            let wait = Duration::from_secs(1);
            let (locked, changed) =
                switch_with_books(&accounts, &place.app, place.belongings(), wait, App::lock);
            assert!(locked.is_ok() && changed);
        }
    };
    place.run(
        &started,
        &How {
            tell: &lock,
            ..PLAIN
        },
    );
    assert_eq!(
        place.stage(started.book),
        Progress::Unfinished(Why::Stopped)
    );
    assert_eq!(accounts.scope(), Scope::Nobody);
    assert!(place.remarks(started.book).is_empty());
    assert!(place.listed(accounts.scope()).is_empty() && place.listed(KIM).is_empty());
    // Back again, it goes on.
    let unlock = |app: &App| app.unlock(ALEX, PASSWORD);
    let wait = Duration::from_secs(1);
    switch_with_books(&accounts, &place.app, place.belongings(), wait, unlock)
        .0
        .unwrap();
    let again = place.books.begin_again(mine, started.book).unwrap();
    place.run(&again, &PLAIN);
    assert_eq!(place.stage(started.book), Progress::Finished);
    std::fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn signing_in_takes_the_books_without_an_account_over() {
    let (place, _) = Place::signed_in("books-claim");
    let book = place.begin(Scope::Unowned).book;
    place.books.end();
    place.app.lock().unwrap();
    let viewer = Arc::new(Viewer::new());
    viewer.refresh(&place.app);
    let accounts = Accounts::new(viewer);
    let unlock = |app: &App| app.unlock(ALEX, PASSWORD);
    let wait = Duration::from_secs(1);
    switch_with_books(&accounts, &place.app, place.belongings(), wait, unlock)
        .0
        .unwrap();
    assert_eq!(place.listed(Scope::Owner(ALEX)), [book]);
    assert!(place.listed(Scope::Unowned).is_empty());
    std::fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn removing_the_account_removes_its_books() {
    let (place, accounts) = Place::signed_in("books-remove");
    let mine = place.begin(accounts.scope());
    let folder = place.books.store.folder(mine.book);
    place.books.end();
    let other = place.begin(KIM).book;
    place.books.end();
    let running = place.books.begin_again(accounts.scope(), mine.book);
    let remove = |password: &str| {
        let wait = Duration::from_secs(1);
        let remove = |app: &App| remove_account(app, place.belongings(), password);
        let user = switch_with_books(&accounts, &place.app, place.belongings(), wait, remove)
            .0?
            .user;
        place.books.forget(user)
    };
    assert_eq!(code(remove("wrong horse battery")), "wrong_password");
    assert!(folder.exists());
    remove(PASSWORD).unwrap();
    assert!(!folder.exists());
    assert!(place.books.store.folder(other).exists());
    // The run goes on for a moment, and brings nothing back.
    let running = running.unwrap();
    running.stop.store(false, Ordering::SeqCst);
    place.run(&running, &PLAIN);
    assert!(!folder.exists());

    // Should that fail, it is told, as nobody could see them any more.
    let books = place.dir.join("books");
    std::fs::remove_dir_all(&books).unwrap();
    std::fs::write(&books, b"x").unwrap();
    assert_eq!(code(place.books.forget(ALEX)), "books_left");
    std::fs::remove_dir_all(&place.dir).unwrap();
}

#[test]
fn deleting_the_tour_keeps_the_book() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    crate::media::delete_tour(&place.app, place.tour).unwrap();
    assert!(place.books.store.book(id).is_ok());
    let pdf = tempfile::tempdir().unwrap();
    let saved = place
        .books
        .save_pdf(Scope::Unowned, id, true, &pdf.path().join("buch.pdf"));
    assert_eq!(saved.unwrap().pages % 2, 0);
}

#[test]
fn an_open_book_tells_all_the_page_needs() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    let book = place.books.store.book(id).unwrap();
    let open = json_of(place.books.open(Scope::Unowned, id).unwrap());
    let entry = &open["entry"];
    assert_eq!(entry["title"], NAME);
    assert_eq!(entry["id"], json!(id));
    assert_eq!(
        (&entry["stage"], &entry["unread"]),
        (&json!("finished"), &Value::Null)
    );
    assert_eq!(entry["pages"], 2 + 2 * book.spreads.len());
    assert_eq!(
        open["order"],
        json!({"tours": [place.tour], "other_days": true, "amount": "normal", "title": null})
    );
    assert_eq!(open["map_place"], json!({"width": 250.0, "height": 146.0}));
    let parts = open["parts"].as_array().unwrap();
    assert_eq!(parts.len(), 2 + book.spreads.len());
    assert_eq!(parts[0]["key"], entry["cover"]);
    assert_eq!(parts[0]["left_out"], false);
    let kinds = |part: &Value| -> Vec<Value> {
        let spots = part["spots"].as_array().unwrap();
        spots.iter().map(|spot| spot["kind"].clone()).collect()
    };
    assert_eq!(kinds(&parts[0]), ["title", "cover"]);
    assert!(kinds(&parts[1]).contains(&json!("day_text")));
    assert!(parts[0]["spots"][1]["photo"].is_string());
    assert!(parts[0]["spots"][1]["w"].as_f64().unwrap() > 50.0);
    assert!(kinds(parts.last().unwrap()).is_empty());
    let maps = &open["maps"];
    assert_eq!(maps[0]["route"], 0);
    assert_eq!(maps[0]["line"][0][0], json!([20.0, 10.0]));
}

#[test]
fn a_book_that_is_not_finished_has_no_pages() {
    let place = Place::new();
    let id = place.begin(Scope::Unowned).book;
    place.books.end();
    let open = json_of(place.books.open(Scope::Unowned, id).unwrap());
    assert_eq!(open["entry"]["stage"], "stopped");
    assert_eq!((&open["parts"], &open["maps"]), (&json!([]), &json!([])));
    assert_eq!(
        code(place.books.book(Scope::Unowned, id).map(drop)),
        "not_found"
    );
}

#[test]
fn a_book_of_a_newer_base_says_so() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    let books = &place.books;
    for file in ["book.json", "state.json"] {
        let newer = json!({"version": 99}).to_string();
        std::fs::write(books.store.folder(id).join(file), newer).unwrap();
        let entry = &json_of(books.overview(Scope::Unowned))["books"][0];
        assert_eq!(entry["unread"], "newer", "{file}");
        assert_eq!(code(books.open(Scope::Unowned, id)), "book_newer");
    }
    books.delete(Scope::Unowned, id).unwrap();
    assert!(place.listed(Scope::Unowned).is_empty());
}

#[test]
fn a_book_nobody_can_read_can_only_be_deleted() {
    let place = Place::new();
    let id = place.begin(Scope::Owner(ALEX)).book;
    place.books.end();
    let state = place.books.store.folder(id).join("state.json");
    std::fs::write(state, "{").unwrap();
    let books = &place.books;
    let listed = json_of(books.overview(KIM));
    assert_eq!(listed["books"][0]["stage"], Value::Null);
    assert_eq!(listed["books"][0]["unread"], "damaged");
    // It is not known whose it is, so it goes with nobody.
    assert_eq!(books.count(KIM), 0);
    assert_eq!(code(books.open(KIM, id)), "book_damaged");
    assert_eq!(code(books.begin_again(KIM, id)), "book_damaged");
    assert_eq!(code(books.delete(Scope::Nobody, id)), "not_signed_in");
    books.delete(KIM, id).unwrap();
    assert!(place.listed(KIM).is_empty());
}

#[test]
fn a_map_is_kept_and_replaced() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    let books = &place.books;
    let set =
        |route, jpeg: &[u8]| books.set_map(Scope::Unowned, id, route, Some("© Karte".into()), jpeg);
    let route = || books.store.book(id).unwrap().routes.remove(0);
    let wanted = || books.open(Scope::Unowned, id).unwrap().maps.len();
    let files = || {
        let folder = std::fs::read_dir(books.store.folder(id)).unwrap();
        let names = folder.map(|e| e.unwrap().file_name().into_string().unwrap());
        names.filter(|n| n.starts_with("map-")).collect::<Vec<_>>()
    };
    let jpeg = std::fs::read(fixture("a.jpg")).unwrap();
    let huge = [&jpeg[..], &vec![0; MOST_MAP_BYTES]].concat();
    assert_eq!(code(set(0, b"no picture")), "map_no_jpeg");
    assert_eq!(code(set(0, &huge)), "map_too_large");
    assert_eq!(code(set(7, &jpeg)), "not_found");
    assert!(!route().map_tried && files().is_empty());
    assert_eq!(wanted(), 1);

    set(0, &jpeg).unwrap();
    let first = route();
    assert_eq!(first.credit.as_deref(), Some("© Karte"));
    assert_eq!(files(), [first.map.clone().unwrap()]);
    assert_eq!(wanted(), 0);
    set(0, &jpeg).unwrap();
    assert_ne!(route().map, first.map);
    assert_eq!(files(), [route().map.unwrap()]);
    // None can be drawn: not asked for again.
    set(0, b"").unwrap();
    assert_eq!((route().map, route().credit), (None, None));
    assert!(route().map_tried && files().is_empty());
    assert_eq!(wanted(), 0);
}

#[test]
fn no_map_is_asked_for_a_tour_of_the_table() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    let mut book = place.books.store.book(id).unwrap();
    let bare = book.routes.len();
    book.routes.push(book.routes[0].clone());
    assert!(wanted_maps(&book).iter().any(|m| m.route == bare));
    book.spreads.push(Spread::Tours {
        routes: vec![bare],
        left_out: false,
    });
    assert!(wanted_maps(&book).iter().all(|m| m.route != bare));
    assert_eq!(wanted_maps(&book).len(), bare);
}

#[test]
fn a_map_the_book_names_stays_whatever_failed() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    let store = &place.books.store;
    let folder = store.folder(id);
    let allow = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(&folder, mode).unwrap();
    };
    // The book is written, but its folder cannot be opened to be synced.
    allow(0o300);
    let jpeg = std::fs::read(fixture("a.jpg")).unwrap();
    let set = place.books.set_map(Scope::Unowned, id, 0, None, &jpeg);
    allow(0o700);
    assert_eq!(code(set), "io");
    let map = store.book(id).unwrap().routes.remove(0).map.unwrap();
    assert!(folder.join(map).is_file());
}

#[test]
fn a_failed_pdf_leaves_the_old_file() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let id = place.made(Scope::Unowned);
    let out = tempfile::tempdir().unwrap();
    let old = out.path().join("Buch.PDF");
    let before = b"an older book".to_vec();
    std::fs::write(&old, &before).unwrap();
    let photos = place.books.store.folder(id).join(PHOTOS);
    let hidden = photos.with_extension("away");
    std::fs::rename(&photos, &hidden).unwrap();
    let save = |to: &Path| place.books.save_pdf(Scope::Unowned, id, false, to);
    let failed = save(&old).unwrap_err();
    assert_eq!(failed.code, "book_pages");
    // No heading of a day: it may be logged.
    assert_eq!(failed.message, "the pages cannot be made");
    assert_eq!(std::fs::read(&old).unwrap(), before);
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
    // The dialog has asked whether to replace it.
    std::fs::rename(&hidden, &photos).unwrap();
    let saved = save(&old).unwrap();
    assert!(std::fs::read(&old).unwrap().starts_with(b"%PDF"));
    assert_eq!(
        saved.pages,
        place.books.overview(Scope::Unowned).books[0].pages
    );
    assert_eq!(saved.coarse[0].0, "Einband");
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 1);
}

#[test]
fn an_added_ending_never_replaces_a_file() {
    let data = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let there = out.path().join("buch.pdf");
    std::fs::write(&there, b"mine").unwrap();
    let of = |name: &str| Target::of(&out.path().join(name), data.path());
    assert_eq!(code(of("buch")), "exists");
    assert_eq!(of("buch.pdf").unwrap().pdf, there);
    // Whatever looks like an ending stays.
    let target = of("Tour am 3.10").unwrap();
    assert_eq!(target.pdf, out.path().join("Tour am 3.10.pdf"));
    // One that came meanwhile stays as well.
    std::fs::write(&target.pdf, b"mine").unwrap();
    assert_eq!(code(target.write(b"%PDF")), "exists");
    assert_eq!(std::fs::read(&target.pdf).unwrap(), b"mine");
    assert_eq!(std::fs::read_dir(out.path()).unwrap().count(), 2);
}

#[test]
fn no_pdf_goes_among_the_data_of_base() {
    let data = tempfile::tempdir().unwrap();
    let out = tempfile::tempdir().unwrap();
    let media = data.path().join("media");
    std::fs::create_dir(&media).unwrap();
    let link = out.path().join("link");
    std::os::unix::fs::symlink(&media, &link).unwrap();
    for folder in [data.path(), &media, &link] {
        let target = Target::of(&folder.join("buch.pdf"), data.path());
        assert_eq!(code(target), "in_data_folder");
    }
    let nowhere = Target::of(&out.path().join("no/buch.pdf"), data.path());
    assert_eq!(code(nowhere), "io");
}

#[test]
fn a_check_tells_what_the_book_would_have() {
    let place = Place::new();
    place.add_voice();
    let settings = crate::book_models::tests::settings("http://127.0.0.1:1".into());
    let found = check(&place.app, &[place.tour], &settings).unwrap();
    assert_eq!(found.photos + found.other_days, 2);
    assert_eq!((found.notes, found.untranscribed), (0, 1));
    assert_eq!(found.title, NAME);
    assert_eq!(found.models.problem, Some("ollama_silent"));
    assert_eq!(code(check(&place.app, &[], &settings)), "book_empty");
}

#[test]
fn an_address_elsewhere_is_not_stored() {
    let dir = tempfile::tempdir().unwrap();
    let books = Books::new(dir.path());
    assert_eq!(books.settings(), ModelSettings::default());
    let mut settings = ModelSettings {
        judge: Some("gemma4:31b".into()),
        ..ModelSettings::default()
    };
    books.set_settings(&settings).unwrap();
    assert_eq!(books.settings(), settings);
    settings.address = Some("http://192.168.1.5:11434".into());
    assert_eq!(code(books.set_settings(&settings)), "not_here");
    assert_eq!(books.settings().address, None);
    assert_eq!(books.settings().judge.as_deref(), Some("gemma4:31b"));
    // They are no book.
    assert!(books.overview(Scope::Unowned).books.is_empty());
}

#[test]
fn only_a_finished_book_names_tours_to_label() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let started = place.begin(Scope::Unowned);
    assert!(place.books.tours_of_finished(started.book).is_empty());
    started.stop.store(true, Ordering::SeqCst);
    place.run(&started, &PLAIN);
    assert!(place.books.tours_of_finished(started.book).is_empty());
    let again = place.books.begin_again(Scope::Unowned, started.book);
    place.run(&again.unwrap(), &PLAIN);
    assert_eq!(place.books.tours_of_finished(started.book), [place.tour]);
    assert!(place.books.tours_of_finished(Uuid::nil()).is_empty());
}
