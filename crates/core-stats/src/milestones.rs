//! Milestones: fixed ladders of thresholds and the highest step reached.

use core_track::Activity;
use serde::Serialize;

/// A ladder of thresholds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ladder {
    /// Total ascent of all tours, in metres.
    Ascent,
    /// Total distance of all tours, in metres.
    Distance,
    /// Distance of one sport, in metres.
    DistanceOf(Activity),
    /// Number of flights.
    Flights,
    /// Hours of flight.
    FlightHours,
}

/// Where the total stands on one ladder. All values are in the unit of the
/// [`Ladder`] (metres for ascent and distance).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Milestone {
    pub ladder: Ladder,
    /// The total so far.
    pub current: f64,
    /// The highest step reached, if any.
    pub reached: Option<f64>,
    /// When `reached` was passed; `None` if undated entries alone reached it.
    pub reached_at_ms: Option<i64>,
    /// The next step; `None` above the last one.
    pub next: Option<f64>,
}

/// Total ascent steps, in metres.
pub(crate) const ASCENT_STEPS_M: [f64; 6] = [
    10_000.0, 25_000.0, 50_000.0, 100_000.0, 250_000.0, 500_000.0,
];

/// Total distance steps, in metres (500 · 1 000 · … · 25 000 km).
pub(crate) const DISTANCE_STEPS_M: [f64; 6] = [
    500_000.0,
    1_000_000.0,
    2_500_000.0,
    5_000_000.0,
    10_000_000.0,
    25_000_000.0,
];

/// Distance steps of one sport, in metres (100 · 250 · … · 10 000 km).
pub(crate) const SPORT_DISTANCE_STEPS_M: [f64; 7] = [
    100_000.0,
    250_000.0,
    500_000.0,
    1_000_000.0,
    2_500_000.0,
    5_000_000.0,
    10_000_000.0,
];

/// Flight count steps.
pub(crate) const FLIGHT_STEPS: [f64; 6] = [10.0, 25.0, 50.0, 100.0, 250.0, 500.0];

/// Flight hour steps.
pub(crate) const FLIGHT_HOURS_STEPS: [f64; 6] = [5.0, 10.0, 25.0, 50.0, 100.0, 250.0];

impl Milestone {
    /// Climbs `steps` (ascending) with `entries`: each a time (`None` when it
    /// has none) and an amount. Entries without time count as before all
    /// others; among the rest the order is by time.
    pub(crate) fn climb(ladder: Ladder, steps: &[f64], entries: &[(Option<i64>, f64)]) -> Self {
        let mut ordered: Vec<&(Option<i64>, f64)> = entries.iter().collect();
        // `None` sorts before every `Some`: undated entries come first.
        ordered.sort_by_key(|(t, _)| *t);
        let current: f64 = ordered.iter().map(|(_, amount)| amount).sum();
        let reached = steps.iter().copied().rfind(|&step| step <= current);
        let next = steps.iter().copied().find(|&step| step > current);
        let reached_at_ms = reached.and_then(|step| {
            let mut sum = 0.0;
            ordered
                .iter()
                .find(|(_, amount)| {
                    sum += amount;
                    sum >= step
                })
                .and_then(|(t, _)| *t)
        });
        Milestone {
            ladder,
            current,
            reached,
            reached_at_ms,
            next,
        }
    }
}
