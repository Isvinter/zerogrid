//! Statistics of paraglider flights: sums for a period, bars, records and
//! milestones.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::milestones::{Entry, FLIGHT_HOURS_STEPS, FLIGHT_STEPS, Ladder, Milestone};
use crate::query::{Query, Span};

/// One flight of the logbook.
#[derive(Debug, Clone, PartialEq)]
pub struct FlightInput {
    pub id: Uuid,
    pub label: String,
    /// Takeoff, for a flight with a recording.
    pub at_ms: Option<i64>,
    /// "YYYY-MM-DD", for a flight entered by hand.
    pub day: Option<String>,
    pub duration_s: Option<u32>,
    pub max_altitude_m: Option<i32>,
    /// Distance flown along the path, in metres.
    pub path_m: Option<f64>,
    pub max_climb_mps: Option<f64>,
    pub min_climb_mps: Option<f64>,
    pub site: Option<String>,
}

/// The start value from the logbook: flights flown before the app.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Before {
    pub flights: u32,
    pub minutes: Option<u32>,
}

/// Sums over a period.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FlightSums {
    pub flights: u32,
    pub seconds: u64,
    /// The time is a minimum: a counted flight (or the start value) has no
    /// duration.
    pub at_least: bool,
    pub longest_s: Option<u32>,
    /// Distinct non-empty site names.
    pub sites: u32,
}

/// Values of one bar.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct FlightBar {
    pub seconds: u64,
    pub flights: u32,
}

/// Kind of personal record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightRecordKind {
    /// Duration, in seconds.
    Longest,
    /// Distance flown, in metres.
    Path,
    /// Highest altitude, in metres.
    Altitude,
    /// Best climb, in metres per second.
    Climb,
    /// Strongest sink, in metres per second (negative).
    Sink,
}

/// A personal record and the flight that holds it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlightRecord {
    pub kind: FlightRecordKind,
    pub value: f64,
    pub flight: Uuid,
    pub label: String,
}

/// Everything the flights page shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlightStatistics {
    pub sums: FlightSums,
    pub previous: Option<FlightSums>,
    /// Only without a period, and only if it has flights.
    pub before: Option<Before>,
    pub bars: Vec<FlightBar>,
    pub records: Vec<FlightRecord>,
    pub milestones: Vec<Milestone>,
}

/// The statistics of `flights` for `query`; `query.metric` is ignored.
///
/// A flight with `at_ms` lies in a span by time, else with `day` by
/// `from_day <= day < to_day`, else it counts only without a period (in no
/// bar). `before` counts only without a period. Records and milestones
/// always cover everything.
pub fn flight_statistics(
    flights: &[FlightInput],
    before: Before,
    query: &Query,
) -> FlightStatistics {
    let period = query.period.as_ref();
    FlightStatistics {
        sums: sums(flights, period, Some(&before)),
        previous: query
            .previous
            .as_ref()
            .map(|span| sums(flights, Some(span), None)),
        before: (period.is_none() && before.flights > 0).then(|| before.clone()),
        bars: query.bars.iter().map(|span| bar(flights, span)).collect(),
        records: records(flights),
        milestones: milestones(flights, &before),
    }
}

/// Whether the flight lies in `span`.
fn in_span(flight: &FlightInput, span: &Span) -> bool {
    if let Some(t) = flight.at_ms {
        span.contains(t)
    } else if let Some(day) = &flight.day {
        span.from_day.as_str() <= day.as_str() && day.as_str() < span.to_day.as_str()
    } else {
        false
    }
}

fn counts_in(flight: &FlightInput, period: Option<&Span>) -> bool {
    period.is_none_or(|span| in_span(flight, span))
}

fn sums(flights: &[FlightInput], period: Option<&Span>, before: Option<&Before>) -> FlightSums {
    let counted: Vec<&FlightInput> = flights.iter().filter(|f| counts_in(f, period)).collect();
    let mut sums = FlightSums {
        flights: counted.len().try_into().unwrap_or(u32::MAX),
        seconds: counted
            .iter()
            .map(|f| u64::from(f.duration_s.unwrap_or(0)))
            .sum(),
        at_least: counted.iter().any(|f| f.duration_s.is_none()),
        longest_s: counted.iter().filter_map(|f| f.duration_s).max(),
        sites: 0,
    };
    let sites: HashSet<String> = counted
        .iter()
        .filter_map(|f| f.site.as_deref())
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .collect();
    sums.sites = sites.len().try_into().unwrap_or(u32::MAX);
    if let (None, Some(before)) = (period, before) {
        sums.flights = sums.flights.saturating_add(before.flights);
        sums.seconds += u64::from(before.minutes.unwrap_or(0)) * 60;
        if before.flights > 0 && before.minutes.is_none() {
            sums.at_least = true;
        }
    }
    sums
}

fn bar(flights: &[FlightInput], span: &Span) -> FlightBar {
    let mut bar = FlightBar::default();
    for f in flights.iter().filter(|f| in_span(f, span)) {
        bar.flights += 1;
        bar.seconds += u64::from(f.duration_s.unwrap_or(0));
    }
    bar
}

/// The flight holding the record for `score` (greater is better, only
/// finite scores above 0 count). Ties go to the earlier flight, then the
/// smaller id.
fn best(
    flights: &[FlightInput],
    score: impl Fn(&FlightInput) -> Option<f64>,
) -> Option<(f64, &FlightInput)> {
    let mut best: Option<(f64, &FlightInput)> = None;
    for f in flights {
        let Some(s) = score(f).filter(|s| s.is_finite() && *s > 0.0) else {
            continue;
        };
        let better = match best {
            None => true,
            Some((b, bf)) => s > b || (s == b && (f.at_ms, f.id) < (bf.at_ms, bf.id)),
        };
        if better {
            best = Some((s, f));
        }
    }
    best
}

fn records(flights: &[FlightInput]) -> Vec<FlightRecord> {
    use FlightRecordKind::*;
    let finite = |v: Option<f64>| v.filter(|v| v.is_finite());
    let entries = [
        (
            Longest,
            false,
            best(flights, |f| f.duration_s.map(f64::from)),
        ),
        (Path, false, best(flights, |f| finite(f.path_m))),
        (
            Altitude,
            false,
            best(flights, |f| f.max_altitude_m.map(f64::from)),
        ),
        (Climb, false, best(flights, |f| finite(f.max_climb_mps))),
        // The sink is the most negative value; score its magnitude.
        (
            Sink,
            true,
            best(flights, |f| finite(f.min_climb_mps).map(|v| -v)),
        ),
    ];
    entries
        .into_iter()
        .filter_map(|(kind, negate, found)| {
            found.map(|(score, f)| FlightRecord {
                kind,
                value: if negate { -score } else { score },
                flight: f.id,
                label: f.label.clone(),
            })
        })
        .collect()
}

/// The flight ladders, climbed in the order of the days: the start value
/// first, then the flights by when they were flown.
///
/// Recorded flights are ordered among themselves by takeoff, flights entered
/// by hand among themselves by day. This crate knows no time zone, so a flight
/// entered by hand is placed among the recorded ones at 00:00 UTC of its day:
/// next to a recorded flight of the same or a neighbouring day the order may
/// be off by the offset of the local zone. A step crossed by a flight entered
/// by hand has no time (`reached_at_ms` is `None`).
fn milestones(flights: &[FlightInput], before: &Before) -> Vec<Milestone> {
    let start = |amount: f64| Entry {
        order: None,
        at_ms: None,
        amount,
    };
    let mut counts = vec![start(f64::from(before.flights))];
    let mut hours = vec![start(f64::from(before.minutes.unwrap_or(0)) / 60.0)];
    for f in flights {
        let order = f
            .at_ms
            .or_else(|| f.day.as_deref().and_then(day_start_utc_ms));
        let entry = |amount| Entry {
            order,
            at_ms: f.at_ms,
            amount,
        };
        counts.push(entry(1.0));
        hours.push(entry(f64::from(f.duration_s.unwrap_or(0)) / 3600.0));
    }
    vec![
        Milestone::climb_in_order(Ladder::Flights, &FLIGHT_STEPS, counts),
        Milestone::climb_in_order(Ladder::FlightHours, &FLIGHT_HOURS_STEPS, hours),
    ]
}

/// 00:00 UTC of the day "YYYY-MM-DD", in milliseconds since the epoch;
/// `None` if it is no such day.
fn day_start_utc_ms(day: &str) -> Option<i64> {
    let mut parts = day.splitn(3, '-');
    let year: i64 = parts.next()?.parse().ok()?;
    let month: i64 = parts.next()?.parse().ok()?;
    let day: i64 = parts.next()?.parse().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    // Days from the civil date (H. Hinnant's algorithm), March-based years.
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    days.checked_mul(86_400_000)
}

#[cfg(test)]
mod tests {
    use super::day_start_utc_ms;

    #[test]
    fn days_start_at_midnight_utc() {
        assert_eq!(day_start_utc_ms("1970-01-01"), Some(0));
        assert_eq!(day_start_utc_ms("2026-01-01"), Some(1_767_225_600_000));
        assert_eq!(day_start_utc_ms("2024-03-01"), Some(1_709_251_200_000));
        assert_eq!(day_start_utc_ms("1969-12-31"), Some(-86_400_000));
        assert_eq!(day_start_utc_ms("2026-13-01"), None);
        assert_eq!(day_start_utc_ms("someday"), None);
    }
}
