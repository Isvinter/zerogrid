//! Changing a finished review, taking that back and copying it, as the page asks for it.

mod away;
mod candidates;
mod older;
mod pages;
mod pictures;
mod random;
mod refused;
mod rewritten;
mod speed;

use std::collections::BTreeSet;
use std::path::PathBuf;

use core_book::review::{ReviewAsked, ReviewEdit};
use serde_json::Value;

use super::*;

impl Year {
    fn change_while(
        &self,
        id: Uuid,
        mut edit: Value,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Value> {
        if let Ok(open) = self.reviews().open(&self.sources(), id) {
            see(&json_of(open), &mut edit);
        }
        let edit: ReviewEdit = serde_json::from_value(edit).unwrap();
        let (reviews, from) = (self.reviews(), self.sources());
        let gather = |scope, asked: &ReviewAsked| from.gather(scope, asked, &self.s.place.dir);
        let changed = reviews.change_book_from((&from, &gather), id, edit, meanwhile);
        changed.map(json_of)
    }

    /// As a page does that shows the review as it is, unless `seen` says else.
    fn try_change(&self, id: Uuid, edit: Value) -> CommandResult<Value> {
        self.change_while(id, edit, || {})
    }

    #[track_caller]
    fn change(&self, id: Uuid, edit: Value) -> Value {
        self.try_change(id, edit).unwrap()
    }

    /// All files of a review with what is in them.
    fn files(&self, id: Uuid) -> Vec<(PathBuf, Vec<u8>)> {
        let files = fs::read_dir(self.reviews().store.folder(id)).unwrap();
        let files = files.map(|file| file.unwrap().path());
        let files = files.filter(|path| path.is_file());
        let mut files: Vec<_> = files
            .map(|path| (path.clone(), fs::read(path).unwrap()))
            .collect();
        files.sort();
        files
    }

    fn undo(&self, id: Uuid) -> Value {
        json_of(self.reviews().undo(self.scope(), id).unwrap())
    }

    fn opened(&self, id: Uuid) -> Value {
        json_of(self.open(id))
    }

    /// Puts something in the place of the folder with the maps, so that none can be read.
    fn spoil_maps(&self) {
        let maps = self.s.place.dir.join("regions");
        let _ = fs::remove_dir_all(&maps);
        fs::write(maps, "no folder").unwrap();
    }

    /// The pictures of these tests all look the same, and so do their copies. Afterwards
    /// none of the review is like a new one.
    fn tell_copies_apart(&self, id: Uuid) {
        let store = &self.reviews().store;
        for photo in store.review(id).unwrap().photos.keys() {
            let copy = store.folder(id).join(format!("photos/{photo}.jpg"));
            let bytes = fs::read(&copy).unwrap();
            fs::write(&copy, [&*bytes, b"x"].concat()).unwrap();
        }
    }
}

impl Year {
    /// A review whose page for the hikes has one photo: which of them stand there, and how
    /// many, is not the same each time, as they all look the same.
    fn made_with_one(&self) -> (Uuid, Value) {
        let id = self.made();
        (id, self.change(id, count(1, 0, 1)))
    }
}

/// The page with this id.
#[track_caller]
fn page<'a>(open: &'a Value, id: &str) -> &'a Value {
    let mut pages = open["made"]["pages"].as_array().unwrap().iter();
    pages.find(|page| page["id"] == id).unwrap()
}

/// The ids of all pages in their order.
fn order(open: &Value) -> Vec<&str> {
    let pages = open["made"]["pages"].as_array().unwrap().iter();
    pages.map(|page| page["id"].as_str().unwrap()).collect()
}

/// The photos of a page.
#[track_caller]
fn on(open: &Value, id: &str) -> Vec<Value> {
    let fields = page(open, id)["fields"].as_array().unwrap();
    fields.iter().map(|field| field["photo"].clone()).collect()
}

#[track_caller]
fn uuid(photo: &Value) -> Uuid {
    photo.as_str().unwrap().parse().unwrap()
}

#[track_caller]
fn text<'a>(open: &'a Value, id: &str, what: &str) -> &'a Value {
    let mut texts = page(open, id)["texts"].as_array().unwrap().iter();
    texts.find(|text| text["what"] == what).unwrap()
}

/// Tells for a field what is there.
fn see(open: &Value, edit: &mut Value) {
    for (kind, edit) in edit.as_object_mut().unwrap() {
        let at = match &**kind {
            "photo" => edit["page"].clone(),
            "leave_out" => json!({ "photos": [edit["chapter"], edit["page"]] }),
            _ => continue,
        };
        let mut pages = open["made"]["pages"].as_array().into_iter().flatten();
        let on = pages.find(|page| page["page"] == at);
        if let Some(on) = on.filter(|_| edit.get("seen").is_none()) {
            let field = edit["field"].as_u64().unwrap() as usize;
            edit["seen"] = on["fields"][field]["photo"].clone();
        }
    }
}

fn title(text: &str) -> Value {
    json!({ "title": text })
}

fn put(page: Value, field: usize, with: Uuid) -> Value {
    json!({ "photo": { "page": page, "field": field, "with": with } })
}

fn photos(chapter: usize, page: usize) -> Value {
    json!({ "photos": [chapter, page] })
}

fn count(chapter: usize, page: usize, count: usize) -> Value {
    json!({ "count": { "chapter": chapter, "page": page, "count": count } })
}

/// The first photo of a chapter for the large one at its beginning: that tells the strips of
/// the chapter anew.
fn exchange(open: &Value, chapter: usize) -> Value {
    let large = uuid(&on(open, &format!("c{chapter}"))[0]);
    put(photos(chapter, 0), 0, large)
}

#[test]
fn a_change_gives_back_the_review_and_can_be_taken_back() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let first = year.opened(id);
    assert_eq!(first["undo"], false);
    let open = year.change(id, title("  Für Oma "));
    assert_eq!(text(&open, "cover", "title")["text"], "Für Oma");
    assert_eq!(open["entry"]["title"], "Für Oma");
    assert_eq!((&open["undo"], &open), (&json!(true), &year.opened(id)));

    // A photo of the days on skis goes to the December of Emma, and hers there. The strips
    // tell it, and the other chapter stays as it is.
    let [snow, emma] = ["c0-p0", "c2-p1"].map(|page| on(&first, page)[0].clone());
    let open = year.change(id, put(photos(2, 1), 0, uuid(&snow)));
    assert!(on(&open, "c2-p1").contains(&snow) && on(&open, "c0-p0").contains(&emma));
    for (id, as_proposed) in [("c0-p0", false), ("c2-p1", false), ("c2-p0", true)] {
        let page = page(&open, id);
        assert_eq!(page["actions"]["as_proposed"], as_proposed, "{id}");
    }
    assert_ne!(
        page(&open, "c0-p0")["strip"]["date"],
        page(&first, "c0-p0")["strip"]["date"]
    );
    for same in ["numbers", "map", "c1", "c1-p0", "closing"] {
        assert_eq!(page(&open, same), page(&first, same));
    }

    // Base was closed in between.
    let place = &year.s.place;
    let again = Reviews::new(&place.dir, place.books.making().clone());
    let back = json_of(again.undo(year.scope(), id).unwrap());
    assert_eq!(back["undo"], true);
    assert_eq!(back["made"]["pages"][4], first["made"]["pages"][4]);
    let back = year.undo(id);
    assert_eq!(back, first);
    // Nothing is left to take back.
    assert_eq!(year.undo(id), first);
}

#[test]
fn a_found_photo_is_read_in() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, _) = year.made_with_one();
    // One of a tour and one of a folder, long ago and without a date.
    let tour = year.s.of_tour("tour", Some("1999-05-01T10:00:00Z"));
    let (_, folder) = year.s.folder("b", &["Oma.jpg"]);
    let undated = year.s.id(&folder.join("Oma.jpg"));
    year.tell_copies_apart(id);
    let open = year.change(id, put(photos(1, 0), 0, tour));
    assert_eq!(on(&open, "c1-p0"), [json!(tour)]);
    // Of a day nobody told of here: no value may stand beside it.
    let strip = &page(&open, "c1-p0")["strip"];
    assert_eq!(
        (&strip["date"], &strip["values"]),
        (&json!("1. Mai 1999"), &json!(""))
    );
    year.tell_copies_apart(id);
    let open = year.change(id, put(json!("cover"), 0, undated));
    assert_eq!(on(&open, "cover"), [json!(undated)]);

    // The originals may go, and what is in the book can still be moved.
    fs::remove_file(folder.join("Oma.jpg")).unwrap();
    let open = year.change(id, put(photos(0, 0), 0, undated));
    assert!(on(&open, "c0-p0").contains(&json!(undated)));
    // Taken back beyond its coming it is new again, and gone.
    for _ in 0..2 {
        year.undo(id);
    }
    let gone = year.try_change(id, put(photos(0, 0), 0, undated));
    assert_eq!(code(gone), "review_photo_gone");
    let unknown = year.try_change(id, put(photos(0, 0), 0, Uuid::now_v7()));
    assert_eq!(code(unknown), "review_photo_gone");
}

/// The photo of a page that shows it now, and nothing stands twice.
#[track_caller]
fn stands_once(open: &Value, page: &str, photo: Uuid) {
    let all = order(open).into_iter().flat_map(|page| on(open, page));
    assert_eq!(all.filter(|on| *on == json!(photo)).count(), 1);
    assert!(on(open, page).contains(&json!(photo)));
}

#[test]
fn a_photo_that_has_another_id_by_now_is_the_same() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let of_folder = uuid(&on(&year.opened(id), "c0-p0")[0]);
    let days = ["0206-1", "0206-2", "0207-1", "0207-2", "0213-1"];
    let names = days.map(|day| format!("IMG-2025{day}.jpg"));
    let is_it = |name: &&String| year.s.id(&year.path.join(name)) == of_folder;
    let name = names.iter().find(is_it).unwrap();
    // The same file, which nobody has read there yet.
    let of_tour = year.s.of_tour(name, Some("2025-02-07T12:00:00Z"));
    let onto_cover = put(json!("cover"), 0, of_tour);
    stands_once(&year.change(id, onto_cover.clone()), "cover", of_folder);
    year.undo(id);
    // Also if the copy was made in another way.
    year.tell_copies_apart(id);
    stands_once(&year.change(id, onto_cover), "cover", of_folder);
}

#[test]
fn a_copy_is_opened_and_goes_its_own_way() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, scope) = (year.made(), year.scope());
    let reviews = year.reviews();
    let made = year.opened(id);
    let first = year.change(id, count(2, 1, 1));
    // Links need no room.
    let nothing = |_: &Path| Ok(0);
    let copy = reviews.copy(scope, id, " Für Opa ", &nothing).unwrap();
    let copy = json_of(copy);
    assert_eq!(text(&copy, "cover", "title")["text"], "Für Opa");
    assert_eq!(
        (&copy["undo"], &copy["entry"]["stage"]),
        (&json!(false), &json!("finished"))
    );
    assert_eq!(
        (page(&copy, "c2-p1"), &copy["asked"]),
        (page(&first, "c2-p1"), &first["asked"])
    );
    let copy = uuid(&copy["entry"]["id"]);
    assert_eq!(reviews.count(scope), 2);
    reviews.delete(scope, id).unwrap();
    let back = year.change(copy, json!({ "as_proposed": { "page": photos(2, 1) } }));
    assert_eq!(page(&back, "c2-p1")["actions"]["as_proposed"], true);
    assert!(on(&back, "c2-p1") == on(&made, "c2-p1") && on(&first, "c2-p1").len() == 1);

    let long = "x".repeat(81);
    let refused = reviews.copy(scope, copy, &long, &MUCH).unwrap_err();
    assert_eq!((refused.code, refused.most), ("review_too_long", Some(80)));
    // Without a title it has that of the other one.
    let third = json_of(reviews.copy(scope, copy, "  ", &MUCH).unwrap());
    assert_eq!(text(&third, "cover", "title")["text"], "Für Opa");
}

#[test]
fn a_pdf_has_the_pages_as_they_are_now() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, open) = year.made_with_one();
    let before = order(&open).len();
    let out = tempfile::tempdir().unwrap();
    let pdf = |name: &str, print| {
        let to = out.path().join(name);
        let saved = year
            .reviews()
            .save_pdf(&|| year.scope(), id, print, &to)
            .unwrap();
        saved.pages
    };
    assert_eq!(pdf("a.pdf", false), before);
    year.change(id, json!({ "hide": { "page": "map", "hidden": true } }));
    assert_eq!(pdf("b.pdf", false), before - 1);
    let remove = json!({ "remove_page": { "chapter": 2, "page": 1 } });
    year.change(id, remove);
    assert_eq!(pdf("c.pdf", false), before - 2);
    // A page without a photo can be looked at, but nobody wants it on paper.
    let out_of = json!({ "leave_out": { "chapter": 1, "page": 0, "field": 0 } });
    let open = year.change(id, out_of);
    assert_eq!(page(&open, "c1-p0")["empty"], true);
    assert_eq!(on(&open, "c1-p0"), [Value::Null]);
    assert_eq!(order(&open).len(), before - 2);
    assert_eq!(pdf("d.pdf", false), before - 3);
    let blank = open["made"]["blank_pages"].as_u64().unwrap() as usize;
    assert_eq!(pdf("e.pdf", true), before - 3 + blank);
}
