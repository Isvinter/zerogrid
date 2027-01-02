//! Single photos the user does not want in the book.

use std::collections::BTreeSet;

use core_track::Activity;

use super::*;
use crate::review::testing::{km, order, tour, views};
use crate::review::{expected_pages, name_places, renewed};

/// The list with these photos taken out, wherever they are.
fn taken_out(outline: &Outline, photos: impl IntoIterator<Item = Uuid>) -> Outline {
    let mut outline = outline.clone();
    outline.without.extend(photos);
    outline
}

/// As [`produce_review`](crate::review::produce_review) has them.
pub(super) fn of_book(input: &ReviewInput, outline: &Outline) -> (ReviewInput, Outline) {
    let here = without_away(outline, input);
    (taken(input, &here), still_there(&here, input))
}

#[test]
fn a_photo_that_is_taken_out_is_nowhere_but_its_day_stays() {
    let input = varied();
    let before = outlined(&input, ReviewKind::Mixed);
    let ride = &before.chapters[4].days[1];
    assert_eq!(ride.date, date(8, 4));
    let gone = ride.photos[0];
    let outline = taken_out(&before, [gone]);
    let (without, printed) = of_book(&input, &outline);
    fits(&without);
    assert_eq!(without.photos.len(), input.photos.len() - 1);
    assert!(without.photos.iter().all(|photo| photo.offer.id != gone));
    assert!(without.tours == input.tours && without.flights == input.flights);
    let day = &printed.chapters[4].days[1];
    assert_eq!(day.photos, ride.photos[1..]);
    assert!((day.date, day.what, &day.tours) == (ride.date, ride.what, &ride.tours));
    assert_eq!(titles_of(&printed), titles_of(&before));
    assert_eq!(
        unrecorded_days(&printed, &without),
        unrecorded_days(&before, &input)
    );
}

#[test]
fn home_stays_where_it_is_without_all_photos() {
    let mut input = varied();
    input.tours.clear();
    input.around.clear();
    let before = (home(&input), is_unsure(&input));
    assert!(before.0.is_some());
    let all = input.photos.iter().map(|photo| photo.offer.id);
    let outline = taken_out(&outlined(&input, ReviewKind::Mixed), all);
    let (without, _) = of_book(&input, &outline);
    assert!(without.photos.is_empty());
    assert!((home(&without), is_unsure(&without)) == before);
}

#[test]
fn a_day_without_a_photo_is_still_one_of_the_book() {
    let input = varied();
    let before = outlined(&input, ReviewKind::Outdoor);
    let ski = &before.chapters[0].days[0];
    let camp = &before.loose[0];
    let gone = ski.photos.iter().chain(&camp.photos).copied();
    let outline = taken_out(&before, gone);
    let (without, printed) = of_book(&input, &outline);
    assert_eq!(dates(&printed.chapters[0]), dates(&before.chapters[0]));
    assert!(printed.chapters[0].days[0].photos.is_empty());
    let then = numbers(&input, &before).unrecorded;
    assert_eq!(numbers(&without, &printed).unrecorded, then);

    // Once its photos are deleted it goes, as all others.
    let mut input = input.clone();
    input
        .photos
        .retain(|photo| !ski.photos.contains(&photo.offer.id));
    let (_, printed) = of_book(&input, &outline);
    assert_eq!(dates(&printed.chapters[0]), [date(2, 6)]);
}

#[test]
fn the_rest_of_a_tour_that_is_left_out_makes_no_day() {
    let input = varied();
    let before = outlined(&input, ReviewKind::Outdoor);
    let outline = left_out(&input, ReviewKind::Outdoor, &[day_of(&before, 2, 0)]);
    let (_, printed) = of_book(&input, &outline);
    assert_eq!(dates(&printed.chapters[2]), [date(6, 14)]);
}

/// A town every ten kilometres.
struct Towns;

impl crate::review::Ground for Towns {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<crate::review::Place> {
        let towns = (0..40).map(|i| crate::review::Place {
            name: format!("Beispiel {i}"),
            kind: crate::review::PlaceKind::Town,
            at: km(f64::from(i * 10)),
            ele: None,
        });
        let away = |place: &crate::review::Place| crate::review::home::metres(at, place.at);
        let mut near: Vec<_> = towns.filter(|place| away(place) <= within_m).collect();
        near.sort_by(|a, b| away(a).total_cmp(&away(b)));
        near
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<crate::review::Heights> {
        None
    }
}

/// The list is asked with all there is, the book with what was taken.
#[test]
fn a_list_says_of_it_what_the_book_will_have() {
    let mut input = varied();
    // A day nobody recorded beside a tour that was elsewhere, seen by a few photos only.
    let more = views(59_000, date(8, 4), 3, "Skitour", km(300.0));
    input.photos.extend(more);
    for kind in [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed] {
        let all = outlined(&input, kind);
        let mut others = 0;
        for of in 2..9 {
            for rest in 0..of {
                let photos = input.photos.iter().map(|photo| photo.offer.id);
                let gone = photos.filter(|id| id.as_u128() % of == rest);
                let outline = taken_out(&all, gone);
                let (without, printed) = of_book(&input, &outline);
                let days = unrecorded_days(&printed, &without);
                assert_eq!(unrecorded_days(&outline, &input), days);
                assert_eq!(unrecorded_days(&all, &input), days);
                let pages = expected_pages(&without, &printed, &order(kind));
                assert_eq!(expected_pages(&input, &outline, &order(kind)), pages);
                let named = name_places(&without, &printed, &Towns);
                assert!(name_places(&input, &outline, &Towns) == named);
                let of_all = expected_pages(&input, &all, &order(kind));
                others += usize::from(pages != of_all);
            }
        }
        assert!(others > 0);
    }
}

/// What the page of numbers and the map reckon as days without a recording.
fn unrecorded(input: &ReviewInput, outline: &Outline) -> (String, BTreeSet<Date>) {
    let (without, printed) = of_book(input, outline);
    let days = unrecorded_days(&printed, &without);
    (numbers(&without, &printed).unrecorded, days)
}

/// Those of the day in the list, wherever it is there.
fn photos_of(outline: &Outline, date: Date) -> Vec<Uuid> {
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let days = days.chain(&outline.loose).filter(|day| day.date == date);
    days.flat_map(|day| day.photos.clone()).collect()
}

/// It was recorded, whatever the user calls it and whether its photos are in the book.
#[test]
fn a_day_of_a_tour_that_is_left_out_was_recorded_also_without_its_photos() {
    let input = varied();
    let mut outline = outlined(&input, ReviewKind::Outdoor);
    let long = day_of(&outline, 2, 0);
    let last = outline.chapters[2].days.last_mut().unwrap();
    last.what = DayKind::Mountains;
    let day = last.date;
    change(&mut outline, &input, OutlineEdit::LeaveOut(long));
    let before = unrecorded(&input, &outline);
    assert!(!before.0.is_empty() && !before.1.contains(&day));
    let photos = photos_of(&outline, day);
    assert!(photos.len() > 1);
    // One after the other, in the end all.
    for taken in 1..=photos.len() {
        let outline = taken_out(&outline, photos[..taken].iter().copied());
        assert!(unrecorded(&input, &outline) == before, "{taken} taken out");
        assert!(!unrecorded_days(&outline, &input).contains(&day));
    }
}

/// The list knew it as a day on ski, and its tour came later.
#[test]
fn a_tour_that_came_later_and_is_left_out_makes_no_day_without_a_recording() {
    let mut input = varied();
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&input, kind);
    change(&mut outline, &input, OutlineEdit::TickBetween(false));
    let day = date(2, 5);
    let photos = photos_of(&outline, day);
    assert!(unrecorded(&input, &outline).1.contains(&day) && !photos.is_empty());

    let id = Uuid::from_u128(990);
    let tour = tour(990, Activity::Hike, day, [km(90.0); 2]);
    input.tours.push(tour);
    input.tours.sort_by_key(|tour| (tour.start, tour.id));
    let of_it = input.photos.iter_mut();
    for photo in of_it.filter(|photo| photos.contains(&photo.offer.id)) {
        photo.from = PhotoFrom::Tour(id);
    }
    let mut outline = renewed(&outline, &input, &order(kind));
    assert!(outline.between.contains(&id));
    change(&mut outline, &input, OutlineEdit::LeaveOut(between(990)));
    assert_eq!(photos_of(&outline, day), photos);
    let before = unrecorded(&input, &outline);
    assert!(!before.0.is_empty() && !before.1.contains(&day));
    let outline = taken_out(&outline, photos);
    assert!(unrecorded(&input, &outline) == before);
    // The list says the same.
    assert!(!unrecorded_days(&outline, &input).contains(&day));

    // Beside another photo there was more on that day, as before.
    let mut more = input.clone();
    let other = more.photos.iter_mut();
    let mut other = other.filter(|photo| photo.from == PhotoFrom::Tour(id));
    other.next().unwrap().from = PhotoFrom::None;
    assert!(unrecorded(&more, &outline).1.contains(&day));
}
