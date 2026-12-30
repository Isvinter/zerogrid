//! Track model, GPS filtering and statistics.
//!
//! This crate is platform independent: no I/O, no clock, no UI. Statistics are a
//! pure function of the recorded points and a set of [`StatsParams`].

mod body;
mod energy;
mod error;
mod filter;
pub mod geo;
mod model;
mod pace;
mod params;
mod recorder;
mod rest;
mod sections;
mod stats;

pub use body::{BodyError, BodyFields, BodyProfile, Sex, WeightEntry};
pub use energy::{
    Energy, EnergyBlocks, TourEnergy, basal_w, has_model, kcal, round_kcal, round_kj,
    section_blocks, section_energy, tour_energy,
};
pub use error::TrackError;
pub use filter::filter_segment;
pub use model::{Activity, Segment, SegmentReason, Track, TrackPoint};
pub use pace::{Hint, Pace, hint, pace};
pub use params::StatsParams;
pub use recorder::{Recorder, RecorderState};
pub use rest::{RestDetector, RestEvent, RestParams};
pub use sections::{
    RulesVersion, SECTION_RULES_VERSION, SectionValues, TourSections, TourValues, tour_values,
};
pub use stats::{
    TrackStats, compute_section_stats, compute_stats, elevation_gain, smooth_by_distance,
};
