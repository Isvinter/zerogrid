//! Many edits, one after the other, by the dice.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicUsize, Ordering};

use super::super::testing::{is_fine, lose_values, plug_in, stand_out, unplug};
use super::*;
use crate::review::home::{home, metres};
use crate::review::pieces::pieces;
use crate::review::testing::{from as of_recording, km, mixed as chance, order, views};
use crate::review::{Ground, Heights, KnownNames, PhotoFrom, Place, PlaceKind};
use crate::review::{name_places, name_places_again, renewed};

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

/// Runs it for so many seeds, several at a time, and adds up what it gives.
fn each_seed(seeds: u64, run: impl Fn(Dice) -> usize + Sync) -> usize {
    const AT_A_TIME: u64 = 8;
    std::thread::scope(|scope| {
        let run = &run;
        let start = |first: u64| {
            let mine = (first..seeds).step_by(AT_A_TIME as usize);
            scope.spawn(move || {
                mine.map(|seed| run(Dice { seed, rolled: 0 }))
                    .sum::<usize>()
            })
        };
        let started: Vec<_> = (0..AT_A_TIME).map(start).collect();
        started.into_iter().map(|of_it| of_it.join().unwrap()).sum()
    })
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

/// One of a row, if it has any.
fn photo_at(dice: &mut Dice, outline: &Outline, at: At) -> Uuid {
    let on = |days: &[OutlineDay], date: Date| {
        let day = days.iter().find(|day| day.date == date);
        day.map_or(Vec::new(), |day| day.photos.clone())
    };
    let photos = match at {
        At::Day { chapter, date } => {
            let mut chapters = outline.chapters.iter();
            let chapter = chapters.find(|one| one.id == chapter);
            chapter.map_or(Vec::new(), |chapter| on(&chapter.days, date))
        }
        At::Loose(date) => on(&outline.loose, date),
        At::LeftOut(at) => {
            let left = outline.left_out.get(at);
            left.map_or(Vec::new(), |left| left.day.photos.clone())
        }
        // So these are numbered in the year.
        At::Between(id) => vec![Uuid::from_u128(id.as_u128() * 100)],
    };
    match photos.len() {
        0 => Uuid::nil(),
        photos_there => photos[dice.below(photos_there)],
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
    match dice.below(20) {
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
        14..18 => {
            let at = match dice.below(4) {
                0 => At::LeftOut(dice.below(outline.left_out.len() + 1)),
                _ => from,
            };
            let photo = photo_at(dice, outline, at);
            // More often out than in again.
            let on = dice.below(3) == 0;
            OutlineEdit::Photo { at, photo, on }
        }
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

/// Nothing is kept out of the book that is not in the list.
fn check_without(outline: &Outline, photos: &[Uuid]) {
    let mut without = outline.without.iter();
    assert!(without.all(|id| photos.binary_search(id).is_ok()));
}

/// Each photo of a chapter stands on its day, and no loose day has one of a recording that
/// is in between. What is left out has a date of something in it.
fn check_dates(outline: &Outline, input: &ReviewInput) {
    let mut dates: HashMap<Uuid, Vec<Date>> = HashMap::new();
    for piece in pieces(input, Date::MIN..=Date::MAX, home(input)) {
        let photos = piece.photos.iter().map(|photo| photo.offer.id);
        for id in photos.chain(piece.recording) {
            dates.entry(id).or_default().push(piece.date);
        }
    }
    let is_on = |id: &Uuid, date: Date| dates[id].contains(&date);
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    for day in days.chain(&outline.loose) {
        assert!(day.ids().all(|id| is_on(id, day.date)));
    }
    for LeftOut { day, .. } in &outline.left_out {
        assert!(!day.is_anything() || day.ids().any(|id| is_on(id, day.date)));
    }
    let of_between = input.photos.iter().filter(|photo| {
        let from = photo.from.recording();
        from.is_some_and(|id| outline.between.contains(&id))
    });
    let of_between: HashSet<Uuid> = of_between.map(|photo| photo.offer.id).collect();
    let mut loose = outline.loose.iter().flat_map(|day| &day.photos);
    assert!(!loose.any(|id| of_between.contains(id)));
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
    let out = AtomicUsize::new(0);
    let done = each_seed(SEQUENCES, |mut dice| {
        let mut done = 0;
        let kind = dice.seed as usize % 3;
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
            check_without(&outline, &all[kind].1);
        }
        out.fetch_add(outline.without.len(), Ordering::Relaxed);
        there_and_back(&mut dice, &outline, &input);
        assert!(renewed(&outline, &input, &order(kinds[kind])) == outline);
        let json = serde_json::to_string(&outline).unwrap();
        assert!(serde_json::from_str::<Outline>(&json).unwrap() == outline);
        done
    });
    // Most of them can be done.
    assert!(done > SEQUENCES as usize * EDITS / 2, "{done}");
    let out = out.into_inner();
    assert!(out > SEQUENCES as usize / 2, "{out}");
}

/// A map with something every few kilometres to the north of home.
struct Everywhere;

impl Ground for Everywhere {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        const KINDS: [PlaceKind; 4] = [
            PlaceKind::Peak,
            PlaceKind::Town,
            PlaceKind::Hut,
            PlaceKind::Pass,
        ];
        let places = (0..200).map(|i| Place {
            name: format!("Beispiel {i}"),
            kind: KINDS[i % 4],
            // By fours at one place, as a day has only some.
            at: km((i / 4 * 10) as f64),
            ele: None,
        });
        let mut near: Vec<Place> = places.filter(|p| metres(at, p.at) <= within_m).collect();
        near.sort_by(|a, b| metres(at, a.at).total_cmp(&metres(at, b.at)));
        near
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

#[test]
fn names_after_each_edit_are_those_of_a_new_look_at_the_map() {
    let input = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let lists = kinds.map(|kind| outlined(&input, kind));
    let named_otherwise = each_seed(SEQUENCES / 10, |mut dice| {
        let mut outline = lists[dice.seed as usize % 3].clone();
        let mut known = KnownNames::default();
        let mut others = 0;
        for _ in 0..EDITS {
            let again = name_places_again(&input, &outline, &Everywhere, &mut known);
            assert!(again == name_places(&input, &outline, &Everywhere));
            let titles = outline.chapters.iter().map(|chapter| &chapter.title);
            others += usize::from(!titles.eq(&again.titles) && !again.strip.is_empty());
            let edit = edit(&mut dice, &outline);
            let _ = apply_outline(&mut outline, &input, edit);
        }
        others
    });
    // The map has something to say.
    assert!(
        named_otherwise > SEQUENCES as usize / 10,
        "{named_otherwise}"
    );
}

/// Something the user does to tours and photos between two looks at the list.
fn other_data(dice: &mut Dice, input: &mut ReviewInput, number: u128) {
    let tour_at = dice.below(input.tours.len());
    let id = input.tours[tour_at].id;
    let from = PhotoFrom::Tour(id);
    let day = date(1 + dice.below(12) as u8, 1 + dice.below(28) as u8);
    match dice.below(9) {
        7 => {
            // Its photos remain.
            input.tours.remove(tour_at);
            let of_it = input.photos.iter_mut().filter(|photo| photo.from == from);
            of_it.for_each(|photo| photo.from = PhotoFrom::None);
        }
        8 => {
            // The clock of the camera was wrong.
            let at = dice.below(input.photos.len());
            let same = input.photos[at..].iter_mut().take(6);
            same.for_each(|photo| photo.offer.taken.0 += 24 * 60 * 60 * 1000);
        }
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

/// What a new list has, and what the old one had that is still there.
fn all_of(fresh: &Outline, old: &Outline, input: &ReviewInput) -> (Vec<Uuid>, Vec<Uuid>) {
    let left_out = old.left_out.iter().map(|left| &left.day);
    let days = old.chapters.iter().flat_map(|chapter| &chapter.days);
    let days: Vec<&OutlineDay> = days.chain(&old.loose).chain(left_out).collect();
    let (mut recorded, mut photos) = everything(fresh, input);
    let tours = input.tours.iter().map(|tour| tour.id);
    let flights = input.flights.iter().map(|flight| flight.values.id);
    let there: HashSet<Uuid> = tours.chain(flights).collect();
    let had = days.iter().flat_map(|day| day.recordings());
    let had = had.chain(&old.between).filter(|id| there.contains(id));
    let had: Vec<Uuid> = had.copied().collect();
    let on_days: HashSet<Uuid> = days.iter().flat_map(|day| &day.photos).copied().collect();
    photos.extend(input.photos.iter().filter_map(|photo| {
        let of_between = match photo.from {
            PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => {
                old.between.contains(&id) && had.contains(&id)
            }
            _ => false,
        };
        let id = photo.offer.id;
        (of_between || on_days.contains(&id)).then_some(id)
    }));
    recorded.extend(had);
    for all in [&mut recorded, &mut photos] {
        all.sort_unstable();
        all.dedup();
    }
    (recorded, photos)
}

#[test]
fn whatever_the_data_become_the_list_has_what_there_is_once() {
    let first = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let lists = kinds.map(|kind| outlined(&first, kind));
    each_seed(SEQUENCES / 4, |mut dice| {
        let kind = dice.seed as usize % 3;
        let mut input = first.clone();
        let mut outline = lists[kind].clone();
        for round in 0..3 {
            for _ in 0..5 {
                let edit = edit(&mut dice, &outline);
                let before = everything(&outline, &input);
                let _ = apply_outline(&mut outline, &input, edit);
                check(&outline);
                check_dates(&outline, &input);
                let after = everything(&outline, &input);
                assert!(after.0 == before.0);
                // A book for the family has not all photos of a tour, but what is in
                // between is there as a whole.
                let is_family = kinds[kind] == ReviewKind::Family;
                assert!(is_family || after.1 == before.1);
                assert!(before.1.iter().all(|id| after.1.contains(id)));
            }
            for number in 0..3 {
                other_data(&mut dice, &mut input, 3 * round + number);
            }
            let fresh = outlined(&input, kinds[kind]);
            // A list nobody changed is made anew.
            let there_is = match outline.changed {
                true => all_of(&fresh, &outline, &input),
                false => everything(&fresh, &input),
            };
            let before = outline;
            outline = renewed(&before, &input, &order(kinds[kind]));
            check(&outline);
            check_dates(&outline, &input);
            assert!(everything(&outline, &input) == there_is);
            let photos = input.photos.iter().map(|photo| photo.offer.id);
            let photos: BTreeSet<Uuid> = photos.collect();
            assert!(outline.without == &before.without & &photos);
            let mut again = renewed(&outline, &input, &order(kinds[kind]));
            again.hints.clone_from(&outline.hints);
            assert!(again == outline);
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
                    // Another day may have come to a date of which nothing is left.
                    let is_it = |was: &&OutlineDay| was.ids().any(|id| day.ids().any(|i| i == id));
                    let was = days.find(|was| was.date == day.date && is_it(was));
                    assert!(was.is_none_or(|was| was.ticked == day.ticked));
                }
            }
        }
        0
    });
}

/// Folders and tours are away for a while, twice, while the user goes on.
#[test]
fn what_was_away_for_a_while_is_found_where_it_would_be() {
    let input = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let fresh = kinds.map(|kind| outlined(&input, kind));
    let tours_away = each_seed(SEQUENCES / 4, |mut dice| {
        let kind = dice.seed as usize % 3;
        let renew =
            |outline: &Outline, input: &ReviewInput| renewed(outline, input, &order(kinds[kind]));
        let mut wanted = fresh[kind].clone();
        for _ in 0..EDITS {
            let edit = edit(&mut dice, &wanted);
            let _ = apply_outline(&mut wanted, &input, edit);
        }
        // One nobody changed is proposed anew.
        wanted.changed = true;
        let mut outline = wanted.clone();
        let mut tours = 0;
        for _ in 0..2 {
            let mut without = input.clone();
            // What is only proposed has no place to be kept.
            let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
            let days = days.chain(outline.left_out.iter().map(|left| &left.day));
            let kept: Vec<u128> = days.flat_map(|day| &day.tours).map(Uuid::as_u128).collect();
            let mut out = Vec::new();
            for _ in 0..3.min(kept.len()) {
                let id = kept[dice.below(kept.len())];
                out.push((id, stand_out(&mut without, id)));
            }
            tours += out.len();
            let part = 1 + dice.below(4) as u128;
            let is_away = |photo: &crate::review::ReviewPhoto| {
                let id = photo.offer.id.as_u128();
                (id / 100).is_multiple_of(part) && id < 900_000
            };
            let photos = unplug(&mut without, is_away);
            outline = renew(&outline, &without);
            check(&outline);
            plug_in(&mut without, photos);
            for (id, photos) in out.iter().rev() {
                is_fine(&mut without, *id, photos);
            }
            outline = renew(&outline, &without);
            check(&outline);
            assert!(everything(&outline, &input) == everything(&wanted, &input));
            outline.hints.clone_from(&wanted.hints);
            assert!(outline == wanted);
        }
        tours
    });
    assert!(tours_away > SEQUENCES as usize / 4, "{tours_away}");
}

/// As after an update, while the user goes on as if nothing had happened.
#[test]
fn whatever_is_changed_while_values_are_missing_is_so_with_them() {
    let input = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let fresh = kinds.map(|kind| outlined(&input, kind));
    // Names and whether a new chapter is a journey follow what is known of its days.
    let days_of = |outline: &Outline| {
        let mut days = outline.clone();
        for chapter in days.chapters.iter_mut().chain(&mut days.emptied) {
            chapter.title.clear();
        }
        days.hints.clear();
        days
    };
    let done = each_seed(SEQUENCES / 4, |mut dice| {
        let kind = dice.seed as usize % 3;
        let renew =
            |outline: &Outline, input: &ReviewInput| renewed(outline, input, &order(kinds[kind]));
        let mut wanted = fresh[kind].clone();
        wanted.changed = true;
        let mut outline = wanted.clone();
        let mut done = 0;
        for _ in 0..2 {
            let mut without = input.clone();
            let part = 1 + dice.below(3) as u128;
            lose_values(&mut without, |id| id % part == 0);
            outline = renew(&outline, &without);
            for _ in 0..EDITS / 2 {
                let edit = edit(&mut dice, &wanted);
                let is_done = apply_outline(&mut wanted, &input, edit.clone());
                assert!(apply_outline(&mut outline, &without, edit) == is_done);
                done += usize::from(is_done.is_ok());
                assert!(days_of(&outline) == days_of(&wanted));
            }
            outline = renew(&outline, &without);
            check(&outline);
            outline = renew(&outline, &input);
            check(&outline);
            outline.hints.clone_from(&wanted.hints);
            assert!(outline == wanted);
        }
        done
    });
    assert!(done > SEQUENCES as usize, "{done}");
}

/// The list was made while nobody knew them, and the user changed it.
#[test]
fn tours_that_get_their_values_later_come_to_their_photos_once() {
    let input = varied();
    let kinds = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];
    let fresh = kinds.map(|kind| outlined(&input, kind));
    let done = each_seed(SEQUENCES / 4, |mut dice| {
        let kind = dice.seed as usize % 3;
        let mut without = input.clone();
        let part = 1 + dice.below(3) as u128;
        lose_values(&mut without, |id| id % part == 0);
        let mut outline = outlined(&without, kinds[kind]);
        outline.changed = true;
        let mut done = 0;
        for _ in 0..EDITS {
            let edit = edit(&mut dice, &outline);
            done += usize::from(apply_outline(&mut outline, &without, edit).is_ok());
        }
        let there_is = all_of(&fresh[kind], &outline, &input);
        // With a look at the list meanwhile, or not.
        if dice.below(2) == 0 {
            outline = renewed(&outline, &without, &order(kinds[kind]));
            check(&outline);
        }
        outline = renewed(&outline, &input, &order(kinds[kind]));
        check(&outline);
        check_dates(&outline, &input);
        assert!(everything(&outline, &input) == there_is);
        done
    });
    assert!(done > SEQUENCES as usize, "{done}");
}
