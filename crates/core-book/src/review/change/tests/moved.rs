//! Pages that come and go.

use super::*;
use crate::review::MadeAs;

#[test]
fn a_page_that_goes_leaves_its_photos_and_its_ways() {
    let mut book = book();
    let gone = book.all_on(Photos(1, 2));
    let last = book.all_on(Photos(1, 3));
    book.change(ReviewEdit::RemovePage {
        chapter: 1,
        page: 2,
    });
    assert_eq!(book.review.chapters[1].pages.len(), 3);
    assert_eq!(book.all_on(Photos(1, 2)), last);
    // The ride of that day was on the page that is gone.
    assert_eq!(book.below(1, 2), ["6. August", "Kogel 6, 2.000 m", "60 km"]);
    assert!(
        gone.iter()
            .all(|photo| book.review.place_of(*photo).is_none())
    );
    assert!(
        gone.iter()
            .all(|photo| book.review.photos.contains_key(photo))
    );
    assert_eq!(book.as_proposed(Photos(1, 2)), Some(true));
    // It goes back to its own photos, not to those of the page that was here.
    book.put(Photos(1, 2), 0, gone[0]);
    assert_eq!(book.as_proposed(Photos(1, 2)), Some(false));
    book.change(back(Photos(1, 2)));
    assert_eq!(book.all_on(Photos(1, 2)), last);
}

/// Another page comes behind one that is there, and a month has none to open it.
#[test]
fn the_only_page_of_a_month_stays() {
    let mut book = book();
    let remove = |chapter, page| ReviewEdit::RemovePage { chapter, page };
    let can_go = |book: &Book, page| page_actions(&book.review, None, page).remove;
    for _ in 0..2 {
        assert!(can_go(&book, Photos(2, 0)));
        book.change(remove(2, 0));
    }
    let before = book.review.clone();
    assert!(!can_go(&book, Photos(2, 0)));
    assert_eq!(book.apply(remove(2, 0)), Err(NotHere));
    assert!(book.review == before);
    // Also without a photo; and with another one beside it, it can go.
    while !book.all_on(Photos(2, 0)).is_empty() {
        book.change(out(2, 0, 0));
    }
    assert_eq!(book.apply(remove(2, 0)), Err(NotHere));
    book.change(insert(2, Some(0)));
    assert!(can_go(&book, Photos(2, 0)) && can_go(&book, Photos(2, 1)));
    book.change(remove(2, 0));
    assert_eq!(book.all_on(Photos(2, 0)).len(), 2);

    // Of a chapter that has a page to open it all can go, and new ones can come.
    for _ in 0..4 {
        assert!(can_go(&book, Photos(1, 0)));
        book.change(remove(1, 0));
    }
    assert!(book.review.chapters[1].pages.is_empty());
    book.change(insert(1, None));
    assert_eq!(book.all_on(Photos(1, 0)).len(), 2);
    for page in [Cover, Numbers, Map, Opener(1), Photos(1, 9), Closing] {
        assert!(!can_go(&book, page), "{page:?}");
    }
}

/// As it could be stored before that.
#[test]
fn a_month_without_a_page_stays_as_it_is() {
    let mut book = book();
    book.review.chapters[2].pages.clear();
    book.change(out(1, 2, 0));
    book.change(ReviewEdit::Title("Unser Jahr".into()));
    assert!(book.review.chapters[2].pages.is_empty());
    let pages = book.review.pages().into_iter();
    assert!(!pages.clone().any(|page| matches!(page, Photos(2, _))));
    book.change(insert(2, None));
    assert_eq!(book.all_on(Photos(2, 0)).len(), 2);
}

#[test]
fn a_new_page_has_the_two_best_photos_that_are_free() {
    let mut book = book();
    let second = book.all_on(Photos(1, 1));
    book.change(insert(1, Some(0)));
    assert_eq!(book.review.chapters[1].pages.len(), 5);
    assert_eq!(
        book.all_on(Photos(1, 1)),
        sorted([of_day(8, 3, 3), of_day(8, 4, 3)])
    );
    assert_eq!(book.all_on(Photos(1, 2)), second);
    assert_eq!(book.below(1, 1)[0], "3. – 4. August");
    // The ride of the 3rd is on the page before, that of the 4th is here now.
    assert_eq!(
        (book.below(1, 0)[2], book.below(1, 1)[2]),
        ("30 km", "40 km")
    );
    assert_eq!(book.below(1, 2)[2], "");
    assert_eq!(book.review.chapters[1].pages[1].made_as, MadeAs::Added(0));
    // Nobody made it, so it cannot go back; the others can.
    assert_eq!(book.as_proposed(Photos(1, 1)), None);
    assert_eq!(book.apply(back(Photos(1, 1))), Err(NoProposal));
    for (page, made) in [(0, 0), (2, 1), (3, 2), (4, 3)] {
        assert_eq!(book.as_proposed(Photos(1, page)), Some(true));
        assert_eq!(
            book.review.chapters[1].pages[page].made_as,
            MadeAs::Page(made)
        );
    }
    // Before all others, and at the end.
    book.change(insert(1, None));
    book.change(insert(1, Some(5)));
    let made: Vec<MadeAs> = book.review.chapters[1]
        .pages
        .iter()
        .map(|p| p.made_as)
        .collect();
    let at = |at| MadeAs::Page(at);
    let added = MadeAs::Added;
    assert_eq!(
        made,
        [added(1), at(0), added(0), at(1), at(2), at(3), added(2)]
    );
}

/// By it the page on the screen is found again when others come and go.
#[test]
fn a_page_keeps_its_name_when_others_come_and_go() {
    let mut book = book();
    let ids = |book: &Book| -> Vec<String> {
        let pages = book.review.pages().into_iter();
        let pages = pages.filter(|page| matches!(page, Photos(1, _)));
        pages
            .map(|page| book.review.page_id(page).unwrap())
            .collect()
    };
    let remove = |page| ReviewEdit::RemovePage { chapter: 1, page };
    assert_eq!(ids(&book), ["c1-p0", "c1-p1", "c1-p2", "c1-p3"]);
    book.change(insert(1, Some(1)));
    assert_eq!(ids(&book), ["c1-p0", "c1-p1", "c1-a0", "c1-p2", "c1-p3"]);
    book.change(insert(1, None));
    book.change(remove(1));
    assert_eq!(ids(&book), ["c1-a1", "c1-p1", "c1-a0", "c1-p2", "c1-p3"]);
    // That of one that is gone is not given to another one while a later one is there.
    book.change(remove(2));
    book.change(insert(1, Some(2)));
    assert_eq!(ids(&book), ["c1-a1", "c1-p1", "c1-p2", "c1-a2", "c1-p3"]);
    // Each chapter counts for itself.
    book.change(insert(2, None));
    let of_month = book.review.page_id(Photos(2, 0));
    assert_eq!(of_month.as_deref(), Some("c2-a0"));
    // Nothing else gives a page another name.
    let before = ids(&book);
    book.change(count(1, 0, 3));
    book.change(back(Photos(1, 1)));
    book.change(out(1, 4, 0));
    assert_eq!(ids(&book), before);
}

#[test]
fn a_new_page_without_a_photo_for_it_has_an_empty_field() {
    let mut book = book();
    let free = |book: &Book| -> Vec<Uuid> {
        let photos = book.review.photos.iter();
        let of_month = photos.filter(|(_, photo)| photo.months == [2]);
        let free = of_month.filter(|(id, _)| book.review.place_of(**id).is_none());
        free.map(|(id, _)| *id).collect()
    };
    let keep = free(&book)[0];
    for photo in free(&book).into_iter().filter(|photo| *photo != keep) {
        book.review.photos.remove(&photo);
    }
    book.change(insert(2, Some(2)));
    assert_eq!(book.review.chapters[2].pages[3].photos, [Some(keep)]);
    book.change(insert(2, Some(3)));
    assert_eq!(book.review.chapters[2].pages[4].photos, [None]);
    assert_eq!(book.below(2, 4), ["", "", ""]);
    assert!(!book.review.printed().contains(&Photos(2, 4)));
}
