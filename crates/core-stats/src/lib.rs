//! Statistics over tours (and later flights): sums for a period, bars, sports,
//! personal records and milestones.
//!
//! Pure: no database, no clock, no time zone. The caller turns local calendar
//! days into [`Span`]s of milliseconds.

mod milestones;
mod query;
mod tours;

pub use milestones::{Ladder, Milestone};
pub use query::{Metric, Query, Span};
pub use tours::{
    Bar, Record, RecordKind, SportRow, Sums, TourInput, TourStatistics, tour_statistics,
};
