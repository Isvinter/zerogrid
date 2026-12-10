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
    /// What is left to the next step (`next - current`, never negative);
    /// `None` above the last one.
    pub remaining: Option<f64>,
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
        let entries: Vec<Entry> = entries
            .iter()
            .map(|&(at_ms, amount)| Entry {
                order: at_ms,
                at_ms,
                amount,
            })
            .collect();
        Self::climb_in_order(ladder, steps, entries)
    }

    /// Climbs `steps` (ascending) with `entries` taken in the order of
    /// [`Entry::order`]; a step is dated by the entry that crosses it.
    pub(crate) fn climb_in_order(ladder: Ladder, steps: &[f64], mut entries: Vec<Entry>) -> Self {
        // `None` sorts before every `Some`; the sort is stable.
        entries.sort_by_key(|e| e.order);
        let current: f64 = entries.iter().map(|e| e.amount).sum();
        let reached = steps.iter().copied().rfind(|&step| step <= current);
        let next = steps.iter().copied().find(|&step| step > current);
        let reached_at_ms = reached.and_then(|step| {
            let mut sum = 0.0;
            entries
                .iter()
                .find(|e| {
                    sum += e.amount;
                    sum >= step
                })
                .and_then(|e| e.at_ms)
        });
        Milestone {
            ladder,
            current,
            reached,
            reached_at_ms,
            next,
            remaining: next.map(|next| (next - current).max(0.0)),
        }
    }
}

/// One entry on the way up a ladder.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Entry {
    /// Where it lies among the entries, in milliseconds; `None` before all others.
    pub order: Option<i64>,
    /// When it happened, if known.
    pub at_ms: Option<i64>,
    pub amount: f64,
}
