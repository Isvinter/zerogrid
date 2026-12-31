//! Days that come together.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::super::outline::days_of;
use super::super::pieces::of_recording;
use super::super::{DayKind, Outline, OutlineDay, ReviewInput};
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
            sort(into, input);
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

fn sort(day: &mut OutlineDay, input: &ReviewInput) {
    let taken = input.photos.iter();
    let taken: HashMap<Uuid, LocalTime> = taken.map(|p| (p.offer.id, p.offer.taken)).collect();
    day.photos.sort_by_key(|id| (taken.get(id).copied(), *id));
    day.tours.sort_by_key(|id| (start_of(input, *id), *id));
    day.flights.sort_by_key(|id| (start_of(input, *id), *id));
}

/// In the order of time, as all in between.
pub(super) fn put_between(outline: &mut Outline, input: &ReviewInput, id: Uuid) {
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
