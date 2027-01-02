//! A review that was stored before anything could be changed in it.

use super::*;
use crate::review::MadeAs;

/// Without the numbers of its pages.
fn of_stage_three() -> Book {
    let mut book = book();
    for review in [&mut book.review, &mut book.proposed] {
        let pages = review.chapters.iter_mut().flat_map(|c| &mut c.pages);
        pages.for_each(|page| page.made_as = MadeAs::Unknown);
    }
    book
}

fn made_as(review: &Review) -> Vec<MadeAs> {
    let pages = review.chapters.iter().flat_map(|chapter| &chapter.pages);
    pages.map(|page| page.made_as).collect()
}

#[test]
fn its_pages_get_their_numbers_with_the_first_change() {
    let mut book = of_stage_three();
    book.rest_is_as_made(&[]);
    // Nothing changed, so nothing is to be stored.
    book.change(ReviewEdit::Title(book.proposed.cover.title.clone()));
    book.change(back(Photos(1, 1)));
    assert!(book.review == book.proposed);
    book.change(ReviewEdit::Title("Neu".into()));
    let counted = [2, 4, 3].map(|pages| (0..pages).map(MadeAs::Page));
    assert!(
        made_as(&book.review)
            .into_iter()
            .eq(counted.into_iter().flatten())
    );
    book.rest_is_as_made(&[]);
}

#[test]
fn its_pages_are_found_when_others_come_and_go() {
    let mut book = of_stage_three();
    let last = book.all_on(Photos(1, 3));
    // It has its name already before the first change.
    let named = Some("c1-p3".to_owned());
    assert_eq!(book.review.page_id(Photos(1, 3)), named);
    book.change(ReviewEdit::RemovePage {
        chapter: 1,
        page: 0,
    });
    book.change(insert(1, None));
    book.change(insert(1, None));
    assert_eq!(book.review.page_id(Photos(1, 4)), named);
    assert_eq!(book.all_on(Photos(1, 4)), last);
    book.put(Photos(1, 4), 0, of_day(8, 3, 6));
    assert_eq!(book.as_proposed(Photos(1, 4)), Some(false));
    book.change(back(Photos(1, 4)));
    assert_eq!(book.all_on(Photos(1, 4)), last);
    assert_eq!(book.as_proposed(Photos(1, 4)), Some(true));
}

/// The store takes the book itself for a proposal that is lost.
#[test]
fn a_changed_book_does_for_a_proposal() {
    let mut book = book();
    book.change(insert(1, Some(0)));
    book.proposed = book.review.clone();
    book.change(out(1, 2, 0));
    book.change(back(Photos(1, 2)));
    assert!(book.review == book.proposed);
}
