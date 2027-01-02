//! Books that were made before they could be changed, while something of their year is away
//! for a moment. In the end they tell the same as one that has what it is told from.

use core_book::review::{Ground, Heights, Place as Named, PlaceKind};

use super::super::named::in_the_mountains;
use super::super::year::folder_of;
use super::*;
use crate::making::What;

const HIKES: usize = 1;

impl Year {
    /// A book that was made then, and the same one with what it is told from.
    fn then_and_now(&self, id: Uuid) -> [Uuid; 2] {
        let copy = self.reviews().copy(self.scope(), id, "", &MUCH).unwrap();
        self.as_then(id);
        [id, uuid(&json_of(copy)["entry"]["id"])]
    }

    /// The same change of both, and what each of them tells then.
    #[track_caller]
    fn both(&self, books: [Uuid; 2], edit: &Value) -> [Vec<Strip>; 2] {
        books.map(|id| strips(&self.change(id, edit.clone())))
    }
}

/// The page, and the date, the place and the values below its photos.
type Strip = (String, [String; 3]);

fn strips(open: &Value) -> Vec<Strip> {
    let pages = open["made"]["pages"].as_array().unwrap().iter();
    let pages = pages.filter(|page| page["strip"].is_object());
    let strips = pages.map(|page| {
        let strip = &page["strip"];
        let parts = ["date", "place", "values"];
        let parts = parts.map(|part| match &strip[part] {
            Value::String(text) => text.clone(),
            place => place["text"].as_str().unwrap().to_owned(),
        });
        (page["id"].as_str().unwrap().to_owned(), parts)
    });
    strips.collect()
}

fn without_places(strips: &[Strip]) -> Vec<[&str; 3]> {
    let strips = strips.iter();
    let strips = strips.map(|(page, [date, _, values])| [&**page, date, values]);
    strips.collect()
}

/// That of a page.
#[track_caller]
fn strip<'a>(strips: &'a [Strip], id: &str) -> [&'a str; 3] {
    let (_, strip) = strips.iter().find(|(page, _)| page == id).unwrap();
    strip.each_ref().map(|part| &**part)
}

/// As after an update of Base, when such a book is most likely changed for the first time.
#[test]
fn a_change_waits_for_the_values_of_the_tours() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, first) = year.made_with_one();
    let books = year.then_and_now(id);
    let [old, _] = books;
    let edit = exchange(&first, HIKES);
    year.update();
    let before = year.files(old);
    let refused = year.try_change(old, edit.clone());
    assert_eq!(code(refused), "review_values_away");
    assert_eq!(year.files(old), before);

    // They are made just after the year was gathered without them.
    let (reviews, from) = (year.reviews(), year.sources());
    let gather = |scope: Scope, asked: &ReviewAsked| {
        let gathered = from.gather(scope, asked, &year.s.place.dir);
        year.refresh();
        gathered
    };
    let mut seen = edit.clone();
    see(&first, &mut seen);
    let seen: ReviewEdit = serde_json::from_value(seen).unwrap();
    let refused = reviews.change_book_from((&from, &gather), old, seen, || {});
    assert_eq!(code(refused.map(json_of)), "review_values_away");
    assert_eq!(year.files(old), before);

    let [old_strips, strips] = year.both(books, &edit);
    assert_eq!(old_strips, strips);
    assert_eq!(strip(&strips, "c1-p0")[2], "4,4 km · 200 Hm");
    assert!(year.is_told(old));
}

/// Another device with a newer Base has made them, in a shape that this one cannot read.
#[test]
fn a_change_does_not_wait_for_values_that_never_come() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, first) = year.made_with_one();
    let books = year.then_and_now(id);
    let [old, _] = books;
    let edit = exchange(&first, HIKES);
    year.set_values(Some(r#"{"v":999,"sections":{}}"#));
    let [old_strips, strips] = year.both(books, &edit);
    let [date, place, values] = strip(&strips, "c1-p0");
    assert_eq!(values, "4,4 km · 200 Hm");
    assert_eq!(strip(&old_strips, "c1-p0"), [date, place, ""]);
    assert!(!year.is_told(old));
    // This Base can be updated too.
    year.update();
    year.refresh();
    let back = exchange(&year.opened(old), HIKES);
    let [old_strips, strips] = year.both(books, &back);
    assert_eq!(old_strips, strips);
    assert!(year.is_told(old));
}

#[test]
fn a_change_that_tells_nothing_anew_waits_for_nothing() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, first) = year.made_with_one();
    let books = year.then_and_now(id);
    let [old, _] = books;
    year.update();
    let making = year.s.place.books.making();
    making.free().unwrap().begin(What::Book, Uuid::nil(), None);
    let (chapter, page) = (HIKES, 0);
    for edit in [
        title("Für Oma"),
        json!({ "chapter_text": { "chapter": chapter, "text": "Zu Fuß." } }),
        json!({ "place": { "chapter": chapter, "page": page, "place": "Oben" } }),
        json!({ "place": { "chapter": chapter, "page": page, "place": null } }),
        json!({ "hide": { "page": "map", "hidden": true } }),
    ] {
        let [old_strips, strips] = year.both(books, &edit);
        assert_eq!(old_strips, strips);
        assert!(!year.is_told(old));
    }
    making.end();
    // What was not there then is not missing for good.
    year.refresh();
    let [old_strips, strips] = year.both(books, &exchange(&first, HIKES));
    assert_eq!(old_strips, strips);
    assert_eq!(strip(&strips, "c1-p0")[2], "4,4 km · 200 Hm");
    assert!(year.is_told(old));
}

/// On a page with a hike and a day nobody recorded, whose photo is in the folder: without that
/// day nothing would say that the page tells only of days of its chapter.
#[test]
fn a_change_goes_on_without_a_folder_and_nothing_is_kept_then() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let list = year.list(id);
    let (from, to) = (At::Loose(date(11, 10)), Some(list.chapters[HIKES].id));
    year.edit(id, OutlineEdit::Move { from, to }).unwrap();
    year.run(&year.begin(id), &PLAIN);
    let of_folder = year.s.id(&year.path.join("IMG-20251110-1.jpg"));
    let on_page = |id| on(&year.opened(id), "c1-p0");
    year.change(id, count(HIKES, 0, 2));
    if !on_page(id).contains(&json!(of_folder)) {
        let empty = on_page(id).iter().position(Value::is_null);
        let field = empty.unwrap_or(0);
        year.change(id, put(photos(HIKES, 0), field, of_folder));
    }
    // The one of a hike that stands beside it goes, and that of another one comes.
    let other = |id| {
        let of_hike = |photo: &Value| *photo != json!(of_folder);
        let field = on_page(id).iter().position(of_hike).unwrap();
        let large = uuid(&on(&year.opened(id), "c1")[0]);
        put(photos(HIKES, 0), field, large)
    };
    let books = year.then_and_now(id);
    let [old, _] = books;

    year.unplug();
    let [old_strips, strips] = year.both(books, &other(old));
    assert_eq!(without_places(&old_strips), without_places(&strips));
    let [date, _, values] = strip(&old_strips, "c1-p0");
    assert!(date.ends_with(" – 10. November"), "{date}");
    assert!(values.contains(" km · "), "{values}");
    assert!(!year.is_told(old));

    year.plug_in();
    let [old_strips, strips] = year.both(books, &other(old));
    assert_eq!(old_strips, strips);
    assert!(year.is_told(old));
}

/// A village in the south and one in the north, far from home.
struct Villages;

const SOUTH: [f64; 2] = [14.0, 20.0];
const NORTH: [f64; 2] = [14.5, 20.0];

impl Ground for Villages {
    fn places(&self, at: [f64; 2], _: f64) -> Vec<Named> {
        let village = |name: &str, at| Named {
            name: name.into(),
            kind: PlaceKind::Town,
            at,
            ele: None,
        };
        let mut villages = vec![village("Adorf", SOUTH), village("Bdorf", NORTH)];
        villages.retain(|village| (village.at[0] - at[0]).abs() < 0.01);
        villages
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

/// Of the photos of a page some are in the folder and others are not: the place of these is
/// not that of the page, and it would stay.
#[test]
fn without_a_folder_a_page_has_no_place_rather_than_a_wrong_one() {
    needs_ffmpeg!();
    let year = Year::new();
    let (folder, path) = folder_of(&year.s, "near", &["0206-7"], "landscape");
    year.s.place.app.set_outdoor_folder(folder, true).unwrap();
    let near = year.s.id(&path.join("IMG-20250206-7.jpg"));
    let in_folder = |name: &str| year.s.id(&year.path.join(format!("IMG-2025{name}.jpg")));
    let [first, second, other] = ["0206-1", "0206-2", "0207-1"].map(in_folder);
    let id = year.made();
    year.change(id, count(0, 0, 3));
    let far = [first, second, other].map(|photo| json!(photo));
    for photo in [first, second, other] {
        let there = on(&year.opened(id), "c0-p0");
        if !there.contains(&json!(photo)) {
            let field = there.iter().position(|there| !far.contains(there));
            year.change(id, put(photos(0, 0), field.unwrap(), photo));
        }
    }
    let books = year.then_and_now(id);
    let [old, own] = books;
    let (reviews, from) = (year.reviews(), year.sources());
    let gather = |scope: Scope, asked: &ReviewAsked| {
        let mut gathered = from.gather(scope, asked, &year.s.place.dir)?;
        for photo in &mut gathered.input.photos {
            let is_far = [first, second, other].contains(&photo.offer.id);
            photo.place = match photo.offer.id == near {
                true => Some(SOUTH),
                false => is_far.then_some(NORTH).or(photo.place),
            };
        }
        Ok(gathered.on(Villages))
    };
    let change = |id: Uuid, [gone, photo]: [Uuid; 2]| {
        let open = year.opened(id);
        let field = on(&open, "c0-p0").iter().position(|on| *on == json!(gone));
        let mut edit = put(photos(0, 0), field.unwrap(), photo);
        see(&open, &mut edit);
        let edit: ReviewEdit = serde_json::from_value(edit).unwrap();
        let changed = reviews.change_book_from((&from, &gather), id, edit, || {});
        strips(&json_of(changed.unwrap()))
    };
    // A run knows no names here, but the one that was changed before has them.
    year.as_then(own);
    change(own, [other, near]);
    assert!(year.is_told(own));
    year.undo(own);

    year.unplug();
    let [old_strips, strips] = books.map(|id| change(id, [other, near]));
    assert_eq!(strip(&strips, "c0-p0"), ["6. Februar", "Bdorf", ""]);
    assert_eq!(strip(&old_strips, "c0-p0"), ["6. Februar", "", ""]);
    assert!(!year.is_told(old));

    year.plug_in();
    let [old_strips, strips] = books.map(|id| change(id, [near, other]));
    assert_eq!(strip(&strips, "c0-p0"), ["6. – 7. Februar", "Bdorf", ""]);
    assert_eq!(strip(&old_strips, "c0-p0"), strip(&strips, "c0-p0"));
    assert!(year.is_told(old));
}

#[test]
fn a_change_goes_on_without_maps_and_nothing_is_kept_then() {
    needs_ffmpeg!();
    let (year, id, peak, june) = in_the_mountains();
    year.run(&year.begin(id), &PLAIN);
    let books = year.then_and_now(id);
    let [old, own] = books;
    let (reviews, from) = (year.reviews(), year.sources());
    let gather = |scope: Scope, asked: &ReviewAsked| {
        let gathered = from.gather(scope, asked, &year.s.place.dir)?;
        // None are installed but this one.
        Ok(match gathered.maps.are_read() {
            true => gathered.on(peak.clone()),
            false => gathered,
        })
    };
    let change = |id: Uuid| {
        let open = year.opened(id);
        let mut edit = exchange(&open, june);
        see(&open, &mut edit);
        let edit: ReviewEdit = serde_json::from_value(edit).unwrap();
        let changed = reviews.change_book_from((&from, &gather), id, edit, || {});
        strips(&json_of(changed.unwrap()))
    };
    // A run knows no names here, but the one that was changed before has them.
    year.as_then(own);
    change(own);
    assert!(year.is_told(own));
    year.undo(own);

    const PEAK: &str = "Beispielspitze, 700 m";
    let page = format!("c{june}-p0");
    year.spoil_maps();
    let [old_strips, strips] = books.map(change);
    assert_eq!(without_places(&old_strips), without_places(&strips));
    let places = [&old_strips, &strips].map(|strips| strip(strips, &page)[1]);
    assert_eq!(places, ["", PEAK]);
    assert!(!year.is_told(old));

    fs::remove_file(year.s.place.dir.join("regions")).unwrap();
    let [old_strips, strips] = books.map(change);
    assert_eq!(old_strips, strips);
    assert_eq!(strip(&strips, &page)[1], PEAK);
    assert!(year.is_told(old));
}
