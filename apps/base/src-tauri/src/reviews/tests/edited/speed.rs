//! How long the page waits for a large book.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use image::codecs::jpeg::JpegEncoder;
use image::{Rgb, RgbImage};

use super::*;

const CHAPTERS: usize = 14;
const PAGES: usize = 4;
/// So long the page may wait.
const MOST: Duration = Duration::from_millis(300);

/// A photo of 24 megapixels with much in it.
fn camera() -> Vec<u8> {
    let mut dice = 1_u32;
    let picture = RgbImage::from_fn(6000, 4000, |x, y| {
        dice = dice.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        let noise = (dice >> 27) as u8;
        let slope = |a: u32, most: u32| (a * 200 / most) as u8;
        Rgb([slope(x, 6000) + noise, slope(y, 4000) + noise, 90 + noise])
    });
    let mut bytes = Vec::new();
    let encoder = JpegEncoder::new_with_quality(&mut bytes, 92);
    picture.write_with_encoder(encoder).unwrap();
    bytes
}

/// The same with other ids for the photos.
fn with_ids(of: &Value, ids: &mut HashMap<String, String>) -> Value {
    match of {
        Value::String(text) if Uuid::parse_str(text).is_ok() => {
            let new = ids.entry(text.clone());
            json!(new.or_insert_with(|| Uuid::now_v7().to_string()))
        }
        Value::Array(all) => all.iter().map(|one| with_ids(one, ids)).collect(),
        Value::Object(all) => {
            let all = all.iter();
            all.map(|(key, one)| (key.clone(), with_ids(one, ids)))
                .collect()
        }
        other => other.clone(),
    }
}

impl Year {
    fn change_json(&self, id: Uuid, name: &str, change: impl FnOnce(&mut Value)) {
        let file = self.reviews().store.folder(id).join(name);
        let mut value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
        change(&mut value);
        fs::write(file, value.to_string()).unwrap();
    }

    /// A book of 60 pages and more, whose photos are as large as those of a camera.
    fn large(&self) -> Uuid {
        let id = self.made();
        let big = self.s.of_tour("big", Some("2025-09-05T08:30:00Z"));
        fs::write(self.s.place.app.photo_file(big).unwrap(), camera()).unwrap();
        self.change(id, put(photos(1, 0), 0, big));
        let folder = self.reviews().store.folder(id);
        let read = |name| -> Value {
            serde_json::from_slice(&fs::read(folder.join(name)).unwrap()).unwrap()
        };
        let (book, told) = (read("review.json"), read("told.json"));
        let (mut chapters, mut all_told) = (Vec::new(), Vec::new());
        let mut all_photos = book["photos"].as_object().unwrap().clone();
        for chapter in 0..CHAPTERS {
            let mut new = with_ids(&book["chapters"][0], &mut HashMap::new());
            new["opener"] = Value::Null;
            new["number"] = json!(chapter + 1);
            let mut new_told = told["chapters"][0].clone();
            let (mut pages, mut days) = (Vec::new(), Vec::new());
            for page in 0..PAGES {
                let mut ids = HashMap::new();
                let mut of = with_ids(&book["chapters"][2]["pages"][0], &mut ids);
                of["made_as"] = json!({ "page": page });
                pages.push(of);
                let of_day = with_ids(&told["chapters"][2]["days"], &mut ids);
                days.extend(of_day.as_array().unwrap().iter().cloned());
                for (old, new) in &ids {
                    let Some(photo) = book["photos"].get(old) else {
                        continue;
                    };
                    let mut photo = photo.clone();
                    (photo["width"], photo["height"]) = (json!(6000), json!(4000));
                    photo["months"] = json!([chapter]);
                    all_photos.insert(new.clone(), photo);
                    let copies = folder.join("photos");
                    let copy = copies.join(format!("{big}.jpg"));
                    fs::hard_link(copy, copies.join(format!("{new}.jpg"))).unwrap();
                }
            }
            new["pages"] = json!(pages);
            new_told["days"] = json!(days);
            chapters.push(new);
            all_told.push(new_told);
        }
        for name in ["review.json", "proposal.json"] {
            self.change_json(id, name, |book| {
                book["chapters"] = json!(chapters);
                book["photos"] = json!(all_photos);
            });
        }
        self.change_json(id, "told.json", |told| told["chapters"] = json!(all_told));
        id
    }
}

#[test]
#[ignore = "takes a while; for the release build"]
fn a_book_of_sixty_pages_is_opened_and_changed_in_a_moment() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.large();
    let open = year.opened(id);
    let review = year.reviews().store.review(id).unwrap();
    let copies = fs::read_dir(year.reviews().store.folder(id).join("photos")).unwrap();
    let bytes: u64 = copies
        .map(|copy| copy.unwrap().metadata().unwrap().len())
        .sum();
    println!(
        "{} pages, {} photos, {} MB",
        order(&open).len(),
        review.photos.len(),
        bytes / 1_000_000
    );
    assert!(order(&open).len() >= 60);

    let other = on(&open, "c9-p3")[0].clone();
    let edits = [
        ("title", title("Für Oma")),
        (
            "text of a chapter",
            json!({ "chapter_text": { "chapter": 5, "text": "Emma war dabei. ".repeat(30) } }),
        ),
        (
            "place",
            json!({ "place": { "chapter": 3, "page": 1, "place": "Im Schnee" } }),
        ),
        ("photo", put(photos(2, 1), 1, uuid(&other))),
        (
            "leave out",
            json!({ "leave_out": { "chapter": 4, "page": 0, "field": 0 } }),
        ),
        ("count", count(4, 0, 4)),
        (
            "next cut",
            json!({ "next_cut": { "chapter": 6, "page": 2 } }),
        ),
        (
            "colour",
            json!({ "next_colour": { "page": { "opener": 6 } } }),
        ),
        (
            "insert",
            json!({ "insert_page": { "chapter": 0, "after": null } }),
        ),
        (
            "remove",
            json!({ "remove_page": { "chapter": 0, "page": 0 } }),
        ),
        ("hide", json!({ "hide": { "page": "map", "hidden": true } })),
        ("back", json!({ "as_proposed": { "page": photos(2, 1) } })),
        (
            "crop",
            json!({ "crop": { "photo": other, "crop": { "x": 0.4, "y": 0.4 } } }),
        ),
    ];
    let mut all = Vec::new();
    let mut measure = |what: &str, run: &dyn Fn()| {
        let began = Instant::now();
        run();
        let took = began.elapsed();
        println!("{what}: {took:.1?}");
        all.push(took);
    };
    for _ in 0..3 {
        measure("open", &|| {
            json_of(year.open(id));
        });
    }
    let (reviews, from) = (year.reviews(), year.sources());
    for (what, mut edit) in edits {
        see(&year.opened(id), &mut edit);
        let edit: ReviewEdit = serde_json::from_value(edit).unwrap();
        measure(what, &|| {
            json_of(reviews.change_book(&from, id, edit.clone()).unwrap());
        });
    }
    for _ in 0..3 {
        measure("undo", &|| {
            year.undo(id);
        });
    }
    measure("candidates", &|| {
        let of = reviews.candidates(&from, id, core_book::review::ReviewPage::Photos(2, 0));
        json_of(of.unwrap());
    });
    measure("copy", &|| {
        json_of(reviews.copy(year.scope(), id, "", &MUCH).unwrap());
    });
    // One that has to be read in, decoded and made smaller first.
    let new = year.s.of_tour("new", Some("2025-09-05T08:31:00Z"));
    let bytes = [camera(), b"x".to_vec()].concat();
    fs::write(year.s.place.app.photo_file(new).unwrap(), bytes).unwrap();
    let began = Instant::now();
    year.change(id, put(photos(3, 0), 0, new));
    println!("a new photo: {:.1?}", began.elapsed());
    assert!(all.iter().all(|took| *took <= MOST), "{all:?}");
}
