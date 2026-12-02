//! What Sky keeps about its pairing with Base and about which flights it has
//! sent. Everything is in files of its own, never in the flights folder.

// The crate-internal items are used by the sending flow (Task 4); remove the
// allow when it lands.
#[allow(dead_code, unused_imports)]
mod store;

#[allow(unused_imports)]
pub(crate) use store::{Entry, Pairing, UploadRef};
pub use store::{FlightFile, FlightOutbox, FlightSendStatus, FlightTransfer, PairedBase};
