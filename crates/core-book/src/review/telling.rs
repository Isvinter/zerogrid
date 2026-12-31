//! What a chapter is told from: what was done on its days, and the values of that.

use std::collections::{BTreeSet, HashMap};

use core_stats::{
    Before, FlightRecordKind, Metric, Query, RecordKind, Sums, TourStatistics, flight_statistics,
    tour_statistics,
};
use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::along::highest;
use super::figures::thousands;
use super::home::{home, is_away, metres};
use super::nouns::{Noun, of_day, of_tour};
use super::words::usable;
use super::{
    Chapter, ChapterKind, DayKind, OutlineDay, Place, PlaceKind, ReviewFlight, ReviewInput,
    ReviewPhoto, ReviewTour, Standing,
};
use crate::write::{one_line, without_marks};

#[cfg(test)]
pub(super) mod testing;

/// A tour that took longer has more days than the one it began on.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// How near the highest point of a recording has to be to what it is called by.
const HIGHEST_M: f64 = 150.0;
/// And how far its height may be off.
const HEIGHT_OFF_M: f64 = 60.0;
/// Everything there is: which tours count is chosen before.
const ALL: Query = Query {
    period: None,
    previous: None,
    bars: Vec::new(),
    metric: Metric::Distance,
};

/// What there is, by id.
pub(super) struct Things<'a> {
    tours: HashMap<Uuid, &'a ReviewTour>,
    flights: HashMap<Uuid, &'a ReviewFlight>,
    photos: HashMap<Uuid, &'a ReviewPhoto>,
    home: Option<[f64; 2]>,
}

impl<'a> Things<'a> {
    pub fn of(input: &'a ReviewInput) -> Self {
        Things {
            tours: input.tours.iter().map(|tour| (tour.id, tour)).collect(),
            flights: input.flights.iter().map(|f| (f.values.id, f)).collect(),
            photos: input.photos.iter().map(|p| (p.offer.id, p)).collect(),
            home: home(input),
        }
    }
}

/// A chapter without what is not ticked or left out.
pub(super) struct Telling<'a> {
    pub kind: ChapterKind,
    pub keywords: &'a str,
    pub days: Vec<TellingDay<'a>>,
}

pub(super) struct TellingDay<'a> {
    pub date: Date,
    what: DayKind,
    /// Those that begin on it.
    pub tours: Vec<&'a ReviewTour>,
    pub flights: Vec<&'a ReviewFlight>,
    pub places: &'a [Place],
    /// Of use on a page, and not known to be taken near home.
    pub photos: Vec<&'a ReviewPhoto>,
    /// Whether a tour of a day before goes on.
    pub goes_on: bool,
}

/// How much of what was done the sums of the tours are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Share {
    All,
    /// There are flights besides.
    Tours,
    /// Not everything was recorded, or not everything counts.
    Part,
}

pub(super) struct Highest<'a> {
    pub name: Option<&'a str>,
    pub ele: i32,
    /// Whether nobody can have been higher.
    pub sure: bool,
}

impl Highest<'_> {
    /// "Höchster Punkt: Beispielspitze, 2.104 m"
    pub fn told(&self) -> String {
        let known = if self.sure { "" } else { "bekannter " };
        let name = self.name.map(|name| one_line(&without_marks(name)) + ", ");
        let ele = thousands(self.ele.into());
        format!("Höchster {known}Punkt: {}{ele} m", name.unwrap_or_default())
    }
}

impl<'a> Telling<'a> {
    /// `places` are those of the days of the chapter, as [`Named`](super::Named) has them.
    pub fn of(chapter: &'a Chapter, places: &'a [(Date, Vec<Place>)], things: &Things<'a>) -> Self {
        let mut days: Vec<TellingDay> = Vec::new();
        for (i, day) in chapter.days.iter().enumerate().filter(|(_, d)| d.ticked) {
            let places = places.get(i).filter(|(date, _)| *date == day.date);
            let places = places.map_or(&[][..], |(_, places)| places);
            let goes_on = days.iter().flat_map(|before| &before.tours);
            let goes_on = goes_on.into_iter().any(|t| t.end.date() >= day.date);
            days.extend(TellingDay::of(day, places, goes_on, things));
        }
        Telling {
            kind: chapter.kind,
            keywords: &chapter.keywords,
            days,
        }
    }

    pub fn tours(&self) -> Vec<&'a ReviewTour> {
        self.days.iter().flat_map(|d| d.tours.clone()).collect()
    }

    pub fn flights(&self) -> Vec<&'a ReviewFlight> {
        self.days.iter().flat_map(|d| d.flights.clone()).collect()
    }

    /// The days it took, also those of a long tour that have no photos.
    pub fn dates(&self) -> BTreeSet<Date> {
        let mut dates: BTreeSet<Date> = self.days.iter().map(|day| day.date).collect();
        for tour in self.tours() {
            if tour.end.0.saturating_sub(tour.start.0) > DAY_MS {
                let days = std::iter::successors(Some(tour.start.date()), |day| day.next_day());
                dates.extend(days.take_while(|day| *day <= tour.end.date()));
            }
        }
        dates
    }

    /// The first day and the last; `None` if there is nothing to tell.
    pub fn period(&self) -> Option<(Date, Date)> {
        let (first, last) = (self.days.first()?.date, self.days.last()?.date);
        let ends = self.tours().into_iter().map(|tour| tour.end.date());
        Some((first, ends.fold(last, Date::max)))
    }

    /// What was done, and how often.
    pub fn done(&self) -> Vec<(Noun, usize)> {
        let mut all: Vec<(Noun, usize)> = Vec::new();
        for (noun, n) in self.days.iter().flat_map(TellingDay::done) {
            add(&mut all, noun, n);
        }
        all
    }

    /// The sums of the tours that count, and what they are the sums of.
    pub fn sums(&self) -> Option<(Sums, Share)> {
        let sums = statistics(&self.tours()).sums;
        let share = match self.days.iter().all(TellingDay::is_known) {
            true if self.days.iter().all(|day| day.flights.is_empty()) => Share::All,
            true => Share::Tours,
            false => Share::Part,
        };
        (sums.tours > 0).then_some((sums, share))
    }

    /// The highest point, if a recording has one. Not beside a flight: that was higher.
    pub fn highest(&self) -> Option<Highest<'a>> {
        let tours = self.tours();
        if !self.flights().is_empty() || tours.iter().any(|t| t.activity == Activity::Flight) {
            return None;
        }
        let mut records = statistics(&tours).records.into_iter();
        let record = records.find(|r| r.kind == RecordKind::HighestPoint)?;
        let places = self.days.iter().flat_map(|day| day.places);
        let places = places.filter(|p| matches!(p.kind, PlaceKind::Peak | PlaceKind::Pass));
        let places: Vec<(&Place, i32)> = places.filter_map(|p| Some((p, p.ele?))).collect();

        let tour = tours.iter().find(|tour| tour.id == record.tour)?;
        let top = highest(&tour.line).map(|point| point.at);
        let away = |place: &Place| top.map_or(f64::INFINITY, |top| metres(top, place.at));
        let off = |ele: i32| (f64::from(ele) - record.value).abs();
        let there = places.iter();
        let there = there.filter(|(p, ele)| away(p) <= HIGHEST_M && off(*ele) <= HEIGHT_OFF_M);
        let there = there.min_by(|a, b| away(a.0).total_cmp(&away(b.0)));
        let recorded = there.map_or((None, record.value.round() as i32), |(place, ele)| {
            (Some(&*place.name), *ele)
        });
        // On another day somebody may have stood higher.
        let known = places.iter().map(|(place, ele)| (Some(&*place.name), *ele));
        let (name, ele) = known.fold(recorded, |most, one| match one.1 > most.1 {
            true => one,
            false => most,
        });
        let sure = self.days.iter().all(TellingDay::is_known);
        Some(Highest { name, ele, sure })
    }
}

impl<'a> TellingDay<'a> {
    /// `None` if all that was done on it is left out.
    fn of(
        day: &OutlineDay,
        places: &'a [Place],
        goes_on: bool,
        things: &Things<'a>,
    ) -> Option<Self> {
        let tours = day.tours.iter().filter_map(|id| things.tours.get(id));
        let mut tours: Vec<&ReviewTour> = tours.copied().collect();
        let listed = tours.len();
        tours.retain(|tour| tour.standing != Standing::LeftOut);
        let flights = day.flights.iter().filter_map(|id| things.flights.get(id));
        let photos = day.photos.iter().filter_map(|id| things.photos.get(id));
        let away = |photo: &ReviewPhoto| photo.place.is_none_or(|at| is_away(things.home, at));
        let photos = photos.filter(|photo| usable(photo) && away(photo));
        let left_out = listed > tours.len() && tours.is_empty();
        let day = TellingDay {
            date: day.date,
            what: day.what,
            tours,
            flights: flights.copied().collect(),
            places,
            photos: photos.copied().collect(),
            goes_on,
        };
        let nothing = left_out && day.flights.is_empty() && !goes_on && !day.is_guessed();
        (!nothing).then_some(day)
    }

    /// Whether photos tell of something besides the recordings.
    fn is_guessed(&self) -> bool {
        !matches!(self.what, DayKind::Tour(_) | DayKind::Flight)
    }

    /// Whether the values of all that was done on it are known.
    fn is_known(&self) -> bool {
        let recorded = self.goes_on || !self.tours.is_empty() || !self.flights.is_empty();
        recorded && !self.is_guessed() && (self.tours.is_empty() || self.sums().is_some())
    }

    pub fn what(&self) -> DayKind {
        self.what
    }

    /// What was done on it, and how often.
    pub fn done(&self) -> Vec<(Noun, usize)> {
        let mut all = Vec::new();
        let recorded = self.goes_on || !self.tours.is_empty() || !self.flights.is_empty();
        if self.is_guessed() || !recorded {
            all.extend(of_day(self.what).map(|noun| (noun, 1)));
        }
        for tour in &self.tours {
            add(&mut all, of_tour(tour.activity), 1);
        }
        if !self.flights.is_empty() {
            add(&mut all, of_tour(Activity::Flight), self.flights.len());
        }
        all
    }

    /// The sums of its tours, if all of them count.
    pub fn sums(&self) -> Option<Sums> {
        let sums = statistics(&self.tours).sums;
        let all = usize::try_from(sums.tours) == Ok(self.tours.len());
        (all && !self.tours.is_empty()).then_some(sums)
    }
}

fn add(all: &mut Vec<(Noun, usize)>, noun: Noun, n: usize) {
    match all.iter_mut().find(|(known, _)| *known == noun) {
        Some((_, times)) => *times += n,
        None => all.push((noun, n)),
    }
}

/// Of the tours that count. No number is added up anywhere else.
fn statistics(tours: &[&ReviewTour]) -> TourStatistics {
    let counts = tours.iter().filter(|t| t.standing == Standing::Counts);
    let values: Vec<_> = counts.map(|tour| tour.values.clone()).collect();
    tour_statistics(&values, &ALL)
}

/// How many seconds flights took together, and how high the highest went; `None` where it
/// is not known of each.
pub(super) fn in_the_air(flights: &[&ReviewFlight]) -> (Option<u64>, Option<f64>) {
    let values: Vec<_> = flights.iter().map(|flight| flight.values.clone()).collect();
    let before = Before {
        flights: 0,
        minutes: None,
    };
    let statistics = flight_statistics(&values, before, &ALL);
    let all_high = values.iter().all(|flight| flight.max_altitude_m.is_some());
    let mut records = statistics.records.into_iter();
    let altitude = records.find(|r| r.kind == FlightRecordKind::Altitude);
    let sums = statistics.sums;
    (
        (!values.is_empty() && !sums.at_least).then_some(sums.seconds),
        altitude.filter(|_| all_high).map(|record| record.value),
    )
}
