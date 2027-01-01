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

/// A day of a kind with these places reached, and where people were.
struct Day(DayKind, Vec<Place>, Stay);

fn day(what: DayKind, places: &[Place]) -> Day {
    Day(what, places.to_vec(), Stay::Unknown)
}

fn in_town(what: DayKind, name: &str) -> Day {
    Day(what, Vec::new(), Stay::In(place(Town, name)))
}

struct Made {
    chapter: Chapter,
    days: Vec<(Date, Vec<Place>)>,
    stays: Vec<Stay>,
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
        own_title: false,
        days: outline_days.collect(),
    };
    Made {
        chapter,
        stays: days.iter().map(|day| day.2.clone()).collect(),
        days: dates.zip(days.iter().map(|day| day.1.clone())).collect(),
    }
}

fn titles_of(made: Vec<Made>) -> Vec<String> {
    let chapters: Vec<Chapter> = made.iter().map(|made| made.chapter.clone()).collect();
    let days: Vec<_> = made.iter().flat_map(|made| made.days.clone()).collect();
    let stays: Vec<_> = made.into_iter().flat_map(|made| made.stays).collect();
    titles(&chapters, &days, &stays)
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
    let places = [Peak, Pass, Hut, Town].map(|kind| high(kind, &format!("{kind:?}"), Some(1500)));
    assert_eq!(hikes(Group, &[&places]), "Peak");
    assert_eq!(hikes(Group, &[&places[1..]]), "Pass");
    assert_eq!(hikes(Group, &[&places[2..]]), "Hut");
    assert_eq!(hikes(Group, &[&places[3..]]), "Schlicht");
    assert_eq!(hikes(Group, &[&[]]), "Schlicht");
    let pass = |name, ele| high(Pass, name, Some(ele));
    let two = [pass("Eins", 1500), pass("Zwei", 1500), place(Hut, "Drei")];
    assert_eq!(hikes(Group, &[&two]), "Schlicht");
}

/// A road over a hill has a pass too, and nobody would call it one.
#[test]
fn a_low_pass_is_in_no_title() {
    let pass = |name, ele| high(Pass, name, ele);
    let of = |ele| hikes(Group, &[&[pass("Musterpass", ele), place(Hut, "Haus")]]);
    assert_eq!(of(Some(1000)), "Musterpass");
    assert_eq!(of(Some(999)), "Haus");
    assert_eq!(of(None), "Haus");
    let ride = |ele| {
        let days = [pass("Beispieljoch", Some(1900)), pass("Musterpass", ele)];
        title(Journey, vec![day(BIKE, &days), day(BIKE, &[])])
    };
    assert_eq!(ride(Some(1000)), "Beispieljoch und Musterpass");
    assert_eq!(ride(Some(999)), "Beispieljoch");
    assert_eq!(ride(None), "Beispieljoch");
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
    // One that was crossed twice is one.
    let third = pass("Scharte", 1100);
    assert_eq!(
        of(vec![
            ride(&[third.clone(), a.clone()]),
            ride(std::slice::from_ref(&b))
        ]),
        both
    );
    assert_eq!(
        of(vec![ride(&[a.clone(), a.clone()]), ride(&[third])]),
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
    let of = |days: Vec<Day>| title(Journey, days);
    let here = || in_town(DayKind::Away, "Beispielort");
    let there = || in_town(DayKind::Away, "Dorf");
    let on_the_way = || Day(DayKind::Away, Vec::new(), Stay::OnTheWay);
    let yes = "In Beispielort";
    assert_eq!(of(vec![here(), here(), there(), there(), here()]), yes);
    assert_eq!(of(vec![here(), here(), there(), on_the_way()]), yes);
    let less = vec![here(), here(), there(), on_the_way(), on_the_way()];
    assert_eq!(of(less), "Schlicht");
    assert_eq!(of(vec![here()]), "Schlicht");
    // A day nobody knows the place of does not count.
    let unknown = || day(DayKind::Away, &[]);
    assert_eq!(
        of(vec![here(), unknown(), unknown(), here(), unknown()]),
        yes
    );
    // Half of the days here, half there.
    assert_eq!(of(vec![here(), here(), there(), there()]), "Schlicht");
    // Not a group, and not on wheels.
    assert_eq!(title(Group, vec![here(), here()]), "Schlicht");
    let ride = || in_town(BIKE, "Beispielort");
    assert_eq!(of(vec![ride(), ride(), here()]), "Schlicht");
}

#[test]
fn a_town_nobody_can_be_in_names_nothing() {
    let of = |name| {
        let day = || in_town(DayKind::Away, name);
        title(Journey, vec![day(), day()])
    };
    for name in [
        "Am Beispiel",
        "Im Muster",
        "Dorf (Muster)",
        "Dorf - Muster",
        "Dorf / Village",
        "Der Winkel",
        "An der Au",
    ] {
        assert_eq!(of(name), "Schlicht", "{name}");
    }
    for name in ["Bad Beispiel", "Amberg", "Imst", "Derendorf", "Muster-Dorf"] {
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
        let days = [0, 1].map(|_| in_town(DayKind::Away, "Beispielort"));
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
