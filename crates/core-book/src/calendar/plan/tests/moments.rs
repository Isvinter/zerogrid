//! The same scene, photographed again and again, but framed differently.

use super::super::score::Score;
use super::super::supply::Supply;
use super::super::year::{Group, Year};
use super::*;

const TEN: i64 = 10 * 60 * 1000;

/// So many moments a month, each some hours or days from the next, with three
/// photos a minute apart.
fn moments(month: u8, count: usize, persons: &[Uuid]) -> Vec<Known> {
    let photo = |i: usize| {
        let moment = i / 3;
        let day = 1 + (moment / 2) as u8;
        let minute = 540 + 300 * (moment % 2) + i % 3;
        let number = usize::from(month) * 1000 + i;
        let photo = of(persons, number, at(2027, month, day, minute as i64));
        marked(1.0 + (mixed(number) % 80) as f32 / 10.0, photo)
    };
    (0..3 * count).map(photo).collect()
}

/// How many pairs of the photos on the pages were taken within ten minutes.
fn twice(plan: &Plan, known: &[Known]) -> usize {
    let all = standing(plan);
    let taken = |id: &Uuid| find(known, *id).offer.taken.0;
    let again = |(at, id): (usize, &Uuid)| {
        let before = all[..at].iter();
        before
            .filter(|other| taken(other).abs_diff(taken(id)) <= TEN as u64)
            .count()
    };
    all.iter().enumerate().map(again).sum()
}

#[test]
fn no_moment_stands_twice_where_there_are_others() {
    for persons in [&[][..], &[EMMA], &[EMMA, OMA]] {
        let year = |month| moments(month, 8, persons);
        let known: Vec<Known> = (1..=12).flat_map(year).collect();
        let plan = planned(&known, &wanted(&[EMMA, OMA]));
        assert_sound(&plan, &known);
        assert_eq!(twice(&plan, &known), 0);
        // To exchange a photo for the one taken a minute later is fine.
        let sheet = &plan.sheets[0];
        let id = sheet.photos[0].id;
        let near = |other: &Uuid| {
            let [a, b] = [&id, other].map(|id| find(&known, *id).offer.taken.0);
            a.abs_diff(b) <= TEN as u64
        };
        assert!(sheet.spare.iter().any(near));
    }
}

#[test]
fn the_cover_shows_a_moment_no_sheet_has() {
    // All four are together once only, in August; two of these photos are the
    // best there are.
    let all = [EMMA, OMA, OPA, PAUL];
    let mut known: Vec<Known> = (1..=12).flat_map(|m| moments(m, 6, &[EMMA])).collect();
    for (number, minute) in [(1, 600), (2, 601), (3, 609)] {
        let mut photo = marked(9.0, of(&all, number, at(2027, 8, 20, minute)));
        photo.offer.faces.truncate(1);
        known.push(photo);
    }
    let plan = planned(&known, &wanted(&all));
    let shown = standing(&plan);
    let together = [1, 2, 3].map(id);
    let shown = together.iter().filter(|id| shown.contains(id)).count();
    assert_eq!((shown, twice(&plan, &known)), (1, 0));
}

#[test]
fn a_sheet_is_not_empty_for_the_sake_of_a_moment() {
    // One moment in June, and all months within two of it are without photos.
    let known = moments(6, 1, &[EMMA]);
    let plan = planned(&known, &wanted(&[]));
    assert_eq!(plan.sheets[5].photos[0].from, None);
    assert_eq!(standing(&plan).len(), 3);
}

fn on(sheets: &[(usize, &[usize])], cover: usize) -> Year {
    let mut year = Year {
        cover: Some(cover),
        ..Year::default()
    };
    for (sheet, photos) in sheets {
        let group = photos.iter().fold(Group::default(), |g, p| g.with(*p));
        year.sheets[*sheet] = group;
    }
    year
}

#[test]
fn the_same_hours_on_two_pages_cost_a_little() {
    // The others an hour, five minutes, and five hours after the first; the
    // last ones of this day too, but nobody knows when.
    let minutes = [600, 660, 605, 900, 0, 0];
    let known: Vec<Known> = (0..6)
        .map(|i| of(&[], i, at(2027, 1, 5, minutes[i])))
        .collect();
    let lists = std::array::from_fn(|_| known.iter().map(|k| k.offer.id).collect());
    let supply = Supply::new(&known, &lists, &wanted(&[]));
    let mut score = Score::new(&supply);
    let mut of = |first: &[usize], second: &[usize], cover: usize| {
        score.of(&on(&[(0, first), (1, second)], cover))
    };
    let far = of(&[0], &[3], 4);
    for (hour, moment) in [
        (of(&[0], &[1], 4), of(&[0], &[2], 4)),
        // The cover counts like a sheet.
        (of(&[0], &[3], 1), of(&[0], &[3], 2)),
    ] {
        assert!(hour < far - 0.5 && hour > far - 3.0, "{hour} {far}");
        assert!(moment < far - 20.0, "{moment} {far}");
    }
    assert!((of(&[0], &[4], 5) - far).abs() < 0.001);
    // On one sheet the hours are what it shows.
    let together = of(&[0, 1], &[3], 4) - of(&[0, 3], &[1], 4);
    assert!(together > 0.5, "{together}");
}
