use std::collections::BTreeSet;

use rayon::prelude::*;

use super::*;
use crate::book::tests::{HOUR, L, P, days_of, note, source, tour};
use crate::book::{Slot, make};
use crate::select::Amount;
use crate::source::Source;
use crate::templates::{Part, spots_of_part};
use crate::when::LocalTime;
use crate::write::{DayTexts, Texts};
use crate::{layouts, relayout};

fn id(number: u128) -> Uuid {
    Uuid::from_u128(number)
}

fn book(shapes: &[&[(u32, u32)]]) -> Book {
    of(&source(shapes))
}

fn of(source: &Source) -> Book {
    make(source, &days_of(source), Amount::Normal, &Texts::default())
}

/// Spreads 0 and 1 are of a day with eight photos, 1 to 8, and two quotes, 2 is
/// that of its tour, and two short days share 3.
fn full_book() -> Book {
    let mut source = source(&[&[L, P, L, L, L, L, P, L], &[L, P], &[L]]);
    source.tours = vec![tour(1, &[8 * HOUR, 9 * HOUR])];
    let day = DayTexts {
        quote: Some("Kurz und gut.".into()),
        quote_note: Some(0),
        second: Some("Der Bus war voll.".into()),
        second_note: Some(1),
        ..DayTexts::default()
    };
    let texts = Texts {
        days: vec![day],
        ..Texts::default()
    };
    let book = make(&source, &days_of(&source), Amount::Normal, &texts);
    assert!(matches!(
        book.spreads[..],
        [
            Spread::Day { .. },
            Spread::Day { .. },
            Spread::Route { .. },
            Spread::TwoDays { .. }
        ]
    ));
    book
}

/// Makes a photo of this size known, taken at an hour of the first day.
fn known(book: &mut Book, number: u128, (width, height): (u32, u32), hour: i64) -> Uuid {
    let photo = Photo {
        id: id(number),
        file: "neu.jpg".into(),
        tour: None,
        taken: Some(LocalTime(hour * HOUR)),
        place: None,
    };
    let measured = Measured {
        width,
        height,
        sharpness: 1.0,
        exposure: 1.0,
        print: 0,
        middle: 0.4,
    };
    add_photo(book, 0, &photo, &measured);
    photo.id
}

fn replace(spread: usize, photo: Uuid, with: impl Into<Option<Uuid>>) -> Edit {
    Edit::Replace {
        spread,
        photo,
        with: with.into(),
    }
}

fn leave_out(spread: usize, photo: Uuid, out: bool) -> Edit {
    Edit::LeaveOut { spread, photo, out }
}

fn all_texts(book: &Book) -> Vec<Vec<Which>> {
    (0..=book.spreads.len())
        .map(|i| texts_on(book, i))
        .collect()
}

fn quote(second: bool, text: Option<&str>) -> Edit {
    Edit::Quote {
        day: 0,
        second,
        text: text.map(str::to_owned),
    }
}

fn day_text(text: Option<&str>) -> Edit {
    Edit::DayText {
        day: 0,
        text: text.map(str::to_owned),
    }
}

fn caption(photo: Uuid, text: Option<&str>) -> Edit {
    Edit::Caption {
        photo,
        text: text.map(str::to_owned),
    }
}

fn take(which: Which, text: &str) -> Edit {
    let text = text.to_owned();
    Edit::Take { which, text }
}

fn which_quote(day: usize, second: bool) -> Which {
    Which::Quote { day, second }
}

/// The spread and the place a photo is at.
fn where_is(book: &Book, photo: Uuid) -> Option<(usize, Rect)> {
    let all = (0..book.spreads.len()).flat_map(|i| spots(book, i).into_iter().map(move |s| (i, s)));
    all.filter(|(_, (spot, _))| *spot == Spot::Photo(photo))
        .map(|(i, (_, place))| (i, place))
        .next()
}

fn has(book: &Book, spot: Spot) -> bool {
    let mut all = (0..book.spreads.len()).flat_map(|i| spots(book, i));
    all.any(|(s, _)| s == spot)
}

/// All photos of the slots are there once, and each one to be seen has a place.
fn check(book: &Book) {
    let shown: Vec<Uuid> = places(book).iter().map(|(_, s)| *s.photo.shown()).collect();
    let once: BTreeSet<Uuid> = shown.iter().copied().collect();
    assert_eq!(once.len(), shown.len());
    for photo in shown {
        let seen = !book.photos[&photo].left_out;
        assert_eq!(where_is(book, photo).is_some(), seen, "{photo}");
    }
}

fn after(book: &Book, edit: Edit) -> Book {
    let mut book = book.clone();
    apply(&mut book, edit).unwrap();
    check(&book);
    book
}

/// Every kind of change of [`full_book`], with what takes it back.
fn edits(new: Uuid, upright: Uuid, out: Uuid) -> Vec<(Edit, Edit)> {
    let long = "Weit hinauf. ".repeat(20);
    let crop = Crop { x: 0.2, y: 0.9 };
    let swap = |spread, photo, with| (replace(spread, photo, with), replace(spread, with, None));
    vec![
        (Edit::Title(Some("Am See".into())), Edit::Title(None)),
        (Edit::Title(Some(" ".into())), Edit::Title(None)),
        (Edit::Cover(Some(id(4))), Edit::Cover(None)),
        (caption(id(1), Some("Meine Worte")), caption(id(1), None)),
        (day_text(Some(&long)), day_text(None)),
        (day_text(Some("")), day_text(None)),
        (quote(false, Some("Anders gesagt")), quote(false, None)),
        (quote(false, Some("")), quote(false, None)),
        (quote(true, Some("Anders gesagt")), quote(true, None)),
        (quote(true, Some("")), quote(true, None)),
        (take(Which::Title, "Am Fluss"), Edit::Title(None)),
        (
            take(Which::Caption(id(1)), "Kuh am Zaun"),
            caption(id(1), None),
        ),
        (take(Which::DayText(0), &long), day_text(None)),
        (take(which_quote(0, false), "Kurz."), quote(false, None)),
        (take(which_quote(0, true), "Voller Bus."), quote(true, None)),
        (
            Edit::Crop {
                photo: id(1),
                crop: Some(crop),
            },
            Edit::Crop {
                photo: id(1),
                crop: None,
            },
        ),
        // One of the same shape, one of another, one left out.
        swap(0, id(1), new),
        swap(0, id(1), upright),
        swap(0, id(1), out),
        swap(1, id(5), out),
        // On the same spread, and between the two of the day.
        swap(0, id(1), id(3)),
        swap(0, id(1), id(5)),
        swap(0, id(1), id(7)),
        swap(1, id(7), id(1)),
        // Taken back by the photo that was there first.
        (replace(0, id(1), new), replace(0, id(1), None)),
        (replace(0, id(1), id(7)), replace(0, id(1), None)),
        (leave_out(0, id(1), true), leave_out(0, id(1), false)),
        (leave_out(1, id(7), true), leave_out(1, id(7), false)),
        (leave_out(3, id(101), true), leave_out(3, id(101), false)),
        (next(0), first(0)),
        (next(1), first(1)),
        (out_of_book(0, true), out_of_book(0, false)),
        (out_of_book(2, true), out_of_book(2, false)),
        (out_of_book(3, true), out_of_book(3, false)),
    ]
}

fn next(spread: usize) -> Edit {
    Edit::Layout { spread, next: true }
}

fn first(spread: usize) -> Edit {
    Edit::Layout {
        spread,
        next: false,
    }
}

fn out_of_book(spread: usize, out: bool) -> Edit {
    Edit::LeaveOutSpread { spread, out }
}

/// [`full_book`] with two photos more and one that is left out: a landscape
/// photo of the second spread.
fn with_spares() -> (Book, [Uuid; 3]) {
    let mut book = full_book();
    let new = known(&mut book, 20, L, 12);
    let upright = known(&mut book, 21, P, 13);
    apply(&mut book, leave_out(1, id(8), true)).unwrap();
    (book, [new, upright, id(8)])
}

#[test]
fn every_edit_can_be_taken_back() {
    let (before, [new, upright, out]) = with_spares();
    for (edit, back) in edits(new, upright, out) {
        let mut book = after(&before, edit.clone());
        assert_ne!(book, before, "{edit:?}");
        apply(&mut book, back.clone()).unwrap();
        assert_eq!(book, before, "{edit:?} and {back:?}");
        // Twice does no harm.
        let _ = apply(&mut book, back);
        assert_eq!(book, before, "{edit:?}");
    }
}

/// In a book without a photo left out, too.
#[test]
fn every_edit_of_a_new_book_can_be_taken_back() {
    let mut before = full_book();
    let new = known(&mut before, 20, L, 12);
    let upright = known(&mut before, 21, P, 13);
    for (edit, back) in edits(new, upright, id(8)) {
        let book = after(&before, edit.clone());
        assert_ne!(book, before, "{edit:?}");
        assert_eq!(after(&book, back), before, "{edit:?}");
    }
}

/// Of a book: what the user wrote and cut.
fn of_the_user(book: &Book) -> impl PartialEq + std::fmt::Debug {
    let photos = book.photos.iter();
    let photos = photos.map(|(id, p)| (*id, p.caption.edited.clone(), p.crop.edited));
    let days = book.days.iter().map(|d| {
        let [text, quotes] = [
            vec![Some(d.text.edited.clone())],
            vec![d.quote.edited.clone(), d.second.edited.clone()],
        ];
        (text, quotes)
    });
    (
        book.title.edited.clone(),
        book.cover.edited,
        photos.collect::<Vec<_>>(),
        days.collect::<Vec<_>>(),
    )
}

/// Takes back all that is changed, as one sees it in the book.
fn take_all_back(book: &mut Book) {
    apply(book, Edit::Title(None)).unwrap();
    apply(book, Edit::Cover(None)).unwrap();
    // One replacement taken back can leave another photo in a wrong place.
    let replaced = |book: &Book| {
        let places = places(book).into_iter();
        let mut changed = places.filter(|(_, slot)| slot.photo.edited.is_some());
        changed
            .next()
            .map(|(p, slot)| (p.spread, *slot.photo.shown()))
    };
    // Those left out first, else a page could lose its last photo.
    for (photo, about) in book.photos.clone() {
        apply(book, caption(photo, None)).unwrap();
        apply(book, Edit::Crop { photo, crop: None }).unwrap();
        if about.left_out {
            apply(book, leave_out(0, photo, false)).unwrap();
        }
    }
    while let Some((spread, photo)) = replaced(book) {
        apply(book, replace(spread, photo, None)).unwrap();
    }
    apply(book, day_text(None)).unwrap();
    apply(book, quote(false, None)).unwrap();
    apply(book, quote(true, None)).unwrap();
    for spread in 0..book.spreads.len() {
        apply(book, first(spread)).unwrap();
        apply(book, out_of_book(spread, false)).unwrap();
    }
}

#[test]
fn two_edits_can_be_taken_back_in_either_order() {
    let mut start = full_book();
    let new = known(&mut start, 20, L, 12);
    let upright = known(&mut start, 21, P, 13);
    let new_book = start.clone();
    // Words that none of the edits touches.
    apply(&mut start, caption(new, Some("Meine Worte"))).unwrap();
    apply(&mut start, caption(id(2), Some("Auch meine"))).unwrap();
    let mut edits = edits(new, upright, id(8));
    edits.push((leave_out(1, id(8), true), leave_out(1, id(8), false)));
    edits.par_iter().for_each(|(one, back_one)| {
        for (two, back_two) in &edits {
            let mut both = after(&start, one.clone());
            if apply(&mut both, two.clone()).is_err() {
                // Its photo is not there any more, or it is as it was.
                continue;
            }
            check(&both);
            for backs in [[back_two, back_one], [back_one, back_two]] {
                let what = format!("{one:?}, {two:?}, {backs:?}");
                let mut book = both.clone();
                for back in backs {
                    match apply(&mut book, back.clone()) {
                        // Its photo went with the replacement taken back before,
                        // or is back already.
                        Err(EditError::NotHere | EditError::NoOther)
                            if matches!(back, Edit::Replace { .. }) => {}
                        done => assert_eq!(done, Ok(()), "{what}"),
                    }
                    check(&book);
                }
                assert_eq!(of_the_user(&book), of_the_user(&start), "{what}");
                let replaces = |edit: &Edit| matches!(edit, Edit::Replace { .. });
                if !replaces(one) && !replaces(two) {
                    assert_eq!(book, start, "{what}");
                }
                take_all_back(&mut book);
                assert_eq!(book, new_book, "{what}");
            }
        }
    });
}

fn others(book: &Book, spread: usize) -> Vec<Spread> {
    let mut spreads = book.spreads.clone();
    spreads.remove(spread);
    spreads
}

#[test]
fn a_photo_left_out_moves_only_its_spread() {
    let before = full_book();
    for (spread, photo) in [(0, 1), (0, 2), (1, 5), (3, 101)] {
        let book = after(&before, leave_out(spread, id(photo), true));
        assert_ne!(book.spreads[spread], before.spreads[spread]);
        assert_eq!(others(&book, spread), others(&before, spread));
    }
}

#[test]
fn a_caption_survives_leaving_out_and_coming_back() {
    let mut book = full_book();
    for edit in [
        caption(id(1), Some(" Meine Worte\n")),
        leave_out(0, id(1), true),
        leave_out(0, id(1), false),
    ] {
        apply(&mut book, edit).unwrap();
        assert_eq!(book.photos[&id(1)].caption.shown(), "Meine Worte");
    }
}

#[test]
fn two_photos_of_the_book_change_places() {
    let before = full_book();
    // On one spread, and on two.
    for (a, b) in [(id(1), id(3)), (id(1), id(5)), (id(2), id(7))] {
        let (was_a, was_b) = (where_is(&before, a), where_is(&before, b));
        let mut book = after(&before, replace(0, a, b));
        assert_eq!((where_is(&book, a), where_is(&book, b)), (was_b, was_a));
        // Nor does a later change of the spread put them back.
        apply(&mut book, day_text(Some("Früh los"))).unwrap();
        (0..2).for_each(|spread| relayout(&mut book, spread));
        assert_eq!((where_is(&book, a), where_is(&book, b)), (was_b, was_a));
    }
}

/// Also if the new one is so good or bad that it would be given another place.
#[test]
fn a_replacement_stands_where_the_other_one_was() {
    for score in [0.0, 1.4] {
        let mut before = full_book();
        let new = known(&mut before, 20, L, 23);
        before.photos.get_mut(&new).unwrap().score = score;
        for (spread, photo) in [(0, 1), (0, 3), (0, 4), (1, 5), (1, 8)] {
            let was = where_is(&before, id(photo));
            let mut book = after(&before, replace(spread, id(photo), new));
            assert_eq!(where_is(&book, new), was);
            relayout(&mut book, spread);
            assert_eq!(where_is(&book, new), was);
        }
    }
}

/// The pages before a spread may have changed since it was laid out.
#[test]
fn a_replacement_does_not_catch_up_on_other_changes() {
    let mut book = self::book(&[&[L; 5], &[L; 5]]);
    // As if there were another page before the second spread.
    let shown = book.spreads[1].days()[0].1.template.shown().clone();
    for (_, laid) in book.spreads[0].days_mut() {
        laid.template.edited = Some(shown.clone());
    }
    let mut again = book.clone();
    relayout(&mut again, 1);
    assert_ne!(again.spreads[1], book.spreads[1]);
    let changed = after(&book, replace(1, id(101), id(102)));
    let template = |book: &Book| book.spreads[1].days()[0].1.template.clone();
    assert_eq!(template(&changed), template(&book));
}

#[test]
fn a_photo_of_another_shape_gets_a_fitting_place() {
    let mut before = full_book();
    let upright = known(&mut before, 21, P, 13);
    let book = after(&before, replace(0, id(1), upright));
    let (_, place) = where_is(&book, upright).unwrap();
    assert!(place.h > place.w);
    assert_eq!(others(&book, 0), others(&before, 0));
}

#[test]
fn one_left_out_comes_in_for_the_other() {
    let (mut book, _) = with_spares();
    let (photo, with) = (id(1), id(8));
    let was = where_is(&book, photo);
    apply(&mut book, replace(0, photo, with)).unwrap();
    assert!(!book.photos[&with].left_out && book.photos[&photo].left_out);
    assert_eq!((where_is(&book, with), where_is(&book, photo)), (was, None));
    // The other one is brought back where it is now.
    apply(&mut book, leave_out(0, photo, false)).unwrap();
    assert_eq!(where_is(&book, photo).unwrap().0, 1);
}

#[test]
fn a_photo_of_another_day_is_refused() {
    let mut book = full_book();
    let new = known(&mut book, 20, L, 12);
    let before = book.clone();
    for edit in [
        replace(0, id(1), id(101)),
        // Of the other day on the same spread.
        replace(3, id(101), id(201)),
        replace(3, id(101), new),
    ] {
        assert_eq!(apply(&mut book, edit), Err(EditError::NotHere));
        assert_eq!(book, before);
    }
}

#[test]
fn what_is_not_there_is_refused() {
    let mut book = full_book();
    let new = known(&mut book, 20, L, 12);
    apply(&mut book, leave_out(1, id(8), true)).unwrap();
    let before = book.clone();
    let none = id(999);
    let far = usize::MAX;
    for edit in [
        Edit::Cover(Some(none)),
        caption(none, Some("x")),
        caption(none, None),
        Edit::Crop {
            photo: none,
            crop: None,
        },
        Edit::DayText {
            day: far,
            text: None,
        },
        Edit::Quote {
            day: far,
            second: false,
            text: None,
        },
        // This day has only one spread.
        Edit::Quote {
            day: 1,
            second: true,
            text: Some("x".into()),
        },
        take(Which::Caption(none), "x"),
        take(Which::DayText(far), "x"),
        take(which_quote(far, false), "x"),
        take(which_quote(1, true), "x"),
        replace(0, none, new),
        replace(0, id(1), none),
        // It is on the next spread, or left out.
        replace(0, id(5), new),
        replace(1, id(8), new),
        replace(far, id(1), new),
        replace(2, id(1), None),
        leave_out(0, none, true),
        leave_out(0, none, false),
        leave_out(0, id(5), true),
        leave_out(0, new, true),
        leave_out(far, id(1), true),
        next(far),
        first(far),
        out_of_book(far, true),
        out_of_book(far, false),
    ] {
        let result = apply(&mut book, edit.clone());
        assert_eq!(result, Err(EditError::NotHere), "{edit:?}");
        assert_eq!(book, before);
    }
}

#[test]
fn a_new_photo_belongs_to_its_day() {
    let mut book = book(&[&[L, L, L], &[L]]);
    let new = known(&mut book, 20, P, 9);
    assert_eq!(book.days[0].photos, [id(1), id(2), new, id(3)]);
    let photo = &book.photos[&new];
    assert_eq!((photo.width, photo.height), P);
    assert_eq!(*photo.crop.shown(), Crop { x: 0.5, y: 0.4 });
    // It is there once, whatever is said about it later.
    let before = book.clone();
    known(&mut book, 20, L, 11);
    known(&mut book, 1, P, 11);
    assert_eq!(book, before);
    let photo = Photo {
        id: id(30),
        file: "neu.jpg".into(),
        tour: None,
        taken: None,
        place: None,
    };
    let measured = Measured {
        width: 4,
        height: 3,
        sharpness: 0.0,
        exposure: 0.0,
        print: 0,
        middle: 0.5,
    };
    add_photo(&mut book, 9, &photo, &measured);
    assert_eq!(book, before);
    // Without a time it is among the first, as in the source.
    add_photo(&mut book, 1, &photo, &measured);
    assert_eq!(book.days[1].photos, [id(30), id(101)]);
}

/// The names of the layouts shown on a spread.
fn template(book: &Book, spread: usize) -> String {
    let halves = book.spreads[spread].days().into_iter();
    let names: Vec<String> = halves.map(|(_, l)| l.template.shown().clone()).collect();
    names.join(" || ")
}

#[test]
fn the_layouts_come_round_again() {
    let nearly = (1100, 1000);
    for (mut book, spread) in [
        (full_book(), 0),
        (full_book(), 1),
        (self::book(&[&[L; 6]]), 0),
        // Two days on a spread, each with two ways to lie.
        (self::book(&[&[nearly], &[nearly, L]]), 0),
    ] {
        let before = book.clone();
        let all = layouts(&book, spread);
        assert!(all.len() > 1, "{all:?}");
        let mut seen = Vec::new();
        for _ in 0..all.len() {
            apply(&mut book, next(spread)).unwrap();
            check(&book);
            assert_eq!(layouts(&book, spread), all);
            assert_eq!(others(&book, spread), others(&before, spread));
            // Every quote that had a place has one.
            for quote in [Spot::Quote(0), Spot::Second(0)] {
                assert_eq!(has(&book, quote), has(&before, quote));
            }
            seen.push(template(&book, spread));
        }
        assert_eq!(book, before);
        seen.sort();
        let mut all = all;
        all.sort();
        assert_eq!(seen, all);
    }
}

#[test]
fn where_there_is_no_other_layout_nothing_changes() {
    let mut source = source(&[&[L], &[P]]);
    source.tours = vec![tour(1, &[8 * HOUR])];
    let mut book = of(&source);
    let before = book.clone();
    assert_eq!(layouts(&book, 0), ["line L || line P"]);
    assert_eq!(layouts(&book, 1), Vec::<String>::new());
    assert_eq!(layouts(&book, 9), Vec::<String>::new());
    for spread in [0, 1] {
        assert_eq!(apply(&mut book, next(spread)), Err(EditError::NoOther));
        assert_eq!(apply(&mut book, first(spread)), Ok(()));
        assert_eq!(book, before);
    }
}

/// The photos the user exchanged stay so in every layout.
#[test]
fn another_layout_keeps_what_was_replaced() {
    let mut book = full_book();
    apply(&mut book, replace(0, id(1), id(5))).unwrap();
    let slots = |book: &Book| -> Vec<Vec<Slot>> {
        let spreads = book.spreads.iter().flat_map(Spread::days);
        spreads.map(|(_, laid)| laid.slots.clone()).collect()
    };
    let before = slots(&book);
    for _ in layouts(&book, 0) {
        apply(&mut book, next(0)).unwrap();
        check(&book);
        assert_eq!(slots(&book), before);
    }
}

#[test]
fn a_chosen_layout_stays_when_a_photo_is_replaced() {
    let mut before = full_book();
    let new = known(&mut before, 20, L, 12);
    apply(&mut before, next(0)).unwrap();
    let was = where_is(&before, id(1));
    let book = after(&before, replace(0, id(1), new));
    assert_eq!(template(&book, 0), template(&before, 0));
    assert_eq!(where_is(&book, new), was);
    assert_eq!(after(&book, replace(0, new, None)), before);
}

#[test]
fn a_cleared_quote_gives_its_room_away_and_comes_back() {
    let before = full_book();
    for (second, spot) in [(false, Spot::Quote(0)), (true, Spot::Second(0))] {
        assert!(has(&before, spot));
        let book = after(&before, quote(second, Some(" \n")));
        assert!(!has(&book, spot));
        let day = &book.days[0];
        let cleared = if second { &day.second } else { &day.quote };
        assert_eq!(cleared.edited, Some(None));
        // Without a hole where it was.
        let names = [template(&book, 0), template(&book, 1)];
        let quotes = names.iter().filter(|name| name.contains("quote"));
        assert_eq!(quotes.count(), 1, "{names:?}");
        assert_eq!(after(&book, quote(second, None)), before);
    }
}

#[test]
fn blank_words_are_none() {
    let mut book = full_book();
    for edit in [
        Edit::Title(Some("\n \t".into())),
        caption(id(1), Some("  ")),
        day_text(Some("\r\n")),
        quote(false, Some("")),
    ] {
        apply(&mut book, edit).unwrap();
    }
    assert_eq!(book.title.edited.as_deref(), Some(""));
    assert_eq!(book.days[0].text.edited.as_deref(), Some(""));
    assert_eq!(book.days[0].quote.edited, Some(None));
    // It was empty before: that is no change.
    assert_eq!(book.photos[&id(1)].caption.edited, None);
}

#[test]
fn characters_are_counted_not_bytes() {
    let of = |edit: fn(String) -> Edit, most: usize| {
        let mut book = full_book();
        apply(&mut book, edit("\u{1F44D}".repeat(most))).unwrap();
        apply(&mut book, edit(format!("  {}\n", "ü".repeat(most)))).unwrap();
        let before = book.clone();
        let result = apply(&mut book, edit("a".repeat(most + 1)));
        assert_eq!(result, Err(EditError::TooLong(most)));
        assert_eq!(book, before);
    };
    of(|text| Edit::Title(Some(text)), 80);
    of(|text| caption(id(1), Some(&text)), 120);
    of(|text| day_text(Some(&text)), 900);
    of(|text| quote(false, Some(&text)), 240);
    of(|text| quote(true, Some(&text)), 240);
    of(|text| take(Which::Title, &text), 80);
    of(|text| take(Which::Caption(id(1)), &text), 120);
    of(|text| take(Which::DayText(0), &text), 900);
    of(|text| take(which_quote(0, false), &text), 240);
    of(|text| take(which_quote(0, true), &text), 240);
}

#[test]
fn a_crop_is_inside_the_photo_and_holds_on_the_cover_too() {
    let mut book = full_book();
    let on_cover = book.cover.shown().unwrap();
    let mut crop = |x, y| {
        let crop = Some(Crop { x, y });
        let photo = on_cover;
        apply(&mut book, Edit::Crop { photo, crop }).unwrap();
        *book.photos[&photo].crop.shown()
    };
    assert_eq!(crop(0.2, 0.7), Crop { x: 0.2, y: 0.7 });
    assert_eq!(crop(-3.0, f32::INFINITY), Crop { x: 0.0, y: 1.0 });
    assert_eq!(crop(f32::NAN, 0.7), Crop { x: 0.5, y: 0.7 });
}

#[test]
fn the_cover_can_show_any_photo_of_the_book() {
    let (mut book, [new, _, out]) = with_spares();
    for photo in [id(2), out, new] {
        apply(&mut book, Edit::Cover(Some(photo))).unwrap();
        let spots = spots_of_part(&book, Part::Cover);
        assert!(spots.iter().any(|(s, _)| *s == Spot::Cover(photo)));
    }
}

#[test]
fn the_last_photo_stays_where_nothing_else_would_be() {
    // The second spread of a day has no words.
    let mut book = self::book(&[&[L; 7]]);
    for photo in [4, 5, 6] {
        apply(&mut book, leave_out(1, id(photo), true)).unwrap();
    }
    let before = book.clone();
    let result = apply(&mut book, leave_out(1, id(7), true));
    assert_eq!(result, Err(EditError::LastPhoto));
    assert_eq!(book, before);
    // On the first one its text is left, if there is one.
    let mut book = self::book(&[&[L]]);
    let with_text = after(&book, leave_out(0, id(1), true));
    assert!(has(&with_text, Spot::DayText(0)));
    apply(&mut book, day_text(Some(""))).unwrap();
    let result = apply(&mut book, leave_out(0, id(1), true));
    assert_eq!(result, Err(EditError::LastPhoto));
    apply(&mut book, quote(false, Some("Allein"))).unwrap();
    apply(&mut book, leave_out(0, id(1), true)).unwrap();
}

#[test]
fn the_last_spread_stays() {
    let mut book = full_book();
    for spread in [0, 1, 3] {
        apply(&mut book, out_of_book(spread, true)).unwrap();
    }
    let before = book.clone();
    let result = apply(&mut book, out_of_book(2, true));
    assert!(matches!(result, Err(EditError::LastSpread)));
    assert_eq!(book, before);
    // One that is out already may be left out again.
    assert_eq!(apply(&mut book, out_of_book(0, true)), Ok(()));
    apply(&mut book, out_of_book(0, false)).unwrap();
    apply(&mut book, out_of_book(2, true)).unwrap();
}

#[test]
fn an_edit_is_read_as_the_page_writes_it() {
    let read = |json: &str| serde_json::from_str::<Edit>(json).unwrap();
    assert_eq!(read(r#"{"Title":null}"#), Edit::Title(None));
    let written = r#"{"Quote":{"day":0,"second":false,"text":null}}"#;
    assert_eq!(read(written), quote(false, None));
    let written = format!(
        r#"{{"Replace":{{"spread":1,"photo":"{}","with":"{}"}}}}"#,
        id(1),
        id(2)
    );
    assert_eq!(read(&written), replace(1, id(1), id(2)));
    let written = r#"{"Layout":{"spread":2,"next":true}}"#;
    assert_eq!(read(written), next(2));
    let written = r#"{"Take":{"which":{"DayText":0},"text":"Früh los"}}"#;
    assert_eq!(read(written), take(Which::DayText(0), "Früh los"));
}

/// Of the texts of the first day: whether each is changed, and by the model.
fn writers(book: &Book) -> [(bool, bool); 5] {
    fn of<T>(choice: &Choice<T>) -> (bool, bool) {
        (choice.edited.is_some(), choice.by_model)
    }
    let day = &book.days[0];
    let caption = &book.photos[&id(1)].caption;
    let (text, quote, second) = (of(&day.text), of(&day.quote), of(&day.second));
    [of(&book.title), of(caption), text, quote, second]
}

#[test]
fn a_text_taken_over_is_that_of_the_model_until_it_is_changed() {
    let before = full_book();
    let all = |text: &str| {
        [
            Edit::Title(Some(text.into())),
            caption(id(1), Some(text)),
            day_text(Some(text)),
            quote(false, Some(text)),
            quote(true, Some(text)),
        ]
    };
    let places = [
        Which::Title,
        Which::Caption(id(1)),
        Which::DayText(0),
        which_quote(0, false),
        which_quote(0, true),
    ];
    for (i, which) in places.into_iter().enumerate() {
        let of = |book: &Book| writers(book)[i];
        let typed = |text: &str| all(text)[i].clone();
        let taken = after(&before, take(which, " Früh los "));
        assert_eq!(of(&taken), (true, true), "{which:?}");
        // The same layout as if it were typed.
        let by_hand = after(&before, typed("Früh los"));
        assert_eq!(of(&by_hand), (true, false));
        assert_eq!(taken.spreads, by_hand.spreads);
        let json = serde_json::to_string(&taken).unwrap();
        assert_eq!(serde_json::from_str::<Book>(&json).unwrap(), taken);
        assert!(
            !serde_json::to_string(&by_hand)
                .unwrap()
                .contains("by_model")
        );
        // A field that is left as it was changes nothing.
        assert_eq!(after(&taken, typed("Früh los")), taken);
        assert_eq!(of(&after(&taken, typed("Früh los!"))), (true, false));
        // What is suggested is no change, whoever wrote it.
        let suggested = [
            before.title.suggested.clone(),
            String::new(),
            before.days[0].text.suggested.clone(),
            "Kurz und gut.".into(),
            "Der Bus war voll.".into(),
        ];
        assert_eq!(after(&taken, take(which, &suggested[i])), before);
        assert_eq!(after(&taken, typed(&suggested[i])), before);
    }
}

#[test]
fn errors_name_nothing_of_the_book() {
    assert_eq!(
        EditError::TooLong(80).to_string(),
        "the text is longer than 80 characters"
    );
}

/// A book as version 2 wrote it can be changed, and is read again.
#[test]
fn a_changed_book_of_version_two_is_read_again() {
    let mut source = source(&[&[L; 4]]);
    source.notes = vec![note(0, "kurz und gut")];
    let mut book = of(&source);
    book.version = 2;
    let new = known(&mut book, 20, P, 10);
    for edit in [replace(0, id(1), new), next(0), quote(false, Some(""))] {
        apply(&mut book, edit).unwrap();
    }
    let json = serde_json::to_string(&book).unwrap();
    assert_eq!(serde_json::from_str::<Book>(&json).unwrap(), book);
    assert_eq!(book.version, 2);
}

/// A book of one day with these photos, of which one is much better.
fn with_best(shapes: &[(u32, u32)], best: usize) -> Book {
    let mut book = self::book(&[shapes]);
    for (i, photo) in book.photos.values_mut().enumerate() {
        photo.score = if i == best { 1.0 } else { 0.2 };
    }
    relayout(&mut book, 0);
    book
}

/// A later photo of another shape needs another layout, but in it the two that
/// changed places still have.
#[test]
fn a_new_layout_does_not_undo_what_was_replaced() {
    // As wide by its height as most phones and as most cameras take them.
    let wider = (4500, 3000);
    let mixes: [&[(u32, u32)]; 7] = [
        &[L, L, P],
        &[wider, L, P],
        &[L, wider, L, P],
        &[L, L, L, P],
        &[L, P, L, L],
        &[L, L, L, L, P],
        &[L, P, L, L, P, L],
    ];
    for shapes in mixes {
        let upright = shapes.iter().position(|s| *s == P).unwrap();
        let wide = || (0..shapes.len()).filter(|i| shapes[*i] != P);
        for best in 0..shapes.len() {
            let mut before = with_best(shapes, best);
            let new = known(&mut before, 20, L, 12);
            let third = replace(0, id(upright as u128 + 1), new);
            let never = after(&before, third.clone());
            for (a, b) in wide().flat_map(|a| wide().map(move |b| (a, b))) {
                if a >= b {
                    continue;
                }
                let (a, b) = (id(a as u128 + 1), id(b as u128 + 1));
                let swapped = after(&before, replace(0, a, b));
                let book = after(&swapped, third.clone());
                let what = format!("{shapes:?} {best} {a} {b}");
                assert_eq!(where_is(&book, a), where_is(&never, b), "{what}");
                assert_eq!(where_is(&book, b), where_is(&never, a), "{what}");
                // The other way round it comes to the same.
                assert_eq!(after(&never, replace(0, a, b)), book, "{what}");
                assert_eq!(after(&book, replace(0, new, None)), swapped, "{what}");
            }
        }
    }
}

/// Of two shapes on a spread each can only stand where it was. That is said,
/// not done in silence.
#[test]
fn a_swap_that_would_move_nothing_is_refused() {
    type Pairs = &'static [(u128, u128)];
    let mixes: [(&[(u32, u32)], Pairs); 4] = [
        (&[L, P], &[(1, 2)]),
        (&[L, P, L], &[(1, 2), (2, 3)]),
        (&[L, P, L, L], &[(1, 2)]),
        (&[L, P, L, L, P, L], &[(1, 2), (2, 3), (4, 5), (5, 6)]),
    ];
    for (shapes, still) in mixes {
        let before = self::book(&[shapes]);
        let n = shapes.len() as u128;
        for (a, b) in (1..=n).flat_map(|a| (a + 1..=n).map(move |b| (a, b))) {
            for (a, b) in [(a, b), (b, a)] {
                let mut book = before.clone();
                let result = apply(&mut book, replace(0, id(a), id(b)));
                if still.contains(&(a.min(b), a.max(b))) {
                    assert_eq!(result, Err(EditError::NoOther), "{shapes:?} {a} {b}");
                    assert_eq!(book, before);
                } else {
                    assert_eq!(result, Ok(()), "{shapes:?} {a} {b}");
                    assert_ne!(photo_spots(&book, 0), photo_spots(&before, 0));
                }
            }
        }
        // Nothing to take back, and nothing to put there.
        let mut book = before.clone();
        for with in [None, Some(id(1))] {
            let result = apply(&mut book, replace(0, id(1), with));
            assert_eq!(result, Err(EditError::NoOther));
            assert_eq!(book, before);
        }
    }
}

/// As in a book in which it was stored although it moves nothing.
#[test]
fn a_replacement_that_moved_nothing_can_be_taken_back() {
    let before = self::book(&[&[L, P]]);
    let mut book = before.clone();
    for (_, laid) in book.spreads[0].days_mut() {
        laid.slots[0].photo.edited = Some(id(2));
        laid.slots[1].photo.edited = Some(id(1));
    }
    relayout(&mut book, 0);
    assert_eq!(photo_spots(&book, 0), photo_spots(&before, 0));
    assert_eq!(after(&book, replace(0, id(2), None)), before);
}

#[test]
fn taking_a_photo_back_leaves_no_page_empty() {
    let mut book = full_book();
    for edit in [
        replace(1, id(5), id(1)),
        leave_out(1, id(6), true),
        leave_out(1, id(7), true),
        leave_out(1, id(8), true),
        leave_out(0, id(5), true),
    ] {
        apply(&mut book, edit).unwrap();
    }
    let before = book.clone();
    // Photo 5, which is left out, would be alone on the second spread.
    let result = apply(&mut book, replace(0, id(5), None));
    assert_eq!(result, Err(EditError::LastPhoto));
    assert_eq!(book, before);
    apply(&mut book, leave_out(0, id(5), false)).unwrap();
    apply(&mut book, replace(0, id(5), None)).unwrap();
    assert_eq!(photo_spots(&book, 1).len(), 1);
}

#[test]
fn words_can_be_cleared_where_no_photo_is_left() {
    let mut book = self::book(&[&[L]]);
    apply(&mut book, leave_out(0, id(1), true)).unwrap();
    apply(&mut book, day_text(Some(""))).unwrap();
    assert_eq!(book.days[0].text.shown(), "");
}

/// How often a book is changed ten times by chance.
const RUNS: usize = 100;

/// The edits are by chance, but always the same ones.
#[test]
fn no_sequence_of_edits_harms_the_book() {
    let mut seed = 12_345_u64;
    let mut chance = move |below: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 20) as usize % below
    };
    let mut start = full_book();
    known(&mut start, 20, L, 12);
    known(&mut start, 21, P, 13);
    known(&mut start, 22, (1100, 1000), 14);
    let photos: Vec<Uuid> = start.days[0].photos.clone();
    let long = "Lang genug. ".repeat(20);
    let mut done = 0;
    for run in 0..RUNS {
        let mut book = start.clone();
        let mut log = Vec::new();
        for _ in 0..10 {
            let (spread, photo) = (chance(2), photos[chance(photos.len())]);
            let edit = match chance(11) {
                0..=2 => replace(spread, photo, photos[chance(photos.len())]),
                3 => replace(spread, photo, None),
                4 => leave_out(spread, photo, true),
                5 => leave_out(spread, photo, false),
                6 => next(spread),
                7 => quote(chance(2) == 0, [None, Some(""), Some("Hallo")][chance(3)]),
                8 => take(
                    which_quote(0, chance(2) == 0),
                    ["", "Hallo", "Na"][chance(3)],
                ),
                9 => take(Which::DayText(0), ["", "Kurz", &long][chance(3)]),
                _ => day_text([None, Some(""), Some("Kurz"), Some(&long)][chance(4)]),
            };
            let before = book.clone();
            log.push(edit.clone());
            if apply(&mut book, edit.clone()).is_err() {
                assert_eq!(book, before, "{run} {log:?}");
                log.pop();
                continue;
            }
            done += 1;
            check(&book);
            // The second spread has no words of the day.
            assert!(!photo_spots(&book, 1).is_empty(), "{run} {log:?}");
            if let Edit::Replace {
                photo,
                with: Some(with),
                ..
            } = edit
            {
                let shape = |id: Uuid| (book.photos[&id].width, book.photos[&id].height);
                if shape(photo) == shape(with) {
                    let was = where_is(&before, photo);
                    assert_eq!(where_is(&book, with), was, "{run} {log:?}");
                }
            }
        }
        take_all_back(&mut book);
        assert_eq!(book, start, "{run} {log:?}");
    }
    assert!(done > RUNS * 4, "{done}");
}

#[test]
fn each_text_belongs_to_the_spread_it_would_stand_on() {
    let mut book = full_book();
    let texts = [
        vec![Which::DayText(0), which_quote(0, false)],
        vec![which_quote(0, true)],
        vec![],
        vec![
            Which::DayText(1),
            which_quote(1, false),
            Which::DayText(2),
            which_quote(2, false),
        ],
        // There is no such spread.
        vec![],
    ];
    assert_eq!(all_texts(&book), texts);
    // Also once they are cleared, or were never there.
    apply(&mut book, quote(false, Some(""))).unwrap();
    apply(&mut book, day_text(Some(""))).unwrap();
    assert_eq!(all_texts(&book), texts);
    // They are those that can be changed, and no others.
    let known: Vec<Which> = texts.into_iter().flatten().collect();
    for day in 0..4 {
        for which in [
            Which::DayText(day),
            which_quote(day, false),
            which_quote(day, true),
        ] {
            let taken = apply(&mut book.clone(), take(which, "Neu"));
            assert_eq!(taken.is_ok(), known.contains(&which), "{which:?}");
        }
    }
}
