use std::collections::BTreeMap;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use core_app::{MediaInput, MediaKind, MediaSource};
use core_book::{Amount, Crop, Judgement, Kind, Order, Progress, Spread, WISH_CHARS, Why, layouts};
use ollama_model::server::{Reply, Request, Server, sees};
use serde_json::{Value, json};

use super::*;
use crate::book_models::tests::{helpful, helpful_until, ollama, settings};
use crate::books::tests::{KIM, PLAIN, Place, code, json_of};
use crate::media::ffmpeg_available;
use crate::media::tests::fixture;

const MINE: Scope = Scope::Unowned;
const ANNA: Scope = Scope::Owner(Uuid::from_u128(0xa1));
/// When the tour of a [`Place`] begins.
const START_MS: i64 = 1_800_000_000_000;

fn add(place: &Place, input: MediaInput) -> Uuid {
    let added = place.app.add_track_media(place.tour, None, input);
    added.unwrap().record.id
}

/// A photo taken so many minutes after the start; five minutes apart, two of
/// them are no burst.
fn add_photo_at(place: &Place, minute: i64) -> Uuid {
    let file = format!("media/{}.jpg", Uuid::now_v7());
    std::fs::copy(fixture("c.jpg"), place.dir.join(&file)).unwrap();
    add(
        place,
        MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Camera,
            file: Some(file),
            text: None,
            time_ms: Some(START_MS + minute * 60_000),
            lat: None,
            lon: None,
        },
    )
}

/// A book of one day with four of its seven photos and a quote.
struct Made {
    place: Place,
    id: Uuid,
}

impl Made {
    fn new() -> Option<Made> {
        Made::of(MINE)
    }

    fn of(scope: Scope) -> Option<Made> {
        if !ffmpeg_available() {
            return None;
        }
        let place = Place::new();
        for minute in [5, 10, 15, 20, 25] {
            add_photo_at(&place, minute);
        }
        add(
            &place,
            MediaInput {
                kind: MediaKind::Text,
                source: MediaSource::Typed,
                file: None,
                text: Some("Der Steg war noch nass.".into()),
                time_ms: Some(START_MS),
                lat: None,
                lon: None,
            },
        );
        let id = another(&place, scope);
        let made = Made { place, id };
        assert_eq!(made.book().photos.len(), 4);
        Some(made)
    }

    fn book(&self) -> Book {
        self.place.books.store().book(self.id).unwrap()
    }

    fn folder(&self) -> PathBuf {
        self.place.books.store().folder(self.id)
    }

    fn copy(&self, photo: Uuid) -> PathBuf {
        self.folder().join(PHOTOS).join(format!("{photo}.jpg"))
    }

    fn edit(&self, edit: Edit) -> CommandResult<OpenBook> {
        self.place.books.edit(&self.place.app, MINE, self.id, edit)
    }

    fn candidates(&self, spread: Option<usize>, photo: Uuid) -> CommandResult<Candidates> {
        let Place { app, books, .. } = &self.place;
        books.candidates(app, MINE, self.id, spread, photo)
    }

    fn rewrite(&self, which: Which) -> CommandResult<Option<String>> {
        self.wished(which, None)
    }

    fn wished(&self, which: Which, wish: Option<&str>) -> CommandResult<Option<String>> {
        self.place.books.rewrite(&|| MINE, self.id, which, wish)
    }

    fn use_model(&self, answer: impl Fn(&Request) -> Reply + Send + 'static) -> Server {
        let server = ollama(vec![("m", sees())], answer);
        let books = &self.place.books;
        books.set_settings(&settings(server.address())).unwrap();
        server
    }

    /// The photos on the first spread.
    fn shown(&self) -> Vec<Uuid> {
        photos_on(&self.book(), 0)
    }

    /// A photo of the tour the book does not have.
    fn unused(&self) -> Uuid {
        let found = self.candidates(Some(0), self.shown()[0]).unwrap();
        let mut photos = found.photos.iter();
        photos
            .find(|p| !p.in_book && p.taken.is_some())
            .unwrap()
            .photo
    }

    /// All files of the book with what is in them.
    fn files(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut files = BTreeMap::new();
        for folder in [self.folder(), self.folder().join(PHOTOS)] {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_file() {
                    files.insert(path.clone(), std::fs::read(path).unwrap());
                }
            }
        }
        files
    }
}

fn another(place: &Place, scope: Scope) -> Uuid {
    let order = Order {
        amount: Amount::Short,
        ..place.order()
    };
    let started = place.books.begin(scope, order).unwrap();
    place.run(&started, &PLAIN);
    assert_eq!(place.stage(started.book), Progress::Finished);
    started.book
}

fn photos_on(book: &Book, spread: usize) -> Vec<Uuid> {
    let spots = spots(book, spread).into_iter();
    let photos = spots.filter_map(|(spot, _)| match spot {
        Spot::Photo(photo) => Some(photo),
        _ => None,
    });
    photos.collect()
}

fn replace(photo: Uuid, with: Uuid) -> Edit {
    Edit::Replace {
        spread: 0,
        photo,
        with: Some(with),
    }
}

fn title(text: &str) -> Edit {
    Edit::Title(Some(text.into()))
}

#[test]
fn a_new_photo_is_copied_before_it_is_shown() {
    let Some(made) = Made::new() else { return };
    let (gone, with) = (made.shown()[0], made.unused());
    let copy = made.copy(with);
    assert!(!copy.exists());
    let open = json_of(made.edit(replace(gone, with)).unwrap());
    assert!(copy.is_file());
    let book = made.book();
    assert!(made.shown().contains(&with) && !made.shown().contains(&gone));
    // It is in the order of time, so it can be told from the others.
    let taken: Vec<_> = book.days[0]
        .photos
        .iter()
        .map(|p| book.photos[p].taken)
        .collect();
    assert!(taken.is_sorted() && taken.len() == 5);
    assert_eq!(open["photos"][with.to_string()]["width"], 64);
    // Nothing is left of the making, and the page can be drawn.
    let photos = std::fs::read_dir(made.folder().join(PHOTOS)).unwrap();
    assert_eq!(photos.count(), 5);
    let out = tempfile::tempdir().unwrap();
    let pdf = out.path().join("buch.pdf");
    made.place
        .books
        .save_pdf(MINE, made.id, false, &pdf)
        .unwrap();
    // The photo that went is there to come back, first of all.
    let found = made.candidates(Some(0), with).unwrap();
    let back = found.photos.iter().find(|p| p.photo == gone).unwrap();
    assert!(back.in_book && !back.used);
}

#[test]
fn unused_photos_of_the_day_come_first() {
    let Some(made) = Made::new() else { return };
    let (book, photo) = (made.book(), made.shown()[0]);
    let found = made.candidates(Some(0), photo).unwrap();
    assert_eq!((found.photos.len(), found.gone), (6, 0));
    assert!(found.photos.iter().all(|p| p.photo != photo));
    let used: Vec<bool> = found.photos.iter().map(|p| p.used).collect();
    assert_eq!(used, [false, false, false, true, true, true]);
    // Then by time, last those without one.
    let [first, a, b, ..] = &found.photos[..] else {
        panic!("too few");
    };
    assert!(first.taken.is_some() && (a.taken, b.taken) == (None, None));
    assert!(found.photos[3..].is_sorted_by_key(|p| p.taken));
    for found in &found.photos {
        assert_eq!(found.in_book, book.photos.contains_key(&found.photo));
    }
    // On the cover there can be any of the book, but no other.
    let on_cover = book.cover.shown().unwrap();
    let found = made.candidates(None, on_cover).unwrap();
    assert_eq!((found.photos.len(), found.gone), (3, 0));
    assert!(
        found
            .photos
            .iter()
            .all(|p| p.in_book && p.photo != on_cover)
    );

    // What is not there has no others.
    let other = found.photos[0].photo;
    for (spread, photo) in [
        (Some(0), Uuid::from_u128(1)),
        (Some(99), photo),
        (None, other),
    ] {
        assert_eq!(code(made.candidates(spread, photo)), "book_not_here");
    }
}

#[test]
fn what_is_none_for_a_book_is_only_for_who_looks_for_it() {
    let Some(made) = Made::new() else { return };
    let photo = made.shown()[0];
    let offered = || -> Vec<Uuid> {
        let found = made.candidates(Some(0), photo).unwrap();
        let fit = found.photos.iter().filter(|p| !p.unfit);
        fit.map(|p| p.photo).collect()
    };
    let unused = |offered: &[Uuid]| -> Vec<Uuid> {
        let used = made.book().photos;
        let photos = offered.iter().copied();
        photos.filter(|p| !used.contains_key(p)).collect()
    };
    let [by_words, unsuitable, refused] = unused(&offered())[..] else {
        panic!("three are left over")
    };
    let words = crate::library::find::tests::label;
    let label = words(&["Körper", "Haut"]);
    made.place.app.set_photo_label(by_words, &label).unwrap();
    assert_eq!(unused(&offered()), [unsuitable, refused]);

    let store = made.place.books.store();
    let mut done = store.done(made.id).unwrap();
    let unfit = Judgement::new(9.0, Kind::Unsuitable);
    done.marks.insert(unsuitable, Some(unfit));
    done.marks.insert(refused, None);
    // One in use can still be exchanged for another in use.
    let used = made.shown()[1];
    done.marks.insert(used, None);
    store.keep(made.id, &done).unwrap();
    let offered = offered();
    assert!(unused(&offered).is_empty() && offered.contains(&used));
    // Found by a search, it can be put in all the same.
    let all = made.candidates(Some(0), photo).unwrap();
    assert_eq!(all.unread, None);
    let all = all.photos;
    assert!(all.iter().any(|p| p.photo == unsuitable && p.unfit));
    made.edit(replace(photo, unsuitable)).unwrap();
    assert!(made.shown().contains(&unsuitable));
    // Without the marks nobody can tell, so all others are only for who looks for them.
    std::fs::write(made.folder().join("done.json"), "{").unwrap();
    let found = made.candidates(Some(0), unsuitable).unwrap();
    assert!(found.unread.is_some() && found.photos.iter().any(|p| p.unfit));
    assert!(found.photos.iter().all(|p| p.unfit != p.used));
    let on_cover = made.book().cover.shown().unwrap();
    let found = made.candidates(None, on_cover).unwrap();
    assert!(found.unread.is_some() && found.photos.iter().all(|p| p.unfit != p.used));
}

#[test]
fn a_photo_that_is_not_seen_is_not_used() {
    let Some(made) = Made::new() else { return };
    let [photo, out, ..] = made.shown()[..] else {
        panic!("too few")
    };
    let leave_out = Edit::LeaveOut {
        spread: 0,
        photo: out,
        out: true,
    };
    made.edit(leave_out).unwrap();
    let found = made.candidates(Some(0), photo).unwrap();
    let found = found.photos.iter().find(|p| p.photo == out).unwrap();
    assert!(!found.used && found.in_book);
    // It comes back in the place of another one.
    made.edit(replace(photo, out)).unwrap();
    assert!(made.shown().contains(&out) && !made.shown().contains(&photo));
}

#[test]
fn when_the_tour_is_gone_the_photos_of_the_book_are_left() {
    let Some(made) = Made::new() else { return };
    let unused = made.unused();
    crate::media::delete_tour(&made.place.app, made.place.tour).unwrap();
    let photo = made.shown()[0];
    let found = made.candidates(Some(0), photo).unwrap();
    assert_eq!(found.photos.len(), 3);
    assert!(found.photos.iter().all(|p| p.used && p.in_book));
    assert_eq!(found.gone, 3);
    // Asked for all the same, it is refused.
    let before = made.files();
    assert_eq!(code(made.edit(replace(photo, unused))), "book_photo_gone");
    assert_eq!(made.files(), before);
    // Without what the book was made of there are its own photos still.
    std::fs::write(made.folder().join("source.json"), "{").unwrap();
    assert_eq!(made.candidates(Some(0), photo).unwrap().photos.len(), 3);
}

#[test]
fn an_edit_that_fails_changes_no_file() {
    let Some(made) = Made::new() else { return };
    let (photo, new) = (made.shown()[0], made.unused());
    let before = made.files();
    let long = Edit::Caption {
        photo,
        text: Some("x".repeat(121)),
    };
    let last = Edit::LeaveOutSpread {
        spread: 99,
        out: true,
    };
    for (edit, refused) in [
        (long, "book_too_long"),
        (last, "book_not_here"),
        (replace(photo, Uuid::from_u128(1)), "book_not_here"),
        // Not where the page says.
        (replace(Uuid::from_u128(1), new), "book_not_here"),
        (replace(photo, photo), "book_no_other"),
    ] {
        assert_eq!(code(made.edit(edit)), refused);
        assert_eq!(made.files(), before);
    }
    // The photo can be copied, but the book not be written.
    let allow = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(made.folder(), mode).unwrap();
    };
    allow(0o500);
    let failed = made.edit(replace(photo, new));
    allow(0o700);
    assert_eq!(code(failed), "io");
    assert_eq!(made.files(), before);
}

#[test]
fn an_error_of_the_disk_names_no_path() {
    let Some(made) = Made::new() else { return };
    let (photo, new) = (made.shown()[0], made.unused());
    let allow = |folder: PathBuf, mode| {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).unwrap();
    };
    let dir = made.place.dir.to_str().unwrap().to_owned();
    let is_plain = |error: CommandError| {
        assert_eq!(error.code, "io");
        assert!(!error.message.contains(&dir), "{}", error.message);
        // Why it failed is still said.
        let denied = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
        assert!(
            error.message.ends_with(&denied.to_string()),
            "{}",
            error.message
        );
    };
    let photos = made.folder().join(PHOTOS);
    allow(photos.clone(), 0o500);
    let failed = made.edit(replace(photo, new));
    allow(photos, 0o700);
    is_plain(failed.unwrap_err());

    let books = &made.place.books;
    allow(made.folder(), 0o500);
    let jpeg = std::fs::read(fixture("c.jpg")).unwrap();
    let failed = books.set_map(MINE, made.id, 0, None, &jpeg);
    allow(made.folder(), 0o700);
    is_plain(failed.unwrap_err());

    let all = made.place.dir.join("books");
    allow(all.clone(), 0o500);
    let failed = books.set_settings(&settings("http://127.0.0.1:1".into()));
    allow(all, 0o700);
    is_plain(failed.unwrap_err());

    let out = tempfile::tempdir().unwrap();
    allow(out.path().to_owned(), 0o500);
    let failed = books.save_pdf(MINE, made.id, false, &out.path().join("buch.pdf"));
    allow(out.path().to_owned(), 0o700);
    let failed = failed.unwrap_err();
    assert!(!failed.message.contains(out.path().to_str().unwrap()));
    is_plain(failed);
}

#[test]
fn a_new_photo_takes_the_copies_of_a_crash_away() {
    let Some(made) = Made::new() else { return };
    let orphan = made.copy(Uuid::from_u128(1));
    std::fs::write(&orphan, "left by a crash").unwrap();
    let new = made.unused();
    made.edit(replace(made.shown()[0], new)).unwrap();
    assert!(!orphan.exists());
    let book = made.book();
    assert!(book.photos.contains_key(&new));
    assert!(book.photos.keys().all(|photo| made.copy(*photo).is_file()));
}

/// Two edits bring the same photo, and the place of one of them is gone by the
/// time it is its turn. Whoever is first, the other one needs the copy.
#[test]
fn an_edit_that_is_refused_leaves_the_copy_to_another() {
    let Some(made) = Made::new() else { return };
    let Place { app, books, .. } = &made.place;
    let [gone, photo, ..] = made.shown()[..] else {
        panic!("too few")
    };
    let new = made.unused();
    let (refused, accepted) = (replace(gone, new), replace(photo, new));
    let bring = |edit: &Edit| books.new_photo(app, made.id, &made.book(), edit).unwrap();
    let whole = made.book();
    let leave_out = Edit::LeaveOut {
        spread: 0,
        photo: gone,
        out: true,
    };
    for _ in 0..50 {
        let (first, second) = (bring(&refused), bring(&accepted));
        assert!(first.is_some() && second.is_some());
        made.edit(leave_out.clone()).unwrap();
        let start = std::sync::Barrier::new(2);
        let store = |edit: &Edit, new| {
            let edit = edit.clone();
            start.wait();
            books.store_edit(made.id, edit, new)
        };
        std::thread::scope(|scope| {
            let one = scope.spawn(|| store(&refused, first));
            store(&accepted, second).unwrap();
            assert_eq!(code(one.join().unwrap()), "book_not_here");
        });
        assert!(made.shown().contains(&new));
        assert!(made.copy(new).is_file());
        // As before, for the next round.
        let back = |book: &mut Book| {
            *book = whole.clone();
            Ok(())
        };
        books.store().change(made.id, back).unwrap();
        books.store().tidy(made.id);
        assert!(!made.copy(new).exists());
    }
}

#[test]
fn a_caption_can_be_rewritten_without_the_source() {
    let Some(made) = Made::new() else { return };
    let _server = made.use_model(helpful);
    let source = made.folder().join("source.json");
    let before = std::fs::read(&source).unwrap();
    let spoil: [&dyn Fn(); 2] = [&|| std::fs::write(&source, "{").unwrap(), &|| {
        std::fs::remove_file(&source).unwrap()
    }];
    for spoil in spoil {
        std::fs::write(&source, &before).unwrap();
        spoil();
        let caption = Which::Caption(made.shown()[0]);
        assert_eq!(
            made.rewrite(caption).unwrap().as_deref(),
            Some("Rast am Bach")
        );
        // The rest is written from it: there is nothing to write from.
        for which in [
            Which::Title,
            Which::DayText(0),
            Which::Quote {
                day: 0,
                second: false,
            },
        ] {
            assert_eq!(made.rewrite(which).unwrap(), None);
        }
    }
}

#[test]
fn a_photo_that_cannot_be_read_changes_nothing() {
    let Some(made) = Made::new() else { return };
    let (photo, new) = (made.shown()[0], made.unused());
    let file = made.place.app.media_path(new).unwrap();
    let before = made.files();
    let whole = std::fs::read(&file).unwrap();
    for broken in [&b"no picture"[..], &whole[..whole.len() / 2]] {
        std::fs::write(&file, broken).unwrap();
        assert_eq!(code(made.edit(replace(photo, new))), "book_photo");
        assert_eq!(made.files(), before);
    }
    std::fs::remove_file(&file).unwrap();
    assert_eq!(code(made.edit(replace(photo, new))), "book_photo_gone");
    assert_eq!(made.files(), before);
}

#[test]
fn a_photo_the_book_could_not_read_is_not_offered() {
    if !ffmpeg_available() {
        return;
    }
    let place = Place::new();
    let broken = add_photo_at(&place, 5);
    std::fs::write(place.app.media_path(broken).unwrap(), "no picture").unwrap();
    let id = another(&place, MINE);
    let photo = photos_on(&place.books.store().book(id).unwrap(), 0)[0];
    let found = place.books.candidates(&place.app, MINE, id, Some(0), photo);
    let found = found.unwrap();
    assert!(!found.photos.is_empty());
    assert!(found.photos.iter().all(|p| p.photo != broken));
    assert_eq!(found.gone, 0);
}

#[test]
fn an_edit_is_there_after_a_restart() {
    let Some(made) = Made::new() else { return };
    made.edit(title("Meins")).unwrap();
    made.edit(replace(made.shown()[0], made.unused())).unwrap();
    let before = made.book();
    let books = Books::new(&made.place.dir);
    assert_eq!(books.book(MINE, made.id).unwrap(), before);
    let open = json_of(books.open(MINE, made.id).unwrap());
    assert_eq!(open["entry"]["title"], "Meins");
    assert_eq!(
        open["title"],
        json!({"suggested": "Rund um den See", "edited": "Meins", "by_model": false})
    );
}

#[test]
fn a_book_of_version_two_can_be_changed() {
    let Some(made) = Made::new() else { return };
    let file = made.folder().join("book.json");
    let mut book: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    book["version"] = json!(2);
    std::fs::write(&file, book.to_string()).unwrap();
    made.edit(replace(made.shown()[0], made.unused())).unwrap();
    made.edit(title("Meins")).unwrap();
    assert_eq!((made.book().version, made.book().photos.len()), (2, 5));
}

#[test]
fn a_book_of_another_account_is_not_changed() {
    let Some(made) = Made::of(ANNA) else { return };
    let Place { app, books, .. } = &made.place;
    let photo = made.shown()[0];
    let before = made.files();
    for (scope, refused) in [
        (KIM, "not_found"),
        (MINE, "not_found"),
        (Scope::Nobody, "not_signed_in"),
    ] {
        assert_eq!(code(books.edit(app, scope, made.id, title("x"))), refused);
        let found = books.candidates(app, scope, made.id, Some(0), photo);
        assert_eq!(code(found), refused);
        assert_eq!(
            code(books.rewrite(&|| scope, made.id, Which::Title, None)),
            refused
        );
    }
    assert_eq!(made.files(), before);
    books.edit(app, ANNA, made.id, title("x")).unwrap();
}

#[test]
fn only_the_book_that_is_being_made_cannot_be_changed() {
    let Some(made) = Made::new() else { return };
    let Place { app, books, .. } = &made.place;
    let started = made.place.begin(MINE);
    // Another account does not learn that it is being made.
    assert_eq!(
        code(books.edit(app, KIM, started.book, title("x"))),
        "not_found"
    );
    assert_eq!(
        code(books.edit(app, MINE, started.book, title("x"))),
        "book_busy"
    );
    made.edit(replace(made.shown()[0], made.unused())).unwrap();
    // The models are at work for the other one.
    assert_eq!(code(made.rewrite(Which::Title)), "book_busy");
    books.end();
    assert_eq!(
        code(books.edit(app, MINE, started.book, title("x"))),
        "not_found"
    );

    // There already, and only to be noted as finished.
    let unfinished = Progress::Unfinished(Why::Stopped);
    books
        .store()
        .set_stage(made.id, unfinished, vec![])
        .unwrap();
    books.begin_again(MINE, made.id).unwrap();
    assert_eq!(code(made.edit(title("x"))), "book_busy");
}

#[test]
fn the_list_and_the_pages_follow_a_change() {
    let Some(made) = Made::new() else { return };
    let books = &made.place.books;
    let listed = || json_of(books.overview(MINE))["books"][0].clone();
    let keys = |open: &Value| -> Vec<Value> {
        let parts = open["parts"].as_array().unwrap();
        parts.iter().map(|part| part["key"].clone()).collect()
    };
    let first = json_of(books.open(MINE, made.id).unwrap());
    let photo = made.candidates(None, made.book().cover.shown().unwrap());
    let photo = photo.unwrap().photos[0].photo;

    let open = json_of(made.edit(Edit::Cover(Some(photo))).unwrap());
    assert_eq!(open["entry"], listed());
    assert_ne!(listed()["cover"], first["entry"]["cover"]);
    assert_eq!(listed()["cover"], open["parts"][0]["key"]);
    // The others are not drawn anew.
    assert_eq!(keys(&open)[1..], keys(&first)[1..]);
    assert_eq!(open["cover"]["photo"], json!(photo));
    assert_eq!(open["cover"]["suggested"], first["cover"]["photo"]);

    let crop = Edit::Crop {
        photo: made.shown()[0],
        crop: Some(Crop { x: 0.5, y: 0.25 }),
    };
    let moved = json_of(made.edit(crop).unwrap());
    assert_ne!(keys(&moved)[1], keys(&open)[1]);

    // The way is the last spread.
    let way = made.book().spreads.len() - 1;
    assert!(matches!(made.book().spreads[way], Spread::Route { .. }));
    let pages = open["entry"]["pages"].as_u64().unwrap();
    let open = json_of(
        made.edit(Edit::LeaveOutSpread {
            spread: way,
            out: true,
        })
        .unwrap(),
    );
    assert_eq!(open["parts"][way + 1]["left_out"], true);
    assert_eq!(open["entry"]["pages"], pages - 2);
    assert_eq!(listed()["pages"], pages - 2);
    let out = tempfile::tempdir().unwrap();
    let pdf = out.path().join("buch.pdf");
    let saved = books.save_pdf(MINE, made.id, false, &pdf).unwrap();
    assert_eq!(json_of(saved)["pages"], pages - 2);

    // Without a title the page has to say something else.
    made.edit(title(" ")).unwrap();
    assert_eq!(
        (&listed()["title"], &listed()["stage"]),
        (&json!(""), &json!("finished"))
    );
}

#[test]
fn an_open_book_tells_what_was_changed() {
    let Some(made) = Made::new() else { return };
    let open = json_of(made.place.books.open(MINE, made.id).unwrap());
    let quote = json!({"Quote": {"day": 0, "second": false}});
    assert_eq!(open["parts"][0]["texts"], json!(["Title"]));
    let texts = open["parts"][1]["texts"].as_array().unwrap();
    assert_eq!(texts[..2], [json!({"DayText": 0}), quote.clone()]);
    assert_eq!(
        open["days"][0]["quote"],
        json!({"suggested": "Der Steg war noch nass.", "edited": null, "by_model": false})
    );
    assert_eq!(
        open["most"],
        json!({"title": 80, "caption": 120, "day_text": 900, "quote": 240})
    );
    let part = &open["parts"][1];
    assert_eq!(part["layout_edited"], false);
    let count = layouts(&made.book(), 0).len();
    assert_eq!(part["layouts"], count);
    assert_eq!(open["parts"][0]["layouts"], 0);

    let [photo, out, ..] = made.shown()[..] else {
        panic!("too few")
    };
    let new = made.unused();
    let clear = Edit::Quote {
        day: 0,
        second: false,
        text: Some(String::new()),
    };
    let take = Edit::Take {
        which: Which::Caption(new),
        text: "Am Steg".into(),
    };
    let crop = Edit::Crop {
        photo: new,
        crop: Some(Crop { x: 0.5, y: 0.0 }),
    };
    let leave_out = Edit::LeaveOut {
        spread: 0,
        photo: out,
        out: true,
    };
    let mut last = Value::Null;
    for edit in [clear, replace(photo, new), take, crop, leave_out] {
        last = json_of(made.edit(edit).unwrap());
    }
    // Cleared, it has no spot any more, but still belongs there.
    let part = &last["parts"][1];
    let spots = part["spots"].as_array().unwrap();
    assert!(spots.iter().all(|spot| spot["kind"] != "quote"));
    assert!(part["texts"].as_array().unwrap().contains(&quote));
    assert_eq!(last["days"][0]["quote"]["edited"], "");
    let changed = json!({"photo": new, "suggested": photo});
    let photos = part["photos"].as_array().unwrap();
    assert!(photos.contains(&changed));
    assert!(photos.contains(&json!({"photo": out, "suggested": out})));
    assert_eq!(last["photos"][out.to_string()]["left_out"], true);
    let new = &last["photos"][new.to_string()];
    assert_eq!(
        new["caption"],
        json!({"suggested": "", "edited": "Am Steg", "by_model": true})
    );
    assert_eq!(
        (&new["crop"], &new["crop_edited"]),
        (&json!({"x": 0.5, "y": 0.0}), &json!(true))
    );
    assert_eq!((&new["width"], &new["height"]), (&json!(64), &json!(48)));
    assert!(new["taken"].is_i64());
}

#[test]
fn a_rewritten_text_is_not_stored_by_itself() {
    let Some(made) = Made::new() else { return };
    let server = made.use_model(helpful);
    let before = made.files();
    let caption = Which::Caption(made.shown()[0]);
    assert_eq!(
        made.rewrite(caption).unwrap().as_deref(),
        Some("Rast am Bach")
    );
    let of_title = made.rewrite(Which::Title).unwrap();
    assert_eq!(made.files(), before);
    // Taken over, it is that of the model.
    let text = "Rast am Bach".to_owned();
    made.edit(Edit::Take {
        which: caption,
        text,
    })
    .unwrap();
    assert!(made.book().photos[&made.shown()[0]].caption.by_model);

    let sent = server.sent("/v1/chat/completions");
    let (first, last) = (&sent[0], &sent[sent.len() - 1]);
    // A caption is written about the photo, the rest a little more freely.
    assert!(first["messages"].to_string().contains("image_url"));
    assert_eq!(first["temperature"].as_f64().unwrap() as f32, 0.2);
    assert_eq!(
        last["temperature"].as_f64().unwrap() as f32,
        0.5,
        "{of_title:?}"
    );
    assert!(!last["messages"].to_string().contains("image_url"));
}

#[test]
fn a_book_can_be_changed_while_a_text_is_written() {
    let Some(made) = Made::new() else { return };
    let (asked, is_asked) = mpsc::channel();
    let (go, may_go) = mpsc::channel::<()>();
    let _server = made.use_model(move |request| {
        asked.send(()).unwrap();
        let _ = may_go.recv_timeout(Duration::from_secs(20));
        helpful(request)
    });
    let caption = Which::Caption(made.shown()[0]);
    std::thread::scope(|scope| {
        let written = scope.spawn(|| made.rewrite(caption));
        is_asked.recv_timeout(Duration::from_secs(20)).unwrap();
        made.edit(title("Meins")).unwrap();
        assert_eq!(code(made.rewrite(Which::Title)), "book_rewriting");
        go.send(()).unwrap();
        assert_eq!(
            written.join().unwrap().unwrap().as_deref(),
            Some("Rast am Bach")
        );
    });
    assert_eq!(made.book().title.shown(), "Meins");
    // It is the turn of the next one.
    drop(go);
    assert!(made.rewrite(caption).is_ok());
}

#[test]
fn a_text_for_another_account_is_thrown_away() {
    let Some(made) = Made::new() else { return };
    let _server = made.use_model(helpful);
    let caption = Which::Caption(made.shown()[0]);
    let before = made.files();
    let asked = std::cell::Cell::new(false);
    let scope = || match asked.replace(true) {
        false => MINE,
        true => Scope::Nobody,
    };
    let books = &made.place.books;
    assert_eq!(
        code(books.rewrite(&scope, made.id, caption, None)),
        "not_found"
    );
    assert_eq!(made.files(), before);
    // The book was deleted meanwhile, and does not come back.
    let store = books.store().clone();
    let id = made.id;
    let _server = made.use_model(move |request| {
        let _ = store.delete(id);
        helpful(request)
    });
    assert_eq!(code(made.rewrite(caption)), "not_found");
    assert!(!made.folder().exists());
}

#[test]
fn a_wish_that_is_too_long_is_refused() {
    let Some(made) = Made::new() else { return };
    let server = made.use_model(helpful);
    let caption = Which::Caption(made.shown()[0]);
    let long = "ü".repeat(WISH_CHARS + 1);
    let refused = made.wished(caption, Some(&long)).unwrap_err();
    assert_eq!(refused.code, "wish_too_long");
    assert!(!refused.message.contains('ü'));
    assert!(server.sent("/v1/chat/completions").is_empty());
    // What fits goes to the model.
    let fits = "ü".repeat(WISH_CHARS);
    let new = made.wished(caption, Some(&fits)).unwrap();
    assert_eq!(new.as_deref(), Some("Rast am Bach"));
    let sent = server.sent("/v1/chat/completions");
    assert!(sent[0].to_string().contains(&format!("„{fits}“")));
}

#[test]
fn without_a_model_there_is_a_code() {
    let Some(made) = Made::new() else { return };
    let caption = Which::Caption(made.shown()[0]);
    let use_address = |address: String| {
        let books = &made.place.books;
        books.set_settings(&settings(address)).unwrap();
    };
    use_address("http://127.0.0.1:1".into());
    assert_eq!(code(made.rewrite(caption)), "ollama_silent");
    let empty = ollama(Vec::new(), helpful);
    use_address(empty.address());
    assert_eq!(code(made.rewrite(caption)), "no_model");
    let _gone = made.use_model(helpful_until(0));
    assert_eq!(code(made.rewrite(caption)), "model_gone");
    // Places that are not in the book are not even asked for.
    for which in [
        Which::Caption(Uuid::from_u128(1)),
        Which::DayText(7),
        Which::Quote {
            day: 7,
            second: false,
        },
    ] {
        assert_eq!(code(made.rewrite(which)), "book_not_here");
    }
}
