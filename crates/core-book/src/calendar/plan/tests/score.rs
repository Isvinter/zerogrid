//! What a photo weighs, and what counts for and against a plan.

use super::super::score::Score;
use super::super::supply::Supply;
use super::super::year::{Group, Year};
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

/// Two photos much the same, the second changed by `change`.
fn twins(change: impl Fn(&mut Known)) -> Vec<Known> {
    let photo = |number| {
        let mut photo = of(&[EMMA], number, at(2027, 5, 1, 600));
        photo.measured.print = 77;
        photo
    };
    let mut second = photo(2);
    change(&mut second);
    vec![photo(1), second]
}

#[test]
fn an_original_goes_before_its_smaller_copy() {
    for (sharpness, clock) in [(100.0, 0), (101.0, 0), (101.0, 600)] {
        // With an id before that of the original, and after it.
        for copy in [0, 3] {
            for (width, height) in [(1280, 960), (1600, 1200), (3000, 2250)] {
                let known = twins(|photo| {
                    photo.offer.id = id(copy);
                    photo.offer.taken = at(2027, 5, 1, clock);
                    (photo.measured.width, photo.measured.height) = (width, height);
                    photo.measured.sharpness = sharpness;
                });
                assert_eq!(by_weight(&known, &[]), [1], "{sharpness}, {copy}, {width}");
            }
        }
    }
}

#[test]
fn a_copy_does_not_stand_for_an_original_that_gave_way() {
    // The last is a copy of the first, which is much the same as the second.
    // The copy itself is a little less so.
    let mut known = twins(|photo| {
        photo.measured.sharpness = 200.0;
        photo.measured.print = 77 ^ 0x3ff;
    });
    let mut copy = known[0].clone();
    copy.offer.id = id(3);
    copy.offer.taken = at(2027, 5, 1, 0);
    (copy.measured.width, copy.measured.height) = (1280, 960);
    copy.measured.print = 77 ^ 0xc000;
    known.push(copy);
    assert_eq!(by_weight(&known, &[]), [2]);
}

#[test]
fn of_a_series_a_photo_stands_that_can_be_printed_well() {
    // Too small for half a sheet, although sharper.
    let small = twins(|photo| {
        (photo.measured.width, photo.measured.height) = (1200, 900);
        photo.offer.taken = at(2027, 5, 1, 601);
        photo.measured.sharpness = 200.0;
    });
    assert_eq!(by_weight(&small, &[]), [1]);
    // Faces at both edges are in no field whole.
    let apart = twins(|photo| {
        photo.offer.faces = vec![[0.0, 0.0, 0.1, 0.12], [0.9, 0.88, 0.1, 0.12]];
        photo.measured.sharpness = 200.0;
    });
    assert_eq!(by_weight(&apart, &[]), [1]);
}

#[test]
fn a_smaller_photo_that_is_no_copy_can_stand() {
    // From another phone, seconds later.
    let other = twins(|photo| {
        photo.offer.taken.0 += 5000;
        (photo.measured.width, photo.measured.height) = (1600, 1200);
        photo.measured.sharpness = 200.0;
    });
    assert_eq!(by_weight(&other, &[]), [2]);
    // Of another shape, so with something else on it.
    let part = twins(|photo| {
        (photo.measured.width, photo.measured.height) = (2000, 1125);
        photo.measured.sharpness = 200.0;
    });
    assert_eq!(by_weight(&part, &[]), [2]);
}

#[test]
fn a_view_is_only_measured_fine_if_it_beats_people_and_other_views() {
    let fine = |views: f32, people: f32| {
        let known: Vec<Known> = (0..20)
            .map(|i| {
                let mut photo = known(offer(i, at(2027, 5, 1 + i as u8, 600)));
                photo.offer.people = u32::from(i >= 10);
                photo.measured.sharpness = i as f32 + if i < 10 { views } else { people };
                photo
            })
            .collect();
        let photos = supply(&known, &wanted(&[])).photos;
        photos.iter().filter(|photo| photo.fine_view > 0.0).count()
    };
    assert_eq!(fine(100.0, 0.0), 2);
    assert_eq!(fine(0.0, 100.0), 0);
}

#[test]
fn of_a_series_the_photo_with_a_rare_person_stands() {
    let mut known = twins(|photo| photo.offer.persons = vec![OMA]);
    known[0] = marked(9.0, known[0].clone());
    known[1] = marked(1.0, known[1].clone());
    // Emma is there all year, Oma only here.
    let year = (1..=12).map(|month| {
        let photo = of(&[EMMA], 100 + usize::from(month), at(2027, month, 9, 600));
        marked(5.0, photo)
    });
    known.extend(year);
    let stand = by_weight(&known, &[EMMA, OMA]);
    assert!(stand.contains(&2) && !stand.contains(&1), "{stand:?}");
    // Were she there all year, too, the better one would.
    let more = (1..=12).map(|month| {
        let photo = of(&[OMA], 200 + usize::from(month), at(2027, month, 19, 600));
        marked(5.0, photo)
    });
    known.extend(more);
    let stand = by_weight(&known, &[EMMA, OMA]);
    assert!(stand.contains(&1) && !stand.contains(&2), "{stand:?}");
}

#[test]
fn the_same_view_hours_later_is_no_series() {
    let later = twins(|photo| photo.offer.taken = at(2027, 5, 1, 900));
    assert_eq!(by_weight(&later, &[]).len(), 2);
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
fn the_cover_leaves_a_person_the_third_sheet() {
    // Oma is on three photos only, one of them with everybody.
    let mut known = rich(3);
    for photo in &mut known {
        photo.offer.persons.retain(|&person| person != OMA);
        photo.offer.persons.truncate(2);
        photo.offer.faces.truncate(photo.offer.persons.len());
    }
    for (month, number) in [(2, 1001), (6, 1002)] {
        known.push(marked(5.0, of(&[OMA], number, at(2027, month, 5, 1300))));
    }
    let mut together = of(&[EMMA, OMA, PAUL], 1003, at(2027, 10, 5, 1300));
    together.offer.faces = vec![FACE];
    known.push(marked(9.0, together));
    let plan = planned(&known, &wanted(&[EMMA, OMA, OPA, PAUL]));
    assert_eq!(sheets_with(&plan, &known, OMA), [1, 5, 9]);
    assert_ne!(plan.cover, Some(id(1003)));
}

#[test]
fn a_third_sheet_goes_before_the_cover() {
    // Oma in January, May and September, one photo of the last on the cover. The
    // last two are of September without her.
    let known: Vec<Known> = (0..15)
        .map(|i| {
            let oma = [0, 4, 8, 12].contains(&i);
            let persons: &[Uuid] = if oma { &[EMMA, OMA] } else { &[EMMA] };
            let month = if i >= 12 { 9 } else { 1 + i as u8 };
            let mut photo = of(persons, i, at(2027, month, 5 + i as u8, 600));
            photo.offer.faces = vec![FACE];
            photo
        })
        .collect();
    let supply = supply(&known, &wanted(&[EMMA, OMA]));
    let mut score = Score::new(&supply);
    let mut of = |september: usize, cover: usize| {
        let mut sheets = std::array::from_fn(|sheet| group(&[sheet]));
        sheets[8] = group(&[september]);
        let cover = Some(cover);
        score.of(&Year { sheets, cover })
    };
    let without = of(13, 14) - of(13, 12);
    let third = of(8, 12) - of(8, 14);
    assert!(third > 3.0, "on the cover she counts: {third}");
    assert!(without > 2.0, "but not instead of a third sheet: {without}");
}

#[test]
fn one_person_more_on_the_cover_counts_however_many_are_chosen() {
    let many: Vec<Uuid> = (1..=8).map(|n| Uuid::from_u128(n << 100)).collect();
    let mut known = [
        marked(9.0, of(&many[..2], 1, at(2027, 5, 5, 600))),
        marked(1.0, of(&many[..3], 2, at(2027, 5, 6, 600))),
    ];
    for photo in &mut known {
        photo.offer.faces = vec![FACE];
    }
    for chosen in 3..=8 {
        let supply = supply(&known, &wanted(&many[..chosen]));
        let score = Score::new(&supply);
        assert!(score.of_cover(1) > score.of_cover(0) + 1.0, "{chosen}");
    }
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
