//! A year to change the outline of.

use std::collections::HashSet;

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::{At, OutlineEdit, OutlineEditError, apply_outline};
use crate::review::testing::*;
use crate::review::{
    AwayPhoto, AwayRecording, Been, LinePoint, Outline, OutlineDay, PhotoFrom, ReviewInput,
    ReviewPhoto, ReviewTour, Standing,
};

/// Goes on over several days, and has nothing but nice weather in between.
pub const JOURNEY: u128 = 700;
/// Is in between, also over several days.
pub const LONG: u128 = 710;
/// Is in between, on 30 October.
pub const ROUND: u128 = 720;
/// The flight in between, of 1 July.
pub const FLIGHT: u128 = 500;

/// A tour of three days, away from home.
pub fn long_tour(id: u128, activity: Activity, first: Date) -> ReviewTour {
    let mut tour = tour(id, activity, first, [km(100.0); 2]);
    let days = [0, 1, 2].map(|days| first + time::Duration::days(days));
    tour.end = at(days[2], 960);
    let point = |day| LinePoint {
        at: km(100.0),
        ele: None,
        time: Some(at(day, 700)),
    };
    tour.line = days.map(point).to_vec();
    tour
}

/// As [`full`], with tours over several days, more photos in between and another loose day.
pub fn varied() -> ReviewInput {
    let mut input = full();
    for (id, activity, first, photos) in [
        (JOURNEY, Activity::Hike, date(6, 12), 3),
        (LONG, Activity::Longboard, date(10, 20), 1),
    ] {
        let tour = long_tour(id, activity, first);
        // None on the day in the middle.
        for (day, id_of_day) in [(tour.start.date(), 0), (tour.end.date(), 10)] {
            let views = views(id * 100 + id_of_day, day, photos, "Himmel", km(100.0));
            input
                .photos
                .extend(from(views, PhotoFrom::Tour(Uuid::from_u128(id))));
        }
        input.tours.push(tour);
    }
    // One of them is for the family, and so in its month.
    input.photos.last_mut().unwrap().offer.persons = vec![EMMA];
    input.photos.extend(people(58_000, date(10, 5), 4, HOME));
    let round = tour(ROUND, Activity::Bike, date(10, 30), [HOME; 2]);
    add_tour(&mut input, round, 2);
    let camp = views(57_000, date(5, 25), 3, "Zelt", km(70.0));
    input.photos.extend(camp);
    input
}

/// Photos of a folder that is not connected any more, or whose files are missing. Returns
/// them for [`plug_in`].
pub fn unplug(
    input: &mut ReviewInput,
    is_of_it: impl Fn(&ReviewPhoto) -> bool,
) -> Vec<ReviewPhoto> {
    let gone = input.photos.extract_if(.., |photo| is_of_it(photo));
    let gone: Vec<ReviewPhoto> = gone.collect();
    input.away.photos.extend(gone.iter().map(|photo| AwayPhoto {
        id: photo.offer.id,
        taken: photo.offer.taken,
        from: photo.from,
    }));
    gone
}

/// All of them are there again.
pub fn plug_in(input: &mut ReviewInput, photos: Vec<ReviewPhoto>) {
    input.away.photos.clear();
    input.photos.extend(photos);
}

/// The photos of days nobody recorded, which [`full`] and [`varied`] give these numbers.
pub fn is_of_folder(photo: &ReviewPhoto) -> bool {
    (50_000..60_000).contains(&photo.offer.id.as_u128())
}

/// From now on a tour stands out. Its photos are on no recording then, and returned for
/// [`is_fine`].
pub fn stand_out(input: &mut ReviewInput, id: u128) -> Vec<Uuid> {
    let id = Uuid::from_u128(id);
    let tour = input.tours.iter_mut().find(|tour| tour.id == id).unwrap();
    tour.standing = Standing::LeftOut;
    let photos = input.photos.iter_mut();
    let of_it = photos.filter(|photo| photo.from == PhotoFrom::Tour(id));
    of_it
        .map(|photo| {
            photo.from = PhotoFrom::None;
            photo.offer.id
        })
        .collect()
}

/// The user looked at it: "Stimmt so".
pub fn is_fine(input: &mut ReviewInput, id: u128, photos: &[Uuid]) {
    let id = Uuid::from_u128(id);
    let tour = input.tours.iter_mut().find(|tour| tour.id == id).unwrap();
    tour.standing = Standing::Counts;
    let of_it = input.photos.iter_mut();
    let of_it = of_it.filter(|photo| photos.contains(&photo.offer.id));
    of_it.for_each(|photo| photo.from = PhotoFrom::Tour(id));
}

/// From now on these have no values. Their photos are on no recording then, and where they
/// began is only known around the year.
pub fn lose_values(input: &mut ReviewInput, is_of_it: impl Fn(u128) -> bool) {
    // Whether one stands out its points tell.
    let tours = input.tours.extract_if(.., |tour| {
        tour.standing != Standing::LeftOut && is_of_it(tour.id.as_u128())
    });
    let tours = tours.map(|tour| AwayRecording {
        id: tour.id,
        activity: tour.activity,
        start: tour.start,
        end: tour.end,
        line: tour.line,
        notes: tour.notes,
        photos: Vec::new(),
    });
    let flights = &mut input.flights;
    let flights = flights.extract_if(.., |flight| is_of_it(flight.values.id.as_u128()));
    let flights = flights.map(|flight| AwayRecording {
        id: flight.values.id,
        activity: Activity::Flight,
        start: flight.start,
        end: flight.end,
        line: flight.line,
        notes: Vec::new(),
        photos: Vec::new(),
    });
    for mut recording in tours.chain(flights) {
        if recording.activity != Activity::Flight {
            let begin = recording.line.first().map(|point| Been {
                day: recording.start.date(),
                at: point.at,
                begin: true,
                within: true,
            });
            input.around.extend(begin);
        }
        let here = input.photos.iter_mut();
        let here = here.map(|photo| (photo.offer.id, &mut photo.from));
        let away = input.away.photos.iter_mut();
        let away = away.map(|photo| (photo.id, &mut photo.from));
        for (photo, from) in here.chain(away) {
            if from.recording() == Some(recording.id) {
                *from = PhotoFrom::None;
                recording.photos.push(photo);
            }
        }
        input.away.recordings.push(recording);
    }
}

#[track_caller]
pub fn change(outline: &mut Outline, input: &ReviewInput, edit: OutlineEdit) {
    let told = format!("{edit:?}");
    assert_eq!(apply_outline(outline, input, edit), Ok(()), "{told}");
}

/// An edit that has to fail and to change nothing.
#[track_caller]
pub fn refused(outline: &Outline, input: &ReviewInput, edit: OutlineEdit) -> OutlineEditError {
    let mut changed = outline.clone();
    let error = apply_outline(&mut changed, input, edit).unwrap_err();
    assert!(changed == *outline);
    error
}

/// A day of a chapter by its number.
pub fn day_of(outline: &Outline, chapter: usize, day: usize) -> At {
    let chapter = &outline.chapters[chapter];
    At::Day {
        chapter: chapter.id,
        date: chapter.days[day].date,
    }
}

/// Everything there is in the list, sorted: recordings, and photos, those of what is in
/// between included. It fails if something is in it twice.
#[track_caller]
pub fn everything(outline: &Outline, input: &ReviewInput) -> (Vec<Uuid>, Vec<Uuid>) {
    let input = input.with_recordings_away();
    let left_out = outline.left_out.iter().map(|left| &left.day);
    let days = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let days: Vec<&OutlineDay> = days.chain(&outline.loose).chain(left_out).collect();
    let recorded = days
        .iter()
        .flat_map(|day| day.tours.iter().chain(&day.flights));
    let mut recorded: Vec<Uuid> = recorded.chain(&outline.between).copied().collect();
    let mut photos: Vec<Uuid> = days.iter().flat_map(|day| &day.photos).copied().collect();
    let told: HashSet<Uuid> = photos.iter().copied().collect();
    let between = input.photos.iter().filter(|photo| match photo.from {
        PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => outline.between.contains(&id),
        PhotoFrom::LeftOut | PhotoFrom::None => false,
    });
    let between = between.map(|photo| photo.offer.id);
    photos.extend(between.filter(|id| !told.contains(id)));
    for all in [&mut recorded, &mut photos] {
        all.sort_unstable();
        assert!(all.is_sorted_by(|a, b| a < b), "something is there twice");
    }
    (recorded, photos)
}
