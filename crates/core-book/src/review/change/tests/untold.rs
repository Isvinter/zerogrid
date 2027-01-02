//! Changes of a review of which nobody says what it is told from.

use super::*;
use crate::picture::Crop;
use crate::review::change::tests::random::Dice;

impl Book {
    /// What becomes of it with `told`, and without.
    fn both(&self, edit: &ReviewEdit) -> [Result<Review, ReviewEditError>; 2] {
        [Some(&self.told), None].map(|told| {
            let mut review = self.review.clone();
            let done = apply_review(&mut review, &self.proposed, told, edit.clone());
            assert!(done.is_ok() || review == self.review);
            done.map(|()| review)
        })
    }
}

#[test]
fn what_tells_nothing_anew_can_be_done_all_the_same() {
    let mut book = book();
    let photo = book.there(Photos(0, 0), 0).unwrap();
    let opener = book.there(Opener(0), 0).unwrap();
    let text = || Some("Neu".to_owned());
    let (chapter, page) = (0, 0);
    for edit in [
        ReviewEdit::Title("Neu".into()),
        ReviewEdit::Below("Neu".into()),
        ReviewEdit::ChapterTitle {
            chapter,
            title: text(),
        },
        ReviewEdit::ChapterText {
            chapter,
            text: text(),
        },
        ReviewEdit::Place {
            chapter,
            page,
            place: text(),
        },
        ReviewEdit::Crop {
            photo,
            crop: Some(Crop { x: 0.3, y: 0.3 }),
        },
        ReviewEdit::NextCut { chapter, page },
        ReviewEdit::NextColour { page: Cover },
        ReviewEdit::Hide {
            page: Closing,
            hidden: true,
        },
        // No strip tells of the large photos.
        put(Cover, 0, opener),
        back(Cover),
    ] {
        let edit = book.as_seen(edit);
        let [with, without] = book.both(&edit);
        let (with, without) = (with.unwrap(), without.unwrap());
        assert!(with == without && with != book.review, "{edit:?}");
        book.review = with;
    }
}

#[test]
fn what_tells_something_anew_is_refused() {
    let book = book();
    let (chapter, page) = (1, 1);
    let of_page = book.there(Photos(1, 1), 0).unwrap();
    for edit in [
        put(Photos(1, 1), 0, of_day(8, 5, 5)),
        // The photo of the cover comes onto its page.
        put(Cover, 0, of_page),
        out(chapter, page, 0),
        count(0, 1, 1),
        insert(chapter, None),
        ReviewEdit::RemovePage { chapter, page },
    ] {
        let [with, without] = book.both(&book.as_seen(edit.clone()));
        assert!(with.is_ok() && without == Err(NotTold), "{edit:?}");
    }
    // First it is said what cannot be done at all.
    for edit in [count(9, 0, 1), out(1, 9, 0)] {
        let [with, without] = book.both(&edit);
        assert!(with.is_err() && with == without, "{edit:?}");
    }
}

/// Whatever is done, it is either refused or right.
#[test]
fn a_change_without_it_is_never_another_one() {
    let mut refused = 0;
    for seed in 0..300 {
        let (mut book, mut dice) = (book(), Dice::new(2_000_000 + seed));
        for _ in 0..20 {
            let edit = dice.edit(&book);
            let [with, without] = book.both(&edit);
            match without {
                Err(NotTold) => refused += usize::from(with.is_ok()),
                without => assert!(with == without, "{seed}: {edit:?}"),
            }
            book.review = with.unwrap_or(book.review);
        }
    }
    assert!((1_000..4_000).contains(&refused), "{refused}");
}
