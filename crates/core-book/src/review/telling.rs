//! What a chapter is told from: what was done on its days, and the values of that.

use std::collections::{BTreeSet, HashMap};

use core_stats::{Before, Metric, Query, Sums, TourStatistics, flight_statistics, tour_statistics};
use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::home::{home, is_away, metres};
use super::nouns::{Noun, of_day, of_tour};
use super::pieces::day_of;
use super::sights::Sights;
use super::words::usable;
use super::{
    Chapter, ChapterKind, DayKind, OutlineDay, Place, PlaceKind, ReviewFlight, ReviewInput,
    ReviewKind, ReviewPhoto, ReviewTour, Standing,
};

mod highest;
#[cfg(test)]
pub(super) mod testing;
mod towns;

pub(super) use towns::Towns;

/// The most of a chapter is one of at least so many days, and not of a flat land.
const DAYS_OF_MOST: usize = 3;
const MUCH_ASCENT_M: f64 = 300.0;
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
    sights: Sights,
    /// Whether values are told; a book for the family has none.
    has_values: bool,
}

impl<'a> Things<'a> {
    pub fn of(input: &'a ReviewInput, kind: ReviewKind) -> Self {
        Things {
            tours: input.tours.iter().map(|tour| (tour.id, tour)).collect(),
            flights: input.flights.iter().map(|f| (f.values.id, f)).collect(),
            photos: input.photos.iter().map(|p| (p.offer.id, p)).collect(),
            home: home(input),
            sights: Sights::of(&input.photos),
            has_values: kind != ReviewKind::Family,
        }
    }
}

/// A chapter without what is not ticked or left out.
pub(super) struct Telling<'a> {
    pub kind: ChapterKind,
    pub keywords: &'a str,
    pub days: Vec<TellingDay<'a>>,
    pub sights: &'a Sights,
    pub has_values: bool,
    /// Whether every tour of its days counts.
    all_count: bool,
}

pub(super) struct TellingDay<'a> {
    pub date: Date,
    pub what: DayKind,
    /// Those that begin on it.
    pub tours: Vec<&'a ReviewTour>,
    pub flights: Vec<&'a ReviewFlight>,
    /// Without towns, and without peaks and passes if it was perhaps a car that got there.
    pub places: Vec<&'a Place>,
    pub towns: Towns<'a>,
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

impl<'a> Telling<'a> {
    /// `places` are those of the days of the chapter, as [`Named`](super::Named) has them.
    pub fn of(
        chapter: &'a Chapter,
        places: &'a [(Date, Vec<Place>)],
        things: &'a Things<'a>,
    ) -> Self {
        let mut days: Vec<TellingDay> = Vec::new();
        // Also those of days without a tick.
        let all = chapter.days.iter().flat_map(|day| &day.tours);
        let all: Vec<&ReviewTour> = all.filter_map(|id| things.tours.get(id).copied()).collect();
        for (i, day) in chapter.days.iter().enumerate().filter(|(_, d)| d.ticked) {
            let places = places.get(i).filter(|(date, _)| *date == day.date);
            let places = places.map_or(&[][..], |(_, places)| places);
            let mut before = days.iter().flat_map(|before| &before.tours);
            let goes_on = before.find(|tour| last_day(tour) >= day.date).copied();
            let on_it = |tour: &&ReviewTour| {
                (tour.start.date()..=last_day(tour)).contains(&day.date)
                    || day.tours.contains(&tour.id)
            };
            let mut on_it: Vec<&ReviewTour> = all.iter().copied().filter(on_it).collect();
            let counts = on_it.iter().all(|tour| tour.standing == Standing::Counts);
            on_it.retain(|tour| tour.standing != Standing::LeftOut);
            days.extend(TellingDay::of(
                day,
                (places, counts),
                goes_on,
                &on_it,
                things,
            ));
        }
        let ticked = chapter.days.iter().filter(|day| day.ticked);
        let mut tours = ticked.flat_map(|day| &day.tours);
        let counts = |id| {
            things
                .tours
                .get(id)
                .is_none_or(|t| t.standing == Standing::Counts)
        };
        Telling {
            all_count: tours.all(counts),
            kind: chapter.kind,
            keywords: &chapter.keywords,
            days,
            sights: &things.sights,
            has_values: things.has_values,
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
            let days = std::iter::successors(Some(tour.start.date()), |day| day.next_day());
            dates.extend(days.take_while(|day| *day <= last_day(tour)));
        }
        dates
    }

    /// What each of [`dates`](Self::dates) is called by.
    pub fn kinds(&self) -> Vec<DayKind> {
        let tours = self.tours();
        let kind = |date: Date| {
            let day = self.days.iter().find(|day| day.date == date);
            let on_it = |tour: &&&ReviewTour| (tour.start.date()..=last_day(tour)).contains(&date);
            let tour = || tours.iter().find(on_it);
            day.map(|day| day.what)
                .or_else(|| Some(DayKind::Tour(tour()?.activity)))
        };
        self.dates().into_iter().filter_map(kind).collect()
    }

    /// The first day and the last; `None` if there is nothing to tell.
    pub fn period(&self) -> Option<(Date, Date)> {
        let (first, last) = (self.days.first()?.date, self.days.last()?.date);
        let ends = self.tours().into_iter().map(last_day);
        Some((first, ends.fold(last, Date::max)))
    }

    /// Whether it is all on a single tour of several days.
    pub fn is_one_tour(&self) -> bool {
        let days = |tour: &ReviewTour| Some((tour.start.date(), last_day(tour)));
        matches!(self.tours()[..], [tour] if is_long(tour) && days(tour) == self.period())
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
        if !self.has_values {
            return None;
        }
        let sums = statistics(&self.tours()).sums;
        let share = match self.days.iter().all(TellingDay::is_known) {
            true if self.days.iter().all(|day| day.flights.is_empty()) => Share::All,
            true => Share::Tours,
            false => Share::Part,
        };
        (sums.tours > 0).then_some((sums, share))
    }

    /// The days with the longest way and with the most ascent, by their number. `None` for
    /// two alike, if one day is not known, and beside a tour of several days: which of them
    /// had it, nobody knows.
    pub fn most(&self) -> (Option<usize>, Option<usize>) {
        let days = self.days.iter().enumerate();
        let sums: Vec<_> = days
            .filter_map(|(at, day)| Some((at, day.sums()?)))
            .collect();
        let long = self.tours().into_iter().any(is_long);
        let known = self.all_count && self.days.iter().all(TellingDay::is_known);
        let flown = !self.flights().is_empty();
        if !self.has_values || long || !known || flown || sums.len() < DAYS_OF_MOST {
            return (None, None);
        }
        let most = |value: fn(&Sums) -> f64, least: f64| {
            let most = sums.iter().map(|(_, s)| value(s)).fold(least, f64::max);
            let mut those = sums.iter().filter(|(_, s)| value(s) == most);
            let (at, _) = those.next().filter(|_| most > least)?;
            those.next().is_none().then_some(*at)
        };
        (
            most(|sums| sums.distance_m, 0.0),
            most(|sums| sums.ascent_m, MUCH_ASCENT_M),
        )
    }

    /// How long all flights took together, if that is known of each.
    pub fn in_the_air(&self) -> Option<u64> {
        in_the_air(&self.flights()).filter(|_| self.has_values)
    }
}

impl<'a> TellingDay<'a> {
    /// `None` if all that was done on it is left out.
    /// `goes_on` is a tour of a day before that does, `on_it` are all tours of that day. Only
    /// if all of them count, which goes with the `places`, is it known who was up on a peak.
    fn of(
        day: &OutlineDay,
        (places, all_count): (&'a [Place], bool),
        goes_on: Option<&ReviewTour>,
        on_it: &[&ReviewTour],
        things: &Things<'a>,
    ) -> Option<Self> {
        let tours = day.tours.iter().filter_map(|id| things.tours.get(id));
        let mut tours: Vec<&ReviewTour> = tours.copied().collect();
        let left_out = tours.iter().filter(|t| t.standing == Standing::LeftOut);
        let left_out: Vec<Activity> = left_out.map(|tour| tour.activity).collect();
        tours.retain(|tour| tour.standing != Standing::LeftOut);
        let flights = day.flights.iter().filter_map(|id| things.flights.get(id));
        let photos = day.photos.iter().filter_map(|id| things.photos.get(id));
        let all_photos: Vec<&ReviewPhoto> = photos.copied().collect();
        let away = |photo: &&ReviewPhoto| photo.place.is_none_or(|at| is_away(things.home, at));
        let photos: Vec<&ReviewPhoto> = all_photos.iter().copied().filter(away).collect();
        let (towns, mut places): (Vec<&Place>, Vec<&Place>) = places
            .iter()
            .partition(|place| place.kind == PlaceKind::Town);
        if !all_count {
            let high = [PlaceKind::Peak, PlaceKind::Pass];
            places.retain(|place| !high.contains(&place.kind));
        }
        // What was left out does not name the day.
        let others = tours
            .iter()
            .copied()
            .chain(goes_on)
            .map(|tour| tour.activity);
        let others: Vec<Activity> = others.collect();
        let what = match day.what {
            DayKind::Tour(of) if left_out.contains(&of) && !others.contains(&of) => {
                match (&tours[..], &day.flights[..]) {
                    ([], [_, ..]) => DayKind::Flight,
                    _ => others.first().map_or(day.what, |of| DayKind::Tour(*of)),
                }
            }
            what => what,
        };
        let only_left_out = !left_out.is_empty() && tours.is_empty();
        let flights: Vec<&ReviewFlight> = flights.copied().collect();
        let towns = match what {
            DayKind::Tour(_) => Towns::of_tours(&towns, on_it, &photos, !places.is_empty()),
            DayKind::Flight => Towns::of_flights(&towns, &flights, &photos),
            // Each of its towns was on the way.
            DayKind::Away | DayKind::Home => Towns::at(towns.first().copied()),
            _ => Towns::of_photos(&towns, &all_photos),
        };
        let day = TellingDay {
            date: day.date,
            what,
            towns,
            tours,
            flights,
            places,
            photos: photos.into_iter().filter(|photo| usable(photo)).collect(),
            goes_on: goes_on.is_some(),
        };
        let nothing = only_left_out && day.flights.is_empty() && !day.goes_on && !day.is_guessed();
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

/// How many seconds flights took together.
fn in_the_air(flights: &[&ReviewFlight]) -> Option<u64> {
    let values: Vec<_> = flights.iter().map(|flight| flight.values.clone()).collect();
    let before = Before {
        flights: 0,
        minutes: None,
    };
    let sums = flight_statistics(&values, before, &ALL).sums;
    (!values.is_empty() && !sums.at_least).then_some(sums.seconds)
}

/// The last day of a tour: the first one, but for one of more than a day.
pub(super) fn last_day(tour: &ReviewTour) -> Date {
    day_of(tour.start, tour.end, tour.end)
}

pub(super) fn is_long(tour: &ReviewTour) -> bool {
    last_day(tour) > tour.start.date()
}
