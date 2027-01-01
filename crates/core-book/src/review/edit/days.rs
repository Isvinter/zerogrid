//! Days that come together.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::super::outline::days_of;
use super::super::pieces::of_recording;
use super::super::renewed::Now;
use super::super::{DayKind, Outline, OutlineDay, ReviewInput};
use super::is_recorded;
use crate::when::LocalTime;

/// The days of a recording, without those that have nothing to show, but for the first. It
/// has only the photos that are nowhere else in the list. Empty if it is not there.
pub(super) fn days_in_between(outline: &Outline, input: &ReviewInput, id: Uuid) -> Vec<OutlineDay> {
    let left_out = outline.left_out.iter().map(|left| &left.day);
    let elsewhere = outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let elsewhere = elsewhere.chain(&outline.loose).chain(left_out);
    let elsewhere: HashSet<Uuid> = elsewhere.flat_map(|day| &day.photos).copied().collect();
    days_of(of_recording(input, id), &elsewhere)
}

/// Puts a day where it belongs in time. With one of the same date it becomes one.
pub(super) fn put(days: &mut Vec<OutlineDay>, day: OutlineDay, input: &ReviewInput) {
    match days.binary_search_by_key(&day.date, |day| day.date) {
        Err(at) => days.insert(at, day),
        Ok(at) => {
            let into = &mut days[at];
            into.ticked |= day.ticked;
            merge(into, day);
            InTime::of(input).sort(into);
        }
    }
}

/// What the other day has comes behind what is there. It is called as a day with both.
pub(in crate::review) fn merge(into: &mut OutlineDay, day: OutlineDay) {
    // What was recorded is sure.
    let order = |what: DayKind| (what.rank(), Reverse(what.is_recorded()));
    if order(day.what) < order(into.what) {
        into.what = day.what;
    }
    into.tours.extend(day.tours);
    into.flights.extend(day.flights);
    into.photos.extend(day.photos);
}

/// When each recording begins and each photo was taken.
pub(in crate::review) struct InTime(HashMap<Uuid, LocalTime>);

impl InTime {
    pub fn of(input: &ReviewInput) -> InTime {
        let photos = input.photos.iter();
        let photos = photos.map(|photo| (photo.offer.id, photo.offer.taken));
        let tours = input.tours.iter().map(|tour| (tour.id, tour.start));
        let flights = input.flights.iter();
        let flights = flights.map(|flight| (flight.values.id, flight.start));
        let away = input
            .away
            .photos
            .iter()
            .map(|photo| (photo.id, photo.taken));
        InTime(photos.chain(tours).chain(flights).chain(away).collect())
    }

    /// Puts what a day has in the order everything here is in.
    pub fn sort(&self, day: &mut OutlineDay) {
        for all in [&mut day.tours, &mut day.flights, &mut day.photos] {
            all.sort_by_key(|id| (self.0.get(id).copied(), *id));
        }
    }
}

/// The photos that are on a recording in between, also those that are away.
pub(in crate::review) fn photos_between(outline: &Outline, input: &ReviewInput) -> HashSet<Uuid> {
    let photos = input.photos.iter();
    let photos = photos.map(|photo| (photo.offer.id, photo.from));
    let photos = photos.chain(input.away.photos.iter().map(|photo| (photo.id, photo.from)));
    let of_between = photos.filter(|(_, from)| {
        let from = from.recording();
        from.is_some_and(|id| outline.between.contains(&id))
    });
    of_between.map(|(id, _)| id).collect()
}

/// Puts a day back that is in no chapter: its recordings in between, and the photos that
/// are not on one of those to the loose days, each on its date.
pub(in crate::review) fn put_back(
    outline: &mut Outline,
    input: &ReviewInput,
    now: &Now,
    mut day: OutlineDay,
) {
    let was_recorded = is_recorded(&day);
    for id in day.recordings() {
        put_between(outline, input, *id);
    }
    let between = photos_between(outline, input);
    day.tours.clear();
    day.flights.clear();
    day.photos.retain(|id| !between.contains(id));
    day.ticked = false;
    let mut days = now.by_date(&day);
    if days.is_empty() && !was_recorded {
        // All of it is gone, which only a new list tells.
        days.push(day);
    }
    for mut day in days.into_iter().filter(OutlineDay::is_anything) {
        if was_recorded {
            // Nothing that was recorded is a loose day.
            day.what = now.guessed(&day);
        }
        put(&mut outline.loose, day, input);
    }
}

/// In the order of time, as all in between.
pub(in crate::review) fn put_between(outline: &mut Outline, input: &ReviewInput, id: Uuid) {
    let key = |id: Uuid| (start_of(input, id), id);
    let later = outline
        .between
        .iter()
        .position(|other| key(*other) > key(id));
    let at = later.unwrap_or(outline.between.len());
    outline.between.insert(at, id);
}

/// `None` if it is not there any more.
fn start_of(input: &ReviewInput, id: Uuid) -> Option<LocalTime> {
    let tour = input.tours.iter().find(|tour| tour.id == id);
    let flight = || input.flights.iter().find(|flight| flight.values.id == id);
    tour.map(|tour| tour.start)
        .or_else(|| flight().map(|flight| flight.start))
}
