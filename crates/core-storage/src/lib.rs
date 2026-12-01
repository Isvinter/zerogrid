//! SQLite persistence for tracks, their photos and notes, routes and settings.
//!
//! The schema is prepared for synchronisation: UUID primary keys, creation and
//! modification timestamps, soft deletes and a per-row revision counter.
//! The caller supplies the current time, so the crate needs no clock.

mod error;
mod flights;
mod media;
mod migrations;
mod storage;
mod transaction;
mod transfer;

pub use error::StorageError;
pub use flights::{FlightFields, FlightRow, HandTime, Launch, RecordingRow};
pub use media::{MediaKind, MediaRecord, MediaSource, NewMedia, UnknownMediaValue};
pub use storage::{
    Presence, RouteRecord, RouteSync, Storage, SyncedRoute, TrackRecord, TrackState,
};
pub use transaction::Aborted;
pub use transfer::{DeviceRow, PairedBaseRow, SentRow, UploadRow};
