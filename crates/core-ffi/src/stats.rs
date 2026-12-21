//! The statistics of the tours for the apps: the figures of a period, the
//! bars, the records and the milestones, and the pass that computes the
//! values they are made of.

use std::collections::HashMap;
use std::fmt;

use core_app::{TourStatisticsView, ValuesRefresh};
use core_stats::{Bar, Ladder, Metric, Milestone, Query, Record, RecordKind, Span, SportRow, Sums};
use uuid::Uuid;

use crate::track::started_ms;
use crate::{CoreApp, CoreError};

/// A span of time: `from_ms` inclusive, `to_ms` exclusive; the days are local
/// calendar days "YYYY-MM-DD".
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsSpan {
    pub from_ms: i64,
    pub to_ms: i64,
    pub from_day: String,
    pub to_day: String,
}

/// What the statistics are asked for.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsQuery {
    /// `None` for everything.
    pub period: Option<StatsSpan>,
    pub previous: Option<StatsSpan>,
    /// One bar per span, in this order.
    pub bars: Vec<StatsSpan>,
    /// The order of the sports: "time", "distance", "ascent" or "energy".
    pub metric: String,
}

#[derive(Clone, PartialEq, uniffi::Record)]
pub struct StatsSums {
    pub distance_m: f64,
    pub ascent_m: f64,
    pub descent_m: f64,
    pub moving_s: f64,
    pub pause_s: f64,
    pub tours: u32,
    /// Net energy in kcal, rounded; `None` if no tour has a value.
    pub energy_kcal: Option<f64>,
    /// Tours of the period without an energy value.
    pub energy_missing: u32,
}

/// Without the energy fields: kcal values stay out of logs.
impl fmt::Debug for StatsSums {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatsSums")
            .field("distance_m", &self.distance_m)
            .field("ascent_m", &self.ascent_m)
            .field("descent_m", &self.descent_m)
            .field("moving_s", &self.moving_s)
            .field("pause_s", &self.pause_s)
            .field("tours", &self.tours)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, uniffi::Record)]
pub struct StatsSport {
    pub activity: String,
    pub distance_m: f64,
    pub ascent_m: f64,
    pub descent_m: f64,
    pub moving_s: f64,
    /// Net energy in kcal, rounded; `None` if the sport has no value.
    pub energy_kcal: Option<f64>,
}

/// Without the energy field: kcal values stay out of logs.
impl fmt::Debug for StatsSport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatsSport")
            .field("activity", &self.activity)
            .field("distance_m", &self.distance_m)
            .field("ascent_m", &self.ascent_m)
            .field("descent_m", &self.descent_m)
            .field("moving_s", &self.moving_s)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, PartialEq, uniffi::Record)]
pub struct StatsBar {
    pub moving_s: f64,
    pub distance_m: f64,
    pub ascent_m: f64,
    /// Net energy in kcal, rounded; 0 if nothing is counted.
    pub energy_kcal: f64,
}

/// Without the energy field: kcal values stay out of logs.
impl fmt::Debug for StatsBar {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatsBar")
            .field("moving_s", &self.moving_s)
            .field("distance_m", &self.distance_m)
            .field("ascent_m", &self.ascent_m)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsRecord {
    /// "longest_tour", "most_ascent", "longest_moving", "highest_point" or "top_speed".
    pub kind: String,
    /// The sport of a record per sport; `None` over all.
    pub activity: Option<String>,
    pub value: f64,
    pub tour: String,
    pub name: Option<String>,
    /// Start of the tour, if the list of tours knows it.
    pub started_ms: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct StatsMilestone {
    /// "ascent", "distance" or "distance_of".
    pub ladder: String,
    /// The sport of "distance_of".
    pub activity: Option<String>,
    pub current: f64,
    pub reached: Option<f64>,
    pub reached_at_ms: Option<i64>,
    pub next: Option<f64>,
    pub remaining: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TourStats {
    pub sums: StatsSums,
    pub previous: Option<StatsSums>,
    pub sports: Vec<StatsSport>,
    pub bars: Vec<StatsBar>,
    pub records: Vec<StatsRecord>,
    pub milestones: Vec<StatsMilestone>,
    /// Tours whose values are not computed yet.
    pub waiting: u32,
    /// Start of the first tour of the account, for the bars of "Gesamt".
    pub first_tour_ms: Option<i64>,
    /// Complete body data are there; without them no energy is counted.
    pub body: bool,
}

/// What the pass over the values of the tours did.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ValuesRefreshInfo {
    pub recomputed: u32,
    /// Tours that got the building blocks of the current section rules.
    pub upgraded: u32,
    pub terrain: u32,
    pub waiting: u32,
    pub failed: u32,
}

impl From<StatsSpan> for Span {
    fn from(span: StatsSpan) -> Self {
        Span {
            from_ms: span.from_ms,
            to_ms: span.to_ms,
            from_day: span.from_day,
            to_day: span.to_day,
        }
    }
}

fn metric(name: &str) -> Result<Metric, CoreError> {
    match name {
        "time" => Ok(Metric::Time),
        "distance" => Ok(Metric::Distance),
        "ascent" => Ok(Metric::Ascent),
        "energy" => Ok(Metric::Energy),
        _ => Err(CoreError::Failed {
            code: "unknown_activity".into(),
            message: format!("unknown metric: {name}"),
        }),
    }
}

impl TryFrom<StatsQuery> for Query {
    type Error = CoreError;

    fn try_from(query: StatsQuery) -> Result<Self, CoreError> {
        Ok(Query {
            period: query.period.map(Span::from),
            previous: query.previous.map(Span::from),
            bars: query.bars.into_iter().map(Span::from).collect(),
            metric: metric(&query.metric)?,
        })
    }
}

impl From<&Sums> for StatsSums {
    fn from(sums: &Sums) -> Self {
        StatsSums {
            distance_m: sums.distance_m,
            ascent_m: sums.ascent_m,
            descent_m: sums.descent_m,
            moving_s: sums.moving_s,
            pause_s: sums.pause_s,
            tours: sums.tours,
            energy_kcal: sums.energy_kcal,
            energy_missing: sums.energy_missing,
        }
    }
}

impl From<&SportRow> for StatsSport {
    fn from(row: &SportRow) -> Self {
        StatsSport {
            activity: row.activity.as_str().into(),
            distance_m: row.distance_m,
            ascent_m: row.ascent_m,
            descent_m: row.descent_m,
            moving_s: row.moving_s,
            energy_kcal: row.energy_kcal,
        }
    }
}

impl From<&Bar> for StatsBar {
    fn from(bar: &Bar) -> Self {
        StatsBar {
            moving_s: bar.moving_s,
            distance_m: bar.distance_m,
            ascent_m: bar.ascent_m,
            energy_kcal: bar.energy_kcal,
        }
    }
}

fn record_kind(kind: RecordKind) -> &'static str {
    match kind {
        RecordKind::LongestTour => "longest_tour",
        RecordKind::MostAscent => "most_ascent",
        RecordKind::LongestMoving => "longest_moving",
        RecordKind::HighestPoint => "highest_point",
        RecordKind::TopSpeed => "top_speed",
    }
}

fn stats_record(record: &Record, starts: &HashMap<Uuid, i64>) -> StatsRecord {
    StatsRecord {
        kind: record_kind(record.kind).into(),
        activity: record.activity.map(|a| a.as_str().into()),
        value: record.value,
        tour: record.tour.to_string(),
        name: record.name.clone(),
        started_ms: starts.get(&record.tour).copied(),
    }
}

/// `None` for a ladder of flights, which the statistics of tours do not have.
fn stats_milestone(milestone: &Milestone) -> Option<StatsMilestone> {
    let (ladder, activity) = match milestone.ladder {
        Ladder::Ascent => ("ascent", None),
        Ladder::Distance => ("distance", None),
        Ladder::DistanceOf(activity) => ("distance_of", Some(activity.as_str().to_owned())),
        Ladder::Flights | Ladder::FlightHours => return None,
    };
    Some(StatsMilestone {
        ladder: ladder.into(),
        activity,
        current: milestone.current,
        reached: milestone.reached,
        reached_at_ms: milestone.reached_at_ms,
        next: milestone.next,
        remaining: milestone.remaining,
    })
}

fn tour_stats(
    view: &TourStatisticsView,
    starts: &HashMap<Uuid, i64>,
    first_tour_ms: Option<i64>,
) -> TourStats {
    let stats = &view.statistics;
    TourStats {
        sums: StatsSums::from(&stats.sums),
        previous: stats.previous.as_ref().map(StatsSums::from),
        sports: stats.sports.iter().map(StatsSport::from).collect(),
        bars: stats.bars.iter().map(StatsBar::from).collect(),
        records: stats
            .records
            .iter()
            .map(|r| stats_record(r, starts))
            .collect(),
        milestones: stats
            .milestones
            .iter()
            .filter_map(stats_milestone)
            .collect(),
        waiting: view.waiting,
        first_tour_ms,
        body: view.body,
    }
}

impl From<ValuesRefresh> for ValuesRefreshInfo {
    fn from(done: ValuesRefresh) -> Self {
        ValuesRefreshInfo {
            recomputed: done.recomputed,
            upgraded: done.upgraded,
            terrain: done.terrain,
            waiting: done.waiting,
            failed: done.failed,
        }
    }
}

#[uniffi::export]
impl CoreApp {
    /// The statistics of the account's tours for `query`: sums, sports, bars,
    /// records (always over everything) and milestones.
    pub fn tour_statistics(&self, query: StatsQuery) -> Result<TourStats, CoreError> {
        let query = Query::try_from(query)?;
        let view = self.app.tour_statistics(&query)?;
        let extent = self.app.statistics_extent()?;
        let starts: HashMap<Uuid, i64> = self
            .app
            .list_tracks()?
            .iter()
            .map(|r| (r.id, started_ms(r)))
            .collect();
        Ok(tour_stats(&view, &starts, extent.first_tour_ms))
    }

    /// Brings the stored values of the tours up to date; cheap when nothing
    /// changed. Takes long after an update of the rules or of the maps: call
    /// it off the main thread.
    pub fn refresh_tour_values(&self) -> Result<ValuesRefreshInfo, CoreError> {
        Ok(self.app.refresh_tour_values()?.into())
    }
}

#[cfg(test)]
mod tests {
    use core_app::ValuesRefresh;

    use super::ValuesRefreshInfo;

    #[test]
    fn values_refresh_info_carries_every_count() {
        let info = ValuesRefreshInfo::from(ValuesRefresh {
            recomputed: 1,
            upgraded: 2,
            terrain: 3,
            waiting: 4,
            failed: 5,
        });
        assert_eq!(
            (
                info.recomputed,
                info.upgraded,
                info.terrain,
                info.waiting,
                info.failed
            ),
            (1, 2, 3, 4, 5)
        );
    }
}
