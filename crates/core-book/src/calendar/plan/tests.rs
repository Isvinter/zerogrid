use std::collections::HashSet;

use super::*;
use crate::calendar::shortlist::tests::{at, limit, offer, quickest};
use crate::calendar::{cover_field, fields, frame, shortlist};
use crate::describe::Shows;
use crate::model::Kind;

mod little;
mod moments;
mod score;

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);
const OPA: Uuid = Uuid::from_u128(3 << 100);
const PAUL: Uuid = Uuid::from_u128(4 << 100);
const FACE: [f32; 4] = [0.45, 0.4, 0.1, 0.12];

fn id(number: usize) -> Uuid {
    Uuid::from_u128(number as u128)
}

/// Numbers that look like chance, but are the same each time.
fn mixed(number: usize) -> u64 {
    let mut x = (number as u64)
        .wrapping_add(1)
        .wrapping_mul(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// A landscape photo like no other.
fn known(offer: Offer) -> Known {
    let number = offer.id.as_u128() as usize;
    Known {
        offer,
        measured: Measured {
            width: 3600,
            height: 2700,
            sharpness: 100.0,
            exposure: 1.0,
            print: mixed(number),
            middle: 0.5,
        },
        mark: None,
        refused: false,
    }
}

fn of(persons: &[Uuid], number: usize, taken: crate::LocalTime) -> Known {
    let mut photo = known(offer(number, taken));
    photo.offer.persons = persons.to_vec();
    photo.offer.faces = vec![FACE; persons.len()];
    photo
}

fn marked(mark: f32, photo: Known) -> Known {
    let kind = Kind::Other;
    Known {
        mark: Some(Judgement::new(mark, kind)),
        ..photo
    }
}

fn upright(mut photo: Known) -> Known {
    let measured = &mut photo.measured;
    (measured.width, measured.height) = (2700, 3600);
    photo
}

fn wanted(persons: &[Uuid]) -> Wanted {
    Wanted {
        first: (2028, 1),
        persons: persons.to_vec(),
    }
}

/// The plan for all of `known`, as Base would ask for it.
fn planned(known: &[Known], wanted: &Wanted) -> Plan {
    let offers: Vec<Offer> = known.iter().map(|known| known.offer.clone()).collect();
    plan(known, &shortlist(&offers, wanted), wanted)
}

fn standing(plan: &Plan) -> Vec<Uuid> {
    let sheets = plan.sheets.iter().flat_map(|sheet| &sheet.photos);
    sheets.map(|photo| photo.id).chain(plan.cover).collect()
}

fn find(known: &[Known], id: Uuid) -> &Known {
    known.iter().find(|known| known.offer.id == id).unwrap()
}

/// The places in the year of the sheets with this person.
fn sheets_with(plan: &Plan, known: &[Known], person: Uuid) -> Vec<usize> {
    let has = |sheet: &PlannedSheet| {
        let mut photos = sheet.photos.iter().map(|photo| find(known, photo.id));
        photos.any(|photo| photo.offer.persons.contains(&person))
    };
    (0..12).filter(|&i| has(&plan.sheets[i])).collect()
}

fn counts(plan: &Plan) -> [usize; 5] {
    let mut counts = [0; 5];
    for sheet in &plan.sheets {
        counts[sheet.photos.len()] += 1;
    }
    counts
}

/// Whether they are enough and not all side by side, but for a whole half year.
fn are_spread(sheets: &[usize]) -> bool {
    let span = sheets.last().map_or(0, |last| last + 1 - sheets[0]);
    sheets.len() >= 3 && (span > sheets.len() || sheets.len() >= 6)
}

/// 25 photos a month as a family has them, `seed` making them others.
fn rich(seed: usize) -> Vec<Known> {
    let photo = |i: usize| {
        let chance = mixed(i + 1000 * seed);
        let part = |shift: u32, of: u64| (chance >> shift) % of;
        let (month, year) = (1 + (i / 25) as u8, 2025 + part(0, 3) as i32);
        let taken = at(
            year,
            month,
            1 + part(4, 28) as u8,
            480 + part(12, 700) as i64,
        );
        let persons: &[Uuid] = match part(24, 8) {
            0 => &[EMMA, OMA],
            1 => &[OPA],
            2 => &[PAUL, EMMA],
            3 => &[OMA, OPA, EMMA],
            4 | 5 => &[EMMA],
            _ => &[],
        };
        let mut photo = of(persons, i, taken);
        for (at, face) in photo.offer.faces.iter_mut().enumerate() {
            let size = 0.05 + part(30, 20) as f32 / 100.0;
            *face = [0.1 + 0.25 * at as f32, 0.2, size, size * 1.3];
        }
        photo.offer.shows = Some(match persons {
            [] => Shows::Landscape,
            _ => Shows::People,
        });
        photo.measured.sharpness = part(36, 1000) as f32;
        let photo = marked(1.0 + part(46, 80) as f32 / 10.0, photo);
        if part(54, 3) == 0 {
            upright(photo)
        } else {
            photo
        }
    };
    (0..300).map(photo).collect()
}

/// What holds for each plan with enough photos in each month.
fn assert_sound(plan: &Plan, known: &[Known]) {
    let all = standing(plan);
    let different: HashSet<&Uuid> = all.iter().collect();
    assert_eq!(different.len(), all.len(), "a photo stands twice");
    assert!(plan.cover.is_some());
    let [empty, ones, twos, threes, fours] = counts(plan);
    assert_eq!(empty, 0);
    for count in [ones, twos, threes] {
        assert!((3..=5).contains(&count), "{:?}", counts(plan));
    }
    assert!(fours <= 2);
    for pair in plan.sheets.windows(2) {
        assert!(!pair[0].cut.alike(pair[1].cut));
    }
    for (month, sheet) in (1..).zip(&plan.sheets) {
        assert_eq!(sheet.photos.len(), sheet.cut.count());
        assert!(sheet.photos.iter().all(|photo| photo.from.is_none()));
        assert_eq!(sheet.spare.len(), 8);
        let photos = sheet.photos.iter().map(|photo| photo.id);
        for id in photos.chain(sheet.spare.iter().copied()) {
            let date = find(known, id).offer.taken.date();
            assert_eq!(u8::from(date.month()), month);
        }
        assert!(sheet.spare.iter().all(|id| !all.contains(id)));
    }
}

#[test]
fn a_rich_year_is_varied() {
    for seed in 0..6 {
        let known = rich(seed);
        for persons in [&[][..], &[EMMA, OMA, OPA, PAUL], &[PAUL]] {
            let plan = planned(&known, &wanted(persons));
            assert_sound(&plan, &known);
            for &person in persons {
                let sheets = sheets_with(&plan, &known, person);
                assert!(are_spread(&sheets), "{sheets:?}");
            }
            let of_one_year = |sheet: &&PlannedSheet| {
                let taken = |photo: &PlannedPhoto| find(&known, photo.id).offer.taken;
                let years = sheet.photos.iter().map(|photo| taken(photo).date().year());
                years.collect::<HashSet<_>>().len() == 1
            };
            assert!(plan.sheets.iter().filter(of_one_year).count() >= 11);
        }
    }
}

#[test]
fn a_year_is_planned_in_no_time() {
    let known = rich(3);
    let took = quickest(|| drop(planned(&known, &wanted(&[EMMA, OMA, OPA, PAUL]))));
    println!("{took:?}");
    assert!(took < limit(500), "{took:?}");
}

#[test]
fn who_is_wanted_gets_the_sheets() {
    // Opa on better photos than Emma, everywhere.
    let known: Vec<Known> = (0..240)
        .map(|i| {
            let taken = at(2027, 1 + (i / 20) as u8, 1 + (i % 20) as u8, 600);
            match i % 2 {
                0 => marked(5.0, of(&[EMMA], i, taken)),
                _ => marked(7.0, of(&[OPA], i, taken)),
            }
        })
        .collect();
    let plan = planned(&known, &wanted(&[EMMA]));
    assert_eq!(sheets_with(&plan, &known, EMMA).len(), 12);
    let all = standing(&plan);
    let emma = |id: &&Uuid| find(&known, **id).offer.persons == [EMMA];
    assert_eq!(all.iter().filter(emma).count(), all.len());
    // With nobody chosen, both count the same, and the better ones win.
    let plan = planned(&known, &wanted(&[]));
    assert!(sheets_with(&plan, &known, OPA).len() >= 6);
}

#[test]
fn a_rare_person_is_spread_over_the_year() {
    // Paul only on poor photos of March to July, Emma on fine ones all year.
    let mut known: Vec<Known> = (0..240)
        .map(|i| {
            let taken = at(2027, 1 + (i / 20) as u8, 1 + (i % 20) as u8, 600);
            marked(6.0 + (i % 3) as f32, of(&[EMMA], i, taken))
        })
        .collect();
    for month in 3..=7 {
        let photo = of(&[PAUL], 1000 + usize::from(month), at(2027, month, 5, 900));
        known.push(marked(2.0, photo));
    }
    let plan = planned(&known, &wanted(&[EMMA, PAUL]));
    let sheets = sheets_with(&plan, &known, PAUL);
    assert!(are_spread(&sheets), "{sheets:?}");
}

#[test]
fn people_go_before_landscape_even_if_nobody_is_known() {
    for hint in 0..3 {
        let known: Vec<Known> = (0..240)
            .map(|i| {
                let taken = at(2027, 1 + (i / 20) as u8, 1 + (i % 20) as u8, 600);
                let mut photo = known(offer(i, taken));
                photo.measured.sharpness = i as f32;
                match (i % 2, hint) {
                    (0, 0) => photo.offer.people = 2,
                    (0, 1) => photo.offer.faces = vec![FACE],
                    (0, _) => photo.offer.shows = Some(Shows::People),
                    _ => photo.offer.shows = Some(Shows::Landscape),
                }
                photo
            })
            .collect();
        let plan = planned(&known, &wanted(&[]));
        let all = standing(&plan);
        assert!(all.iter().all(|id| id.as_u128() % 2 == 0), "{hint}");
    }
}

#[test]
fn two_or_three_sheets_may_be_views_if_those_are_very_good() {
    // In each month people of whom nobody is known, and views, better or not.
    let year = |views: f32| -> Vec<Known> {
        let photo = |i: usize| {
            let taken = at(2027, 1 + (i / 20) as u8, 1 + (i % 20) as u8, 600);
            let mut photo = known(offer(i, taken));
            if i.is_multiple_of(5) {
                photo.offer.shows = Some(Shows::Landscape);
                marked(views, photo)
            } else {
                photo.offer.people = 1;
                marked(3.0 + (i % 7) as f32 / 2.0, photo)
            }
        };
        (0..240).map(photo).collect()
    };
    let views = |plan: &Plan| {
        let view = |photo: &PlannedPhoto| photo.id.as_u128().is_multiple_of(5);
        let sheets = plan.sheets.iter();
        sheets.filter(|sheet| sheet.photos.iter().all(view)).count()
    };
    assert!((2..=3).contains(&views(&planned(&year(8.5), &wanted(&[])))));
    assert_eq!(views(&planned(&year(4.5), &wanted(&[]))), 0);
}

#[test]
fn without_a_model_a_view_must_be_clearly_sharper_than_the_people() {
    // Every fifth photo is a view; in the last two months the people are blurred.
    let year = |blurred: std::ops::Range<usize>| -> Vec<Known> {
        let photo = |i: usize| {
            let taken = at(2027, 1 + (i / 20) as u8, 1 + (i % 20) as u8, 600);
            let mut photo = known(offer(i, taken));
            if i.is_multiple_of(5) {
                photo.offer.shows = Some(Shows::Landscape);
                photo.measured.sharpness = 300.0 + (i / 20) as f32;
            } else {
                photo.offer.people = 1;
                let blurred = blurred.contains(&(i / 20));
                photo.measured.sharpness = if blurred { 1.0 } else { 299.0 } + (i % 7) as f32;
            }
            photo
        };
        (0..240).map(photo).collect()
    };
    let views = |blurred| {
        let plan = planned(&year(blurred), &wanted(&[]));
        let view = |photo: &PlannedPhoto| photo.id.as_u128().is_multiple_of(5);
        let sheets = (0..12).filter(|&i| plan.sheets[i].photos.iter().all(view));
        sheets.collect::<Vec<_>>()
    };
    assert!(views(0..0).is_empty());
    assert_eq!(views(10..12), [10, 11]);
}

#[test]
fn of_a_series_only_the_best_is_used() {
    // Each month has a single series of ten, a few seconds apart.
    let known: Vec<Known> = (0..120)
        .map(|i| {
            let mut taken = at(2027, 1 + (i / 10) as u8, 5, 600);
            taken.0 += (i % 10) as i64 * 4000;
            let mut photo = of(&[EMMA], i, taken);
            photo.measured.print = mixed(i / 10) ^ (1 << (i % 10));
            marked(if i % 10 == 3 { 7.0 } else { 5.0 }, photo)
        })
        .collect();
    let all: Vec<Uuid> = known.iter().map(|known| known.offer.id).collect();
    let lists = std::array::from_fn(|i| all[i * 10..(i + 1) * 10].to_vec());
    let plan = plan(&known, &lists, &wanted(&[EMMA]));
    for (i, sheet) in plan.sheets.iter().enumerate() {
        assert_eq!(sheet.photos.len(), 1);
        assert_eq!(sheet.photos[0].id, id(i * 10 + 3));
        assert!(sheet.spare.is_empty());
    }
    assert_eq!(plan.cover, None);
}

#[test]
fn the_same_picture_of_one_day_counts_once() {
    // One from the camera, the other from a messenger that dropped the time.
    let mut sent = of(&[EMMA], 2, at(2027, 5, 10, 0));
    let taken = of(&[EMMA], 1, at(2027, 5, 10, 900));
    sent.measured.print = taken.measured.print;
    sent.measured.sharpness = 50.0;
    let plan = planned(&[sent, taken], &wanted(&[]));
    assert_eq!(standing(&plan), [id(1)]);
}

#[test]
fn a_sheet_has_photos_of_one_year_if_it_can() {
    let known: Vec<Known> = (0..288)
        .map(|i| {
            let (month, day) = (1 + (i / 24) as u8, 1 + (i % 24) as u8);
            let taken = at(2025 + (i % 3) as i32, month, day, 600);
            marked(1.0 + (mixed(i) % 80) as f32 / 10.0, of(&[EMMA], i, taken))
        })
        .collect();
    let plan = planned(&known, &wanted(&[EMMA]));
    for sheet in &plan.sheets {
        let years = sheet.photos.iter().map(|photo| photo.id.as_u128() % 3);
        assert_eq!(years.collect::<HashSet<_>>().len(), 1);
    }
}

#[test]
fn the_order_of_the_photos_does_not_matter() {
    for seed in 0..4 {
        let mut known = rich(seed);
        // Many are equally good.
        for photo in &mut known {
            let mark = photo.mark.unwrap().mark.round();
            photo.measured.sharpness = 1.0;
            *photo = marked(mark, photo.clone());
        }
        let first = planned(&known, &wanted(&[EMMA, OPA]));
        known.reverse();
        known.rotate_left(77);
        assert_eq!(planned(&known, &wanted(&[OPA, EMMA])), first);
    }
}

#[test]
fn the_cover_shows_as_many_of_the_wanted_as_it_can() {
    let mut known = rich(5);
    known.retain(|known| known.offer.persons.len() < 3);
    let all = [EMMA, OMA, OPA, PAUL];
    // In some months it stands on the sheet at first.
    for month in 1..=12 {
        let mut together = of(&all, 5000, at(2027, month, 14, 700));
        let face = |i: usize| [0.25 + 0.12 * i as f32, 0.4, 0.08, 0.1];
        together.offer.faces = (0..4).map(face).collect();
        known.push(marked(9.0, together));
        let cover = planned(&known, &wanted(&all)).cover;
        assert_eq!(cover, Some(id(5000)), "{month}");
        known.pop();
    }
}

#[test]
fn faces_are_whole_wherever_there_is_another_photo() {
    for seed in 0..6 {
        let known = rich(seed);
        let plan = planned(&known, &wanted(&[EMMA, OMA]));
        let shot = |id: Uuid| {
            let known = find(&known, id);
            crate::calendar::Shot {
                id,
                width: known.measured.width,
                height: known.measured.height,
                middle: known.measured.middle,
                faces: known.offer.faces.clone(),
                weight: 1.0,
            }
        };
        for sheet in &plan.sheets {
            for (photo, field) in sheet.photos.iter().zip(fields(sheet.cut)) {
                assert_eq!(frame(&shot(photo.id), field).harmed, 0);
            }
        }
        let cover = plan.cover.unwrap();
        let field = cover_field(find(&known, cover).measured.portrait());
        assert_eq!(frame(&shot(cover), field).harmed, 0);
    }
}

#[test]
fn a_coarse_photo_gives_way_to_another() {
    // 400 x 300 pixels are below 150 dpi in the smallest field, too.
    let known: Vec<Known> = (0..240)
        .map(|i| {
            let taken = at(2027, 1 + (i / 20) as u8, 1 + (i % 20) as u8, 600);
            let mut photo = marked(4.0 + (i % 3) as f32, of(&[EMMA], i, taken));
            if i % 2 == 0 {
                (photo.measured.width, photo.measured.height) = (400, 300);
            }
            photo
        })
        .collect();
    let plan = planned(&known, &wanted(&[EMMA]));
    let coarse = |sheet: &PlannedSheet| {
        let photos = sheet.photos.iter();
        photos.filter(|photo| photo.id.as_u128() % 2 == 0).count()
    };
    assert_eq!(plan.sheets.iter().map(coarse).sum::<usize>(), 0);
}

#[test]
fn four_photos_need_many_good_ones() {
    // Four to six photos a month are no reason to show four.
    let known: Vec<Known> = (0..60)
        .map(|i| {
            let taken = at(2027, 1 + (i / 5) as u8, 1 + (i % 5) as u8, 600);
            of(&[EMMA], i, taken)
        })
        .collect();
    assert_eq!(counts(&planned(&known, &wanted(&[EMMA])))[4], 0);
    let years = (0..12).map(|seed| counts(&planned(&rich(seed), &wanted(&[])))[4]);
    assert!(years.sum::<usize>() >= 12, "hardly ever four");
}

#[test]
fn the_photos_are_in_the_order_of_the_fields() {
    // Each month has an upright photo and then a landscape one, for the wide
    // field; every other sheet is mirrored.
    let known: Vec<Known> = (0..24)
        .map(|i| {
            let photo = of(
                &[EMMA],
                i,
                at(2027, 1 + (i / 2) as u8, 5, 600 + 60 * i as i64),
            );
            if i % 2 == 0 { upright(photo) } else { photo }
        })
        .collect();
    let plan = planned(&known, &wanted(&[EMMA]));
    let mut seen = Vec::new();
    for sheet in &plan.sheets {
        if matches!(sheet.cut, Cut::WideLeft | Cut::WideRight) {
            assert_eq!(sheet.photos[0].id.as_u128() % 2, 1);
            seen.push(sheet.cut);
        }
    }
    assert!(seen.len() >= 2);
    assert!(seen.windows(2).all(|pair| pair[0] != pair[1]), "{seen:?}");
}

#[test]
fn a_plan_tells_nothing_private() {
    let mut known = rich(1);
    known.retain(|known| u8::from(known.offer.taken.date().month()) != 7);
    let plan = planned(&known, &wanted(&[EMMA]));
    let told = format!("{plan:?} {:?}", known[0]);
    assert!(told.contains("borrowed: true"));
    for private in ["from", "taken", "private-"] {
        assert!(!told.contains(private), "{private}");
    }
}

#[test]
fn an_unsuitable_photo_is_nowhere() {
    // The only photo of March, and the best of all others.
    let mut known: Vec<Known> = (0..24)
        .map(|i| of(&[], i, at(2027, 1 + (i % 2) as u8, 1 + i as u8, 600)))
        .map(|photo| marked(5.0, photo))
        .collect();
    known.push(of(&[EMMA], 24, at(2027, 3, 3, 600)));
    known.push(of(&[EMMA], 25, at(2027, 1, 30, 600)));
    for photo in &mut known[24..] {
        photo.mark = Some(Judgement::new(9.0, Kind::Unsuitable));
    }
    // Refused by the model, and one of a minute later much like it that nobody saw.
    known.push(of(&[EMMA], 26, at(2027, 4, 3, 600)));
    known[26].refused = true;
    known.push(of(&[EMMA], 27, at(2027, 4, 3, 601)));
    known[27].measured.print = known[26].measured.print ^ 1;
    // Much like it as well, but of another day.
    known.push(marked(5.0, of(&[EMMA], 28, at(2027, 5, 3, 600))));
    known[28].measured.print = known[26].measured.print;
    let wanted = wanted(&[EMMA]);
    let plan = planned(&known, &wanted);
    let spare = plan.sheets.iter().flat_map(|sheet| &sheet.spare);
    let named: Vec<Uuid> = standing(&plan).into_iter().chain(spare.copied()).collect();
    assert!(named.len() > 12 && named.contains(&known[28].offer.id));
    known.pop();
    let offers: Vec<Offer> = known.iter().map(|known| known.offer.clone()).collect();
    let weights = weights(&known, &shortlist(&offers, &wanted), &wanted);
    for photo in &known[24..] {
        assert!(!named.contains(&photo.offer.id) && !weights.contains_key(&photo.offer.id));
    }
}
