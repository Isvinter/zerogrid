//! Books that were made before they could be changed: nobody kept what they are told from.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use super::*;
use crate::making::What;

impl Year {
    /// A book as it was stored then.
    pub(super) fn made_then(&self) -> Uuid {
        let id = self.made();
        self.as_then(id);
        id
    }

    pub(super) fn as_then(&self, id: Uuid) {
        let folder = self.reviews().store.folder(id);
        fs::remove_file(folder.join("told.json")).unwrap();
        for name in ["review.json", "proposal.json"] {
            let file = folder.join(name);
            let mut book: Value = serde_json::from_slice(&fs::read(&file).unwrap()).unwrap();
            for chapter in book["chapters"].as_array_mut().unwrap() {
                for page in chapter["pages"].as_array_mut().unwrap() {
                    page.as_object_mut().unwrap().remove("made_as").unwrap();
                }
            }
            fs::write(file, book.to_string()).unwrap();
        }
    }

    pub(super) fn is_told(&self, id: Uuid) -> bool {
        self.reviews().store.folder(id).join("told.json").is_file()
    }
}

/// The days and the values below the photos.
fn strip<'a>(open: &'a Value, id: &str) -> [&'a str; 2] {
    let strip = &page(open, id)["strip"];
    [&strip["date"], &strip["values"]].map(|part| part.as_str().unwrap())
}

#[test]
fn it_is_gathered_once_for_the_first_change() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_then();
    let first = year.opened(id);
    // Looking at it and taking back gather nothing.
    year.undo(id);
    assert!(!year.is_told(id));
    // Nor does a change that is refused leave anything.
    assert_eq!(
        code(year.try_change(id, count(0, 0, 9))),
        "review_not_in_book"
    );
    assert!(!year.is_told(id));

    let open = year.change(id, exchange(&first, 1));
    assert!(year.is_told(id));
    assert_eq!(on(&open, "c1")[0], on(&first, "c1-p0")[0]);
    // From now on a change does not wait for what is being made.
    let making = year.s.place.books.making();
    making.free().unwrap().begin(What::Book, Uuid::nil(), None);
    let open = year.change(id, json!({ "as_proposed": { "page": photos(1, 0) } }));
    making.end();
    assert_eq!(
        page(&open, "c1-p0")["strip"],
        page(&first, "c1-p0")["strip"]
    );
    year.undo(id);
    assert_eq!(year.undo(id)["made"], first["made"]);
}

#[test]
fn nothing_is_gathered_while_something_is_being_made() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_then();
    let edit = exchange(&year.opened(id), 1);
    let making = year.s.place.books.making();
    making.free().unwrap().begin(What::Book, Uuid::nil(), None);
    assert_eq!(code(year.try_change(id, edit.clone())), "book_busy");
    assert!(!year.is_told(id));
    making.end();
    year.change(id, edit);
    assert!(year.is_told(id));
}

/// What was done on a tour that is gone nobody knows any more, and no number is made up.
#[test]
fn a_book_whose_tour_is_gone_can_be_changed() {
    needs_ffmpeg!();
    let year = Year::new();
    let (id, first) = year.made_with_one();
    year.as_then(id);
    let [date, values] = strip(&first, "c1-p0");
    assert_eq!(values, "4,4 km · 200 Hm");
    let day: usize = date.split('.').next().unwrap().parse().unwrap();
    let hike = year.hikes[(day - 5) / 7];
    year.s.place.app.delete_track(hike).unwrap();
    // The change of another chapter leaves it as it is.
    let open = year.change(id, count(2, 1, 1));
    assert_eq!(
        page(&open, "c1-p0")["strip"],
        page(&first, "c1-p0")["strip"]
    );
    // It goes, and the one of another hike comes, which is still known.
    let [gone, other] = ["c1-p0", "c1"].map(|page| uuid(&on(&first, page)[0]));
    let open = year.change(id, put(photos(1, 0), 0, other));
    let [now, values] = strip(&open, "c1-p0");
    assert!(now != date && now.ends_with("September"));
    assert_eq!(values, "4,4 km · 200 Hm");
    // And back.
    let open = year.change(id, put(photos(1, 0), 0, gone));
    assert_eq!(strip(&open, "c1-p0"), [date, ""]);
    // The text of the chapter is that of the book.
    assert_eq!(text(&open, "c1", "text"), text(&first, "c1", "text"));
}

#[test]
fn a_book_whose_folder_is_not_connected_can_be_changed() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_then();
    year.unplug();
    let first = year.opened(id);
    let before = on(&first, "c0-p0");
    let other = if before.len() == 1 { 2 } else { 1 };
    let open = year.change(id, count(0, 0, other));
    let now = on(&open, "c0-p0");
    assert!(now.len() == other && now.iter().any(|photo| before.contains(photo)));
    assert!(strip(&open, "c0-p0")[0].ends_with("Februar"));
}

/// The second click waits for the first one, and then has all it needs.
#[test]
fn for_two_first_changes_at_once_it_is_gathered_once() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made_then();
    let first = year.opened(id);
    let remove = json!({ "remove_page": { "chapter": 2, "page": 1 } });
    let gathered = AtomicUsize::new(0);
    std::thread::scope(|threads| {
        for mut edit in [exchange(&first, 1), remove] {
            see(&first, &mut edit);
            let edit: ReviewEdit = serde_json::from_value(edit).unwrap();
            let (year, gathered) = (&year, &gathered);
            threads.spawn(move || {
                let from = year.sources();
                let gather = |scope: Scope, asked: &ReviewAsked| {
                    gathered.fetch_add(1, Ordering::SeqCst);
                    // By then the other one is there too.
                    std::thread::sleep(Duration::from_millis(300));
                    from.gather(scope, asked, &year.s.place.dir)
                };
                let reviews = year.reviews();
                let changed = reviews.change_book_from((&from, &gather), id, edit, || {});
                changed.unwrap();
            });
        }
    });
    assert_eq!(gathered.into_inner(), 1);
    let open = year.opened(id);
    assert_eq!(on(&open, "c1")[0], on(&first, "c1-p0")[0]);
    assert!(!order(&open).contains(&"c2-p1"));
    assert!(year.is_told(id));
}
