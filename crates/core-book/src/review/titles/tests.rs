use core_track::Activity;
use uuid::Uuid;

use super::*;
use crate::review::testing::{date, km};
use crate::review::{DayKind, OutlineDay, PlaceKind};
use ChapterKind::{Group, Journey};
use PlaceKind::{Hut, Pass, Peak, Town};

const HIKE: DayKind = DayKind::Tour(Activity::Hike);
const BIKE: DayKind = DayKind::Tour(Activity::Bike);

fn place(kind: PlaceKind, name: &str) -> Place {
    high(kind, name, None)
}

fn high(kind: PlaceKind, name: &str, ele: Option<i32>) -> Place {
    Place {
        name: name.to_owned(),
        kind,
        at: km(60.0),
        ele,
    }
}

/// A day of a kind with these places reached, and the towns of so many photos.
struct Day(DayKind, Vec<Place>, Option<Vec<(&'static str, usize)>>);

fn day(what: DayKind, places: &[Place]) -> Day {
    Day(what, places.to_vec(), None)
}

fn in_towns(what: DayKind, towns: &[(&'static str, usize)]) -> Day {
    Day(what, Vec::new(), Some(towns.to_vec()))
}

struct Made {
    chapter: Chapter,
    days: Vec<(Date, Vec<Place>)>,
    towns: Vec<Option<Vec<(Place, usize)>>>,
}

/// A chapter from the 1st of a month on.
fn chapter_in(month: u8, kind: ChapterKind, title: &str, days: Vec<Day>) -> Made {
    let dates = (1..).map(|day| date(month, day));
    let outline_days = dates.clone().zip(&days).map(|(date, day)| OutlineDay {
        date,
        what: day.0,
        tours: Vec::new(),
        flights: Vec::new(),
        photos: Vec::new(),
        ticked: true,
    });
    let chapter = Chapter {
        id: Uuid::nil(),
        kind,
        title: title.to_owned(),
        keywords: String::new(),
        ticked: true,
        days: outline_days.collect(),
    };
    let towns = days.iter().map(|day| {
        let towns = day.2.as_ref()?.iter();
        Some(towns.map(|(name, n)| (place(Town, name), *n)).collect())
    });
    Made {
        chapter,
        towns: towns.collect(),
        days: dates.zip(days.iter().map(|day| day.1.clone())).collect(),
    }
}

fn titles_of(made: Vec<Made>) -> Vec<String> {
    let chapters: Vec<Chapter> = made.iter().map(|made| made.chapter.clone()).collect();
    let days: Vec<_> = made.iter().flat_map(|made| made.days.clone()).collect();
    let towns: Vec<_> = made.into_iter().flat_map(|made| made.towns).collect();
    titles(&chapters, &days, &towns)
}

fn title(kind: ChapterKind, days: Vec<Day>) -> String {
    titles_of(vec![chapter_in(5, kind, "Schlicht", days)]).remove(0)
}

/// Of hikes with these places.
fn hikes(kind: ChapterKind, days: &[&[Place]]) -> String {
    title(kind, days.iter().map(|places| day(HIKE, places)).collect())
}

#[test]
fn a_peak_of_more_than_half_of_the_days_names_a_chapter() {
    let (peak, other) = ([place(Peak, "Spitze")], [place(Peak, "Kogel")]);
    let third = [place(Peak, "Horn")];
    for kind in [Group, Journey] {
        assert_eq!(
            hikes(kind, &[&peak, &peak, &peak, &other, &third]),
            "Spitze"
        );
        assert_eq!(hikes(kind, &[&peak, &peak, &other, &third]), "Schlicht");
        assert_eq!(hikes(kind, &[&peak, &peak, &other]), "Spitze");
    }
    // Whatever was done there.
    let ride = || day(BIKE, &peak);
    assert_eq!(title(Group, vec![ride(), ride(), ride()]), "Spitze");
}

#[test]
fn a_group_of_one_day_is_named_after_what_is_clear() {
    let places = [Peak, Pass, Hut, Town].map(|kind| place(kind, &format!("{kind:?}")));
    assert_eq!(hikes(Group, &[&places]), "Peak");
    assert_eq!(hikes(Group, &[&places[1..]]), "Pass");
    assert_eq!(hikes(Group, &[&places[2..]]), "Hut");
    assert_eq!(hikes(Group, &[&places[3..]]), "Schlicht");
    assert_eq!(hikes(Group, &[&[]]), "Schlicht");
    let two = [place(Pass, "Eins"), place(Pass, "Zwei"), place(Hut, "Drei")];
    assert_eq!(hikes(Group, &[&two]), "Schlicht");
}

#[test]
fn one_or_two_peaks_name_a_few_days_in_the_mountains() {
    let peaks = ["Großbeispiel", "Beispielspitze", "Horn"].map(|name| [place(Peak, name)]);
    let [a, b, c] = &peaks;
    let both = "Großbeispiel und Beispielspitze";
    for kind in [Group, Journey] {
        assert_eq!(hikes(kind, &[a, &[]]), "Großbeispiel");
        assert_eq!(hikes(kind, &[a, &[], &[], b]), both);
        assert_eq!(hikes(kind, &[b, a]), "Beispielspitze und Großbeispiel");
        // Three of them, or five days.
        assert_eq!(hikes(kind, &[a, b, c]), "Schlicht");
        assert_eq!(hikes(kind, &[a, &[], &[], &[], b]), "Schlicht");
    }
    let on_one_day = [a[0].clone(), b[0].clone()];
    assert_eq!(hikes(Group, &[&on_one_day]), both);
    // Not if most days were something else.
    let of = |kinds: [DayKind; 3]| {
        let mut days = kinds.map(|kind| day(kind, &[]));
        days[0].1 = a.to_vec();
        title(Journey, days.into())
    };
    assert_eq!(
        of([DayKind::Ski, DayKind::Climbing, DayKind::Away]),
        "Großbeispiel"
    );
    assert_eq!(
        of([DayKind::Mountains, HIKE, DayKind::Bike]),
        "Großbeispiel"
    );
    assert_eq!(of([HIKE, DayKind::Away, DayKind::Away]), "Schlicht");
    assert_eq!(of([HIKE, BIKE, BIKE]), "Schlicht");
}

#[test]
fn a_hut_of_several_days_names_a_chapter() {
    let (hut, other) = ([place(Hut, "Musterhütte")], [place(Hut, "Haus")]);
    for kind in [Group, Journey] {
        assert_eq!(hikes(kind, &[&hut, &[], &hut, &[]]), "Musterhütte");
        assert_eq!(hikes(kind, &[&hut, &other, &hut, &[]]), "Musterhütte");
        assert_eq!(hikes(kind, &[&hut, &[], &hut, &[], &[]]), "Schlicht");
        assert_eq!(hikes(kind, &[&hut, &[]]), "Schlicht");
        // From hut to hut.
        let both = [hut[0].clone(), other[0].clone()];
        assert_eq!(hikes(kind, &[&hut, &both, &other]), "Schlicht");
    }
    // Peaks go before.
    let with_peak = [hut[0].clone(), place(Peak, "Spitze")];
    assert_eq!(hikes(Group, &[&hut, &with_peak]), "Spitze");
}

#[test]
fn passes_name_a_journey_on_wheels() {
    let pass = |name, ele| high(Pass, name, Some(ele));
    let (a, b) = (pass("Beispieljoch", 1900), pass("Musterpass", 2000));
    let low = pass("Sattel", 900);
    let ride = |places: &[Place]| day(BIKE, places);
    let of = |days| title(Journey, days);
    let both = "Beispieljoch und Musterpass";
    let days = || {
        vec![
            ride(std::slice::from_ref(&low)),
            ride(&[a.clone(), b.clone()]),
            ride(&[]),
        ]
    };
    assert_eq!(of(days()), both);
    assert_eq!(
        of(vec![
            ride(std::slice::from_ref(&b)),
            ride(&[low.clone(), a.clone()])
        ]),
        "Musterpass und Beispieljoch"
    );
    assert_eq!(
        of(vec![ride(&[]), ride(std::slice::from_ref(&a))]),
        "Beispieljoch"
    );
    // One without a height counts as the lowest; one that was crossed twice is one.
    let bare = place(Pass, "Scharte");
    assert_eq!(
        of(vec![
            ride(&[bare.clone(), a.clone()]),
            ride(std::slice::from_ref(&b))
        ]),
        both
    );
    assert_eq!(
        of(vec![ride(&[a.clone(), a.clone()]), ride(&[bare])]),
        "Beispieljoch und Scharte"
    );
    // Not a group, and not on foot.
    assert_eq!(title(Group, days()), "Schlicht");
    assert_eq!(
        hikes(
            Journey,
            &[std::slice::from_ref(&a), std::slice::from_ref(&b)]
        ),
        "Schlicht"
    );
    let half = vec![ride(&[a]), day(DayKind::Away, &[])];
    assert_eq!(of(half), "Schlicht");
}

#[test]
fn a_town_names_a_journey() {
    let away = |towns: &[(&'static str, usize)]| in_towns(DayKind::Away, towns);
    let of = |days| title(Journey, days);
    let (here, there) = ([("Beispielort", 3)], [("Dorf", 3)]);
    assert_eq!(
        of(vec![
            away(&here),
            away(&here),
            away(&there),
            away(&there),
            away(&here)
        ]),
        "In Beispielort"
    );
    assert_eq!(
        of(vec![away(&here), away(&here), away(&there), away(&[])]),
        "In Beispielort"
    );
    assert_eq!(
        of(vec![
            away(&here),
            away(&here),
            away(&there),
            away(&[]),
            away(&[])
        ]),
        "Schlicht"
    );
    assert_eq!(of(vec![away(&here)]), "Schlicht");
    // A day nobody knows the place of does not count.
    let unknown = || day(DayKind::Away, &[]);
    assert_eq!(
        of(vec![
            away(&here),
            unknown(),
            unknown(),
            away(&here),
            unknown()
        ]),
        "In Beispielort"
    );
    // Of two on as many days the one with more photos, if there is one.
    let two = |n| [("Dorf", 2), ("Beispielort", n)];
    assert_eq!(of(vec![away(&two(2)), away(&two(3))]), "In Beispielort");
    assert_eq!(of(vec![away(&two(2)), away(&two(2))]), "Schlicht");
    // Not a group, and not on wheels.
    assert_eq!(title(Group, vec![away(&here), away(&here)]), "Schlicht");
    let ride = || in_towns(BIKE, &here);
    assert_eq!(of(vec![ride(), ride(), away(&here)]), "Schlicht");
}

#[test]
fn a_town_nobody_can_be_in_names_nothing() {
    let of = |name| {
        let day = || in_towns(DayKind::Away, &[(name, 3), ("Dorf", 1)]);
        title(Journey, vec![day(), day()])
    };
    for name in [
        "Am Beispiel",
        "Im Muster",
        "Dorf (Muster)",
        "Der Winkel",
        "An der Au",
    ] {
        assert_eq!(of(name), "Schlicht", "{name}");
    }
    for name in ["Bad Beispiel", "Amberg", "Imst", "Derendorf"] {
        assert_eq!(of(name), format!("In {name}"));
    }
}

#[test]
fn a_name_that_is_too_long_makes_room_for_the_next() {
    let long = "Beispielspitze am langen Grat der Muster"; // 40 letters
    let longer = format!("{long}n");
    assert_eq!(long.chars().count(), 40);
    assert_eq!(hikes(Group, &[&[place(Peak, long)]]), long);
    assert_eq!(hikes(Group, &[&[place(Peak, &longer)]]), "Schlicht");
    let hut = place(Hut, "Musterhütte");
    let day = [place(Peak, &longer), hut];
    assert_eq!(hikes(Group, &[&day, &day]), "Musterhütte");
}

#[test]
fn a_month_keeps_its_name() {
    let month = ChapterKind::Month {
        year: 2030,
        month: 5,
    };
    let days = || vec![day(HIKE, &[place(Peak, "Spitze"), place(Hut, "Hütte")])];
    assert_eq!(title(month, days()), "Schlicht");
}

/// Two that have the same name keep it, with their time.
#[test]
fn no_two_chapters_have_the_same_name() {
    let days = || vec![day(HIKE, &[place(Peak, "Spitze")])];
    let one = |month| chapter_in(month, Group, "Schlicht", days());
    let town = |month| {
        let days = [0, 1].map(|_| in_towns(DayKind::Away, &[("Beispielort", 3)]));
        chapter_in(month, Journey, "Woanders", days.into())
    };
    assert_eq!(
        titles_of(vec![one(5), one(10)]),
        ["Spitze im Mai", "Spitze im Oktober"]
    );
    assert_eq!(
        titles_of(vec![town(5), town(10), one(6)]),
        [
            "In Beispielort im Mai",
            "In Beispielort im Oktober",
            "Spitze"
        ]
    );
    // In one month with their days; the same days have numbers.
    let mut later = one(5);
    later.chapter.days[0].date = date(5, 20);
    assert_eq!(
        titles_of(vec![one(5), later]),
        ["Spitze, 1. Mai", "Spitze, 20. Mai"]
    );
    assert_eq!(
        titles_of(vec![one(5), one(5)]),
        ["Spitze, 1. Mai", "Spitze, 1. Mai (2)"]
    );
    // A plain title stays as it is.
    let plain = chapter_in(6, Group, "Spitze", vec![day(HIKE, &[])]);
    assert_eq!(titles_of(vec![one(5), plain]), ["Spitze im Mai", "Spitze"]);
}
