use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use core_app::MediaInput;
use core_storage::{MediaKind, MediaSource, PhotoLabel};
use serde_json::{Value, json};

use super::*;
use crate::account::tests::ALEX;
use crate::account::{Accounts, switch_with_books};
use crate::books::tests::{GPX, PASSWORD, Place, code, json_of};
use crate::library::tests::{Folders, accounts_of, add_and_read, read_all};
use crate::media::tests::fixture;
use crate::photo_labels::hand_over;

/// Two hours before UTC, where some photos are of the month before.
pub(crate) fn west() -> TimeZone {
    TimeZone::fixed(jiff::tz::offset(-2))
}

fn ms(time: &str) -> i64 {
    time.parse::<Timestamp>().unwrap().as_millisecond()
}

pub(crate) fn label(words: &[&str]) -> PhotoLabel {
    PhotoLabel {
        kind: "landscape".into(),
        people: 0,
        words: words.iter().map(|word| word.to_string()).collect(),
        sentence: "Ein Bild.".into(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 1,
    }
}

pub(crate) struct Setup {
    pub place: Place,
    pub accounts: Accounts,
    pub folders: Folders,
}

impl Setup {
    /// Without a photo.
    pub fn new() -> Self {
        Self::of(Place::new())
    }

    pub fn of(place: Place) -> Self {
        for photo in place.app.track_detail(place.tour).unwrap().media {
            place.app.delete_media(photo.record.id).unwrap();
        }
        Setup {
            accounts: accounts_of(&place.app),
            folders: Folders::new(),
            place,
        }
    }

    /// A photo of a tour with a content of its own; without a time it gets that of
    /// the begin of the tour.
    pub fn of_tour(&self, content: &str, time: Option<&str>) -> Uuid {
        let file = format!("media/{}.jpg", Uuid::now_v7());
        picture(&self.place.dir.join(&file), content);
        let input = MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Library,
            file: Some(file),
            text: None,
            time_ms: time.map(ms),
            lat: None,
            lon: None,
        };
        let added = self.place.app.add_track_media(self.place.tour, None, input);
        added.unwrap().record.id
    }

    /// A folder with photos of these names, which are their contents too, read.
    pub fn folder(&self, name: &str, photos: &[&str]) -> (Uuid, PathBuf) {
        let path = self.folders.with(name, &[]);
        for photo in photos {
            picture(&path.join(photo), photo);
        }
        (add_and_read(&self.place, &self.accounts, &path), path)
    }

    /// The photo of the folders with this file.
    pub fn id(&self, file: &Path) -> Uuid {
        let print = photo_library::print_of(file).unwrap();
        let (scope, _) = self.place.app.photo_changes();
        let library = self.place.photos.library().unwrap();
        let photo = library.content_with(owner_of(scope).unwrap(), &print);
        photo.unwrap().unwrap().id
    }

    /// Asks as the page does.
    pub fn ask(&self, query: Value) -> CommandResult<Found> {
        let mut whole = json!({
            "text": "", "shows": null, "source": "all", "years": null, "month": null
        });
        for (key, value) in query.as_object().unwrap() {
            whole[key] = value.clone();
        }
        let query = serde_json::from_value(whole).unwrap();
        self.place.photos.find(&self.place.app, &query, &west())
    }

    /// The months with the photos of each.
    pub fn months(&self, query: Value) -> Vec<(Option<String>, Vec<Uuid>)> {
        let months = self.ask(query).unwrap().months.into_iter();
        let ids = |month: Month| month.photos.iter().map(|hit| hit.id).collect();
        months.map(|m| (m.month.clone(), ids(m))).collect()
    }

    /// Which photos are found, in their order.
    pub fn hits(&self, query: Value) -> Vec<Uuid> {
        let months = self.months(query).into_iter();
        months.flat_map(|(_, photos)| photos).collect()
    }

    /// Hits, total, unlabelled.
    pub fn counts(&self, query: Value) -> (usize, usize, usize) {
        let found = self.ask(query).unwrap();
        let hits = found.months.iter().map(|month| month.photos.len()).sum();
        (hits, found.total, found.unlabelled)
    }

    pub fn label(&self, photo: Uuid, words: &[&str]) {
        let library = self.place.photos.library().unwrap();
        let (scope, _) = self.place.app.photo_changes();
        let label = photo_library::Label {
            kind: "landscape".into(),
            people: 0,
            words: words.iter().map(|word| word.to_string()).collect(),
            sentence: "Ein Bild.".into(),
            model: "gespielt:1b".into(),
            version: 1,
            made_at_ms: 1,
        };
        let owner = owner_of(scope).unwrap();
        assert!(library.set_label(owner, photo, &label).unwrap());
    }

    pub fn hand_over(&self) {
        let (scope, _) = self.place.app.photo_changes();
        let owner = owner_of(scope).unwrap();
        let place = &self.place;
        hand_over(&place.app, &self.accounts, &place.photos, owner, &|| true).unwrap();
    }

    pub fn switch<T>(&self, change: impl FnOnce(&App) -> Result<T, core_app::AppError>) {
        let place = &self.place;
        let (books, labels, photos) = (&place.books, &place.labels, &place.photos);
        let wait = std::time::Duration::ZERO;
        let changed = switch_with_books(
            &self.accounts,
            &place.app,
            books,
            labels,
            photos,
            wait,
            change,
        );
        changed.0.unwrap();
    }
}

/// A picture with something behind its end, which makes the content another one.
fn picture(path: &Path, content: &str) {
    let mut bytes = fs::read(fixture("a.jpg")).unwrap();
    bytes.extend(content.as_bytes());
    fs::write(path, bytes).unwrap();
}

fn named(month: &str) -> Option<String> {
    Some(month.to_owned())
}

#[test]
fn photos_stand_by_month_the_newest_first() {
    let s = Setup::new();
    // In the west it is still February.
    let night = s.of_tour("night", Some("2026-03-01T01:00:00Z"));
    let march = s.of_tour("march", Some("2026-03-01T02:00:00Z"));
    let (_, path) = s.folder("a", &["IMG-20260205-1.jpg", "IMG-20240512-1.jpg", "x.jpg"]);
    let id = |name: &str| s.id(&path.join(name));
    let found = s.months(json!({}));
    assert_eq!(
        found[..3],
        [
            (named("2026-03"), vec![march]),
            (named("2026-02"), vec![night, id("IMG-20260205-1.jpg")]),
            (named("2024-05"), vec![id("IMG-20240512-1.jpg")]),
        ]
    );
    assert_eq!(found[3..], [(None, vec![id("x.jpg")])]);

    let found = json_of(s.ask(json!({})).unwrap());
    assert_eq!(
        found["months"][0],
        json!({ "month": "2026-03", "photos": [{ "id": march, "tour": true }] })
    );
    assert_eq!(found["months"][3]["month"], json!(null));
    assert_eq!(found["months"][3]["photos"][0]["tour"], json!(false));
    assert_eq!(found["years"], json!([2024, 2026]));
    assert_eq!(
        (&found["total"], &found["unlabelled"]),
        (&json!(5), &json!(5))
    );
}

#[test]
fn a_month_is_found_in_all_years_and_a_period_leaves_out_what_has_no_date() {
    let s = Setup::new();
    let names = [
        "IMG-20260731-1.jpg",
        "IMG-20250701-1.jpg",
        "IMG-20250801-1.jpg",
        "IMG-20230715-1.jpg",
        "x.jpg",
    ];
    let (_, path) = s.folder("a", &names);
    let ids =
        |at: &[usize]| -> Vec<Uuid> { at.iter().map(|at| s.id(&path.join(names[*at]))).collect() };
    assert_eq!(s.hits(json!({ "month": 7 })), ids(&[0, 1, 3]));
    assert_eq!(s.hits(json!({ "years": [2025, 2025] })), ids(&[2, 1]));
    assert_eq!(
        s.hits(json!({ "years": [2025, 9999], "month": 7 })),
        ids(&[0, 1])
    );
    assert_eq!(s.hits(json!({ "years": [1, 2024] })), ids(&[3]));
    assert_eq!(s.hits(json!({ "years": [1, 9999] })), ids(&[0, 2, 1, 3]));
    assert!(s.hits(json!({ "month": 1 })).is_empty());
    // The numbers are those of the period, the years those of the source.
    let found = s.ask(json!({ "month": 7, "years": [2025, 2025] })).unwrap();
    assert_eq!((found.total, found.unlabelled), (1, 1));
    assert_eq!(found.years, Some((2023, 2026)));
}

#[test]
fn a_source_has_only_its_photos() {
    let s = Setup::new();
    let tour = s.of_tour("tour", Some("2026-05-01T12:00:00Z"));
    let (a, in_a) = s.folder("a", &["IMG-20250101-1.jpg", "both.jpg"]);
    let (b, in_b) = s.folder("b", &["IMG-20240101-1.jpg", "both.jpg"]);
    let both = s.id(&in_a.join("both.jpg"));
    let of_a = s.id(&in_a.join("IMG-20250101-1.jpg"));
    let of_b = s.id(&in_b.join("IMG-20240101-1.jpg"));
    assert_eq!(s.hits(json!({})), [tour, of_a, of_b, both]);
    assert_eq!(s.hits(json!({ "source": "tours" })), [tour]);
    assert_eq!(s.hits(json!({ "source": { "folder": a } })), [of_a, both]);
    assert_eq!(s.hits(json!({ "source": { "folder": b } })), [of_b, both]);
    let found = s.ask(json!({ "source": { "folder": b } })).unwrap();
    assert_eq!((found.total, found.years), (2, Some((2024, 2024))));
    let nowhere = s.ask(json!({ "source": { "folder": Uuid::from_u128(5) } }));
    let nowhere = nowhere.unwrap();
    assert_eq!(
        (nowhere.total, nowhere.years, nowhere.months.len()),
        (0, None, 0)
    );
}

#[test]
fn the_same_content_is_found_once_as_a_photo_of_the_tour() {
    let s = Setup::new();
    let photo = s.of_tour("same.jpg", Some("2026-05-01T12:00:00Z"));
    let (folder, path) = s.folder("a", &["same.jpg", "IMG-20240101-1.jpg"]);
    let other = s.id(&path.join("IMG-20240101-1.jpg"));
    s.hand_over();
    assert_eq!(s.hits(json!({})), [photo, other]);
    assert_eq!(s.counts(json!({})), (2, 2, 2));
    // It is in the folder all the same.
    assert_eq!(
        s.hits(json!({ "source": { "folder": folder } })),
        [photo, other]
    );
    assert_eq!(s.hits(json!({ "source": "tours" })), [photo]);
    // A label of either holds.
    s.label(s.id(&path.join("same.jpg")), &["Berg"]);
    assert_eq!(s.hits(json!({ "text": "berg" })), [photo]);

    // A second tour with it.
    let gpx = GPX.replace("2027-", "2026-");
    let tour = s.place.app.import_gpx(&gpx, None).unwrap()[0].id;
    let file = path.join("same.jpg");
    s.place.app.add_photo_file(tour, &file, 0).unwrap();
    s.hand_over();
    assert_eq!(s.counts(json!({})), (2, 2, 1));

    // Without its file, the tour has nothing to show.
    for photo in s.place.app.tour_photos().unwrap().photos {
        fs::remove_file(s.place.app.photo_file(photo.0.media).unwrap()).unwrap();
    }
    s.place.photos.forget_found();
    assert_eq!(s.hits(json!({})), [other, s.id(&file)]);
}

#[test]
fn words_and_kinds_find_what_has_a_label() {
    let s = Setup::new();
    let tour = s.of_tour("tour", Some("2026-05-01T12:00:00Z"));
    let (_, path) = s.folder("a", &["IMG-20250101-1.jpg", "IMG-20240101-1.jpg"]);
    let of_folder = s.id(&path.join("IMG-20250101-1.jpg"));
    assert_eq!(s.counts(json!({ "text": "berg" })), (0, 3, 3));
    let app = &s.place.app;
    app.set_photo_label(tour, &label(&["Eisberg"])).unwrap();
    s.label(of_folder, &["Bergbahn"]);
    assert_eq!(s.hits(json!({ "text": "berg" })), [tour, of_folder]);
    assert_eq!(s.hits(json!({ "text": "BAHN" })), [of_folder]);
    assert_eq!(s.hits(json!({ "shows": "landscape" })), [tour, of_folder]);
    assert_eq!(s.counts(json!({ "shows": "people" })), (0, 3, 1));
    assert_eq!(
        s.counts(json!({ "text": "berg", "years": [2025, 2025] })),
        (1, 1, 0)
    );
    // Without a letter nothing is looked for.
    assert_eq!(s.counts(json!({ "text": " … " })), (3, 3, 1));
    let odd = s
        .ask(json!({ "text": "geheim", "shows": "Berge" }))
        .unwrap_err();
    assert_eq!(odd.code, "invalid");
    assert!(!odd.message.contains("geheim") && !odd.message.contains("Berge"));
}

#[test]
fn every_change_is_seen_at_the_next_search() {
    let s = Setup::new();
    let (folder, path) = s.folder("a", &["1.jpg", "2.jpg"]);
    let all = || s.counts(json!({}));
    assert_eq!(all(), (2, 2, 2));
    let kept = |s: &Setup| Arc::as_ptr(s.place.photos.memory().as_ref().unwrap());
    let first = kept(&s);
    assert_eq!(all(), (2, 2, 2));
    assert_eq!(kept(&s), first, "nothing changed, and it was read again");

    let tour = s.of_tour("tour", None);
    assert_eq!(all(), (3, 3, 3));
    s.label(s.id(&path.join("1.jpg")), &["Berg"]);
    assert_eq!(all(), (3, 3, 2));
    s.place.app.set_photo_label(tour, &label(&["See"])).unwrap();
    assert_eq!(all(), (3, 3, 1));
    // Away, all stay; missing, one goes.
    let aside = path.with_file_name("aside");
    fs::rename(&path, &aside).unwrap();
    read_all(&s.place, &s.accounts);
    assert_eq!(all(), (3, 3, 1));
    fs::rename(&aside, &path).unwrap();
    fs::remove_file(path.join("2.jpg")).unwrap();
    read_all(&s.place, &s.accounts);
    assert_eq!(all(), (2, 2, 0));
    s.place.app.delete_media(tour).unwrap();
    assert_eq!(all(), (1, 1, 0));
    let library = s.place.photos.library().unwrap();
    library.remove_folder(None, folder).unwrap();
    assert_eq!(all(), (0, 0, 0));
}

#[test]
fn an_account_finds_only_its_own() {
    let (place, accounts) = Place::signed_in("library-find");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    let tour = s.of_tour("tour", None);
    let (folder, path) = s.folder("a", &["1.jpg"]);
    assert_eq!(s.hits(json!({})), [tour, s.id(&path.join("1.jpg"))]);
    // Somebody else has the same photo, and one more.
    let library = s.place.photos.library().unwrap();
    let kim = Some(Uuid::from_u128(0xb2));
    let theirs = library.add_folder(kim, &path).unwrap();
    let stop = std::sync::atomic::AtomicBool::new(false);
    picture(&path.join("2.jpg"), "theirs");
    library
        .read_folder(kim, theirs, &[], &stop, &|_| {})
        .unwrap();
    assert_eq!(s.counts(json!({})), (2, 2, 2));
    assert!(s.hits(json!({ "source": { "folder": theirs } })).is_empty());

    s.switch(|app| app.lock());
    assert!(s.place.photos.memory().is_none(), "it stays in memory");
    for source in [json!("all"), json!({ "folder": folder })] {
        assert_eq!(code(s.ask(json!({ "source": source }))), "not_signed_in");
    }
    s.switch(|app| app.unlock(ALEX, PASSWORD));
    assert_eq!(s.counts(json!({})), (2, 2, 2));
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn an_account_that_goes_during_a_search_finds_nothing() {
    let (place, accounts) = Place::signed_in("library-find-late");
    let s = Setup {
        accounts,
        ..Setup::of(place)
    };
    s.of_tour("tour", None);
    let query = || Query {
        text: String::new(),
        shows: None,
        source: Source::All,
        years: None,
        month: None,
    };
    let (app, photos) = (&s.place.app, &s.place.photos);
    let found = photos.find_while(app, &query(), &west(), || {});
    assert_eq!(found.unwrap().total, 1);
    let found = photos.find_while(app, &query(), &west(), || s.switch(|app| app.lock()));
    assert_eq!(code(found), "busy");
    assert!(photos.memory().is_none());
    fs::remove_dir_all(&s.place.dir).unwrap();
}

#[test]
fn another_time_zone_moves_the_photos_of_tours() {
    let s = Setup::new();
    s.of_tour("night", Some("2026-03-01T01:00:00Z"));
    assert_eq!(s.months(json!({}))[0].0, named("2026-02"));
    let query = serde_json::from_value(json!({ "text": "", "source": "all" })).unwrap();
    let found = s.place.photos.find(&s.place.app, &query, &TimeZone::UTC);
    assert_eq!(found.unwrap().months[0].month, named("2026-03"));
}

#[test]
fn a_broken_library_says_so() {
    let mut s = Setup::new();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("photos.sqlite"), b"no database".repeat(100)).unwrap();
    s.place.photos = Photos::open(dir.path());
    assert_eq!(code(s.ask(json!({}))), "library_broken");
}

/// Prints how long searches take among 50.000 photos:
/// `cargo test --release -p zerogrid-base fifty_thousand -- --ignored --nocapture`.
#[test]
#[ignore = "takes a while; for the release build"]
fn fifty_thousand_photos_are_searched_in_a_moment() {
    let s = Setup::new();
    for n in 0..1_000 {
        s.of_tour(&n.to_string(), None);
    }
    let library = s.place.photos.library().unwrap();
    let folder = library.add_folder(None, &s.folders.with("a", &[])).unwrap();
    // The entries alone: no search looks at a file.
    let mut conn = rusqlite::Connection::open(s.place.dir.join("photos.sqlite")).unwrap();
    let tx = conn.transaction().unwrap();
    let words = [
        "Berg",
        "See",
        "Wald",
        "Skitour",
        "Kapelle",
        "Boot",
        "Kinder",
        "Schnee",
        "Brücke",
        "Zelt",
        "Fahrrad",
        "Sonnenuntergang",
        "Gipfelkreuz",
        "Hund",
        "Tisch",
        "Blumenwiese",
    ];
    let scattered = |n: u32| n.wrapping_mul(2_654_435_761);
    let mut photos = Vec::new();
    for n in 0..50_000_u32 {
        let photo = Uuid::now_v7();
        let print: Vec<u8> = scattered(n).to_le_bytes().repeat(8);
        // Over 15 years, one in 50 without a date.
        let time = (n % 50 != 0).then(|| ms("2011-01-01T00:00:00Z") + i64::from(n) * 9_460_800);
        tx.execute(
            "INSERT INTO photos VALUES (?1, x'', ?2, ?3, 0, NULL, NULL)",
            rusqlite::params![photo, print, time],
        )
        .unwrap();
        tx.execute(
            "INSERT INTO files VALUES (?1, ?2, 1, 1, ?3, 0)",
            rusqlite::params![folder, format!("{n}.jpg").as_bytes(), photo],
        )
        .unwrap();
        photos.push((n, photo));
    }
    // Labels do not come in the order of the photos.
    photos.sort_by_key(|(n, _)| scattered(*n));
    for (n, photo) in photos {
        let word = |step: u32| words[(n.wrapping_mul(step) >> 3) as usize % words.len()];
        let sentence = format!(
            "Zwei Personen stehen vor einem {} und blicken auf {} im Abendlicht.",
            word(7),
            word(13)
        );
        let named: Vec<&str> = [3, 5, 11, 17, 19, 23, 29, 31].map(word).to_vec();
        tx.execute(
            "INSERT INTO labels VALUES (?1, 'landscape', ?2, ?3, ?4, 'gespielt:1b', 1, 1)",
            rusqlite::params![photo, n % 3, json!(named).to_string(), sentence],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    let searches = [
        json!({}),
        json!({ "text": "berg" }),
        json!({ "text": "skitour schnee" }),
        json!({ "text": "gibtesnicht" }),
        json!({ "text": "leute am see" }),
        json!({ "text": "b" }),
        json!({ "shows": "people" }),
        json!({ "text": "hütten", "month": 7 }),
        json!({ "text": "abendlicht", "years": [2015, 2020] }),
        json!({ "text": "blumen", "source": { "folder": folder } }),
    ];
    for query in searches {
        for first in [true, false] {
            if first {
                s.place.photos.forget_found();
            }
            let began = Instant::now();
            let found = s.ask(query.clone()).unwrap();
            let searched = began.elapsed();
            let json = serde_json::to_string(&found).unwrap();
            let all = began.elapsed();
            let hits: usize = found.months.iter().map(|month| month.photos.len()).sum();
            println!(
                "{query} first {first}: {searched:.0?}, with {} KB of JSON {all:.0?}; {hits} of {}",
                json.len() / 1024,
                found.total
            );
            assert!(all.as_millis() <= 300, "{all:?}");
        }
    }
}
