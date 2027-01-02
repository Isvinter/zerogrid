//! Photos that come, go and change places, and texts. Cuts, colours, whole pages and what
//! is refused are in the parts.

mod moved;
mod pages;
pub mod random;
mod refused;
mod stored;
mod untold;

use super::*;
use crate::review::told::testing::{Finished, finished, known, of_day};
use crate::review::{ReviewKind, choose_review_colours};
use ReviewEditError::{Changed, NoOther, NoProposal, NotHere, NotTold};
use ReviewPage::{Closing, Cover, Map, Numbers, Opener, Photos};

/// The book of [`finished`], and how it was made.
pub struct Book {
    pub review: Review,
    pub proposed: Review,
    pub told: ReviewTold,
}

pub fn book_of(kind: ReviewKind) -> Book {
    let Finished {
        mut review, told, ..
    } = finished(kind);
    choose_review_colours(&mut review);
    Book {
        proposed: review.clone(),
        review,
        told,
    }
}

fn book() -> Book {
    book_of(ReviewKind::Mixed)
}

impl Book {
    /// As the page sends it that shows this review.
    pub fn as_seen(&self, mut edit: ReviewEdit) -> ReviewEdit {
        match &mut edit {
            ReviewEdit::Photo {
                page, field, seen, ..
            } => *seen = self.there(*page, *field),
            ReviewEdit::LeaveOut {
                chapter,
                page,
                field,
                seen,
            } => *seen = self.there(Photos(*chapter, *page), *field),
            _ => {}
        }
        edit
    }

    pub fn there(&self, page: ReviewPage, field: usize) -> Option<Uuid> {
        self.review.fields_on(page).get(field)?.1
    }

    fn apply(&mut self, edit: ReviewEdit) -> Result<(), ReviewEditError> {
        apply_review(&mut self.review, &self.proposed, Some(&self.told), edit)
    }

    #[track_caller]
    fn change(&mut self, edit: ReviewEdit) {
        let edit = self.as_seen(edit);
        self.apply(edit).unwrap();
    }

    #[track_caller]
    fn put(&mut self, page: ReviewPage, field: usize, with: Uuid) {
        self.change(put(page, field, with));
    }

    /// The photos of a page, whatever their order.
    fn all_on(&self, page: ReviewPage) -> Vec<Uuid> {
        let fields = self.review.fields_on(page).into_iter();
        let mut photos: Vec<Uuid> = fields.filter_map(|(_, photo)| photo).collect();
        photos.sort_unstable();
        photos
    }

    /// Date, place and values below the photos of a page.
    fn below(&self, chapter: usize, page: usize) -> [&str; 3] {
        let page = &self.review.chapters[chapter].pages[page];
        [&page.date, page.shown_place(), &page.values]
    }

    fn as_proposed(&self, page: ReviewPage) -> Option<bool> {
        page_actions(&self.review, Some(&self.proposed), page).as_proposed
    }

    /// All but these pages are as they were made.
    #[track_caller]
    fn rest_is_as_made(&self, but: &[ReviewPage]) {
        let pages = self.proposed.pages().into_iter();
        for page in pages.filter(|page| !but.contains(page) && ![Map, Closing].contains(page)) {
            assert_eq!(self.as_proposed(page), Some(true), "{page:?}");
        }
    }
}

fn put(page: ReviewPage, field: usize, with: Uuid) -> ReviewEdit {
    let seen = None;
    ReviewEdit::Photo {
        page,
        field,
        with,
        seen,
    }
}

fn out(chapter: usize, page: usize, field: usize) -> ReviewEdit {
    let seen = None;
    ReviewEdit::LeaveOut {
        chapter,
        page,
        field,
        seen,
    }
}

fn count(chapter: usize, page: usize, count: usize) -> ReviewEdit {
    ReviewEdit::Count {
        chapter,
        page,
        count,
    }
}

fn insert(chapter: usize, after: Option<usize>) -> ReviewEdit {
    ReviewEdit::InsertPage { chapter, after }
}

fn back(page: ReviewPage) -> ReviewEdit {
    ReviewEdit::AsProposed { page }
}

fn sorted<const N: usize>(mut photos: [Uuid; N]) -> [Uuid; N] {
    photos.sort_unstable();
    photos
}

#[test]
fn a_photo_of_a_neighbouring_day_brings_what_was_ridden_on_it() {
    let mut book = book();
    assert_eq!(book.below(1, 1), ["4. August", "Dorf 4", "40 km"]);
    let new = of_day(8, 5, 5);
    book.put(Photos(1, 1), 0, new);
    assert_eq!(book.all_on(Photos(1, 1)), [new]);
    assert_eq!(book.below(1, 1), ["5. August", "Kogel 5, 2.000 m", "50 km"]);
    // That counts only once, and the ride of the 4th is on no page any more.
    assert_eq!(book.below(1, 0)[2], "30 km");
    assert_eq!(
        book.below(1, 2)[..2],
        ["5. – 6. August", "Kogel 5, 2.000 m"]
    );
    assert_eq!(book.below(1, 2)[2], "60 km");
    assert_eq!(book.review.place_of(of_day(8, 4, 2)), None);
    book.rest_is_as_made(&[Photos(1, 1)]);
}

#[test]
fn photos_of_two_chapters_change_places() {
    let mut book = book();
    let (skied, ridden) = (of_day(2, 20, 1), of_day(8, 4, 2));
    book.put(Photos(1, 1), 0, skied);
    assert_eq!(book.all_on(Photos(1, 1)), [skied]);
    assert_eq!(book.below(1, 1), ["20. Februar", "Kogel 20, 2.000 m", ""]);
    let others = sorted([of_day(2, 20, 2), of_day(2, 21, 1), ridden]);
    assert_eq!(book.all_on(Photos(0, 1)), others);
    // Nobody skied from February to August.
    assert_eq!(book.below(0, 1)[0], "20. Februar – 4. August");
    assert_eq!(book.below(0, 1)[2], "");
    book.rest_is_as_made(&[Photos(1, 1), Photos(0, 1)]);
    // And on a page with one opener.
    let opener = book.there(Opener(0), 0);
    book.put(Opener(0), 0, skied);
    assert_eq!(book.there(Photos(1, 1), 0), opener);
    assert_eq!(book.below(1, 1)[0], "10. Februar");
}

#[test]
fn a_tour_of_several_days_goes_where_all_of_them_are() {
    let mut book = book();
    assert_eq!(book.below(0, 0)[2], "30 km · 900 Hm");
    let last = book.all_on(Photos(0, 0))[1];
    assert_eq!(last, of_day(2, 12, 1));
    let field = book.review.place_of(last).unwrap().1;
    book.put(Photos(0, 0), field, of_day(2, 10, 3));
    assert_eq!(book.below(0, 0), ["10. Februar", "Kogel 10, 2.000 m", ""]);
    // On its last day it is not told either.
    book.change(count(0, 0, 1));
    book.put(Photos(0, 0), 0, of_day(2, 12, 2));
    assert_eq!(book.below(0, 0)[0], "12. Februar");
    assert_eq!(book.below(0, 0)[2], "");
    // From the 10th to the 21st is also what was between.
    let field = book.review.place_of(of_day(2, 20, 2)).unwrap().1;
    book.put(Photos(0, 1), field, of_day(2, 10, 4));
    let all = "38 km · 1.950 Hm · 1 Flug, 0:30 h";
    assert_eq!(book.below(0, 1)[0], "10. – 21. Februar");
    assert_eq!(book.below(0, 1)[2], all);
}

#[test]
fn a_photo_the_user_found_has_its_date_and_is_forgotten_when_it_goes() {
    let mut book = book();
    let found = Uuid::from_u128(77);
    let photo = crate::calendar::CalendarPhoto {
        months: Vec::new(),
        ..known(8, 20, 1, 0)
    };
    book.review.photos.insert(found, photo);
    book.put(Photos(1, 3), 0, found);
    let there = book.review.place_of(found).unwrap();
    assert_eq!(there.0, Photos(1, 3));
    assert_eq!(book.below(1, 3)[0], "6. – 20. August");
    book.change(out(1, 3, there.1));
    assert_eq!(book.below(1, 3)[0], "6. August");
    assert!(!book.review.photos.contains_key(&found));
    // One of the chapter stays to choose from, and so does one of the proposal.
    let gone = book.all_on(Photos(1, 3))[0];
    book.change(out(1, 3, 0));
    assert!(book.review.photos.contains_key(&gone));
    assert_eq!(book.review.photos.len(), book.proposed.photos.len());
}

#[test]
fn a_photo_on_a_hidden_page_is_as_good_as_free() {
    let mut book = book();
    let hide = |page, hidden| ReviewEdit::Hide { page, hidden };
    let of_numbers = book.there(Numbers, 0).unwrap();
    assert_eq!(book.review.place_of(of_numbers), Some((Numbers, 0)));
    book.change(hide(Numbers, true));
    assert!(!book.review.pages().contains(&Numbers));
    assert_eq!(book.review.place_of(of_numbers), None);
    let gone = book.there(Photos(1, 1), 0).unwrap();
    book.put(Photos(1, 1), 0, of_numbers);
    assert_eq!(book.review.place_of(of_numbers), Some((Photos(1, 1), 0)));
    // It is free, and comes up again with the page.
    assert_eq!(book.review.place_of(gone), None);
    book.change(hide(Numbers, false));
    assert_eq!(book.there(Numbers, 0), Some(gone));
    // While it is hidden nothing can be changed there.
    book.change(hide(Numbers, true));
    let refused = book.as_seen(put(Numbers, 0, of_numbers));
    assert_eq!(book.apply(refused), Err(NotHere));
    assert_eq!(book.apply(back(Numbers)), Err(NotHere));
    // Only what the book has can be hidden, and no other page.
    for page in [Map, Cover, Opener(0), Photos(0, 0)] {
        assert_eq!(book.apply(hide(page, true)), Err(NotHere), "{page:?}");
    }
    book.change(hide(Closing, true));
    assert_eq!(book.review.pages().last(), Some(&Photos(2, 2)));
    let mut family = book_of(ReviewKind::Family);
    assert_eq!(family.apply(hide(Numbers, true)), Err(NotHere));
}

#[test]
fn a_book_for_the_family_stays_without_values() {
    let mut book = book_of(ReviewKind::Family);
    book.put(Photos(1, 1), 0, of_day(8, 5, 5));
    assert_eq!(book.below(1, 1), ["5. August", "Kogel 5, 2.000 m", ""]);
    let pages = book.review.chapters.iter().flat_map(|c| &c.pages);
    assert!(pages.clone().all(|page| page.values.is_empty()));
}

#[test]
fn a_page_goes_on_with_one_photo_less_and_at_last_without_any() {
    let mut book = book();
    let all = book.all_on(Photos(1, 2));
    book.change(out(1, 2, 1));
    let left = book.all_on(Photos(1, 2));
    assert_eq!(left.len(), 2);
    assert!(left.iter().all(|photo| all.contains(photo)));
    assert_eq!(book.review.chapters[1].pages[2].cut.count(), 2);
    for _ in 0..2 {
        book.change(out(1, 2, 0));
    }
    let empty = &book.review.chapters[1].pages[2];
    assert_eq!((&empty.photos, empty.cut.count()), (&vec![None], 1));
    assert_eq!(book.below(1, 2), ["", "", ""]);
    // To be seen, but not in the PDF; and it can be filled again.
    assert!(book.review.pages().contains(&Photos(1, 2)));
    assert!(!book.review.printed().contains(&Photos(1, 2)));
    book.change(out(1, 2, 0));
    book.put(Photos(1, 2), 0, of_day(8, 5, 4));
    assert!(book.review.printed().contains(&Photos(1, 2)));
    assert_eq!(book.below(1, 2)[0], "5. August");
}

/// Also where there was no photo.
#[test]
fn a_photo_changes_places_with_an_empty_field() {
    let mut book = book();
    book.review.chapters[1].pages[3].photos[0] = None;
    let opener = book.there(Opener(1), 0).unwrap();
    book.put(Photos(1, 3), 0, opener);
    assert!(book.all_on(Photos(1, 3)).contains(&opener));
    assert_eq!(book.review.chapters[1].opener, None);
    assert!(book.review.pages().contains(&Opener(1)));
    book.put(Opener(1), 0, opener);
    assert_eq!(book.there(Opener(1), 0), Some(opener));
    assert_eq!(book.all_on(Photos(1, 3)).len(), 1);
}

#[test]
fn texts_are_the_users_until_they_take_them_back() {
    let mut book = book();
    let title = |title: Option<&str>| ReviewEdit::ChapterTitle {
        chapter: 1,
        title: title.map(Into::into),
    };
    let text = |chapter, text: Option<&str>| ReviewEdit::ChapterText {
        chapter,
        text: text.map(Into::into),
    };
    let place = |place: Option<&str>| ReviewEdit::Place {
        chapter: 1,
        page: 1,
        place: place.map(Into::into),
    };
    book.change(ReviewEdit::Title("Unser Jahr".into()));
    book.change(ReviewEdit::Below(String::new()));
    book.change(title(Some("An der Küste")));
    book.change(text(1, Some("")));
    book.change(place(Some("Am Hafen")));
    let chapter = &book.review.chapters[1];
    assert_eq!(book.review.cover.title, "Unser Jahr");
    assert_eq!(book.review.cover.below, "");
    assert_eq!(
        (chapter.shown_title(), chapter.shown_text()),
        ("An der Küste", "")
    );
    // What was made is still there.
    assert_eq!((&*chapter.title, &*chapter.text), ("Titel 2", "Geheimtext"));
    // The place goes with no photo, and neither does any other text.
    book.put(Photos(1, 1), 0, of_day(8, 5, 5));
    assert_eq!(book.below(1, 1), ["5. August", "Am Hafen", "50 km"]);
    for page in [Cover, Opener(1), Photos(1, 1)] {
        book.change(back(page));
    }
    assert_eq!(book.review.cover.title, "Unser Jahr");
    assert_eq!(book.review.chapters[1].shown_title(), "An der Küste");
    assert_eq!(book.below(1, 1), ["4. August", "Am Hafen", "40 km"]);

    // No title is none; but there may be no text and no place.
    book.change(ReviewEdit::Title("  ".into()));
    book.change(title(Some(" ")));
    book.change(text(1, None));
    book.change(place(Some("")));
    assert_eq!(book.review.cover.title, book.proposed.cover.title);
    assert_eq!(book.review.chapters[1].own_title, None);
    assert_eq!(book.review.chapters[1].shown_text(), "Geheimtext");
    assert_eq!(book.below(1, 1)[1], "");
    book.change(place(None));
    assert_eq!(book.below(1, 1)[1], "Dorf 4");

    // A month has a title, but no text.
    assert_eq!(book.apply(text(2, Some("Neu"))), Err(NotHere));
    let of_month = ReviewEdit::ChapterTitle {
        chapter: 2,
        title: Some("Herbst".into()),
    };
    book.change(of_month);
    assert_eq!(book.review.chapters[2].shown_title(), "Herbst");
}

#[test]
fn a_crop_goes_with_its_photo() {
    let mut book = book();
    let photo = book.there(Photos(1, 1), 0).unwrap();
    let part = Crop { x: 0.2, y: 0.9 };
    let crop = |photo, crop: Option<Crop>| ReviewEdit::Crop { photo, crop };
    book.change(crop(photo, Some(part)));
    assert_eq!(book.review.photos[&photo].crop, Some(part));
    assert_eq!(book.as_proposed(Photos(1, 1)), Some(false));
    book.put(Opener(0), 0, photo);
    assert_eq!(book.review.photos[&photo].crop, Some(part));
    book.change(back(Photos(1, 1)));
    assert_eq!(book.review.photos[&photo].crop, None);
    book.rest_is_as_made(&[]);

    let beyond = Crop { x: 1.2, y: 0.5 };
    let refused = book.apply(crop(photo, Some(beyond)));
    assert_eq!(refused, Err(ReviewEditError::Crop));
    let free = of_day(8, 5, 5);
    assert_eq!(book.apply(crop(free, None)), Err(Changed));
}
