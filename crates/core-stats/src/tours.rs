//! Statistics of tours, from the stored values of their sections.

use core_track::{Activity, SectionValues, round_kcal};
use std::fmt;

use serde::Serialize;
use uuid::Uuid;

use crate::milestones::{
    ASCENT_STEPS_M, DISTANCE_STEPS_M, Ladder, Milestone, SPORT_DISTANCE_STEPS_M,
};
use crate::query::{Metric, Query, Span};

/// One tour with the values of its sections.
#[derive(Debug, Clone, PartialEq)]
pub struct TourInput {
    pub id: Uuid,
    pub name: Option<String>,
    pub sections: Vec<SectionValues>,
    /// Net energy in kcal of each section, in the order of `sections`; a
    /// missing entry counts as `None`. Not rounded.
    pub energy_kcal: Vec<Option<f64>>,
}

/// Sums over a period.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Sums {
    pub distance_m: f64,
    pub ascent_m: f64,
    pub descent_m: f64,
    pub moving_s: f64,
    /// Pause of the moving sections plus the whole time of the rests.
    pub pause_s: f64,
    pub tours: u32,
    /// Net energy in kcal, rounded; `None` if no counted section has a value.
    pub energy_kcal: Option<f64>,
    /// Counted tours with a sound non-rest section without an energy value.
    pub energy_missing: u32,
}

/// Without the energy fields: kcal values stay out of logs.
impl fmt::Debug for Sums {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Sums")
            .field("distance_m", &self.distance_m)
            .field("ascent_m", &self.ascent_m)
            .field("descent_m", &self.descent_m)
            .field("moving_s", &self.moving_s)
            .field("pause_s", &self.pause_s)
            .field("tours", &self.tours)
            .finish_non_exhaustive()
    }
}

/// Sums of one sport in the period.
#[derive(Clone, PartialEq, Serialize)]
pub struct SportRow {
    pub activity: Activity,
    pub distance_m: f64,
    pub ascent_m: f64,
    pub descent_m: f64,
    pub moving_s: f64,
    /// Net energy in kcal, rounded; `None` without a value.
    pub energy_kcal: Option<f64>,
}

/// Without the energy field: kcal values stay out of logs.
impl fmt::Debug for SportRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SportRow")
            .field("activity", &self.activity)
            .field("distance_m", &self.distance_m)
            .field("ascent_m", &self.ascent_m)
            .field("descent_m", &self.descent_m)
            .field("moving_s", &self.moving_s)
            .finish_non_exhaustive()
    }
}

/// Values of one bar.
#[derive(Clone, Default, PartialEq, Serialize)]
pub struct Bar {
    pub moving_s: f64,
    pub distance_m: f64,
    pub ascent_m: f64,
    /// Net energy in kcal, rounded; 0 without a value.
    pub energy_kcal: f64,
}

/// Without the energy field: kcal values stay out of logs.
impl fmt::Debug for Bar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Bar")
            .field("moving_s", &self.moving_s)
            .field("distance_m", &self.distance_m)
            .field("ascent_m", &self.ascent_m)
            .finish_non_exhaustive()
    }
}

/// Kind of personal record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordKind {
    /// Distance, in metres.
    LongestTour,
    /// Ascent, in metres.
    MostAscent,
    /// Time in motion, in seconds.
    LongestMoving,
    /// Highest elevation, in metres.
    HighestPoint,
    /// Top speed, in metres per second.
    TopSpeed,
}

/// A personal record and the tour that holds it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Record {
    pub kind: RecordKind,
    /// `None` for a record over the whole tour.
    pub activity: Option<Activity>,
    pub value: f64,
    pub tour: Uuid,
    pub name: Option<String>,
}

/// Everything the tours page shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TourStatistics {
    pub sums: Sums,
    pub previous: Option<Sums>,
    pub sports: Vec<SportRow>,
    pub bars: Vec<Bar>,
    pub records: Vec<Record>,
    pub milestones: Vec<Milestone>,
}

/// The statistics of `tours` for `query`. Records and milestones always
/// cover everything.
///
/// A section counts in the span its start lies in. Sections that are not
/// [`SectionValues::is_sound`] count nowhere; sections without a usable time
/// (no start or a start `<= 0`) count only without a period, in records and
/// in milestones. Rests add their whole time to the pause and nothing else.
pub fn tour_statistics(tours: &[TourInput], query: &Query) -> TourStatistics {
    let tours: Vec<Tour> = tours.iter().map(Tour::new).collect();
    TourStatistics {
        sums: sums(&tours, query.period.as_ref()),
        previous: query.previous.as_ref().map(|p| sums(&tours, Some(p))),
        sports: sports(&tours, query.period.as_ref(), query.metric),
        bars: query.bars.iter().map(|b| bar(&tours, b)).collect(),
        records: records(&tours),
        milestones: milestones(&tours),
    }
}

/// A tour reduced to its sound sections.
struct Tour<'a> {
    input: &'a TourInput,
    sections: Vec<Section<'a>>,
    /// The earliest usable start of its sections.
    begin: Option<i64>,
}

struct Section<'a> {
    values: &'a SectionValues,
    /// The start, if usable.
    time: Option<i64>,
    /// Net energy in kcal, by the index in `TourInput::sections`.
    energy: Option<f64>,
}

impl<'a> Tour<'a> {
    fn new(input: &'a TourInput) -> Self {
        let sections: Vec<Section> = input
            .sections
            .iter()
            .enumerate()
            .filter(|(_, s)| s.is_sound())
            .map(|(i, values)| Section {
                values,
                time: values.start_ms.filter(|&t| t > 0),
                energy: input.energy_kcal.get(i).copied().flatten(),
            })
            .collect();
        let begin = sections.iter().filter_map(|s| s.time).min();
        Tour {
            input,
            sections,
            begin,
        }
    }

    /// Its non-rest sections, of `activity` if given.
    fn moving(&self, activity: Option<Activity>) -> impl Iterator<Item = &Section<'a>> {
        self.sections
            .iter()
            .filter(move |s| !s.values.rest && activity.is_none_or(|a| s.values.activity == a))
    }
}

/// Whether a time counts in `period`; `None` is "Gesamt", where all count.
fn counts_in(period: Option<&Span>, time: Option<i64>) -> bool {
    match period {
        None => true,
        Some(span) => time.is_some_and(|t| span.contains(t)),
    }
}

fn sums(tours: &[Tour], period: Option<&Span>) -> Sums {
    let mut sums = Sums::default();
    let mut energy: Option<f64> = None;
    for tour in tours {
        if !tour.sections.is_empty() && counts_in(period, tour.begin) {
            sums.tours += 1;
            if tour.moving(None).any(|s| s.energy.is_none()) {
                sums.energy_missing += 1;
            }
        }
        for s in tour.sections.iter().filter(|s| counts_in(period, s.time)) {
            let v = s.values;
            if v.rest {
                sums.pause_s += v.total_time_s;
            } else {
                sums.distance_m += v.distance_m;
                sums.ascent_m += v.ascent();
                sums.descent_m += v.descent();
                sums.moving_s += v.moving_time_s;
                sums.pause_s += v.pause_s();
                if let Some(kcal) = s.energy {
                    *energy.get_or_insert(0.0) += kcal;
                }
            }
        }
    }
    sums.energy_kcal = energy.map(round_kcal);
    sums
}

fn bar(tours: &[Tour], span: &Span) -> Bar {
    let mut bar = Bar::default();
    for s in tours.iter().flat_map(|t| t.moving(None)) {
        if counts_in(Some(span), s.time) {
            bar.moving_s += s.values.moving_time_s;
            bar.distance_m += s.values.distance_m;
            bar.ascent_m += s.values.ascent();
            bar.energy_kcal += s.energy.unwrap_or(0.0);
        }
    }
    bar.energy_kcal = round_kcal(bar.energy_kcal);
    bar
}

fn sports(tours: &[Tour], period: Option<&Span>, metric: Metric) -> Vec<SportRow> {
    // The energy stays unrounded until the rows are ordered.
    let mut rows: Vec<(SportRow, Option<f64>)> = Activity::TOURS
        .into_iter()
        .map(|activity| {
            let mut energy: Option<f64> = None;
            let mut row = SportRow {
                activity,
                distance_m: 0.0,
                ascent_m: 0.0,
                descent_m: 0.0,
                moving_s: 0.0,
                energy_kcal: None,
            };
            for s in tours.iter().flat_map(|t| t.moving(Some(activity))) {
                if counts_in(period, s.time) {
                    row.distance_m += s.values.distance_m;
                    row.ascent_m += s.values.ascent();
                    row.descent_m += s.values.descent();
                    row.moving_s += s.values.moving_time_s;
                    if let Some(kcal) = s.energy {
                        *energy.get_or_insert(0.0) += kcal;
                    }
                }
            }
            (row, energy)
        })
        .filter(|(r, _)| {
            r.distance_m > 0.0 || r.ascent_m > 0.0 || r.descent_m > 0.0 || r.moving_s > 0.0
        })
        .collect();
    let key = |(r, energy): &(SportRow, Option<f64>)| match metric {
        Metric::Time => r.moving_s,
        Metric::Distance => r.distance_m,
        Metric::Ascent => r.ascent_m,
        Metric::Energy => energy.unwrap_or(0.0),
    };
    // Stable: equal rows keep the order of `Activity::TOURS`.
    rows.sort_by(|a, b| key(b).total_cmp(&key(a)));
    rows.into_iter()
        .map(|(mut row, energy)| {
            row.energy_kcal = energy.map(round_kcal);
            row
        })
        .collect()
}

/// The value of a record kind for one tour, over its non-rest sections of
/// `activity` (all of them if `None`).
fn record_value(tour: &Tour, kind: RecordKind, activity: Option<Activity>) -> f64 {
    let sections = tour.moving(activity).map(|s| s.values);
    match kind {
        RecordKind::LongestTour => sections.map(|v| v.distance_m).sum(),
        RecordKind::MostAscent => sections.map(SectionValues::ascent).sum(),
        RecordKind::LongestMoving => sections.map(|v| v.moving_time_s).sum(),
        RecordKind::HighestPoint => sections.filter_map(|v| v.max_ele_m).fold(0.0, f64::max),
        RecordKind::TopSpeed => sections.map(|v| v.max_speed_mps).fold(0.0, f64::max),
    }
}

/// The best tour for a record: the highest value above 0; on a tie the tour
/// that began earlier (a tour without time counts as earliest), then the
/// smaller id.
fn record(tours: &[Tour], kind: RecordKind, activity: Option<Activity>) -> Option<Record> {
    let mut best: Option<(f64, &Tour)> = None;
    for tour in tours {
        let value = record_value(tour, kind, activity);
        if value <= 0.0 {
            continue;
        }
        let better = match best {
            None => true,
            Some((best_value, best_tour)) => {
                value > best_value
                    || (value == best_value
                        && (tour.begin, tour.input.id) < (best_tour.begin, best_tour.input.id))
            }
        };
        if better {
            best = Some((value, tour));
        }
    }
    best.map(|(value, tour)| Record {
        kind,
        activity,
        value,
        tour: tour.input.id,
        name: tour.input.name.clone(),
    })
}

fn records(tours: &[Tour]) -> Vec<Record> {
    let overall = [
        RecordKind::LongestTour,
        RecordKind::MostAscent,
        RecordKind::LongestMoving,
        RecordKind::HighestPoint,
    ]
    .into_iter()
    .map(|kind| (kind, None));
    let per_sport = Activity::TOURS
        .into_iter()
        .filter(|&a| a != Activity::Other)
        .flat_map(|a| {
            let second = if a == Activity::Longboard {
                RecordKind::TopSpeed
            } else {
                RecordKind::MostAscent
            };
            [(RecordKind::LongestTour, Some(a)), (second, Some(a))]
        });
    overall
        .chain(per_sport)
        .filter_map(|(kind, activity)| record(tours, kind, activity))
        .collect()
}

fn milestones(tours: &[Tour]) -> Vec<Milestone> {
    let entries = |activity: Option<Activity>, amount: fn(&SectionValues) -> f64| {
        tours
            .iter()
            .flat_map(|t| t.moving(activity))
            .map(|s| (s.time, amount(s.values)))
            .collect::<Vec<_>>()
    };
    let distance = |v: &SectionValues| v.distance_m;
    let mut out = vec![
        Milestone::climb(
            Ladder::Ascent,
            &ASCENT_STEPS_M,
            &entries(None, SectionValues::ascent),
        ),
        Milestone::climb(
            Ladder::Distance,
            &DISTANCE_STEPS_M,
            &entries(None, distance),
        ),
    ];
    out.extend(
        Activity::TOURS
            .into_iter()
            .map(|a| {
                Milestone::climb(
                    Ladder::DistanceOf(a),
                    &SPORT_DISTANCE_STEPS_M,
                    &entries(Some(a), distance),
                )
            })
            .filter(|m| m.reached.is_some()),
    );
    out
}
