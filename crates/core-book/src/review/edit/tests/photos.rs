//! Single photos that are not to be in the book.

use std::collections::BTreeSet;

use super::*;
use crate::review::Outline;

/// Of the rows that are there from the beginning one of each kind, with a photo of it.
fn rows(input: &ReviewInput, outline: &Outline) -> Vec<(At, Uuid)> {
    let between = At::Between(Uuid::from_u128(ROUND));
    let camp = At::Loose(date(5, 25));
    vec![
        (
            day_of(outline, RIDE, 1),
            outline.chapters[RIDE].days[1].photos[2],
        ),
        (camp, outline.loose[0].photos[1]),
        (
            between,
            days_in_between(outline, input, id_of(ROUND))[0].photos[0],
        ),
    ]
}

fn id_of(id: u128) -> Uuid {
    Uuid::from_u128(id)
}

fn take(outline: &mut Outline, input: &ReviewInput, (at, photo): (At, Uuid), on: bool) {
    change(outline, input, OutlineEdit::Photo { at, photo, on });
}

#[test]
fn a_photo_is_taken_out_and_in_again() {
    let (input, before) = year();
    for row in rows(&input, &before) {
        let mut outline = before.clone();
        take(&mut outline, &input, row, false);
        assert!(outline.changed);
        assert_eq!(outline.without, BTreeSet::from([row.1]));
        // The day, its kind, its tour and all its photos are as they were.
        let same = Outline {
            without: BTreeSet::new(),
            changed: false,
            ..outline.clone()
        };
        assert!(same == before);
        let out = outline.clone();
        take(&mut outline, &input, row, false);
        assert!(outline == out);
        take(&mut outline, &input, row, true);
        outline.changed = false;
        assert!(outline == before);
    }
}

#[test]
fn one_that_is_in_the_book_cannot_be_taken_in() {
    let (input, before) = year();
    let mut outline = before.clone();
    take(&mut outline, &input, rows(&input, &before)[0], true);
    assert!(outline == before);
}

#[test]
fn a_photo_is_asked_for_where_it_is() {
    let (input, outline) = year();
    let [(ride, of_ride), (camp, of_camp), (round, of_round)] = rows(&input, &outline)[..] else {
        panic!("three rows");
    };
    for (at, photo) in [(ride, of_camp), (camp, of_round), (round, of_ride)] {
        let edit = OutlineEdit::Photo {
            at,
            photo,
            on: false,
        };
        assert_eq!(refused(&outline, &input, edit), OutlineEditError::NotHere);
    }
}

#[test]
fn a_photo_stays_out_wherever_its_day_goes() {
    let (input, mut outline) = year();
    let rows = rows(&input, &outline);
    for row in &rows {
        take(&mut outline, &input, *row, false);
    }
    let without = outline.without.clone();
    assert_eq!(without.len(), 3);
    let [ride, hikes] = [RIDE, HIKES].map(|at| id(&outline, at));
    let (ride_day, camp, round) = (rows[0].0, rows[1].0, rows[2].0);
    let moved = |from, to| OutlineEdit::Move { from, to };
    let of_hikes = |date| At::Day {
        chapter: hikes,
        date,
    };
    for edit in [
        moved(ride_day, Some(hikes)),
        moved(camp, Some(hikes)),
        moved(round, None),
        moved(of_hikes(date(8, 4)), Some(ride)),
        OutlineEdit::Join { chapter: ride },
        OutlineEdit::Split {
            chapter: ride,
            from: date(8, 4),
        },
        OutlineEdit::LeaveOutChapter { chapter: ride },
        OutlineEdit::TakeBack { at: 0 },
    ] {
        let told = format!("{edit:?}");
        // Whether each can be done is the matter of other tests.
        let _ = apply_outline(&mut outline, &input, edit);
        assert_eq!(outline.without, without, "{told}");
    }
}

#[test]
fn a_photo_of_what_is_left_out_has_its_own_mark() {
    let (input, before) = year();
    let mut outline = before.clone();
    let [row, ..] = rows(&input, &before)[..] else {
        panic!("three rows");
    };
    change(&mut outline, &input, OutlineEdit::LeaveOut(row.0));
    let left_out = At::LeftOut(0);
    take(&mut outline, &input, (left_out, row.1), false);
    change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
    assert_eq!(outline.without, BTreeSet::from([row.1]));
    // Nothing but this can be done with it where it is.
    change(&mut outline, &input, OutlineEdit::LeaveOut(row.0));
    for edit in [
        OutlineEdit::LeaveOut(left_out),
        OutlineEdit::Move {
            from: left_out,
            to: None,
        },
    ] {
        assert_eq!(refused(&outline, &input, edit), OutlineEditError::NotHere);
    }
}

#[test]
fn a_day_all_of_whose_photos_are_out_stays() {
    let (input, before) = year();
    let mut outline = before.clone();
    let at = day_of(&before, SKI, 0);
    for photo in &before.chapters[SKI].days[0].photos {
        take(&mut outline, &input, (at, *photo), false);
    }
    assert!(outline.chapters == before.chapters);
}

#[test]
fn a_list_from_before_keeps_all_photos() {
    let (_, outline) = year();
    let mut old = serde_json::to_value(&outline).unwrap();
    let without = old.as_object_mut().unwrap().remove("without");
    assert_eq!(without, Some(serde_json::json!([])));
    assert!(serde_json::from_value::<Outline>(old).unwrap() == outline);
}

#[test]
fn the_page_says_where_a_photo_is() {
    let photo = id_of(7);
    let edit = |at| OutlineEdit::Photo {
        at,
        photo,
        on: false,
    };
    for (at, told) in [
        (At::LeftOut(3), serde_json::json!({ "left_out": 3 })),
        (At::Between(photo), serde_json::json!({ "between": photo })),
    ] {
        let told = serde_json::json!({ "photo": { "at": told, "photo": photo, "on": false } });
        assert!(serde_json::from_value::<OutlineEdit>(told).unwrap() == edit(at));
    }
}
