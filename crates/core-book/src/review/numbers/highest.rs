//! The highest point of the year.

use std::collections::HashSet;

use core_stats::RecordKind;
use time::Date;

use super::super::german::height;
use super::super::{Best, Named, Outline, Place, PlaceKind, ReviewInput, ReviewTour, Standing};
use super::Recorded;
use crate::texts::day_and_month;

/// A peak was reached if a tour came so near to its height, in metres.
const BELOW_PEAK_M: f64 = 60.0;

/// A peak with its day and height.
pub(super) type Peak<'a> = (Date, &'a str, f64);

/// The peaks of all days in the book, but of those on which perhaps a car got there.
pub(super) fn reached<'a>(
    input: &ReviewInput,
    outline: &Outline,
    named: &'a Named,
) -> Vec<Peak<'a>> {
    let days = |ticked: bool| -> HashSet<Date> {
        let all = outline.chapters.iter().flat_map(|chapter| {
            let days = chapter.days.iter();
            days.map(|day| (day.date, chapter.ticked && day.ticked))
        });
        all.filter(|(_, is)| *is == ticked)
            .map(|(day, _)| day)
            .collect()
    };
    let (ticked, unticked) = (days(true), days(false));
    let by_car = |day: &Date| {
        let tours = input.tours.iter();
        let mut doubtful = tours.filter(|tour| tour.standing != Standing::Counts);
        doubtful.any(|tour| (tour.start.date()..=tour.end.date()).contains(day))
    };
    let in_it = |day: &Date| (ticked.contains(day) || !unticked.contains(day)) && !by_car(day);
    let days = named.days.iter().filter(|(day, _)| in_it(day));
    peaks(days).collect()
}

fn peaks<'a>(days: impl Iterator<Item = &'a (Date, Vec<Place>)>) -> impl Iterator<Item = Peak<'a>> {
    let places = days.flat_map(|(day, places)| places.iter().map(|place| (*day, place)));
    let peaks = places.filter(|(_, place)| place.kind == PlaceKind::Peak);
    peaks.filter_map(|(day, peak)| Some((day, peak.name.as_str(), f64::from(peak.ele?))))
}

/// The greatest height of all tours, or a peak that was reached without a recording. A
/// tour on a peak has the height of that, so that no strip tells of a higher one.
pub(super) fn highest_point(recorded: &Recorded, named: &Named, peaks: &[Peak]) -> Option<Best> {
    let of_tour = |tour: &&ReviewTour| {
        let alone = Recorded {
            tours: vec![*tour],
            flights: Vec::new(),
        };
        let records = alone.of_tours().records;
        let mut records = records.iter();
        let highest = records.find(|record| record.kind == RecordKind::HighestPoint)?;
        let peak = peak_of(tour, highest.value, named);
        let peak = peak.map(|(day, name, metres)| (metres, day, Some(name)));
        Some(peak.unwrap_or((highest.value, tour.start.date(), None)))
    };
    let all = recorded.tours.iter().filter_map(of_tour);
    let peaks = peaks.iter();
    let all = all.chain(peaks.map(|(day, name, metres)| (*metres, *day, Some(*name))));
    // Of equal ones the first day.
    let (metres, day, name) = all.max_by(|a, b| a.0.total_cmp(&b.0).then(b.1.cmp(&a.1)))?;
    let day = day_and_month(day);
    Some(Best {
        value: height(metres)?,
        date: name.map_or(day.clone(), |name| format!("{day}, {name}")),
    })
}

/// The highest peak on the days of a tour that its highest point can have been on, with
/// its day and height.
fn peak_of<'a>(tour: &ReviewTour, highest: f64, named: &'a Named) -> Option<Peak<'a>> {
    let days = tour.start.date()..=tour.end.date();
    let peaks = peaks(named.days.iter().filter(|(day, _)| days.contains(day)));
    // Rounded, as both are printed.
    let highest = highest.round();
    let near = highest..=highest + BELOW_PEAK_M;
    let peaks = peaks.filter(|(.., metres)| near.contains(metres));
    peaks.max_by(|(.., a), (.., b)| a.total_cmp(b))
}
