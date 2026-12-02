//! Sending tours from Trail to Base: what a tour looks like to both sides, and
//! the protocol between them.

mod marks;
mod outbox;
mod send;
pub use core_transfer::wire;

pub use core_transfer::client::SendControl;
pub(crate) use marks::package_marks;
pub use marks::{SectionMark, TourMarks};
pub use outbox::{PairedBase, SendStatus, TourTransfer};
pub(crate) use send::Sending;
pub use send::{SendPhase, SendProgress, SendSummary, SentTour, TourToSend};
