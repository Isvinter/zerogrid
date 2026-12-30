//! What the pace of a recording hints at: a sport stored wrongly, or a car.
//!
//! Only the positions, times and elevations count; rests are left out.

use serde::Serialize;

use crate::geo::haversine_m;
use crate::{Activity, Segment, Track};

/// The percentiles are taken over windows of this length, or a little more.
const WINDOW_MS: i64 = 30_000;
/// A window this long has a hole in it and says nothing about the pace.
const WINDOW_LIMIT_MS: i64 = 120_000;
/// Slower is standing about, not the pace of the tour.
const MOVING_KMH: f64 = 3.0;
/// Fewer windows are too little to judge by.
const MIN_WINDOWS: usize = 10;
/// A rise counts once it is higher than this; less is noise of the receiver.
const RISE_M: f64 = 8.0;

/// A car is looked for in the time before each point: at most this long ...
const CAR_WINDOW_MS: i64 = 150_000;
/// ... and at least this long.
const CAR_WINDOW_MIN_MS: i64 = 110_000;
/// Faster than this on average ...
const CAR_KMH: f64 = 60.0;
/// ... without falling this steeply, which would be a descent.
const CAR_FALL: f64 = 0.03;
/// Half of the time has to be faster than this, so that one jump of the receiver
/// does not make a car.
const CAR_STEP_KMH: f64 = 45.0;
/// Shorter stretches do not count.
const CAR_STRETCH_M: f64 = 1000.0;
/// From this share of the way on the whole tour was a drive.
const CAR_SHARE: f64 = 0.5;

const LONGBOARD_MIN_M: f64 = 1000.0;
const LONGBOARD_MEDIAN_KMH: (f64, f64) = (11.5, 16.5);
const LONGBOARD_FAST_KMH: (f64, f64) = (14.0, 18.6);
const LONGBOARD_CLIMB_PER_KM: f64 = 3.0;
/// A ride exactly on a bound is inside; the sums over the positions miss it by a hair.
const ROUNDING: f64 = 1e-6;

const BIKE_MEDIAN_OVER_KMH: f64 = 12.0;
const BIKE_FAST_MAX_KMH: f64 = 40.0;
const BIKE_CLIMB_PER_KM: f64 = 30.0;

/// Pace of a recording without its rests.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pace {
    pub distance_m: f64,
    pub median_kmh: f64,
    /// The 90th percentile.
    pub fast_kmh: f64,
    /// Metres of climb per kilometre of way.
    pub climb_per_km: f64,
    /// Way of the stretches that only a car explains.
    pub car_m: f64,
}

/// What a recording looks like, where that does not fit its sport.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Hint {
    Longboard,
    Bike,
    Car,
    PartlyCar,
}

/// A point with a time, and what was summed up in its section until there.
struct Fix {
    time_ms: i64,
    way_m: f64,
    /// Time spent in steps faster than [`CAR_STEP_KMH`].
    fast_ms: i64,
    ele: Option<f64>,
}

/// `None` without at least 10 windows with times.
pub fn pace(track: &Track) -> Option<Pace> {
    let mut speeds = Vec::new();
    let (mut distance_m, mut climb_m, mut car_m) = (0.0, 0.0, 0.0);
    for segment in track.segments.iter().filter(|s| !s.is_rest()) {
        let fixes = fixes(segment);
        distance_m += fixes.last().map_or(0.0, |f| f.way_m);
        window_speeds(&fixes, &mut speeds);
        climb_m += climb(&fixes);
        car_m += car_way(&fixes);
    }
    if speeds.len() < MIN_WINDOWS || distance_m <= 0.0 {
        return None;
    }
    Some(Pace {
        distance_m,
        median_kmh: percentile(&mut speeds, 0.5),
        fast_kmh: percentile(&mut speeds, 0.9),
        climb_per_km: climb_m / (distance_m / 1000.0),
        car_m,
    })
}

/// The hint for a tour stored as `activity`. `longboard` says whether it may have
/// been a longboard tour at all, by the day it began. Flights are never judged.
pub fn hint(pace: &Pace, activity: Activity, longboard: bool) -> Option<Hint> {
    if activity == Activity::Flight {
        return None;
    }
    if pace.car_m > 0.0 {
        return Some(if pace.car_m >= CAR_SHARE * pace.distance_m {
            Hint::Car
        } else {
            Hint::PartlyCar
        });
    }
    let within = |v: f64, (low, high): (f64, f64)| v >= low - ROUNDING && v <= high + ROUNDING;
    if longboard
        && matches!(activity, Activity::Hike | Activity::Bike | Activity::Other)
        && pace.distance_m >= LONGBOARD_MIN_M
        && within(pace.median_kmh, LONGBOARD_MEDIAN_KMH)
        && within(pace.fast_kmh, LONGBOARD_FAST_KMH)
        && pace.climb_per_km < LONGBOARD_CLIMB_PER_KM
    {
        return Some(Hint::Longboard);
    }
    (activity == Activity::Hike
        && pace.median_kmh > BIKE_MEDIAN_OVER_KMH
        && pace.fast_kmh <= BIKE_FAST_MAX_KMH
        && pace.climb_per_km < BIKE_CLIMB_PER_KM)
        .then_some(Hint::Bike)
}

fn kmh(way_m: f64, time_ms: i64) -> f64 {
    way_m / time_ms as f64 * 3600.0
}

/// The points of a section whose time grows; the others are left out.
fn fixes(segment: &Segment) -> Vec<Fix> {
    let mut fixes: Vec<Fix> = Vec::with_capacity(segment.points.len());
    let mut last = (0.0, 0.0);
    for p in &segment.points {
        let Some(time_ms) = p.time_ms else { continue };
        let (way_m, fast_ms) = match fixes.last() {
            None => (0.0, 0),
            Some(f) if time_ms <= f.time_ms => continue,
            Some(f) => {
                let step_m = haversine_m(last.0, last.1, p.lat, p.lon);
                let step_ms = time_ms.saturating_sub(f.time_ms);
                let fast = kmh(step_m, step_ms) > CAR_STEP_KMH;
                (
                    f.way_m + step_m,
                    f.fast_ms.saturating_add(if fast { step_ms } else { 0 }),
                )
            }
        };
        last = (p.lat, p.lon);
        fixes.push(Fix {
            time_ms,
            way_m,
            fast_ms,
            ele: p.ele,
        });
    }
    fixes
}

/// Adds the speed of each window of a section in which the user was moving.
fn window_speeds(fixes: &[Fix], speeds: &mut Vec<f64>) {
    let Some(mut start) = fixes.first() else {
        return;
    };
    for f in fixes {
        let time_ms = f.time_ms.saturating_sub(start.time_ms);
        if time_ms < WINDOW_MS {
            continue;
        }
        let speed = kmh(f.way_m - start.way_m, time_ms);
        if time_ms < WINDOW_LIMIT_MS && speed >= MOVING_KMH {
            speeds.push(speed);
        }
        start = f;
    }
}

/// Sum of the rises above the last low point of a section.
fn climb(fixes: &[Fix]) -> f64 {
    let mut elevations = fixes.iter().filter_map(|f| f.ele);
    let Some(mut low) = elevations.next() else {
        return 0.0;
    };
    let mut sum = 0.0;
    for ele in elevations {
        if ele - low > RISE_M {
            sum += ele - low;
            low = ele;
        }
        low = low.min(ele);
    }
    sum
}

/// Way of the car stretches of a section, each at least [`CAR_STRETCH_M`] long.
fn car_way(fixes: &[Fix]) -> f64 {
    let counted = |(from, to): (usize, usize)| {
        let way_m = fixes[to].way_m - fixes[from].way_m;
        if way_m >= CAR_STRETCH_M { way_m } else { 0.0 }
    };
    let mut sum = 0.0;
    // The stretch being gathered from windows that overlap or touch.
    let mut stretch: Option<(usize, usize)> = None;
    let mut i = 0;
    for (j, end) in fixes.iter().enumerate() {
        while end.time_ms.saturating_sub(fixes[i].time_ms) > CAR_WINDOW_MS {
            i += 1;
        }
        if !is_car(&fixes[i], end) {
            continue;
        }
        stretch = match stretch {
            Some((from, to)) if i <= to => Some((from, j)),
            done => {
                sum += done.map_or(0.0, counted);
                Some((i, j))
            }
        };
    }
    sum + stretch.map_or(0.0, counted)
}

fn is_car(from: &Fix, to: &Fix) -> bool {
    let time_ms = to.time_ms.saturating_sub(from.time_ms);
    let way_m = to.way_m - from.way_m;
    // Without elevation the window counts as flat.
    let fall_m = from.ele.zip(to.ele).map_or(0.0, |(a, b)| a - b);
    time_ms >= CAR_WINDOW_MIN_MS
        && kmh(way_m, time_ms) > CAR_KMH
        && fall_m < CAR_FALL * way_m
        && (to.fast_ms - from.fast_ms).saturating_mul(2) >= time_ms
}

/// The value `share` of the way through `values`, which must not be empty.
fn percentile(values: &mut [f64], share: f64) -> f64 {
    let at = ((values.len() - 1) as f64 * share).round() as usize;
    *values.select_nth_unstable_by(at, f64::total_cmp).1
}

#[cfg(test)]
mod tests;
