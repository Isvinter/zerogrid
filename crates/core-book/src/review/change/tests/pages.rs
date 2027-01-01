//! Cuts, colours, pages that come and go, and back to what was made.

use super::*;
use crate::calendar::Cut;
use crate::review::MadeAs;

fn cut_of(book: &Book, chapter: usize, page: usize) -> Cut {
    book.review.chapters[chapter].pages[page].cut
}

fn colour_of(book: &Book, chapter: usize) -> [u8; 3] {
    book.review.chapters[chapter].colour
}

const NEXT_CUT: ReviewEdit = ReviewEdit::NextCut {
    chapter: 1,
    page: 3,
};

#[test]
fn new_fields_are_filled_from_what_was_kept_for_the_chapter() {
    let mut book = book();
    book.change(count(1, 1, 3));
    // The heaviest two of it that stand nowhere; those of the cover and on other pages are
    // not free. Three of them are as heavy but for the day.
    let on = book.all_on(Photos(1, 1));
    assert_eq!(
        on,
        sorted([of_day(8, 4, 2), of_day(8, 3, 3), of_day(8, 4, 3)])
    );
    assert_eq!(book.below(1, 1)[0], "3. – 4. August");
    assert_eq!(cut_of(&book, 1, 1).count(), 3);
    book.rest_is_as_made(&[Photos(1, 1)]);
    // The lightest go first.
    book.change(count(1, 1, 1));
    assert_eq!(book.all_on(Photos(1, 1)), [of_day(8, 4, 2)]);
    assert_eq!(book.below(1, 1), ["4. August", "Dorf 4", "40 km"]);
}

#[test]
fn a_field_without_a_photo_for_it_stays_empty() {
    let mut book = book();
    let of_month = |photo: &crate::calendar::CalendarPhoto| photo.months == [2];
    let on_pages: Vec<Uuid> = (0..3)
        .flat_map(|page| book.all_on(Photos(2, page)))
        .collect();
    book.review
        .photos
        .retain(|id, photo| !of_month(photo) || on_pages.contains(id));
    book.change(count(2, 1, 3));
    let page = &book.review.chapters[2].pages[1];
    assert_eq!(page.photos.len(), 3);
    assert_eq!(page.photos.iter().flatten().count(), 1);
    assert!(book.review.printed().contains(&Photos(2, 1)));
}

/// That of the numbers is heavier than all others of the chapter.
#[test]
fn a_hidden_page_gives_its_photo_for_a_new_field() {
    let mut book = book();
    let of_numbers = book.there(Numbers, 0).unwrap();
    book.review.photos.get_mut(&of_numbers).unwrap().weight = 1.0;
    book.change(ReviewEdit::Hide {
        page: Numbers,
        hidden: true,
    });
    book.change(count(0, 0, 3));
    assert!(book.all_on(Photos(0, 0)).contains(&of_numbers));
    assert_eq!(book.review.numbers.photo, None);
}

#[test]
fn a_chosen_cut_holds_until_the_number_changes() {
    let mut book = book();
    let all = Cut::of(2);
    assert_eq!(cut_of(&book, 1, 3), all[0]);
    assert!(page_actions(&book.review, None, Photos(1, 3)).other_cut);
    assert!(!page_actions(&book.review, None, Photos(1, 1)).other_cut);
    let below = book.below(1, 3).map(str::to_owned);
    book.change(NEXT_CUT);
    assert_eq!(cut_of(&book, 1, 3), all[1]);
    // The same photos tell the same.
    assert_eq!(book.below(1, 3), below);
    let new = of_day(8, 3, 6);
    book.put(Photos(1, 3), 1, new);
    assert_eq!(
        (cut_of(&book, 1, 3), book.there(Photos(1, 3), 1)),
        (all[1], Some(new))
    );
    for _ in 1..all.len() {
        book.change(NEXT_CUT);
    }
    assert_eq!(cut_of(&book, 1, 3), all[0]);
    assert!(book.review.chapters[1].pages[3].cut_picked);
    book.change(count(1, 3, 3));
    assert!(!book.review.chapters[1].pages[3].cut_picked);
}

#[test]
fn a_new_cut_is_not_that_of_a_neighbour() {
    let mut book = book();
    assert_eq!(cut_of(&book, 1, 0), Cut::Halves);
    book.change(count(1, 1, 2));
    assert!(!cut_of(&book, 1, 1).alike(Cut::Halves));
    // That of the chapter before does not count.
    book.change(count(2, 0, 3));
    book.change(count(2, 0, 2));
    assert!(!cut_of(&book, 2, 0).alike(cut_of(&book, 2, 1)));
}

/// As when a review is made.
#[test]
fn photos_in_fields_of_one_size_are_in_the_order_of_time() {
    let mut book = book();
    for photo in book.review.photos.values_mut() {
        (photo.width, photo.height, photo.weight) = (4000, 3000, 0.5);
    }
    book.change(out(1, 3, 0));
    book.put(Photos(1, 3), 0, of_day(8, 6, 4));
    book.change(count(1, 3, 2));
    while cut_of(&book, 1, 3) != Cut::Halves {
        book.change(NEXT_CUT);
    }
    let on = book.review.chapters[1].pages[3].photos.clone();
    let taken = on.iter().map(|id| book.review.photos[&id.unwrap()].taken);
    assert!(taken.is_sorted());
}

#[test]
fn a_chapter_gets_another_colour_with_another_large_photo() {
    let mut book = book();
    let first = colour_of(&book, 1);
    // That of its other pages does not count.
    book.put(Photos(1, 0), 0, of_day(8, 5, 5));
    assert_eq!(colour_of(&book, 1), first);
    let others = [colour_of(&book, 0), colour_of(&book, 2)];
    // Its tones are two others, in the order red, green, blue, yellow.
    book.put(Opener(1), 0, of_day(8, 4, 4));
    let now = colour_of(&book, 1);
    assert_ne!(now, first);
    assert_eq!([colour_of(&book, 0), colour_of(&book, 2)], others);
    book.change(back(Opener(1)));
    assert_eq!(colour_of(&book, 1), first);

    // One the user chose stays.
    let next = |page| ReviewEdit::NextColour { page };
    assert!(page_actions(&book.review, None, Photos(1, 2)).other_colour);
    book.change(next(Photos(1, 2)));
    let chosen = colour_of(&book, 1);
    assert_ne!(chosen, first);
    book.put(Opener(1), 0, of_day(8, 4, 4));
    assert_eq!(
        (colour_of(&book, 1), book.review.chapters[1].picked),
        (chosen, true)
    );
    book.change(back(Opener(1)));
    assert_eq!(
        (colour_of(&book, 1), book.review.chapters[1].picked),
        (first, false)
    );

    // They go round, also on the cover.
    let cover = book.review.cover.colour;
    let mut seen = vec![cover];
    while seen.len() == 1 || seen.last() != Some(&cover) {
        book.change(next(Cover));
        seen.push(book.review.cover.colour);
    }
    assert!(seen.len() > 3 && book.review.cover.picked);
    for photo in book.review.photos.values_mut() {
        photo.tones.clear();
    }
    book.change(next(Cover));
    assert_eq!(book.apply(next(Cover)), Err(NoOther));
    assert!(!page_actions(&book.review, None, Cover).other_colour);
}

#[test]
fn a_month_has_the_colour_of_its_first_photos() {
    let mut book = book();
    let new = of_day(9, 16, 5);
    let on_others = [1, 2].map(|page| book.all_on(Photos(2, page))).concat();
    for (photos, tone) in [
        (book.all_on(Photos(2, 0)), [200, 40, 40]),
        ([on_others, vec![new]].concat(), [40, 60, 200]),
    ] {
        for photo in photos {
            book.review.photos.get_mut(&photo).unwrap().tones = vec![tone];
        }
    }
    choose_review_colours(&mut book.review);
    book.proposed = book.review.clone();
    let first = colour_of(&book, 2);
    for page in [Photos(2, 1), Photos(2, 2)] {
        book.put(page, 0, new);
        assert_eq!(colour_of(&book, 2), first);
    }
    book.change(ReviewEdit::RemovePage {
        chapter: 2,
        page: 0,
    });
    assert_ne!(colour_of(&book, 2), first);
    // By now its first page has it to give back.
    assert_eq!(book.as_proposed(Photos(2, 0)), Some(false));
    book.change(back(Photos(2, 0)));
    assert_eq!(colour_of(&book, 2), first);
    assert_eq!(book.as_proposed(Photos(2, 0)), Some(true));
}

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

    // All of a month can go, and then it can get new ones.
    for _ in 0..3 {
        book.change(ReviewEdit::RemovePage {
            chapter: 2,
            page: 0,
        });
    }
    assert!(
        !book
            .review
            .pages()
            .iter()
            .any(|page| matches!(page, Photos(2, _)))
    );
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
    assert_eq!(book.review.chapters[1].pages[1].made_as, MadeAs::Added);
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
    assert_eq!(made, [added, at(0), added, at(1), at(2), at(3), added]);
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

#[test]
fn a_whole_page_goes_back_to_what_was_made() {
    let mut book = book();
    let page = Photos(1, 2);
    book.change(count(1, 2, 4));
    book.change(out(1, 2, 0));
    book.put(page, 0, of_day(2, 20, 1));
    book.put(page, 1, of_day(9, 9, 1));
    book.put(Cover, 0, book.there(page, 2).unwrap());
    assert_eq!(book.as_proposed(page), Some(false));
    assert_eq!(book.as_proposed(Cover), Some(false));
    book.change(back(page));
    assert_eq!(book.as_proposed(page), Some(true));
    // Whoever came for a photo goes home for it, if that is what left.
    book.change(back(Cover));
    for page in book.review.pages() {
        if book.as_proposed(page) == Some(false) {
            book.change(back(page));
        }
    }
    assert!(book.review == book.proposed);
}

/// Of two places that are as good the first is told, so the order counts.
#[test]
fn a_page_that_goes_back_has_the_place_of_then() {
    let mut book = book();
    assert_eq!(book.below(0, 0)[1], "Dorf 10");
    let page = &mut book.review.chapters[0].pages[0];
    page.photos.swap(0, 1);
    page.place = "Kogel 12, 2.000 m".into();
    book.change(back(Photos(0, 0)));
    assert!(book.review == book.proposed);
}

#[test]
fn whoever_came_for_a_photo_goes_home_for_it() {
    let mut book = book();
    let (one, other) = (Photos(0, 0), Photos(1, 0));
    let (a, b) = (book.there(one, 0).unwrap(), book.there(other, 1).unwrap());
    book.put(one, 0, b);
    book.change(back(one));
    assert_eq!(book.review.place_of(a), Some((one, 0)));
    assert_eq!(book.review.place_of(b).unwrap().0, other);
    book.change(back(other));
    book.rest_is_as_made(&[]);

    // A page that was added gets nothing for what it gives.
    book.change(insert(1, None));
    book.change(count(1, 0, 1));
    let of_opener = book.there(Opener(1), 0).unwrap();
    book.put(Photos(1, 0), 0, of_opener);
    let free = book.there(Opener(1), 0).unwrap();
    book.change(back(Opener(1)));
    assert_eq!(book.there(Opener(1), 0), Some(of_opener));
    assert_eq!(book.there(Photos(1, 0), 0), Some(free));
}

#[test]
fn what_can_be_done_with_a_page_is_told() {
    let book = book();
    let of = |page| page_actions(&book.review, Some(&book.proposed), page);
    let none = PageActions::default();
    assert_eq!(of(Map), none);
    assert_eq!(of(Closing), none);
    assert_eq!(of(Photos(1, 9)), none);
    let numbers = PageActions {
        as_proposed: Some(true),
        ..none
    };
    assert_eq!(of(Numbers), numbers);
    assert!(of(Cover).other_colour && !of(Cover).other_cut);
    assert!(of(Opener(1)).other_colour && of(Photos(1, 3)).other_cut);
    assert_eq!(page_actions(&book.review, None, Cover).as_proposed, None);
}
