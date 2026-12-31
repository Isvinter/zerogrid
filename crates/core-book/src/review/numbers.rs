//! The year in numbers, and what is left to tell at its end. Every sum and every
//! record comes from the statistics, over whole tours; here they are only worded.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use core_stats::{
    Before, FlightInput, FlightRecordKind, FlightStatistics, Metric, Query, RecordKind, TourInput,
    TourStatistics, flight_statistics, tour_statistics,
};
use core_track::Activity;
use time::{Date, Month};
use uuid::Uuid;

use super::covered::unrecorded_days;
use super::german::{ascent, climb, count, distance, duration, height, kilometres, line};
use super::{
    Best, BetweenBars, ClosingPage, MonthBar, MostLine, Named, NumbersPage, Outline, PlaceKind,
    ReviewFlight, ReviewInput, ReviewTour, SportLine, Standing,
};
use crate::texts::{day_and_month, month_name};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// The numbers of all recordings that count, whether they have pages or not. The photo
/// is for the caller to choose.
pub fn numbers(input: &ReviewInput, outline: &Outline) -> NumbersPage {
    let recorded = Recorded::all(input);
    let (tours, flights) = (recorded.of_tours(), recorded.of_flights());
    let days = recorded.days();
    if days.is_empty() {
        return NumbersPage::default();
    }
    // A day is told once, also if there was more on it than its recording.
    let unrecorded = unrecorded_days(outline, input);
    let figure = |value: Option<String>, what: &str| Some((value?, what.to_owned()));
    let counted = |n: usize, one: &str, many: &str| {
        let told = count(n, one, many)?;
        let (value, what) = told.split_once(' ')?;
        Some((value.to_owned(), what.to_owned()))
    };
    let figures = if recorded.tours.is_empty() {
        vec![
            counted(recorded.flights.len(), "Flug", "Flüge"),
            counted(days.len(), "Flugtag", "Flugtage"),
        ]
    } else {
        vec![
            counted(
                recorded.tours.len(),
                "Tour aufgezeichnet",
                "Touren aufgezeichnet",
            ),
            figure(kilometres(tours.sums.distance_m), "Kilometer aufgezeichnet"),
            figure(climb(tours.sums.ascent_m), "Höhenmeter aufgezeichnet"),
            counted(days.len(), "Tag aufgezeichnet", "Tage aufgezeichnet"),
        ]
    };
    let mut rows = sports(&recorded, &tours);
    rows.extend(row_of_flights(&flights));
    NumbersPage {
        photo: None,
        figures: figures.into_iter().flatten().collect(),
        rows,
        unrecorded: match unrecorded.difference(&days).count() {
            0 => String::new(),
            1 => "Dazu kommt 1 Tag draußen ohne Aufzeichnung.".to_owned(),
            n => format!("Dazu kommen {n} Tage draußen ohne Aufzeichnung."),
        },
    }
}

/// A peak was reached if a tour came so near to its height, in metres.
const BELOW_PEAK_M: f64 = 60.0;

/// The recordings without pages by month, and the most on one tour. The highest point
/// is told as the strip of its day tells it, if it was on a peak in `named`.
pub fn closing(input: &ReviewInput, outline: &Outline, named: &Named) -> ClosingPage {
    let between = Recorded::some(input, &outline.between, &outline.between);
    let (most, others) = records(&Recorded::all(input), named);
    ClosingPage {
        between: bars(&between),
        most,
        others,
    }
}

/// What was recorded on some tours and flights, as "42 km · 1.230 Hm · 1 Flug,
/// 0:48 h"; empty without a value.
pub fn day_values(input: &ReviewInput, tours: &[Uuid], flights: &[Uuid]) -> String {
    let recorded = Recorded::some(input, tours, flights);
    let sums = recorded.of_tours().sums;
    let flights = recorded.count_flights().map(|counted| {
        // Together, as the time is not that of the tours.
        match flown(&recorded.of_flights()) {
            Some(time) => format!("{counted}, {time}"),
            None => counted,
        }
    });
    line([distance(sums.distance_m), ascent(sums.ascent_m), flights])
}

/// The same for a chapter, with how many tours they are.
pub fn chapter_values(input: &ReviewInput, tours: &[Uuid], flights: &[Uuid]) -> String {
    let counted = Recorded::some(input, tours, flights).count_tours();
    let values = day_values(input, tours, flights);
    line([counted, (!values.is_empty()).then_some(values)])
}

/// What counts of the input.
struct Recorded<'a> {
    /// Those the statistics count, that is with a sound section.
    tours: Vec<&'a ReviewTour>,
    flights: Vec<&'a ReviewFlight>,
}

impl<'a> Recorded<'a> {
    fn all(input: &'a ReviewInput) -> Recorded<'a> {
        let counts = |tour: &&ReviewTour| {
            let mut sections = tour.values.sections.iter();
            tour.standing == Standing::Counts && sections.any(|section| section.is_sound())
        };
        Recorded {
            tours: input.tours.iter().filter(counts).collect(),
            flights: input.flights.iter().collect(),
        }
    }

    fn some(input: &'a ReviewInput, tours: &[Uuid], flights: &[Uuid]) -> Recorded<'a> {
        let [tours, flights] = [tours, flights].map(|ids| ids.iter().collect::<HashSet<_>>());
        let mut recorded = Recorded::all(input);
        recorded.tours.retain(|tour| tours.contains(&tour.id));
        recorded
            .flights
            .retain(|flight| flights.contains(&flight.values.id));
        recorded
    }

    fn of_tours(&self) -> TourStatistics {
        let tours: Vec<TourInput> = self.tours.iter().map(|tour| tour.values.clone()).collect();
        tour_statistics(&tours, &everything())
    }

    fn of_flights(&self) -> FlightStatistics {
        let flights = self.flights.iter().map(|flight| flight.values.clone());
        let flights: Vec<FlightInput> = flights.collect();
        let before = Before {
            flights: 0,
            minutes: None,
        };
        flight_statistics(&flights, before, &everything())
    }

    fn count_tours(&self) -> Option<String> {
        count(self.tours.len(), "Tour", "Touren")
    }

    fn count_flights(&self) -> Option<String> {
        count(self.flights.len(), "Flug", "Flüge")
    }

    /// Days with a recording.
    fn days(&self) -> BTreeSet<Date> {
        let mut days: BTreeSet<Date> = self.tours.iter().flat_map(|tour| days_of(tour)).collect();
        days.extend(self.flights.iter().map(|flight| flight.start.date()));
        days
    }
}

/// The days of a tour. It belongs to the day it begins, over midnight as well; only one of
/// more than a day has further ones, those with points.
pub(super) fn days_of(tour: &ReviewTour) -> BTreeSet<Date> {
    let (first, last) = (tour.start.date(), tour.end.date());
    let mut days = BTreeSet::from([first]);
    if tour.end.0.saturating_sub(tour.start.0) > DAY_MS {
        let times = tour.line.iter().filter_map(|point| point.time);
        let dates = times.map(|time| time.date());
        days.extend(dates.filter(|day| (first..=last).contains(day)));
    }
    days
}

/// Whole tours, whatever the period: those of the input are in it.
fn everything() -> Query {
    Query {
        period: None,
        previous: None,
        bars: Vec::new(),
        metric: Metric::Distance,
    }
}

/// What a sport is called in a review.
pub(super) fn sport_name(activity: Activity) -> &'static str {
    match activity {
        Activity::Bike => "Radfahren",
        Activity::Longboard => "Longboard",
        Activity::Mtb => "Mountainbike",
        Activity::Hike => "Wandern",
        Activity::SkiTour => "Skitouren",
        Activity::Other => "Sonstiges",
        Activity::Flight => "Fliegen",
    }
}

/// The sports, the longest way first. A tour of several sports counts for its main one,
/// so another one may have a way but no tour.
fn sports(recorded: &Recorded, tours: &TourStatistics) -> Vec<SportLine> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for tour in &recorded.tours {
        *counts.entry(sport_name(tour.activity)).or_default() += 1;
    }
    let mut rows: Vec<SportLine> = Vec::new();
    for sport in &tours.sports {
        let name = sport_name(sport.activity);
        let line = SportLine {
            name: name.to_owned(),
            count: count(counts.remove(name).unwrap_or(0), "Tour", "Touren").unwrap_or_default(),
            far: distance(sport.distance_m).unwrap_or_default(),
            up: ascent(sport.ascent_m).unwrap_or_default(),
        };
        if [&line.count, &line.far, &line.up]
            .iter()
            .any(|value| !value.is_empty())
        {
            rows.push(line);
        }
    }
    // Those without any value of their sport, so that the tours add up.
    rows.extend(counts.into_iter().map(|(name, n)| SportLine {
        name: name.to_owned(),
        count: count(n, "Tour", "Touren").unwrap_or_default(),
        ..SportLine::default()
    }));
    rows
}

fn row_of_flights(flights: &FlightStatistics) -> Option<SportLine> {
    Some(SportLine {
        name: sport_name(Activity::Flight).to_owned(),
        count: count(flights.sums.flights as usize, "Flug", "Flüge")?,
        far: flown(flights).unwrap_or_default(),
        up: String::new(),
    })
}

/// The time in the air; of some flights it may not be known.
fn flown(flights: &FlightStatistics) -> Option<String> {
    let time = duration(flights.sums.seconds)?;
    Some(match flights.sums.at_least {
        true => format!("über {time}"),
        false => time,
    })
}

/// The way of each month, and all together. `None` if nothing of it counts.
fn bars(between: &Recorded) -> Option<BetweenBars> {
    let sums = between.of_tours().sums;
    let total = line([
        between.count_tours(),
        distance(sums.distance_m),
        between.count_flights(),
    ]);
    if total.is_empty() {
        return None;
    }
    let mut months: BTreeMap<i32, Vec<&ReviewTour>> = BTreeMap::new();
    for tour in &between.tours {
        let date = tour.start.date();
        let month = date.year() * 12 + i32::from(u8::from(date.month())) - 1;
        months.entry(month).or_default().push(tour);
    }
    let ways: BTreeMap<i32, f64> = months
        .into_iter()
        .map(|(month, tours)| {
            let of_month = Recorded {
                tours,
                flights: Vec::new(),
            };
            (month, of_month.of_tours().sums.distance_m)
        })
        .filter(|(_, metres)| distance(*metres).is_some())
        .collect();
    let longest = ways.values().copied().fold(0.0, f64::max);
    let ends = ways.keys().next().zip(ways.keys().next_back());
    let all = ends.map_or(0..0, |(first, last)| *first..last + 1);
    let bar = |month: i32| {
        let metres = ways.get(&month).copied().unwrap_or(0.0);
        let name = Month::try_from(month.rem_euclid(12) as u8 + 1).map_or("", month_name);
        MonthBar {
            name: name.to_owned(),
            value: distance(metres).unwrap_or_default(),
            share: (metres / longest) as f32,
        }
    };
    Some(BetweenBars {
        total,
        months: all.map(bar).collect(),
    })
}

/// The longest tour and the most ascent of each sport; then the highest point and the
/// longest flight.
fn records(recorded: &Recorded, named: &Named) -> (Vec<MostLine>, Vec<(String, Best)>) {
    let tours = recorded.of_tours();
    let best = |kind: RecordKind, activity: Option<Activity>, told: fn(f64) -> Option<String>| {
        let mut records = tours.records.iter();
        let record = records.find(|r| r.kind == kind && r.activity == activity)?;
        let tour = recorded.tours.iter().find(|tour| tour.id == record.tour)?;
        Some(Best {
            value: told(record.value)?,
            date: day_and_month(tour.start.date()),
        })
    };
    let of_sport = |name: &str, activity: Option<Activity>| {
        let line = MostLine {
            name: name.to_owned(),
            far: best(RecordKind::LongestTour, activity, distance),
            up: best(RecordKind::MostAscent, activity, ascent),
        };
        (line.far.is_some() || line.up.is_some()).then_some(line)
    };
    let sports = tours.sports.iter().map(|sport| sport.activity);
    let sports = sports.filter(|activity| *activity != Activity::Other);
    let mut most: Vec<MostLine> = sports
        .filter_map(|activity| of_sport(sport_name(activity), Some(activity)))
        .collect();
    if most.is_empty() {
        // There are no records of tours without a sport.
        most.extend(of_sport("Alle Touren", None));
    }

    let flights = recorded.of_flights();
    let mut records = flights.records.iter();
    let longest = records.find(|record| record.kind == FlightRecordKind::Longest);
    let longest = longest.and_then(|record| {
        let mut all = recorded.flights.iter();
        let flight = all.find(|flight| flight.values.id == record.flight)?;
        Some(Best {
            value: duration(record.value as u64)?,
            date: day_and_month(flight.start.date()),
        })
    });
    let highest = highest_point(recorded, named);
    let others = [("Höchster Punkt", highest), ("Längster Flug", longest)];
    let others = others.into_iter();
    let others = others.filter_map(|(name, best)| Some((name.to_owned(), best?)));
    (most, others.collect())
}

/// The greatest height of all tours. A tour on a peak has that of the peak, so that no
/// strip tells of a higher one.
fn highest_point(recorded: &Recorded, named: &Named) -> Option<Best> {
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
fn peak_of<'a>(tour: &ReviewTour, highest: f64, named: &'a Named) -> Option<(Date, &'a str, f64)> {
    let days = tour.start.date()..=tour.end.date();
    let places = named.days.iter().filter(|(day, _)| days.contains(day));
    let peaks = places.flat_map(|(day, places)| places.iter().map(|place| (*day, place)));
    let peaks = peaks.filter(|(_, place)| place.kind == PlaceKind::Peak);
    // Rounded, as both are printed.
    let highest = highest.round();
    let near = highest..=highest + BELOW_PEAK_M;
    let peaks =
        peaks.filter_map(|(day, peak)| Some((day, peak.name.as_str(), f64::from(peak.ele?))));
    let peaks = peaks.filter(|(.., metres)| near.contains(metres));
    peaks.max_by(|(.., a), (.., b)| a.total_cmp(b))
}

#[cfg(test)]
mod tests;
