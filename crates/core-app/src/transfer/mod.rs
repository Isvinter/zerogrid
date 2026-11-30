//! Sending tours from Trail to Base: what a tour looks like to both sides, and
//! the protocol between them.

mod marks;
pub mod wire;

pub(crate) use marks::package_marks;
pub use marks::{SectionMark, TourMarks};
