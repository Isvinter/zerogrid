//! Many edits, one after the other, by the dice.

use super::*;
use crate::review::PhotoFrom;
use crate::review::renewed;
use crate::review::testing::{from as of_recording, km, mixed as chance, views};

const SEQUENCES: u64 = 2_000;
const EDITS: usize = 10;

/// The same numbers for the same seed, which is told if a test fails.
struct Dice {
    seed: u64,
    rolled: u64,
}

impl Dice {
    fn below(&mut self, end: usize) -> usize {
        self.rolled += 1;
        (chance(self.seed * 1_000 + self.rolled) % end as u64) as usize
    }
}

impl Drop for Dice {
    fn drop(&mut self) {
        if std::thread::panicking() {
            eprintln!("the seed was {}", self.seed);
        }
    }
}

/// Sometimes of something that is not there.
fn place(dice: &mut Dice, outline: &Outline) -> At {
    match dice.below(8) {
        0 if !outline.between.is_empty() => {
            At::Between(outline.between[dice.below(outline.between.len())])
        }
        1 | 2 => At::Between(Uuid::from_u128([LONG, ROUND, FLIGHT][dice.below(3)])),
        3 => At::Loose(date(5, 25)),
        _ => match outline.chapters.len() {
            0 => At::Loose(date(1, 1)),
            chapters => {
                let chapter = dice.below(chapters);
                day_of(
                    outline,
                    chapter,
                    dice.below(outline.chapters[chapter].days.len()),
                )
            }
        },
    }
}

fn edit(dice: &mut Dice, outline: &Outline) -> OutlineEdit {
    let some = |dice: &mut Dice| match outline.chapters.len() {
        0 => Uuid::nil(),
        chapters => id(outline, dice.below(chapters)),
    };
    let chapter = some(dice);
    let on = dice.below(2) == 0;
    let from = place(dice, outline);
    let in_chapter = match from {
        At::Day { chapter, date } => (chapter, date),
        _ => (chapter, date(8, 4)),
    };
    match dice.below(16) {
        0 => OutlineEdit::TickChapter { chapter, on },
        1 => OutlineEdit::TickDay {
            chapter: in_chapter.0,
            date: in_chapter.1,
            on,
        },
        2 => OutlineEdit::TickBetween(on),
        3 => OutlineEdit::Title {
            chapter,
            title: ["", "Emmas Tage", "Bei Opa"][dice.below(3)].into(),
        },
        4 => OutlineEdit::Keywords {
            chapter,
            keywords: ["", "Eis mit Oma"][dice.below(2)].into(),
        },
        5 => OutlineEdit::Kind {
            chapter: in_chapter.0,
            date: in_chapter.1,
            what: [DayKind::Climbing, DayKind::Ski, DayKind::Home][dice.below(3)],
        },
        6 | 7 => OutlineEdit::Move {
            from,
            to: Some(some(dice)),
        },
        8 => OutlineEdit::Move { from, to: None },
        9 => OutlineEdit::Join { chapter },
        10 | 11 => OutlineEdit::Split {
            chapter: in_chapter.0,
            from: in_chapter.1,
        },
        12 => OutlineEdit::LeaveOutChapter { chapter },
        13 => OutlineEdit::LeaveOut(from),
        _ => OutlineEdit::TakeBack {
            at: dice.below(outline.left_out.len() + 1),
        },
    }
}

/// What holds for every list.
fn check(outline: &Outline) {
    let mut ids: Vec<Uuid> = outline.chapters.iter().map(|c| c.id).collect();
    ids.extend(outline.emptied.iter().map(|c| c.id));
    ids.sort_unstable();
    assert!(ids.is_sorted_by(|a, b| a < b));
    let firsts = outline.chapters.iter().map(|c| c.days[0].date);
    assert!(firsts.is_sorted());
    for chapter in &outline.chapters {
        assert!(dates(chapter).is_sorted_by(|a, b| a < b));
        assert!(!chapter.title.is_empty() && chapter.keywords.chars().count() <= 300);
    }
    for chapter in &outline.emptied {
        let mut left_out = outline.left_out.iter();
        assert!(chapter.days.is_empty() && left_out.any(|l| l.chapter == Some(chapter.id)));
    }
    assert!(outline.loose.iter().all(|day| !day.ticked));
}

/// Whatever is left out and taken back at once, the list is what it was.
fn there_and_back(dice: &mut Dice, outline: &Outline, input: &ReviewInput) {
    let edits = match outline.chapters.len() {
        0 => vec![OutlineEdit::LeaveOut(place(dice, outline))],
        chapters => vec![
            OutlineEdit::LeaveOut(place(dice, outline)),
            OutlineEdit::LeaveOutChapter {
                chapter: id(outline, dice.below(chapters)),
            },
        ],
    };
    for edit in edits {
        let mut back = outline.clone();
        if apply_outline(&mut back, input, edit).is_err() {
            continue;
        }
        while back.left_out.len() > outline.left_out.len() {
            let more = back.left_out.len() - outline.left_out.len();
            let at = outline.left_out.len() + dice.below(more);
            change(&mut back, input, OutlineEdit::TakeBack { at });
        }
        back.changed = outline.changed;
        assert!(back == *outline);
    }
}

#[test]
fn whatever_is_changed_nothing_is_lost_or_there_twice() {
    let input = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let fresh = kinds.map(|kind| outlined(&input, kind));
    let all = fresh.each_ref().map(|fresh| everything(fresh, &input));
    let mut done = 0;
    for seed in 0..SEQUENCES {
        let mut dice = Dice { seed, rolled: 0 };
        let kind = seed as usize % 3;
        let mut outline = fresh[kind].clone();
        for _ in 0..EDITS {
            let edit = edit(&mut dice, &outline);
            let before = outline.clone();
            match apply_outline(&mut outline, &input, edit) {
                Ok(()) => done += 1,
                Err(_) => assert!(outline == before),
            }
            check(&outline);
            assert!(everything(&outline, &input) == all[kind]);
        }
        there_and_back(&mut dice, &outline, &input);
        assert!(renewed(&outline, fresh[kind].clone()) == outline);
        let json = serde_json::to_string(&outline).unwrap();
        assert!(serde_json::from_str::<Outline>(&json).unwrap() == outline);
    }
    // Most of them can be done.
    assert!(done > SEQUENCES as usize * EDITS / 2, "{done}");
}

/// Something the user does to tours and photos between two looks at the list.
fn other_data(dice: &mut Dice, input: &mut ReviewInput, number: u128) {
    let tour_at = dice.below(input.tours.len());
    let id = input.tours[tour_at].id;
    let from = PhotoFrom::Tour(id);
    let day = date(1 + dice.below(12) as u8, 1 + dice.below(28) as u8);
    match dice.below(7) {
        0 | 1 => {
            input.tours.remove(tour_at);
            input.photos.retain(|photo| photo.from != from);
        }
        2 => input.tours[tour_at].activity = Activity::ALL[dice.below(6)],
        3 => {
            let place = [HOME, km(60.0), km(170.0)][dice.below(3)];
            let activity = Activity::ALL[dice.below(6)];
            add_tour(input, tour(900 + number, activity, day, [place; 2]), 4);
        }
        4 => {
            let day = input.tours[tour_at].start.date();
            let photos = views(1_000_000 + 100 * number, day, 5, "Himmel", km(100.0));
            input.photos.extend(of_recording(photos, from));
        }
        5 => {
            let at = dice.below(input.photos.len());
            let gone = 1 + dice.below(20.min(input.photos.len() - at));
            input.photos.drain(at..at + gone);
        }
        _ => {
            let photos = views(1_000_000 + 100 * number, day, 4, "Berg", km(70.0));
            input.photos.extend(photos);
        }
    }
}

#[test]
fn whatever_the_data_become_the_list_has_what_there_is_once() {
    let first = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let lists = kinds.map(|kind| outlined(&first, kind));
    for seed in 0..SEQUENCES / 4 {
        let mut dice = Dice { seed, rolled: 0 };
        let kind = seed as usize % 3;
        let mut input = first.clone();
        let mut outline = lists[kind].clone();
        for round in 0..3 {
            for _ in 0..5 {
                let edit = edit(&mut dice, &outline);
                let _ = apply_outline(&mut outline, &input, edit);
            }
            for number in 0..3 {
                other_data(&mut dice, &mut input, 3 * round + number);
            }
            let fresh = outlined(&input, kinds[kind]);
            let there_is = everything(&fresh, &input);
            let before = outline;
            outline = renewed(&before, fresh);
            check(&outline);
            assert!(everything(&outline, &input) == there_is);
            // What is ticked is so on each day that is still in its chapter.
            for chapter in &outline.chapters {
                let mut chapters = before.chapters.iter().chain(&before.emptied);
                let Some(was) = chapters.find(|was| was.id == chapter.id) else {
                    continue;
                };
                assert_eq!(chapter.ticked, was.ticked);
                assert_eq!(chapter.keywords, was.keywords);
                assert!(!was.own_title || chapter.title == was.title);
                for day in &chapter.days {
                    let mut days = was.days.iter();
                    let was = days.find(|was| was.date == day.date);
                    assert!(was.is_none_or(|was| was.ticked == day.ticked));
                }
            }
        }
    }
}
