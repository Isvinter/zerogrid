//! Changes of a list with photos and tours that are away for a while.

use super::super::testing::{is_fine, is_of_folder, lose_values, plug_in, stand_out, unplug};
use super::*;
use crate::review::testing::{km, order, views};
use crate::review::{PhotoFrom, ReviewOrder, renewed};

fn by() -> ReviewOrder {
    order(ReviewKind::Outdoor)
}

/// The first day of the journey has the tour, which stands out now.
fn away(input: &ReviewInput) -> ReviewInput {
    let mut away = input.clone();
    unplug(&mut away, is_of_folder);
    stand_out(&mut away, 1);
    away
}

/// Neither a tour nor the flight has values, and the folder is away as well.
fn without_values(input: &ReviewInput) -> ReviewInput {
    let mut without = input.clone();
    unplug(&mut without, is_of_folder);
    lose_values(&mut without, |_| true);
    without
}

/// Every kind of change, each of a day or a chapter that has something away.
fn edits(outline: &Outline) -> Vec<OutlineEdit> {
    let [first, ski, hike, ride] = [SKI, SKI_AGAIN, HIKE, RIDE].map(|at| id(outline, at));
    let day = |chapter, date| At::Day { chapter, date };
    let camp = At::Loose(date(5, 25));
    let on = false;
    vec![
        OutlineEdit::TickChapter { chapter: ski, on },
        OutlineEdit::TickDay {
            chapter: ski,
            date: date(2, 12),
            on,
        },
        OutlineEdit::Title {
            chapter: ski,
            title: "Emmas Schnee".into(),
        },
        OutlineEdit::Keywords {
            chapter: ski,
            keywords: "Pulver".into(),
        },
        OutlineEdit::Kind {
            chapter: ski,
            date: date(2, 12),
            what: DayKind::Climbing,
        },
        OutlineEdit::Move {
            from: day(first, date(2, 6)),
            to: Some(ski),
        },
        OutlineEdit::Move {
            from: day(ride, date(8, 3)),
            to: Some(hike),
        },
        OutlineEdit::Move {
            from: day(ride, date(8, 3)),
            to: None,
        },
        OutlineEdit::Move {
            from: camp,
            to: Some(ride),
        },
        OutlineEdit::Move {
            from: camp,
            to: None,
        },
        OutlineEdit::Join { chapter: first },
        OutlineEdit::Join { chapter: hike },
        OutlineEdit::Split {
            chapter: ski,
            from: date(2, 20),
        },
        OutlineEdit::LeaveOutChapter { chapter: ski },
        OutlineEdit::LeaveOutChapter { chapter: ride },
        OutlineEdit::LeaveOut(day(ski, date(2, 12))),
        OutlineEdit::LeaveOut(day(ride, date(8, 3))),
        OutlineEdit::LeaveOut(camp),
    ]
}

/// The days of all chapters, and those elsewhere. Titles may differ: of a day that is not
/// there nobody knows all.
fn days_of(outline: &Outline) -> Outline {
    let mut days = outline.clone();
    let chapters = days.chapters.iter_mut().chain(&mut days.emptied);
    chapters.for_each(|chapter| chapter.title = String::new());
    days
}

#[test]
fn what_is_away_goes_wherever_the_user_puts_it() {
    let (input, before) = year();
    let inputs = [&input, &away(&input), &without_values(&input)];
    for first in edits(&before) {
        let outlines = inputs.map(|input| {
            let mut outline = before.clone();
            change(&mut outline, input, first.clone());
            // And back again.
            while !outline.left_out.is_empty() {
                change(&mut outline, input, OutlineEdit::TakeBack { at: 0 });
            }
            days_of(&outline)
        });
        let [there, away, without] = &outlines;
        assert!(there == away && there == without, "{first:?}");
    }
}

#[test]
fn a_changed_list_is_the_same_once_all_is_there_again() {
    let (input, before) = year();
    let inputs = [away(&input), without_values(&input)];
    let all = inputs
        .iter()
        .flat_map(|without| edits(&before).into_iter().map(move |edit| (without, edit)));
    for (without, edit) in all {
        let mut wanted = before.clone();
        change(&mut wanted, &input, edit.clone());
        let outline = renewed(&wanted, without, &by());
        for _ in 0..2 {
            let again = renewed(&outline, without, &by());
            assert!(days_of(&again) == days_of(&outline), "{edit:?}");
        }
        let mut back = renewed(&outline, &input, &by());
        back.hints.clone_from(&wanted.hints);
        assert!(back == wanted, "{edit:?}");
    }
}

/// It does not matter when the user does it.
#[test]
fn a_change_made_meanwhile_is_the_same_once_all_is_there_again() {
    let (input, mut before) = year();
    before.changed = true;
    let mut without = away(&input);
    let in_between = [ROUND, LONG].map(|id| PhotoFrom::Tour(Uuid::from_u128(id)));
    unplug(&mut without, |photo| in_between.contains(&photo.from));
    let inputs = [without, without_values(&input)];
    let of_between = [ROUND, LONG].into_iter().flat_map(|id| {
        let from = At::Between(Uuid::from_u128(id));
        let to = [None, Some(before.chapters[HIKE].id)];
        let moves = to.map(|to| OutlineEdit::Move { from, to });
        moves.into_iter().chain([OutlineEdit::LeaveOut(from)])
    });
    let edits: Vec<OutlineEdit> = edits(&before).into_iter().chain(of_between).collect();
    let all = inputs
        .iter()
        .flat_map(|without| edits.iter().map(move |edit| (without, edit)));
    for (without, edit) in all {
        let mut wanted = before.clone();
        change(&mut wanted, &input, edit.clone());
        let mut outline = renewed(&before, without, &by());
        change(&mut outline, without, edit.clone());
        let outline = renewed(&outline, without, &by());
        let mut back = renewed(&outline, &input, &by());
        everything(&back, &input);
        back.hints.clone_from(&wanted.hints);
        // A new chapter is a journey or not by the days it has when it is made.
        for outline in [&mut back, &mut wanted] {
            for chapter in &mut outline.chapters {
                (chapter.id, chapter.kind) = (Uuid::nil(), ChapterKind::Group);
            }
        }
        assert!(back == wanted, "{edit:?}");
    }
}

#[test]
fn a_chapter_that_is_wholly_away_keeps_the_title_it_was_proposed() {
    let (input, before) = year();
    let away = away(&input);
    let mut outline = before.clone();
    let chapter = id(&outline, SKI_AGAIN);
    for title in ["Emmas Schnee", ""] {
        let title = title.to_owned();
        change(&mut outline, &away, OutlineEdit::Title { chapter, title });
    }
    let title = |outline: &Outline| outline.chapters[SKI_AGAIN].title.clone();
    assert_eq!(title(&outline), title(&before));
    // It follows its days all the same.
    let camp = OutlineEdit::Move {
        from: At::Loose(date(5, 25)),
        to: Some(chapter),
    };
    change(&mut outline, &away, camp);
    assert_eq!(title(&outline), "Auf Ski von Februar bis Mai");
}

/// As a photo of a recording that is there.
#[test]
fn a_photo_of_a_recording_in_between_is_on_no_loose_day() {
    let (mut input, mut outline) = year();
    change(
        &mut outline,
        &input,
        OutlineEdit::LeaveOut(At::Loose(date(5, 25))),
    );
    let id = Uuid::from_u128(900);
    let found = tour(900, Activity::Other, date(5, 25), [HOME; 2]);
    input.tours.push(found);
    for photo in &mut input.photos {
        if photo.offer.id.as_u128() == 57_000 {
            photo.from = PhotoFrom::Tour(id);
        }
    }
    outline = renewed(&outline, &input, &by());
    let photos = unplug(&mut input, is_of_folder);
    for _ in 0..2 {
        change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
        assert_eq!(numbers(&outline.loose[0].photos), [57_001, 57_002]);
        change(
            &mut outline,
            &input,
            OutlineEdit::LeaveOut(At::Loose(date(5, 25))),
        );
    }
    plug_in(&mut input, photos);
    change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
    everything(&outline, &input);
}

#[test]
fn photos_that_come_to_a_day_that_is_away_stand_in_the_order_of_time() {
    let (mut input, mut outline) = year();
    let chapter = id(&outline, SKI);
    change(
        &mut outline,
        &input,
        OutlineEdit::Move {
            from: At::Loose(date(5, 25)),
            to: Some(chapter),
        },
    );
    unplug(&mut input, |photo| photo.offer.id.as_u128() == 50_001);
    input
        .photos
        .extend(views(91_000, date(2, 5), 1, "Skitour", km(170.0)));
    input.photos.last_mut().unwrap().offer.taken.0 += 15 * 60_000;
    let renewed = renewed(&outline, &input, &by());
    let ids: Vec<u128> = renewed.chapters[SKI].days[0]
        .photos
        .iter()
        .map(Uuid::as_u128)
        .collect();
    assert_eq!(
        ids,
        [50_000, 50_001, 91_000, 50_002, 50_003, 50_004, 50_005]
    );
}

#[test]
fn a_tour_that_stands_out_can_be_taken_back() {
    let (mut input, mut outline) = year();
    let round = At::Between(Uuid::from_u128(ROUND));
    change(&mut outline, &input, OutlineEdit::LeaveOut(round));
    let before = outline.clone();
    let photos = stand_out(&mut input, ROUND);
    change(&mut outline, &input, OutlineEdit::TakeBack { at: 0 });
    assert!(outline.between.contains(&Uuid::from_u128(ROUND)));
    change(&mut outline, &input, OutlineEdit::LeaveOut(round));
    assert_eq!(numbers(&outline.left_out[0].day.tours), [ROUND]);
    is_fine(&mut input, ROUND, &photos);
    let renewed = renewed(&outline, &input, &by());
    assert!(renewed.left_out.len() == 1 && renewed.between == before.between);
}
