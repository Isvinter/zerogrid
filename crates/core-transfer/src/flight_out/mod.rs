//! What Sky keeps about its pairing with Base and about which flights it has
//! sent, and the sending itself. Everything is in files of its own, never in
//! the flights folder.

mod send;
mod store;

pub use send::{FlightPhase, FlightProgress, FlightSummary, SentFlight};
pub use store::{FlightFile, FlightOutbox, FlightSendStatus, FlightTransfer, PairedBase};
