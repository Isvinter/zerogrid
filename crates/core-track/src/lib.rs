//! Track model, GPS filtering and statistics.
//!
//! This crate is platform independent: no I/O, no clock, no UI. Statistics are a
//! pure function of the recorded points and a set of [`StatsParams`].

mod energy;
mod error;
mod filter;
pub mod geo;
mod model;
mod params;
mod recorder;
mod rest;
mod sections;
mod stats;

pub use energy::{EnergyBlocks, has_model, section_blocks};
pub use error::TrackError;
pub use filter::filter_segment;
pub use model::{Activity, Segment, SegmentReason, Track, TrackPoint};
pub use params::StatsParams;
pub use recorder::{Recorder, RecorderState};
pub use rest::{RestDetector, RestEvent, RestParams};
pub use sections::{
    RulesVersion, SECTION_RULES_VERSION, SectionValues, TourSections, TourValues, tour_values,
};
pub use stats::{TrackStats, compute_section_stats, compute_stats, elevation_gain};
