//! What a family does together, and what somebody does alone.

use super::*;
use crate::review::ReviewPhoto;

fn change(input: &mut ReviewInput, numbers: &[u128], change: impl Fn(&mut ReviewPhoto)) {
    let photos = input.photos.iter_mut();
    photos
        .filter(|photo| numbers.contains(&photo.offer.id.as_u128()))
        .for_each(change);
}

/// Days in a row far away by the sea, from 1 August on, with Emma on two photos each:
/// 1010, 1011, 1020 and so on.
fn by_the_sea(days: u8) -> ReviewInput {
    let mut input = named();
    for day in 1..=days {
        let id = 1000 + 10 * u128::from(day);
        input.photos.extend(people(id, date(8, day), 2, km(600.0)));
        meet(&mut input, id..id + 2, &[EMMA]);
    }
    input
}

/// A hike on one day with photos of Emma: 100 to 103.
fn hike() -> ReviewInput {
    let mut input = named();
    add_tour(&mut input, tour(1, Hike, date(5, 3), [km(60.0); 2]), 4);
    meet(&mut input, 100..=103, &[EMMA]);
    input
}

#[test]
fn a_walk_does_not_empty_a_holiday_by_the_sea() {
    let mut input = by_the_sea(10);
    let walk = tour(1, Hike, date(8, 5), [km(600.0); 2]);
    input.tours.push(walk);
    let outline = family(&input);
    assert_eq!(outline.chapters[0].days.len(), 10);
    assert!(outline.hints.is_empty());
    // With photos of one alone only they are missing.
    let selfies = views(100, date(8, 5), 3, "Himmel", km(600.0));
    let of = PhotoFrom::Tour(Uuid::from_u128(1));
    input.photos.extend(from(selfies, of));
    meet(&mut input, 100..=102, &[EMMA]);
    let outline = family(&input);
    assert_eq!(outline.chapters[0].days.len(), 10);
    assert_eq!(shown(&outline).len(), 20);
    assert!(
        outline.chapters[0]
            .days
            .iter()
            .all(|day| day.what == DayKind::Away)
    );
    assert_eq!(outline.hints, [ONE]);
    meet(&mut input, [102], &[OMA]);
    let outline = family(&input);
    assert_eq!(shown(&outline).len(), 23);
    assert!(outline.hints.is_empty());
}

#[test]
fn a_journey_is_put_to_the_test_if_most_of_its_days_are_outdoors() {
    for (days, of_town) in [(4, 4), (3, 0)] {
        let mut input = by_the_sea(days);
        for (id, day) in [(1, 1), (2, 2)] {
            let ride = tour(id, Bike, date(8, day), [km(600.0); 2]);
            input.tours.push(ride);
        }
        let outline = family(&input);
        let found: usize = outline
            .chapters
            .iter()
            .map(|chapter| chapter.days.len())
            .sum();
        assert_eq!(found, of_town, "{days}");
        assert_eq!(outline.hints.contains(&ONE.to_owned()), of_town == 0);
    }
}

#[test]
fn what_is_sent_from_home_is_neither_proof_nor_lost() {
    for beside in [false, true] {
        let mut input = ride();
        meet(&mut input, 100..=303, &[EMMA]);
        for day in 3..=5 {
            let id = 1000 + 10 * u128::from(day);
            input.photos.extend(people(id, date(8, day), 2, HOME));
            meet(&mut input, id..id + 2, &[OMA]);
            change(&mut input, &[id, id + 1], |photo| photo.place = None);
        }
        if beside {
            // Photos of the ride that hang on no recording.
            input.photos.extend(people(400, date(8, 4), 2, km(250.0)));
            meet(&mut input, 400..=401, &[EMMA]);
        }
        let outline = family(&input);
        assert_eq!(shown(&outline), [1030, 1031, 1040, 1041, 1050, 1051]);
        assert!(matches!(
            outline.chapters[0].kind,
            ChapterKind::Month { .. }
        ));
        assert!(days_of(&outline).iter().all(|day| day.1 == DayKind::Home));
        assert_eq!(outline.hints, [ONE]);
    }
}

#[test]
fn photos_at_home_around_a_round_are_not_of_it() {
    // The round is from 9 to 16 o'clock.
    let round = |place, minutes: [i64; 4]| {
        let mut input = named();
        add_tour(&mut input, tour(1, Bike, date(5, 3), [place; 2]), 4);
        meet(&mut input, 100..=103, &[EMMA]);
        let after = people(500, date(5, 3), 4, place);
        let of = PhotoFrom::Tour(Uuid::from_u128(1));
        input.photos.extend(from(after, of));
        for (id, minute) in (500..).zip(minutes) {
            change(&mut input, &[id], |photo| {
                photo.offer.taken = at(date(5, 3), minute);
            });
        }
        meet(&mut input, 500..=503, &[EMMA, OMA]);
        family(&input)
    };
    let outline = round(HOME, [500, 520, 970, 1040]);
    assert_eq!(shown(&outline), [500, 501, 502, 503]);
    assert_eq!(days_of(&outline), [(date(5, 3), DayKind::Home)]);
    assert_eq!(outline.hints, [ONE]);
    // Where the car stands they are.
    let outline = round(km(60.0), [500, 520, 970, 1040]);
    assert_eq!(shown(&outline).len(), 8);
    assert!(outline.hints.is_empty());
    // One during the round is of it, wherever that was.
    assert_eq!(shown(&round(HOME, [500, 520, 900, 1040])).len(), 8);
}

#[test]
fn what_was_at_home_before_a_journey_alone_stays() {
    let mut input = ride();
    input.tours[0].line[0].at = HOME;
    let before = people(500, date(8, 3), 4, HOME);
    input
        .photos
        .extend(from(before, PhotoFrom::Tour(Uuid::from_u128(1))));
    for (id, minute) in [(500, 480), (501, 490), (502, 500), (503, 510)] {
        change(&mut input, &[id], |photo| {
            photo.offer.taken = at(date(8, 3), minute);
        });
    }
    meet(&mut input, (100..=303).chain([500, 501]), &[EMMA]);
    meet(&mut input, 502..=503, &[OMA]);
    let outline = family(&input);
    assert_eq!(shown(&outline), [500, 501, 502, 503]);
    assert_eq!(outline.hints, [ONE]);
}

#[test]
fn a_child_is_there_with_somebody() {
    for word in ["Kind", "Baby", "Kleinkind", "Säugling", "Kinder"] {
        let mut input = hike();
        change(&mut input, &[100], |photo| photo.words.push(word.into()));
        assert!(family(&input).chapters.is_empty(), "{word}");
        change(&mut input, &[101], |photo| photo.words.push(word.into()));
        assert_eq!(shown(&family(&input)).len(), 4, "{word}");
    }
    let mut input = hike();
    change(&mut input, &[100, 101, 102], |photo| {
        photo.words.push("Kinderwagen".into());
    });
    assert!(family(&input).chapters.is_empty());
}

#[test]
fn somebody_known_with_others_is_not_alone() {
    let two = |photo: &mut ReviewPhoto| photo.offer.people = 2;
    let faces = |photo: &mut ReviewPhoto| photo.offer.faces = vec![[0.1; 4]; 2];
    let mut input = hike();
    change(&mut input, &[100], two);
    change(&mut input, &[101], faces);
    assert!(family(&input).chapters.is_empty());
    change(&mut input, &[102], two);
    assert_eq!(shown(&family(&input)).len(), 4);
    // With nobody known on it, it says nothing.
    change(&mut input, &[102], |photo| photo.offer.persons.clear());
    assert!(family(&input).chapters.is_empty());
}

#[test]
fn what_nobody_known_is_on_is_told_by_itself() {
    let mut input = named();
    for (id, day) in [(1, 3), (2, 10), (3, 17), (4, 24)] {
        add_tour(&mut input, tour(id, Hike, date(5, day), [km(60.0); 2]), 4);
    }
    meet(&mut input, [100], &[EMMA]);
    // Of the last one there is nobody on a photo.
    change(&mut input, &[200, 300], |photo| photo.offer.people = 1);
    let hints = family(&input).hints;
    let unknown = "2 Unternehmungen ohne bekannte Person fehlen im Familienbuch";
    assert_eq!(hints[..2], [ONE, unknown]);
}

#[test]
fn a_short_journey_together_is_not_asked_again_by_day() {
    let mut input = ride();
    // Too few for a chapter of its own.
    meet(&mut input, [100, 101], &[EMMA]);
    meet(&mut input, [200], &[OMA]);
    input.photos.extend(people(500, date(8, 20), 2, HOME));
    let outline = family(&input);
    assert_eq!(shown(&outline), [100, 101, 200, 500, 501]);
    assert!(outline.hints.is_empty());
}
