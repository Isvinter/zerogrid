//! What a photo weighs, and what counts for and against a plan.

use super::super::score::{Group, Score, Year};
use super::super::supply::Supply;
use super::*;

/// All of `known` for each sheet.
fn supply(known: &[Known], wanted: &Wanted) -> Supply {
    let all: Vec<Uuid> = known.iter().map(|known| known.offer.id).collect();
    Supply::new(known, &std::array::from_fn(|_| all.clone()), wanted)
}

fn group(photos: &[usize]) -> Group {
    let group = Group::default();
    photos.iter().fold(group, |group, &photo| group.with(photo))
}

/// The numbers of the photos of a supply, the heaviest first.
fn by_weight(known: &[Known], persons: &[Uuid]) -> Vec<usize> {
    let supply = supply(known, &wanted(persons));
    let list = supply.lists[0].iter();
    list.map(|&photo| supply.photos[photo].shot.id.as_u128() as usize)
        .collect()
}

#[test]
fn a_photo_the_model_did_not_get_counts_as_a_rather_poor_one() {
    let day = |i: usize| at(2027, 5, 1 + i as u8, 600);
    let mut known: Vec<Known> = (0..9)
        .map(|i| marked(1.0 + i as f32, of(&[EMMA], i, day(i))))
        .collect();
    known.push(of(&[EMMA], 9, day(9)));
    assert_eq!(by_weight(&known, &[]), [8, 7, 6, 5, 4, 3, 9, 2, 1, 0]);
}

#[test]
fn with_few_marks_only_what_is_measured_counts() {
    let mut known: Vec<Known> = (0..10)
        .map(|i| of(&[EMMA], i, at(2027, 5, 1 + i as u8, 600)))
        .collect();
    for photo in &mut known {
        photo.measured.sharpness = photo.offer.id.as_u128() as f32;
    }
    known[2] = marked(9.0, known[2].clone());
    known[8] = marked(1.0, known[8].clone());
    assert_eq!(by_weight(&known, &[]), [9, 8, 7, 6, 5, 4, 3, 2, 1, 0]);
}

#[test]
fn a_model_can_be_the_only_one_to_see_people() {
    let photo = |number, kind| Known {
        mark: Some(Judgement { mark: 5.0, kind }),
        ..known(offer(number, at(2027, 5, number as u8, 600)))
    };
    let known = [
        photo(1, Kind::Detail),
        photo(2, Kind::Landscape),
        photo(3, Kind::People),
    ];
    assert_eq!(by_weight(&known, &[]), [3, 2, 1]);
}

#[test]
fn of_a_series_the_photo_that_shows_more_persons_stands() {
    let taken = at(2027, 5, 1, 600);
    let mut known = [of(&[EMMA], 1, taken), of(&[EMMA, OMA], 2, taken)];
    known[1].measured.print = known[0].measured.print;
    assert_eq!(by_weight(&known, &[EMMA, OMA]), [2]);
}

#[test]
fn photos_of_one_moment_do_not_share_a_sheet_gladly() {
    let minutes = [600, 604, 900, 0, 0];
    let known: Vec<Known> = (0..5)
        .map(|i| of(&[EMMA], i, at(2028, 1, 5, minutes[i])))
        .collect();
    let supply = supply(&known, &wanted(&[]));
    let mut score = Score::new(&supply);
    let mut of = |photos| score.of_sheet(0, group(photos));
    assert!(of(&[0, 1]) < of(&[0, 2]));
    // Without a time nobody knows.
    assert_eq!(of(&[3, 4]), of(&[0, 2]));
}

#[test]
fn the_nearer_month_lends_and_keeps_the_better_photo() {
    // January, February and March.
    let known: Vec<Known> = [(1, 7.0), (2, 7.0), (3, 7.0), (2, 3.0)]
        .iter()
        .zip(0..)
        .map(|(&(month, mark), i)| marked(mark, of(&[EMMA], i, at(2027, month, 5 + i as u8, 600))))
        .collect();
    let supply = supply(&known, &wanted(&[]));
    let mut score = Score::new(&supply);
    let mut on = |sheet, photo| score.of_sheet(sheet, group(&[photo]));
    assert!(on(0, 0) > on(0, 1));
    assert!(on(0, 1) > on(0, 2));
    assert!(on(0, 3) + on(1, 1) > on(0, 1) + on(1, 3));
}

#[test]
fn a_fine_photo_goes_before_a_better_one_that_is_too_small() {
    let photo = |number, mark| marked(mark, of(&[EMMA], number, at(2027, 1, 5, number as i64)));
    let mut known = [photo(700, 9.0), photo(800, 1.0)];
    (known[0].measured.width, known[0].measured.height) = (1200, 900);
    let supply = supply(&known, &wanted(&[]));
    let mut score = Score::new(&supply);
    assert!(score.of_sheet(0, group(&[1])) > score.of_sheet(0, group(&[0])));
}

/// What a year is worth in which Emma is on these sheets, and nobody on the
/// others.
fn with_emma_on(sheets: &[usize], persons: &[Uuid]) -> f32 {
    let known: Vec<Known> = (0..24)
        .map(|i| {
            let taken = at(2027, 1 + (i % 12) as u8, 5 + (i / 12) as u8, 600);
            let mut photo = of(if i < 12 { &[EMMA] } else { &[] }, i, taken);
            photo.offer.faces.clear();
            photo
        })
        .collect();
    let supply = supply(&known, &wanted(persons));
    let photo = |sheet| {
        if sheets.contains(&sheet) {
            sheet
        } else {
            12 + sheet
        }
    };
    let year = Year {
        sheets: std::array::from_fn(|sheet| group(&[photo(sheet)])),
        cover: None,
    };
    Score::new(&supply).of(&year)
}

#[test]
fn a_person_is_better_spread_than_side_by_side() {
    let chosen = |sheets: &[usize]| with_emma_on(sheets, &[EMMA]);
    // Both have a pause of five sheets, or one more.
    assert!(chosen(&[4, 6, 7]) - chosen(&[4, 5, 6]) > 2.0);
    assert!(chosen(&[1, 5, 10]) > chosen(&[0, 1, 3]) + 1.0);
    // Nobody chose her, but she is there all year: the same, only less.
    let anyone = |sheets: &[usize]| with_emma_on(sheets, &[]);
    let gain = anyone(&[1, 5, 10]) - anyone(&[0, 1, 2]);
    assert!(gain > 0.5 && gain < chosen(&[1, 5, 10]) - chosen(&[0, 1, 2]));
}

#[test]
fn the_cover_cuts_no_face_for_one_person_more() {
    // Too far apart for a field that is nearly square.
    let mut three = of(&[EMMA, OMA, OPA], 1, at(2027, 5, 5, 600));
    three.offer.faces = vec![[0.0, 0.4, 0.1, 0.12], FACE, [0.9, 0.4, 0.1, 0.12]];
    let two = of(&[EMMA, OMA], 2, at(2027, 5, 6, 600));
    let supply = supply(&[three, two], &wanted(&[EMMA, OMA, OPA]));
    let score = Score::new(&supply);
    assert!(score.of_cover(1) > score.of_cover(0));
}
