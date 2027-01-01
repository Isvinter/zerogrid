use core_track::Activity;

use super::testing::{FLIGHT, LONG, ROUND, change, day_of, everything, refused, varied};
use super::*;
use crate::review::testing::{HOME, add_tour, date, dates, numbers, outlined, titles_of, tour};
use crate::review::{ChapterKind, ReviewKind};

mod away;
mod chapters;
mod days;
mod dice;
mod photos;

// Chapters by their number.
const SKI: usize = 0;
const SKI_AGAIN: usize = 1;
const HIKE: usize = 2;
const RIDE: usize = 3;
const HIKES: usize = 4;
/// Of [`mixed`].
const APRIL: usize = 2;
const OCTOBER: usize = 6;
const DECEMBER: usize = 7;

fn year() -> (ReviewInput, Outline) {
    let input = varied();
    let outline = outlined(&input, ReviewKind::Outdoor);
    (input, outline)
}

/// The same with the photos of the family.
fn mixed() -> (ReviewInput, Outline) {
    let input = varied();
    let outline = outlined(&input, ReviewKind::Mixed);
    (input, outline)
}

fn family() -> (ReviewInput, Outline) {
    let input = varied();
    let outline = outlined(&input, ReviewKind::Family);
    (input, outline)
}

fn id(outline: &Outline, chapter: usize) -> Uuid {
    outline.chapters[chapter].id
}

#[test]
fn the_year_has_what_these_tests_need() {
    let (input, outline) = year();
    let outdoors = [
        "Auf Ski, 5. – 6. Februar",
        "Auf Ski, 12. – 20. Februar",
        "Zu Fuß im Juni",
        "Mit dem Rad im August",
        "Zu Fuß im September",
    ];
    assert_eq!(titles_of(&outline), outdoors);
    let between = numbers(&outline.between);
    assert_eq!(between[between.len() - 3..], [FLIGHT, LONG, ROUND]);
    let loose: Vec<Date> = outline.loose.iter().map(|day| day.date).collect();
    assert_eq!(loose, [date(5, 25), date(11, 10)]);
    let (recorded, _) = everything(&outline, &input);
    assert_eq!(recorded.len(), input.tours.len() + input.flights.len());

    let (_, mixed) = mixed();
    assert_eq!(titles_of(&mixed)[APRIL], "Unterwegs im April");
    assert_eq!(titles_of(&mixed)[OCTOBER], "Oktober");
    assert_eq!(dates(&mixed.chapters[OCTOBER]), [date(10, 5), date(10, 22)]);
    assert_eq!(titles_of(&mixed)[DECEMBER], "Dezember");
}

#[test]
fn what_is_ticked_is_what_the_user_ticks() {
    let (input, mut outline) = year();
    let (chapter, date) = (id(&outline, RIDE), date(8, 4));
    let on = false;
    change(&mut outline, &input, OutlineEdit::TickBetween(on));
    change(
        &mut outline,
        &input,
        OutlineEdit::TickDay { chapter, date, on },
    );
    let ride = &outline.chapters[RIDE];
    let ticked: Vec<bool> = ride.days.iter().map(|day| day.ticked).collect();
    assert_eq!(ticked, [true, false, true]);
    assert!(ride.ticked && !outline.between_ticked && outline.changed);
    change(
        &mut outline,
        &input,
        OutlineEdit::TickChapter { chapter, on },
    );
    assert!(!outline.chapters[RIDE].ticked && outline.chapters[SKI].ticked);
}

#[test]
fn an_edit_that_changes_nothing_is_none() {
    let (input, outline) = year();
    let chapter = id(&outline, SKI);
    let own = day_of(&outline, SKI, 0);
    for edit in [
        OutlineEdit::TickBetween(true),
        OutlineEdit::TickChapter { chapter, on: true },
        OutlineEdit::Title {
            chapter,
            title: String::new(),
        },
        OutlineEdit::Move {
            from: own,
            to: Some(chapter),
        },
    ] {
        let mut same = outline.clone();
        change(&mut same, &input, edit);
        assert!(same == outline);
    }
}

#[test]
fn a_title_is_that_of_the_user_until_it_is_empty() {
    let (input, before) = year();
    let mut outline = before.clone();
    let chapter = id(&outline, SKI);
    let mut call = |title: &str| {
        let title = title.to_owned();
        change(&mut outline, &input, OutlineEdit::Title { chapter, title });
        outline.clone()
    };
    let named = &call(" Emmas Skitage ").chapters[SKI];
    assert_eq!((&*named.title, named.own_title), ("Emmas Skitage", true));
    let mut plain = call("  ");
    assert!(plain.changed);
    plain.changed = false;
    assert!(plain == before);
}

#[test]
fn a_typed_title_is_that_of_the_user_also_if_it_was_proposed() {
    let (input, mut outline) = year();
    let chapter = id(&outline, HIKES);
    let title = outline.chapters[HIKES].title.clone();
    let edit = OutlineEdit::Title {
        chapter,
        title: title.clone(),
    };
    change(&mut outline, &input, edit);
    assert!(outline.chapters[HIKES].own_title && outline.changed);
    let (from, to) = (At::Loose(date(5, 25)), Some(chapter));
    change(&mut outline, &input, OutlineEdit::Move { from, to });
    let mut chapters = outline.chapters.iter();
    assert_eq!(chapters.find(|c| c.id == chapter).unwrap().title, title);
}

#[test]
fn each_chapter_is_proposed_its_first_title_again() {
    for (input, before) in [year(), mixed(), family()] {
        for at in 0..before.chapters.len() {
            let mut outline = before.clone();
            outline.chapters[at].title = "Emmas Tage".into();
            outline.chapters[at].own_title = true;
            let edit = OutlineEdit::Title {
                chapter: id(&outline, at),
                title: String::new(),
            };
            change(&mut outline, &input, edit);
            outline.changed = false;
            assert!(outline == before, "{at}");
        }
    }
}

#[test]
fn texts_have_an_end() {
    let (input, mut outline) = year();
    let chapter = id(&outline, HIKE);
    let title = |chars| OutlineEdit::Title {
        chapter,
        title: "ü".repeat(chars),
    };
    let keywords = |chars| OutlineEdit::Keywords {
        chapter,
        keywords: "ü".repeat(chars),
    };
    change(&mut outline, &input, title(80));
    change(&mut outline, &input, keywords(300));
    assert_eq!(outline.chapters[HIKE].keywords.chars().count(), 300);
    let too_long = |most| OutlineEditError::TooLong { most };
    assert_eq!(refused(&outline, &input, title(81)), too_long(80));
    assert_eq!(refused(&outline, &input, keywords(301)), too_long(300));
}

#[test]
fn only_a_day_nobody_recorded_is_called_something_else() {
    let (input, mut outline) = year();
    let chapter = id(&outline, SKI);
    let kind = |chapter, date, what| OutlineEdit::Kind {
        chapter,
        date,
        what,
    };
    let edit = kind(chapter, date(2, 5), DayKind::Climbing);
    change(&mut outline, &input, edit);
    let kinds = outline.chapters[SKI].days.iter().map(|day| day.what);
    let kinds: Vec<DayKind> = kinds.collect();
    assert_eq!(kinds, [DayKind::Climbing, DayKind::Ski]);
    let hike = id(&outline, HIKE);
    for edit in [
        kind(hike, date(6, 12), DayKind::Ski),
        // The tour goes on, though it is told of on its first day.
        kind(hike, date(6, 13), DayKind::Ski),
        kind(chapter, date(2, 5), DayKind::Tour(Activity::SkiTour)),
        kind(chapter, date(2, 5), DayKind::Flight),
    ] {
        assert_eq!(refused(&outline, &input, edit), OutlineEditError::Recorded);
    }
}

#[test]
fn what_is_not_there_cannot_be_changed() {
    let (input, outline) = year();
    let (chapter, nobody) = (id(&outline, SKI), Uuid::from_u128(1));
    let (there, never) = (date(2, 5), date(7, 7));
    let on = false;
    let day = |chapter, date| At::Day { chapter, date };
    let gone = [
        day(nobody, there),
        day(chapter, never),
        At::Between(nobody),
        At::Loose(never),
    ];
    let mut edits = vec![
        OutlineEdit::TickChapter {
            chapter: nobody,
            on,
        },
        OutlineEdit::TickDay {
            chapter,
            date: never,
            on,
        },
        OutlineEdit::Title {
            chapter: nobody,
            title: "Emma".into(),
        },
        OutlineEdit::Keywords {
            chapter: nobody,
            keywords: "Emma".into(),
        },
        OutlineEdit::Kind {
            chapter,
            date: never,
            what: DayKind::Ski,
        },
        OutlineEdit::Move {
            from: day(chapter, there),
            to: Some(nobody),
        },
        OutlineEdit::Join { chapter: nobody },
        OutlineEdit::Join {
            chapter: id(&outline, HIKES),
        },
        OutlineEdit::Split {
            chapter,
            from: never,
        },
        OutlineEdit::LeaveOutChapter { chapter: nobody },
        OutlineEdit::TakeBack { at: 0 },
        OutlineEdit::Photo {
            at: day(chapter, there),
            photo: nobody,
            on,
        },
    ];
    for from in gone.into_iter().chain([At::LeftOut(0)]) {
        let photo = outline.chapters[SKI].days[0].photos[0];
        edits.push(OutlineEdit::Photo {
            at: from,
            photo,
            on,
        });
        edits.push(OutlineEdit::Move { from, to: None });
        edits.push(OutlineEdit::LeaveOut(from));
    }
    for edit in edits {
        let told = format!("{edit:?}");
        let error = refused(&outline, &input, edit);
        assert_eq!(error, OutlineEditError::NotHere, "{told}");
    }
    // A recording that is no more is in between as long as the list is not renewed.
    let mut without = input.clone();
    without.tours.retain(|tour| tour.id.as_u128() != ROUND);
    let edit = OutlineEdit::LeaveOut(At::Between(Uuid::from_u128(ROUND)));
    assert_eq!(refused(&outline, &without, edit), OutlineEditError::NotHere);
}

#[test]
fn nothing_private_is_in_a_log() {
    let (chapter, date) = (Uuid::nil(), date(8, 3));
    let title = "Geheimtitel".to_owned();
    let told = format!(
        "{:?} {:?} {:?} {:?}",
        OutlineEdit::Title { chapter, title },
        OutlineEdit::Split {
            chapter,
            from: date
        },
        At::Loose(date),
        OutlineEdit::Photo {
            at: At::Loose(date),
            photo: chapter,
            on: false,
        },
    );
    assert_eq!(told, "Title Split Loose Photo");
}
