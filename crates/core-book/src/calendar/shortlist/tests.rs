use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use time::{Date, Month};

use super::*;

const EMMA: Uuid = Uuid::from_u128(1 << 100);
const OMA: Uuid = Uuid::from_u128(2 << 100);
const OPA: Uuid = Uuid::from_u128(3 << 100);
const MINUTE: i64 = 60_000;

/// `minute` of the day; 0 is midnight, so only the day is known.
pub(crate) fn at(year: i32, month: u8, day: u8, minute: i64) -> LocalTime {
    let month = Month::try_from(month).unwrap();
    let date = Date::from_calendar_date(year, month, day).unwrap();
    let days = i64::from(date.to_julian_day() - 2_440_588);
    LocalTime(days * 24 * 60 * MINUTE + minute * MINUTE)
}

pub(crate) fn offer(id: usize, taken: LocalTime) -> Offer {
    Offer {
        id: Uuid::from_u128(id as u128),
        file: PathBuf::from(format!("/photos/private-{id}.jpg")),
        taken,
        persons: Vec::new(),
        faces: Vec::new(),
        people: 0,
        shows: None,
    }
}

fn of(person: Uuid, id: usize, taken: LocalTime) -> Offer {
    Offer {
        persons: vec![person],
        ..offer(id, taken)
    }
}

fn wanted(persons: &[Uuid]) -> Wanted {
    Wanted {
        first: (2028, 1),
        persons: persons.to_vec(),
    }
}

fn number(id: &Uuid) -> usize {
    id.as_u128() as usize
}

/// How many of `list` have a number in `range`.
fn count(list: &[Uuid], range: std::ops::Range<usize>) -> usize {
    list.iter().filter(|id| range.contains(&number(id))).count()
}

/// The shortest of three runs. What else the computer does makes a run longer,
/// never shorter; the limits leave much air for what is left of that.
pub(crate) fn quickest(run: impl Fn()) -> Duration {
    let took = || {
        let start = Instant::now();
        run();
        start.elapsed()
    };
    took().min(took()).min(took())
}

/// For tests that something takes no time: `ms` in release.
pub(crate) fn limit(ms: u64) -> Duration {
    Duration::from_millis(if cfg!(debug_assertions) { 20 * ms } else { ms })
}

#[test]
fn forty_thousand_photos_take_no_time() {
    // Once over the years, once all in one month.
    let spread = |i: usize| {
        let (year, month) = (2015 + (i % 12) as i32, 1 + (i / 12 % 12) as u8);
        at(year, month, 1 + (i % 28) as u8, 1 + (i % 1400) as i64)
    };
    let crowded = |i: usize| at(2027, 5, 1 + (i % 28) as u8, 1 + (i % 1400) as i64);
    for (taken, full) in [(&spread as &dyn Fn(usize) -> LocalTime, 12), (&crowded, 5)] {
        let person = |i: usize| [EMMA, OMA, OPA][i % 3];
        let offers: Vec<Offer> = (0..40_000).map(|i| of(person(i), i, taken(i))).collect();
        let lists = || shortlist(&offers, &wanted(&[EMMA, OPA]));
        let took = quickest(|| drop(lists()));
        assert!(took < limit(500), "{took:?}");
        let lists = lists();
        // In the crowded year, those of May and the months that borrow from it.
        assert_eq!(lists.iter().filter(|list| list.len() == 25).count(), full);
        println!("{took:?}");
    }
}

#[test]
fn a_photo_is_listed_for_its_month_whatever_its_year() {
    let offers = [
        offer(1, at(2025, 7, 31, 600)),
        offer(2, at(2026, 8, 1, 600)),
        offer(3, at(2027, 7, 1, 600)),
        offer(4, at(2027, 6, 30, 1439)),
    ];
    let mut lists = shortlist(&offers, &wanted(&[]));
    lists.iter_mut().for_each(|list| list.sort());
    let ids = |numbers: &[usize]| -> Vec<Uuid> {
        let ids = numbers.iter().map(|&n| Uuid::from_u128(n as u128));
        ids.collect()
    };
    assert_eq!(lists[5], ids(&[4]));
    assert_eq!(lists[6], ids(&[1, 3]));
    assert_eq!(lists[7], ids(&[2]));

    let from_july = Wanted {
        first: (2028, 7),
        persons: vec![],
    };
    let lists = shortlist(&offers, &from_july);
    assert_eq!(lists[0].len(), 2);
    assert_eq!(lists[1], ids(&[2]));
    assert_eq!(lists[11], ids(&[4]));
}

#[test]
fn an_outing_leaves_room_for_the_other_days() {
    // 300 photos of a wanted person on one day, a view on each of 17 others.
    let outing = (0..300).map(|i| of(EMMA, i, at(2027, 5, 10, 600 + i as i64)));
    let others = (0..17).map(|i| offer(1000 + i, at(2027, 5, 11 + i as u8, 600)));
    let offers: Vec<Offer> = outing.chain(others).collect();
    let list = &shortlist(&offers, &wanted(&[EMMA]))[4];
    assert_eq!(list.len(), 25);
    assert_eq!(count(list, 1000..1017), 17);
    assert!(number(&list[0]) < 300);

    // Where there is nothing else, it may fill the list.
    let list = &shortlist(&offers[..300], &wanted(&[EMMA]))[4];
    assert_eq!(list.len(), 25);
}

#[test]
fn who_is_wanted_comes_first_then_others_then_people_then_the_rest() {
    let day = |i: usize| at(2027, 5, 1 + i as u8, 600);
    let mut offers = vec![
        offer(40, day(0)),
        Offer {
            shows: Some(Shows::Other),
            ..offer(41, day(1))
        },
        Offer {
            shows: Some(Shows::Landscape),
            ..offer(42, day(2))
        },
        Offer {
            people: 2,
            ..offer(30, day(3))
        },
        Offer {
            shows: Some(Shows::People),
            ..offer(31, day(4))
        },
        Offer {
            faces: vec![[0.4, 0.4, 0.1, 0.1]],
            ..offer(32, day(5))
        },
        of(OPA, 20, day(6)),
        of(OPA, 21, day(7)),
        of(EMMA, 10, day(8)),
        of(EMMA, 11, day(8)),
    ];
    let groups = |persons: &[Uuid], offers: &[Offer]| -> Vec<usize> {
        let list = &shortlist(offers, &wanted(persons))[4];
        list.iter().map(|id| number(id) / 10).collect()
    };
    assert_eq!(groups(&[EMMA], &offers), [1, 1, 2, 2, 3, 3, 3, 4, 4, 4]);
    // With nobody chosen, all persons come first.
    let nobody = groups(&[], &offers);
    assert_eq!(nobody[4..], [3, 3, 3, 4, 4, 4]);
    // Of the rest, views before odds and ends.
    let rest = &shortlist(&offers, &wanted(&[EMMA]))[4][7..];
    assert_eq!(rest.iter().map(number).collect::<Vec<_>>(), [42, 40, 41]);

    // Among many people there are places for a few others, after them.
    offers.extend((0..40).map(|i| of(OMA, 200 + i, at(2027, 5, 1 + (i % 20) as u8, 700))));
    let list = &shortlist(&offers, &wanted(&[EMMA]))[4];
    assert_eq!(
        (list.len(), count(list, 30..40), count(list, 40..50)),
        (25, 0, 3)
    );
    assert!(number(&list[0]) < 20);
}

#[test]
fn a_month_full_of_people_lists_four_photos_without() {
    let people = (0..200).map(|i| of(EMMA, i, at(2027, 5, 1 + (i % 28) as u8, 1 + i as i64)));
    let views = |many: usize| {
        (0..many).map(|i| Offer {
            shows: Some(Shows::Landscape),
            // On the day of an outing, which has its share of people already.
            ..offer(1000 + i, at(2027, 5, 3, 600 + 10 * i as i64))
        })
    };
    for (many, listed) in [(0, 0), (2, 2), (30, 4)] {
        let mut offers: Vec<Offer> = people.clone().chain(views(many)).collect();
        offers.extend((0..60).map(|i| of(OMA, 300 + i, at(2027, 5, 3, 700 + 9 * i as i64))));
        let list = &shortlist(&offers, &wanted(&[EMMA]))[4];
        assert_eq!((list.len(), count(list, 1000..1100)), (25, listed));
        // The same for a month that borrows them, once for the whole list.
        let list = &shortlist(&offers, &wanted(&[EMMA]))[5];
        assert_eq!((list.len(), count(list, 1000..1100)), (25, listed));
    }
}

#[test]
fn an_outing_with_many_people_lists_views_too() {
    let offers: Vec<Offer> = (0..200)
        .map(|i| match i % 5 {
            0 => offer(1000 + i, at(2027, 5, 3, 400 + 5 * i as i64)),
            _ => of(EMMA, i, at(2027, 5, 3, 400 + 5 * i as i64)),
        })
        .collect();
    let list = &shortlist(&offers, &wanted(&[EMMA]))[4];
    assert_eq!((list.len(), count(list, 1000..1200)), (25, 4));
}

#[test]
fn a_month_that_borrows_twice_keeps_places_once() {
    // June lends all of its two, so July asks May and September, too.
    let of_month = |id: usize, month| {
        let people =
            (0..60).map(move |i| of(EMMA, id + i, at(2027, month, 1 + (i % 28) as u8, 600)));
        let views = (0..20).map(move |i| offer(id + 100 + i, at(2027, month, 1 + i as u8, 900)));
        people.chain(views)
    };
    let june = (0..2).map(|i| offer(i, at(2027, 6, 1 + i as u8, 600)));
    let offers: Vec<Offer> = june
        .chain(of_month(1000, 5))
        .chain(of_month(2000, 9))
        .collect();
    let list = &shortlist(&offers, &wanted(&[]))[6];
    let views = count(list, 0..2) + count(list, 1100..1200) + count(list, 2100..2200);
    assert_eq!((list.len(), views), (25, 4));
}

#[test]
fn a_burst_keeps_some_choice_but_does_not_fill_the_list() {
    // 40 photos within two minutes, and 15 at other times of the same day.
    let burst = (0..40).map(|i| {
        let start = at(2027, 5, 10, 600);
        of(EMMA, i, LocalTime(start.0 + i as i64 * 3000))
    });
    let others = (0..15).map(|i| of(EMMA, 100 + i, at(2027, 5, 10, 700 + 20 * i as i64)));
    let offers: Vec<Offer> = burst.chain(others).collect();
    let list = &shortlist(&offers, &wanted(&[EMMA]))[4];
    assert_eq!(count(list, 100..115), 15);
    assert!((2..=5).contains(&count(list, 0..40)), "{list:?}");
}

#[test]
fn photos_without_a_clock_time_are_no_burst() {
    let offers: Vec<Offer> = (0..20).map(|i| of(EMMA, i, at(2027, 5, 10, 0))).collect();
    assert_eq!(shortlist(&offers, &wanted(&[EMMA]))[4].len(), 20);
}

#[test]
fn nobody_wanted_is_drowned_by_the_photos_of_another() {
    let day = |i: usize| 1 + (i % 28) as u8;
    let mut offers: Vec<Offer> = (0..500)
        .map(|i| of(EMMA, i, at(2027, 5, day(i), 1 + 2 * i as i64)))
        .collect();
    offers.push(of(OMA, 1000, at(2027, 5, 3, 700)));
    offers.push(of(OMA, 1001, at(2027, 5, 3, 900)));
    offers.push(Offer {
        persons: vec![EMMA, OMA, OPA],
        ..offer(2000, at(2027, 5, 3, 1000))
    });
    let list = &shortlist(&offers, &wanted(&[EMMA, OMA, OPA]))[4];
    assert_eq!(number(&list[0]), 2000, "all of them on one photo");
    assert_eq!(count(list, 1000..1002), 2);
}

#[test]
fn a_month_of_many_years_has_enough_of_a_few() {
    let offers: Vec<Offer> = (0..200)
        .map(|i| {
            let year = 2008 + (i % 20) as i32;
            of(EMMA, i, at(year, 5, 1 + (i / 20) as u8, 600))
        })
        .collect();
    let list = &shortlist(&offers, &wanted(&[]))[4];
    let mut years: HashMap<usize, usize> = HashMap::new();
    for id in list {
        *years.entry(number(id) % 20).or_default() += 1;
    }
    assert_eq!(list.len(), 25);
    assert!(years.values().all(|&n| n >= 3), "{years:?}");
}

#[test]
fn an_empty_month_borrows_from_the_next_ones() {
    let june = (0..6).map(|i| offer(600 + i, at(2025, 6, 1 + i as u8, 600)));
    let august = (0..6).map(|i| offer(800 + i, at(2026, 8, 1 + i as u8, 600)));
    let september = (0..6).map(|i| offer(900 + i, at(2026, 9, 1 + i as u8, 600)));
    let offers: Vec<Offer> = june.chain(august).chain(september).collect();
    let lists = shortlist(&offers, &wanted(&[]));
    // Those of July are missing nowhere else.
    assert_eq!((lists[5].len(), lists[7].len(), lists[8].len()), (6, 6, 6));
    assert_eq!(lists[6].len(), 12);
    assert_eq!(count(&lists[6], 900..906), 0);
    // May only has June beside it, April June two months on.
    assert_eq!(count(&lists[4], 600..606), 6);
    assert_eq!(count(&lists[3], 600..606), 6);
    assert_eq!(count(&lists[9], 900..906), 6);
    assert!(lists[2].is_empty());
    assert!(lists[11].is_empty());
}

#[test]
fn a_neighbour_with_nothing_to_spare_is_not_enough() {
    // June needs its only photo; May has several.
    let of_july = |june: usize| {
        let may = (0..6).map(|i| offer(500 + i, at(2027, 5, 1 + i as u8, 600)));
        let june = (0..june).map(|i| offer(600 + i, at(2027, 6, 1 + i as u8, 600)));
        let offers: Vec<Offer> = may.chain(june).collect();
        shortlist(&offers, &wanted(&[]))[6].clone()
    };
    for june in [1, 3] {
        let list = of_july(june);
        assert_eq!(
            count(&list[..june], 600..610),
            june,
            "the nearer ones first"
        );
        assert_eq!(count(&list, 500..506), 6);
    }
    assert_eq!(count(&of_july(4), 500..506), 0);
}

#[test]
fn of_photos_that_add_as_much_the_lowest_id_comes_first() {
    let offers: Vec<Offer> = (0..9)
        .map(|i| offer(9 - i, at(2027, 5, 1 + i as u8, 600)))
        .collect();
    let list = &shortlist(&offers, &wanted(&[]))[4];
    assert!(list.iter().map(number).eq(1..=9), "{list:?}");
}

#[test]
fn december_and_january_are_neighbours() {
    let offers: Vec<Offer> = (0..5)
        .map(|i| offer(i, at(2026, 12, 1 + i as u8, 600)))
        .collect();
    let lists = shortlist(&offers, &wanted(&[]));
    assert_eq!((lists[0].len(), lists[1].len(), lists[2].len()), (5, 5, 0));
}

#[test]
fn the_order_of_the_offers_does_not_matter() {
    let mut offers: Vec<Offer> = (0..900)
        .map(|i| {
            let taken = at(
                2024 + (i % 3) as i32,
                1 + (i % 9) as u8,
                1 + (i % 25) as u8,
                600,
            );
            match i % 4 {
                0 => offer(i, taken),
                1 => of(OMA, i, taken),
                _ => of(EMMA, i, taken),
            }
        })
        .collect();
    let lists = shortlist(&offers, &wanted(&[OMA]));
    offers.reverse();
    offers.rotate_left(333);
    // A photo that is offered twice counts once.
    offers.push(offers[5].clone());
    assert_eq!(shortlist(&offers, &wanted(&[OMA])), lists);
    for list in &lists {
        let different: HashSet<&Uuid> = list.iter().collect();
        assert_eq!(different.len(), list.len());
    }
}

#[test]
fn nothing_offered_gives_empty_lists() {
    assert!(shortlist(&[], &wanted(&[EMMA])).iter().all(Vec::is_empty));
}

#[test]
fn an_offer_tells_nothing_private() {
    let told = format!("{:?}", of(EMMA, 7, at(2027, 5, 10, 600)));
    assert!(told.contains("persons: 1"), "{told}");
    for private in ["private", "photos", "taken", &EMMA.to_string()] {
        assert!(!told.contains(private), "{told}");
    }
}
