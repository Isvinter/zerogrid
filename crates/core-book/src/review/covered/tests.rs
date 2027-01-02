use core_track::Activity;
use time::Duration;

use super::*;
use crate::review::telling::testing::Made;
use crate::review::testing::*;
use crate::review::{DayKind, PhotoFrom, ReviewKind, ReviewPhoto, ReviewTour, Standing, numbers};

const KINDS: [ReviewKind; 3] = [ReviewKind::Outdoor, ReviewKind::Family, ReviewKind::Mixed];

fn day() -> Date {
    date(2, 10)
}

/// Three photos of mountains so many kilometres from home.
fn mountains(north: f64) -> Vec<ReviewPhoto> {
    views(1, day(), 3, "Berg", km(north))
}

fn without_place(mut photos: Vec<ReviewPhoto>) -> Vec<ReviewPhoto> {
    for photo in &mut photos {
        photo.place = None;
    }
    photos
}

fn ski_tour(north: f64) -> ReviewTour {
    tour(9, Activity::SkiTour, day(), [km(north); 2])
}

/// Whether the day counts as one nobody recorded, which a list and a count have to
/// answer alike.
fn is_unrecorded(photos: Vec<ReviewPhoto>, tour: Option<ReviewTour>) -> bool {
    let mut input = at_home();
    input.photos.extend(photos);
    input.tours.extend(tour);
    let answers = KINDS.map(|kind| {
        let outline = outlined(&input, kind);
        let days = unrecorded_days(&outline, &input);
        assert_eq!(outline.loose.len(), days.len());
        assert!(days.iter().all(|date| *date == day()));
        !days.is_empty()
    });
    assert!(answers.iter().all(|answer| *answer == answers[0]));
    answers[0]
}

#[test]
fn a_recording_of_another_kind_covers_a_day_within_25_km() {
    assert!(is_unrecorded(mountains(70.0), None));
    assert!(!is_unrecorded(mountains(70.0), Some(ski_tour(94.9))));
    assert!(is_unrecorded(mountains(70.0), Some(ski_tour(95.1))));
    // Any point by the way does.
    let mut tour = ski_tour(120.0);
    tour.line.insert(1, tour.line[0]);
    tour.line[1].at = km(75.0);
    assert!(!is_unrecorded(mountains(70.0), Some(tour)));
}

#[test]
fn without_a_place_a_recording_away_covers_the_day_and_one_at_home_does_not() {
    let unknown = || without_place(mountains(70.0));
    assert!(!is_unrecorded(unknown(), Some(ski_tour(70.0))));
    assert!(is_unrecorded(unknown(), Some(ski_tour(0.0))));
    assert!(is_unrecorded(mountains(70.0), Some(ski_tour(0.0))));
    // Nobody knows where the recording was.
    let mut nowhere = ski_tour(0.0);
    nowhere.line.clear();
    assert!(!is_unrecorded(unknown(), Some(nowhere.clone())));
    assert!(!is_unrecorded(mountains(70.0), Some(nowhere.clone())));
    // Only its photos do.
    let of = PhotoFrom::Tour(nowhere.id);
    let mut photos = mountains(70.0);
    photos.extend(from(views(101, day(), 1, "Himmel", HOME), of));
    assert!(is_unrecorded(photos, Some(nowhere)));
}

/// Photos without a place and a time are never put on a tour. That they are there does not make
/// a day of it nobody recorded, whether the tour counts or not.
#[test]
fn a_recorded_day_stays_one_beside_photos_nobody_knows_more_of() {
    let mut partly = Made::with_values(ski_tour(70.0), 12_000.0, 600.0);
    partly.standing = Standing::PartlyCar;
    let mut nowhere = partly.clone();
    nowhere.line.clear();
    let mut in_chapters = 0;
    for tour in [partly, nowhere, ski_tour(70.0)] {
        for (of_it, kind) in [8, 0].into_iter().flat_map(|n| KINDS.map(|kind| (n, kind))) {
            let mut input = at_home();
            // Without one that counts there are no numbers at all.
            let in_may = crate::review::testing::tour(1, Activity::Bike, date(5, 1), [km(40.0); 2]);
            let in_may = Made::with_values(in_may, 12_000.0, 600.0);
            input.tours.extend([tour.clone(), in_may]);
            let own = views(100, day(), of_it, "Skitour", km(70.0));
            input.photos.extend(from(own, PhotoFrom::Tour(tour.id)));
            let mut others = without_place(views(200, day(), 4, "Skitour", km(70.0)));
            others.iter_mut().for_each(|p| p.offer.taken = at(day(), 0));
            input.photos.extend(others);
            let outline = outlined(&input, kind);
            assert!(outline.loose.is_empty());
            assert!(unrecorded_days(&outline, &input).is_empty());
            let page = numbers(&input, &outline);
            assert_eq!((&*page.figures[0].0, &*page.unrecorded), ("1", ""));
            in_chapters += outline.chapters.len();
        }
    }
    // The tour in a chapter, and in none.
    assert_eq!(in_chapters, 6);
}

#[test]
fn only_a_recording_of_that_day_that_is_in_the_book_covers_it() {
    let mut left_out = ski_tour(70.0);
    left_out.standing = Standing::LeftOut;
    assert!(is_unrecorded(mountains(70.0), Some(left_out)));
    let mut partly = ski_tour(70.0);
    partly.standing = Standing::PartlyCar;
    assert!(!is_unrecorded(mountains(70.0), Some(partly)));
    let before = tour(9, Activity::SkiTour, date(2, 9), [km(70.0); 2]);
    assert!(is_unrecorded(mountains(70.0), Some(before.clone())));
    // One over several days is there with the points of the day.
    let mut long = before;
    long.end = at(date(2, 11), 960);
    for (point, day) in long.line.iter_mut().zip([9, 11]) {
        point.time = Some(at(date(2, day), 700));
    }
    let mut on_the_day = long.line[0];
    (on_the_day.at, on_the_day.time) = (km(200.0), Some(at(day(), 700)));
    long.line.insert(1, on_the_day);
    let mut input = at_home();
    input.photos.extend(mountains(70.0));
    input.tours.push(long.clone());
    let days = |input: &ReviewInput| {
        let outline = outlined(input, ReviewKind::Outdoor);
        unrecorded_days(&outline, input).len()
    };
    assert_eq!(days(&input), 1);
    input.tours[0].line[1].at = km(80.0);
    assert_eq!(days(&input), 0);
}

#[test]
fn days_in_chapters_are_asked_the_same() {
    let mut input = at_home();
    // A group of ski days, one of them recorded near by, and one with a round at home.
    for i in 0..4 {
        let day = date(2, 1) + Duration::days(7 * i);
        let id = 100 * (i as u128 + 1);
        input.photos.extend(views(id, day, 3, "Skitour", km(70.0)));
    }
    input
        .tours
        .push(tour(1, Activity::Hike, date(2, 8), [km(75.0); 2]));
    input
        .tours
        .push(tour(2, Activity::Hike, date(2, 15), [HOME; 2]));
    // And a journey by bike with a day in the mountains far from the ride.
    for day in 1..=3 {
        let ride = tour(10 + day, Activity::Bike, date(8, day as u8), [km(200.0); 2]);
        add_tour(&mut input, ride, 2);
    }
    input
        .photos
        .extend(views(5000, date(8, 2), 3, "Berg", km(260.0)));
    input
        .photos
        .extend(views(6000, date(8, 3), 3, "Berg", km(201.0)));
    let outline = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(outline.chapters.len(), 2);
    assert_eq!(
        outline.chapters[1].days[1].what,
        DayKind::Tour(Activity::Bike)
    );
    assert!(outline.loose.is_empty());
    let days: Vec<_> = unrecorded_days(&outline, &input).into_iter().collect();
    assert_eq!(days, [date(2, 1), date(2, 15), date(2, 22), date(8, 2)]);
}

#[test]
fn a_day_the_user_calls_something_else_counts_as_that() {
    let mut input = at_home();
    for (id, day) in (1..).zip([3, 10, 17]) {
        input
            .photos
            .extend(people(100 * id, date(6, day), 4, km(70.0)));
    }
    let mut outline = outlined(&input, ReviewKind::Family);
    assert!(unrecorded_days(&outline, &input).is_empty());
    outline.chapters[0].days[1].what = DayKind::Climbing;
    let days: Vec<_> = unrecorded_days(&outline, &input).into_iter().collect();
    assert_eq!(days, [date(6, 10)]);
    // And the other way round.
    let mut input = at_home();
    input.photos.extend(views(1, day(), 12, "Berg", km(70.0)));
    let mut outline = outlined(&input, ReviewKind::Outdoor);
    assert_eq!(unrecorded_days(&outline, &input).len(), 1);
    outline.chapters[0].days[0].what = DayKind::Away;
    assert!(unrecorded_days(&outline, &input).is_empty());
}

#[test]
fn a_tour_over_a_night_covers_both_its_dates() {
    let mut night = tour(9, Activity::Hike, date(2, 9), [km(70.0); 2]);
    (night.start, night.end) = (at(date(2, 9), 14 * 60), at(day(), 10 * 60));
    (night.line[0].time, night.line[1].time) = (Some(night.start), Some(night.end));
    let mut photos = mountains(70.0);
    for photo in &mut photos {
        photo.offer.taken = at(day(), 0);
    }
    assert!(!is_unrecorded(photos.clone(), Some(night.clone())));
    // Each date with its own points.
    night.line[1].at = km(200.0);
    assert!(is_unrecorded(photos.clone(), Some(night.clone())));
    // Without times nobody knows which are whose.
    for point in &mut night.line {
        point.time = None;
    }
    assert!(!is_unrecorded(photos, Some(night)));
}

#[test]
fn a_round_from_the_front_door_does_not_cover_a_day_away() {
    let skis = || views(1, day(), 8, "Skitour", km(20.0));
    assert!(is_unrecorded(skis(), Some(ski_tour(0.0))));
    assert!(is_unrecorded(skis(), Some(ski_tour(14.9))));
    assert!(!is_unrecorded(skis(), Some(ski_tour(15.1))));
}
