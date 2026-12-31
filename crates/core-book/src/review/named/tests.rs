mod again;
mod near_home;
mod reached;
mod speed;
mod stays;

use std::cell::Cell;

use core_track::Activity;

use super::*;
use crate::review::testing::*;
use crate::review::{DayKind, Heights, LinePoint, NoGround, PhotoFrom, ReviewKind, ReviewTour};

/// A made-up map that counts how often it is asked.
struct Drawn {
    places: Vec<Place>,
    /// How high it is where; `None`: it has no heights.
    ground: Option<fn([f64; 2]) -> f32>,
    asked: Cell<usize>,
    asked_heights: Cell<usize>,
}

impl Ground for Drawn {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        self.asked.set(self.asked.get() + 1);
        let mut near = self.places.clone();
        near.retain(|place| metres(at, place.at) <= within_m);
        near.sort_by(|a, b| metres(at, a.at).total_cmp(&metres(at, b.at)));
        near
    }

    fn heights(&self, z: u8, x: u32, y: u32) -> Option<Heights> {
        const SIDE: u32 = 256;
        self.asked_heights.set(self.asked_heights.get() + 1);
        let ground = self.ground?;
        let all = f64::from(1u32 << z);
        let pixel = |tile: u32, at: u32| f64::from(tile) + (f64::from(at) + 0.5) / f64::from(SIDE);
        let metres = (0..SIDE * SIDE).map(|i| {
            let (x, y) = (pixel(x, i % SIDE), pixel(y, i / SIDE));
            let lat = std::f64::consts::PI * (1.0 - 2.0 * y / all);
            ground([lat.sinh().atan().to_degrees(), x / all * 360.0 - 180.0])
        });
        Some(Heights {
            side: SIDE,
            metres: metres.collect(),
        })
    }
}

fn drawn(places: Vec<Place>) -> Drawn {
    Drawn {
        places,
        ground: None,
        asked: Cell::new(0),
        asked_heights: Cell::new(0),
    }
}

fn place(kind: PlaceKind, name: &str, at: [f64; 2], ele: Option<i32>) -> Place {
    Place {
        name: name.to_owned(),
        kind,
        at,
        ele,
    }
}

fn peak(name: &str, at: [f64; 2], ele: i32) -> Place {
    place(Peak, name, at, Some(ele))
}

/// So many metres to the east.
fn beside([lat, lon]: [f64; 2], metres: f64) -> [f64; 2] {
    [lat, lon + metres / 111_195.0 / lat.to_radians().cos()]
}

/// A hike from 800 m up to the third point and down again.
fn hike(id: u128, day: Date, top: [f64; 2], ele: f32) -> ReviewTour {
    let mut hike = tour(id, Activity::Hike, day, [beside(top, 3_000.0); 2]);
    let heights = [(3_000.0, 800.0), (1_000.0, 1_000.0), (0.0, ele)];
    let point = |minute, (east, ele)| LinePoint {
        at: beside(top, east),
        ele: Some(ele),
        time: Some(at(day, minute)),
    };
    let up = (0..)
        .zip(heights)
        .map(|(i, there)| point(540 + 60 * i, there));
    let down = (3..).zip(heights.into_iter().rev().skip(1));
    let down = down.map(|(i, there)| point(540 + 60 * i, there));
    hike.line = up.chain(down).collect();
    hike
}

/// A year in which a single hike with four photos at its top is a chapter.
fn one_hike(top: [f64; 2], ele: f32) -> ReviewInput {
    let mut input = at_home();
    add_tour(&mut input, hike(1, date(5, 3), top, ele), 0);
    let photos = views(100, date(5, 3), 12, "Himmel", top);
    input
        .photos
        .extend(from(photos, PhotoFrom::Tour(Uuid::from_u128(1))));
    input
}

fn named(input: &ReviewInput, places: Vec<Place>) -> Named {
    named_on(input, &drawn(places))
}

fn named_on(input: &ReviewInput, ground: &Drawn) -> Named {
    let outline = outlined(input, ReviewKind::Outdoor);
    let named = name_places(input, &outline, ground);
    assert_eq!(named.titles.len(), outline.chapters.len());
    let days = outline.chapters.iter().flat_map(dates);
    assert!(days.eq(named.days.iter().map(|(date, _)| *date)));
    named
}

/// What the strip says of a photo.
fn strip(named: &Named, id: u128) -> Option<&str> {
    named.strip.get(&Uuid::from_u128(id)).map(String::as_str)
}

/// What it says of the photos of [`one_hike`] to `top`, with this on the map.
fn told(ele: f32, places: Vec<Place>) -> Option<String> {
    let named = named(&one_hike(TOP, ele), places);
    let told = strip(&named, 100).map(str::to_owned);
    assert_eq!(told.is_some(), !named.days[0].1.is_empty());
    told
}

const TOP: [f64; 2] = [48.6, 11.01];

#[test]
fn a_peak_is_at_the_highest_point() {
    let spitze = |metres, ele| vec![peak("Beispielspitze", beside(TOP, metres), ele)];
    let yes = Some("Beispielspitze, 2.104 m".to_owned());
    assert_eq!(told(2100.0, spitze(0.0, 2104)), yes);
    // Not one that was only passed.
    assert_eq!(told(2100.0, spitze(1_000.0, 1010)), None);
}

#[test]
fn a_peak_without_a_height_has_only_its_name() {
    let bare = place(Peak, "Namenskopf", TOP, None);
    assert_eq!(told(2100.0, vec![bare]), Some("Namenskopf".to_owned()));
    let low = peak("Hügel", TOP, 999);
    assert_eq!(told(1010.0, vec![low]), Some("Hügel, 999 m".to_owned()));
}

#[test]
fn of_two_peaks_the_clearly_higher_one_counts() {
    let two = |a: Option<i32>, b: Option<i32>| {
        let first = place(Peak, "Erster", beside(TOP, 20.0), a);
        let second = place(Peak, "Zweiter", beside(TOP, -70.0), b);
        told(2100.0, vec![first, second])
    };
    assert_eq!(two(Some(2070), Some(2100)), Some("Zweiter, 2.100 m".into()));
    assert_eq!(two(Some(2071), Some(2100)), None);
    assert_eq!(two(Some(2100), None), None);
}

#[test]
fn a_pass_is_a_crest_the_line_comes_by() {
    let joch = |metres| vec![place(Pass, "Musterjoch", beside(TOP, metres), Some(1803))];
    let yes = Some("Musterjoch, 1.803 m".to_owned());
    let input = |metres: f64| {
        let mut input = one_hike(TOP, 1800.0);
        // The pass lies to the side of the way, not on it.
        let north = [TOP[0] + metres / 111_195.0, TOP[1]];
        input.tours[0]
            .line
            .iter_mut()
            .for_each(|p| p.at[0] = north[0]);
        strip(&named(&input, joch(0.0)), 100).map(str::to_owned)
    };
    assert_eq!(input(99.0), yes);
    assert_eq!(input(101.0), None);
    // Here the way goes on uphill.
    assert_eq!(told(1800.0, joch(1_000.0)), None);
    // A peak goes before.
    let both = [joch(0.0), vec![peak("Beispielspitze", TOP, 1810)]].concat();
    assert_eq!(told(1800.0, both), Some("Beispielspitze, 1.810 m".into()));
}

#[test]
fn a_hut_is_beside_a_photo_or_the_way() {
    let hut = |at| vec![place(Hut, "Musterhütte", at, Some(1400))];
    let yes = Some("Musterhütte".to_owned());
    // Beside the way.
    let north = |metres: f64| [TOP[0] + metres / 111_195.0, beside(TOP, 1_000.0)[1]];
    assert_eq!(told(2100.0, hut(north(99.0))), yes);
    assert_eq!(told(2100.0, hut(north(101.0))), None);
    // Beside photos that are not on the way.
    let mut input = one_hike(TOP, 2100.0);
    let away = [TOP[0] + 0.01, TOP[1]];
    for photo in input
        .photos
        .iter_mut()
        .filter(|p| p.from != PhotoFrom::None)
    {
        photo.place = Some(away);
    }
    assert_eq!(
        strip(&named(&input, hut(beside(away, 99.0))), 100),
        yes.as_deref()
    );
    assert_eq!(strip(&named(&input, hut(beside(away, 101.0))), 100), None);
    // A pass goes before, a town after.
    let town = place(Town, "Dorf", TOP, None);
    let with = |other: Place| [hut(TOP), vec![other]].concat();
    assert_eq!(told(1800.0, with(town)), yes);
    let pass = place(Pass, "Joch", TOP, None);
    assert_eq!(told(1800.0, with(pass)), Some("Joch".into()));
}

#[test]
fn a_town_is_the_nearest_within_5_km() {
    let town = |name, metres| place(Town, name, beside(TOP, metres), None);
    let near = vec![town("Weiter", 4_990.0), town("Näher", -4_000.0)];
    assert_eq!(told(2100.0, near), Some("Näher".into()));
    assert_eq!(told(2100.0, vec![town("Fern", 5_010.0)]), None);
    // Each photo has its own.
    let mut input = one_hike(TOP, 2100.0);
    for photo in input.photos.iter_mut().skip(30) {
        photo.place = Some(beside(TOP, 40_000.0));
    }
    let named = named(&input, vec![town("Hier", 100.0), town("Dort", 40_100.0)]);
    assert_eq!(
        (strip(&named, 100), strip(&named, 111)),
        (Some("Hier"), Some("Dort"))
    );
    let names: Vec<_> = named.days[0].1.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Hier", "Dort"]);
    assert_eq!(
        named.titles,
        titles_of(&outlined(&input, ReviewKind::Outdoor))
    );
}

/// A long ride has its pass, but not where it is out of sight.
#[test]
fn a_photo_far_from_the_peak_has_its_own_place() {
    let mut input = one_hike(TOP, 2100.0);
    let far = beside(TOP, 5_010.0);
    let mut photos = input
        .photos
        .iter_mut()
        .filter(|p| p.from != PhotoFrom::None);
    photos.next().unwrap().place = Some(far);
    photos.next().unwrap().place = Some(beside(TOP, 4_990.0));
    // It was on the tour, so the tour tells.
    photos.next().unwrap().place = None;
    let map = vec![
        peak("Beispielspitze", TOP, 2104),
        place(Town, "Dorf", far, None),
    ];
    let named = named(&input, map);
    assert_eq!(strip(&named, 100), Some("Dorf"));
    assert_eq!(strip(&named, 101), Some("Beispielspitze, 2.104 m"));
    assert_eq!(strip(&named, 102), Some("Beispielspitze, 2.104 m"));
}

/// Who flies over a peak was not on it.
#[test]
fn a_flight_has_only_towns() {
    let mut input = at_home();
    input.flights.push(flight(7, date(7, 1), TOP));
    input.flights[0]
        .line
        .iter_mut()
        .for_each(|p| p.ele = Some(2200.0));
    let photos = views(100, date(7, 1), 12, "Himmel", TOP);
    input
        .photos
        .extend(from(photos, PhotoFrom::Flight(Uuid::from_u128(7))));
    let named = named(
        &input,
        vec![
            peak("Beispielspitze", TOP, 2104),
            place(Hut, "Musterhütte", TOP, None),
            place(Town, "Dorf", beside(TOP, 900.0), None),
        ],
    );
    assert_eq!(strip(&named, 100), Some("Dorf"));
    assert_eq!(named.days[0].1.len(), 1);
}

/// One recording over three days: each day has the peak of its own.
#[test]
fn a_tour_of_several_days_has_a_peak_each_day() {
    let mut input = at_tops();
    let long = &mut input.tours[0];
    let (first, second) = (
        hike(1, date(6, 1), TOP, 1500.0),
        hike(1, date(6, 2), other(), 2100.0),
    );
    long.start = first.start;
    long.end = second.end;
    long.line = [first.line, second.line].concat();
    let map = vec![peak("Erster", TOP, 1500), peak("Zweiter", other(), 2100)];
    let named = named(&input, map);
    let of = |day: usize| named.days[day].1[0].name.as_str();
    assert_eq!((named.days.len(), of(0), of(1)), (2, "Erster", "Zweiter"));
    assert_eq!(strip(&named, 100), Some("Erster, 1.500 m"));
    assert_eq!(strip(&named, 200), Some("Zweiter, 2.100 m"));
}

fn other() -> [f64; 2] {
    beside(TOP, 20_000.0)
}

/// Photos of a tour on two days at two places.
fn at_tops() -> ReviewInput {
    let mut input = at_home();
    let tour = tour(1, Activity::Hike, date(6, 1), [TOP; 2]);
    let id = PhotoFrom::Tour(tour.id);
    input.tours.push(tour);
    input
        .photos
        .extend(from(views(100, date(6, 1), 4, "Himmel", TOP), id));
    input
        .photos
        .extend(from(views(200, date(6, 2), 4, "Himmel", other()), id));
    input
}

#[test]
fn without_maps_all_stays_plain() {
    let input = one_hike(TOP, 2100.0);
    let outline = outlined(&input, ReviewKind::Outdoor);
    let named = name_places(&input, &outline, &NoGround);
    assert!(named.strip.is_empty());
    assert_eq!(named.titles, titles_of(&outline));
    assert!(named.days.iter().all(|(_, places)| places.is_empty()));
    let empty = ReviewInput::default();
    let outline = outlined(&empty, ReviewKind::Mixed);
    let named = name_places(&empty, &outline, &NoGround);
    assert!(named.days.is_empty() && named.titles.is_empty());
}

#[test]
fn odd_places_do_no_harm() {
    let mut input = one_hike(TOP, 2100.0);
    let odd = [[f64::NAN; 2], [1e300, 0.0], [95.0, 500.0], [90.0, 180.0]];
    for (at, photo) in odd.into_iter().zip(input.photos.iter_mut().skip(28)) {
        photo.place = Some(at);
    }
    for (at, point) in odd.into_iter().zip(&mut input.tours[0].line) {
        point.at = at;
    }
    named(&input, vec![peak("Beispielspitze", TOP, 2104)]);
}

#[test]
fn debug_tells_how_much_there_is() {
    let named = named(
        &one_hike(TOP, 2100.0),
        vec![peak("Beispielspitze", TOP, 2104)],
    );
    assert_eq!(
        format!("{named:?}"),
        "Named { strip: 12, days: 1, titles: 1 }"
    );
}

#[test]
fn a_title_of_the_user_is_no_name_of_the_map() {
    let mut outline = outlined(&full(), ReviewKind::Outdoor);
    outline.chapters[1].title = "Emmas Skitage".into();
    outline.chapters[1].own_title = true;
    let named = Named {
        titles: [
            "Beispielspitze",
            "Musterspitze",
            "Beispieljoch",
            "Musterjoch",
        ]
        .map(str::to_owned)
        .to_vec(),
        ..Named::default()
    };
    let mut titles = named.titles.clone();
    titles[1] = "Emmas Skitage".into();
    assert_eq!(titles_of(&entitled(outline, &named)), titles);
}
