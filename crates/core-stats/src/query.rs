//! What the statistics are asked for: a period, the period before it, the
//! spans of the bars and the order of the sports.

use serde::{Deserialize, Serialize};

/// A span of time. From inclusive, to exclusive; the days are local calendar
/// days "YYYY-MM-DD".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub from_ms: i64,
    pub to_ms: i64,
    pub from_day: String,
    pub to_day: String,
}

impl Span {
    /// Whether the time `t_ms` lies in the span: `from_ms <= t_ms < to_ms`.
    pub fn contains(&self, t_ms: i64) -> bool {
        self.from_ms <= t_ms && t_ms < self.to_ms
    }
}

/// The measure the sports are ordered by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Metric {
    /// Time in motion.
    Time,
    Distance,
    Ascent,
    /// Energy expenditure.
    Energy,
}

/// A request for statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Query {
    /// `None` = "Gesamt", everything.
    pub period: Option<Span>,
    /// The period before, summed separately; `None` for "Gesamt".
    pub previous: Option<Span>,
    /// One bar per span, in the given order.
    pub bars: Vec<Span>,
    /// Order of the sports.
    pub metric: Metric,
}
