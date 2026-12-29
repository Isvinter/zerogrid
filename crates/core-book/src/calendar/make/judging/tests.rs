use super::*;
use crate::calendar::shortlist::tests::{at, offer};
use crate::describe::Shows;
use crate::picture::Measured;

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OPA: Uuid = Uuid::from_u128(2 << 100);

/// A photo of a month, the better the higher its number.
fn known(number: usize, month: u8) -> Known {
    Known {
        offer: offer(number, at(2027, month, 1 + (number % 28) as u8, 600)),
        measured: Measured {
            width: 3600,
            height: 2700,
            sharpness: number as f32,
            exposure: 1.0,
            print: (number as u64 + 1).wrapping_mul(0x9e37_79b9_7f4a_7c15),
            middle: 0.5,
        },
        mark: None,
    }
}

fn with(person: Uuid, photo: Known) -> Known {
    let mut photo = photo;
    photo.offer.persons = vec![person];
    photo
}

/// Those of each month as its list, from January on.
fn asked(known: &[Known], persons: &[Uuid]) -> Vec<usize> {
    let mut lists: [Vec<Uuid>; 12] = Default::default();
    for known in known {
        let month = usize::from(u8::from(known.offer.taken.date().month()));
        lists[month - 1].push(known.offer.id);
    }
    asked_of(known, &lists, persons)
}

fn asked_of(known: &[Known], lists: &[Vec<Uuid>; 12], persons: &[Uuid]) -> Vec<usize> {
    let wanted = Wanted {
        first: (2028, 1),
        persons: persons.to_vec(),
    };
    let asked = to_judge(known, lists, &wanted).into_iter();
    asked.map(|id| id.as_u128() as usize).collect()
}

/// How many of each month, `known` numbered from 0.
fn by_month(known: &[Known], asked: &[usize]) -> [usize; 12] {
    let mut count = [0; 12];
    for number in asked {
        let photo = known
            .iter()
            .find(|k| k.offer.id.as_u128() as usize == *number);
        let month = u8::from(photo.unwrap().offer.taken.date().month());
        count[usize::from(month) - 1] += 1;
    }
    count
}

#[test]
fn every_month_gets_its_share() {
    let year: Vec<Known> = (0..300).map(|i| known(i, 1 + (i / 25) as u8)).collect();
    let asked = asked(&year, &[]);
    assert_eq!(asked.len(), JUDGED);
    let shares = by_month(&year, &asked);
    assert!(shares.iter().all(|n| (12..=13).contains(n)), "{shares:?}");
    // The best of January, the best first.
    let january: Vec<usize> = asked.iter().copied().filter(|n| *n < 25).collect();
    assert_eq!(january, (12..25).rev().collect::<Vec<_>>());
}

#[test]
fn what_a_month_does_not_need_goes_to_the_others() {
    let few = (0..20).map(|i| known(i, 1 + (i / 2) as u8));
    let many = (20..220).map(|i| known(i, 11 + (i % 2) as u8));
    let year: Vec<Known> = few.chain(many).collect();
    let shares = by_month(&year, &asked(&year, &[]));
    assert_eq!(shares, [2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 65, 65]);
    // Fewer photos than places: all of them.
    assert_eq!(asked(&year[..50], &[]).len(), 50);
}

#[test]
fn persons_go_first_but_two_views_come_along() {
    // Far better views, some things of no use, and people of three kinds.
    let photo = |i: usize| match i {
        0..10 => with(EMMA, known(i, 1)),
        10..14 => with(OPA, known(i, 1)),
        14..17 => {
            let mut photo = known(i, 1);
            photo.offer.people = 2;
            photo
        }
        17..20 => known(i, 1),
        _ => {
            let mut photo = known(i, 1);
            photo.offer.shows = Some(Shows::Other);
            photo
        }
    };
    let mut year: Vec<Known> = (0..23).map(photo).collect();
    // So many others that this month gets 12 or 13.
    year.extend((100..500).map(|i| known(i, 2 + (i % 11) as u8)));
    let mut january = asked(&year, &[EMMA]);
    january.retain(|number| *number < 100);
    january.truncate(12);
    january.sort_unstable();
    // Emma's ten, and the two best of what may be a view.
    assert_eq!(january, [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 18, 19]);
    // Without a choice all persons are equal.
    let mut january = asked(&year, &[]);
    january.retain(|number| *number < 100);
    january.truncate(12);
    january.sort_unstable();
    assert_eq!(january, [4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 18, 19]);
}

#[test]
fn of_an_original_and_its_smaller_copy_the_original_is_judged() {
    let mut original = known(1, 3);
    let mut copy = known(2, 3);
    copy.measured.print = original.measured.print;
    (copy.measured.width, copy.measured.height) = (1600, 1200);
    // A messenger keeps only the day; it is sharper, as small photos are.
    original.offer.taken = at(2027, 3, 5, 600);
    copy.offer.taken = at(2027, 3, 5, 0);
    assert_eq!(asked(&[original.clone(), copy.clone()], &[]), [1]);
    assert_eq!(asked(&[copy.clone(), original.clone()], &[]), [1]);
    // Without its original it is a photo like others, and so is one that only
    // looks alike.
    assert_eq!(asked(&[copy.clone()], &[]), [2]);
    copy.offer.taken = at(2027, 3, 6, 0);
    assert_eq!(asked(&[original, copy], &[]).len(), 2);
}

#[test]
fn a_photo_of_two_lists_is_judged_once() {
    let photos: Vec<Known> = (1..=4).map(|i| known(i, 6)).collect();
    let ids: Vec<Uuid> = photos.iter().map(|photo| photo.offer.id).collect();
    let mut lists: [Vec<Uuid>; 12] = Default::default();
    (lists[5], lists[6]) = (ids.clone(), ids);
    // A photo that could not be copied is in no list, or not known here.
    lists[7] = vec![Uuid::from_u128(77)];
    let mut asked = asked_of(&photos, &lists, &[]);
    asked.sort_unstable();
    assert_eq!(asked, [1, 2, 3, 4]);
}
