//! How long searches take among many photos.

use std::time::Instant;

use super::*;
use crate::faces::tests::{lay_over, print};

/// 60.000 faces: on each photo of a folder one, on every fifth two, each confirmed as
/// one of 30 persons. No print is looked at here, so they are all the same.
fn put_people(s: &Setup, photos: &[Vec<u8>]) -> Vec<Uuid> {
    let library = s.place.photos.library().unwrap();
    let persons: Vec<Uuid> = (0..30)
        .map(|n| {
            library
                .person_named(None, &format!("Emma-Lena {n}"))
                .unwrap()
        })
        .collect();
    let mut conn = rusqlite::Connection::open(s.place.dir.join("photos.sqlite")).unwrap();
    let tx = conn.transaction().unwrap();
    let print = print(1).to_bytes();
    let second = photos.iter().step_by(5);
    for (n, photo) in photos.iter().chain(second).enumerate() {
        let face = Uuid::now_v7();
        tx.execute(
            "INSERT INTO faces (id, owner, photo, x, y, w, h, width_px, score, print)
             VALUES (?1, x'', ?2, 0.1, 0.1, 0.1, 0.1, 80, 0.9, ?3)",
            rusqlite::params![face, photo, print],
        )
        .unwrap();
        let person = persons[n * 7 % 30];
        tx.execute(
            "INSERT INTO verdicts (face, person, is_them) VALUES (?1, ?2, 1)",
            rusqlite::params![face, person],
        )
        .unwrap();
    }
    tx.commit().unwrap();
    persons
}

/// So many photos of a folder over 15 years, with labels, and who is on them.
pub(crate) struct Many {
    pub folder: Uuid,
    pub prints: Vec<Vec<u8>>,
    pub persons: Vec<Uuid>,
}

/// Only the entries: none of the files is there.
pub(crate) fn fill(s: &Setup, count: u32) -> Many {
    let library = s.place.photos.library().unwrap();
    let folder = library.add_folder(None, &s.folders.with("a", &[])).unwrap();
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
    let (mut photos, mut prints) = (Vec::new(), Vec::new());
    for n in 0..count {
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
        prints.push(print);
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
    let persons = put_people(s, &prints);
    Many {
        folder,
        prints,
        persons,
    }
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
    // No search looks at a file.
    let Many {
        folder,
        prints,
        persons,
    } = fill(&s, 50_000);
    let began = Instant::now();
    lay_over(&s.place, &s.accounts);
    println!("what the user said laid over: {:.0?}", began.elapsed());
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
        json!({ "text": "emma" }),
        json!({ "text": "emma schnee" }),
        json!({ "text": "emmalena 17 leute" }),
        json!({ "person": persons[3] }),
        json!({ "person": persons[3], "text": "schnee", "month": 7 }),
    ];
    /// What happened just before a search.
    #[derive(Debug, Clone, Copy)]
    enum After {
        /// All is read.
        Start,
        Nothing,
        /// The names are put together anew.
        Rename,
        /// As a run finds faces.
        Search,
    }
    let folder_photo = prints[0].as_slice().try_into().unwrap();
    let library = s.place.photos.library().unwrap();
    library.set_faces_on(None, true).unwrap();
    for query in searches {
        for after in [After::Start, After::Nothing, After::Rename, After::Search] {
            match after {
                After::Start => s.place.photos.forget_found(),
                After::Nothing => {}
                After::Rename => {
                    let name = format!("Emma-Lena {}", Uuid::now_v7().simple());
                    library.rename_person(None, persons[4], &name).unwrap();
                    lay_over(&s.place, &s.accounts);
                }
                After::Search => drop(library.put_faces(None, &folder_photo, 1, &[]).unwrap()),
            }
            let began = Instant::now();
            let found = s.ask(query.clone()).unwrap();
            let searched = began.elapsed();
            let json = serde_json::to_string(&found).unwrap();
            let all = began.elapsed();
            let hits: usize = found.months.iter().map(|month| month.photos.len()).sum();
            println!(
                "{query} after {after:?}: {searched:.0?}, with {} KB of JSON {all:.0?}; {hits} of {}",
                json.len() / 1024,
                found.total
            );
            assert!(all.as_millis() <= 300, "{all:?}");
        }
    }
}
