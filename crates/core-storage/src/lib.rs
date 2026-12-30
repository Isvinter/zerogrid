//! SQLite persistence for tracks, their photos and notes, routes, gear,
//! packing modules, packing lists, contacts, messages and settings.
//!
//! The schema is prepared for synchronisation: UUID primary keys, creation and
//! modification timestamps, soft deletes and a per-row revision counter.
//! The caller supplies the current time, so the crate needs no clock.
//! Every entry has an owner; the storage sees one owner's entries at a time,
//! see [`Scope`].

mod accounts;
mod body;
mod error;
mod flight_sync;
mod flights;
mod media;
mod message_files;
mod message_sync;
mod messages;
mod migrations;
mod pack;
mod pack_sync;
mod photo_labels;
mod route_sync;
mod scope;
mod storage;
mod sync;
mod transaction;
mod transfer;

pub use accounts::AccountRow;
pub use body::{BodyRow, MAX_EXTRA_LOAD_G};
pub use error::StorageError;
pub use flight_sync::SyncFlight;
pub use flights::{FlightFields, FlightRow, HandTime, Launch, RecordingRow};
pub use media::{MediaKind, MediaRecord, MediaSource, NewMedia, UnknownMediaValue};
pub use message_files::MessageFile;
pub use message_sync::{SyncChatState, SyncMessage, SyncMessagePart};
pub use messages::{ChatRow, ContactRow, MessageRow, NewMessage, NewPart, PartRow};
pub use pack::{GearFields, GearRow, ModuleRow, PACK_LIST_NAMESPACE, PackListRow, pack_list_id};
pub use pack_sync::{SyncGear, SyncPackList, SyncPackModule};
pub use photo_labels::{LabelCount, LabelledPhoto, PhotoContent, PhotoLabel, TourHead, TourPhoto};
pub use route_sync::SyncRoute;
pub use scope::{OwnedCounts, Scope};
pub use storage::{
    Presence, RouteRecord, RouteSync, Storage, SyncedRoute, TrackRecord, TrackState,
};
pub use sync::{
    PutSynced, SyncBacklog, SyncFile, SyncKind, SyncMark, SyncMedia, SyncState, SyncTrack, Unsynced,
};
pub use transaction::Aborted;
pub use transfer::{DeviceRow, PairedBaseRow, SentRow, UploadRow};
