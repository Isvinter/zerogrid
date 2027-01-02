//! Which place stands below the photos of a page that is told anew while something is away:
//! rather none than one they are not of, for it stays when all is there again.

use std::collections::BTreeSet;

use time::Date;

use super::placed::on_one_page;
use super::*;
use crate::review::edit::testing::{lose_values, unplug};
use crate::review::home::metres;
use crate::review::testing::{at, flight, photo};
use crate::review::told::{tell, told_of};
use crate::review::{DayKind, OutlineDay, PhotoFrom, PlaceKind, ReviewPhoto};

const A: f64 = 100.0;
const B: f64 = 120.0;
/// Where the hike was highest, far from both.
const TOP: f64 = 140.0;
/// A peak that is clearly higher.
const HIGHER: f64 = 160.0;
const HIKE: u128 = 900;
const FLIGHT: u128 = 901;

/// Two villages and two peaks.
struct Valley;

impl Ground for Valley {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        let place = |name: &str, kind, north, ele| Place {
            name: name.into(),
            kind,
            at: km(north),
            ele,
        };
        let mut near = vec![
            place("Adorf", PlaceKind::Town, A, None),
            place("Bdorf", PlaceKind::Town, B, None),
            place("Beispielkogel", PlaceKind::Peak, TOP, Some(900)),
            place("Musterkogel", PlaceKind::Peak, HIGHER, Some(1_900)),
        ];
        near.retain(|place| metres(at, place.at) <= within_m);
        near
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

/// Photos of this day of August, each with where it was taken. Their ids count on from `id`.
fn taken(id: u128, day: u8, places: &[Option<f64>]) -> Vec<ReviewPhoto> {
    let photos = (id..).zip(places);
    let photos = photos.map(|(id, place)| photo(id, at(date(8, day), 600), place.map(km)));
    photos.collect()
}

/// A hike on this day over the peak.
fn with_a_hike(mut input: ReviewInput, day: u8) -> ReviewInput {
    let mut hike = tour(HIKE, Activity::Hike, date(8, day), [km(B), km(TOP)]);
    hike.line[0].ele = Some(500.0);
    hike.line[1].ele = Some(900.0);
    input.tours.push(Made::with_values(hike, 9_000.0, 400.0));
    input
}

/// With a month at home, which is not in the review.
fn of(photos: Vec<ReviewPhoto>) -> ReviewInput {
    let mut input = at_home();
    input.photos.extend(photos);
    input
}

/// The place below a page with these photos: told from the whole year, and told anew after
/// `lose`.
fn told_twice(input: &ReviewInput, page: &[u128], lose: impl Fn(&mut ReviewInput)) -> [String; 2] {
    let november = date(11, 1);
    let taken = input.photos.iter().map(|photo| photo.offer.taken.date());
    let dates: BTreeSet<Date> = taken.filter(|date| *date < november).collect();
    let days = dates.into_iter().map(|date| {
        let tours = input.tours.iter().filter(|t| t.start.date() == date);
        let flights = input.flights.iter().filter(|f| f.start.date() == date);
        let photos = input.photos.iter();
        let photos = photos.filter(|photo| photo.offer.taken.date() == date);
        OutlineDay {
            date,
            what: DayKind::Mountains,
            tours: tours.map(|tour| tour.id).collect(),
            flights: flights.map(|flight| flight.values.id).collect(),
            photos: photos.map(|photo| photo.offer.id).collect(),
            ticked: true,
        }
    });
    let page = page.iter().copied().map(Uuid::from_u128).collect();
    let (mut review, outline) = on_one_page(input, &Named::default(), days.collect(), page);
    let mut in_part = input.clone();
    lose(&mut in_part);
    let anew = told_anew(&review, &outline, &in_part, &Valley);
    assert!(!anew.is_whole);
    let named = name_places(input, &outline, &Valley);
    let whole = told_of(&review, &outline, input, &named);
    [whole, anew.told].map(|told| {
        tell(&mut review, &told, 0, |_| true);
        review.chapters[0].pages[0].place.clone()
    })
}

/// The folder with the photos from this id on is not connected.
fn without(first: u128) -> impl Fn(&mut ReviewInput) {
    move |input| {
        unplug(input, |photo| {
            (first..HIKE).contains(&photo.offer.id.as_u128())
        });
    }
}

#[test]
fn a_page_with_a_photo_that_is_away_has_no_place() {
    let input = of(taken(1, 20, &[Some(A), Some(B), Some(B), Some(B)]));
    assert_eq!(told_twice(&input, &[1, 2, 3, 4], without(2)), ["Bdorf", ""]);
    // Nobody knows either that it is not the one place all others tell.
    let input = of(taken(1, 20, &[Some(A), Some(A), Some(A), Some(B)]));
    assert_eq!(told_twice(&input, &[1, 2, 3, 4], without(4)), ["Adorf", ""]);
}

/// Without them the day reached another peak, and that would be the place of all its photos.
#[test]
fn a_photo_that_is_away_is_not_of_the_peak_the_others_show() {
    let on_both = [Some(TOP), Some(TOP), Some(HIGHER), Some(HIGHER)];
    let told = told_twice(&of(taken(1, 20, &on_both)), &[1, 2, 3, 4], without(3));
    assert_eq!(told, ["Musterkogel, 1.900 m", ""]);
}

/// Of its tour it is only known where that was highest.
#[test]
fn a_photo_that_is_away_is_not_where_its_tour_was_highest() {
    let mut input = with_a_hike(of(taken(1, 20, &[Some(B), Some(B)])), 20);
    for photo in input
        .photos
        .iter_mut()
        .filter(|p| p.offer.id.as_u128() < HIKE)
    {
        photo.from = PhotoFrom::Tour(Uuid::from_u128(HIKE));
    }
    assert_eq!(told_twice(&input, &[1, 2], without(1)), ["Bdorf", ""]);
}

/// It could as well be where those were taken that are away, or on the tour that is.
#[test]
fn a_photo_without_a_place_is_not_of_the_only_one_that_is_left() {
    let input = of(taken(1, 20, &[Some(A), None, None, Some(B)]));
    assert_eq!(told_twice(&input, &[1, 2, 3], without(4)), ["", ""]);

    let input = with_a_hike(of(taken(1, 20, &[Some(A), None, None])), 20);
    let lose = |input: &mut ReviewInput| {
        lose_values(input, |id| id == HIKE);
        input.away.recordings[0].line.clear();
    };
    assert_eq!(told_twice(&input, &[1, 2, 3], lose), ["", ""]);
}

/// Nobody knows then that they were taken from the air, and not on the peak below.
#[test]
fn photos_from_a_flight_that_is_away_are_of_no_peak() {
    let on_it = PhotoFrom::Flight(Uuid::from_u128(FLIGHT));
    let mut photos = taken(1, 20, &[Some(TOP); 2]);
    // By the wrong clock of its camera.
    photos.extend(taken(3, 21, &[Some(TOP); 2]));
    photos.iter_mut().for_each(|photo| photo.from = on_it);
    // Somebody flew on that day, so these may be from there too.
    photos.extend(taken(5, 20, &[Some(TOP); 2]));
    photos.extend(taken(7, 22, &[Some(A); 2]));
    let mut input = of(photos);
    input.flights.push(flight(FLIGHT, date(8, 20), km(B)));
    let lose = |input: &mut ReviewInput| lose_values(input, |id| id == FLIGHT);
    for page in [[1, 2], [3, 4], [5, 6]] {
        assert_eq!(told_twice(&input, &page, lose), ["", ""], "{page:?}");
    }
    // On another day it does not matter.
    assert_eq!(told_twice(&input, &[7, 8], lose), ["Adorf", "Adorf"]);
}

/// What is known of the photos on it stays true.
#[test]
fn a_page_whose_photos_are_here_keeps_its_place() {
    let input = of(taken(1, 20, &[Some(A), Some(A), Some(B)]));
    let told = told_twice(&input, &[1, 2], without(3));
    assert_eq!(told, ["Adorf", "Adorf"]);
    // What is away on another day does not matter, also not for one without a place.
    let mut photos = taken(1, 20, &[Some(A), None]);
    photos.extend(taken(3, 21, &[Some(B)]));
    let told = told_twice(&of(photos), &[1, 2], without(3));
    assert_eq!(told, ["Adorf", "Adorf"]);
}
