//! What can go wrong in the synchronisation of Sky. No variant holds a
//! password, a code or a device token.

use core_sync::error::SyncError;
use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SkySyncError {
    /// The server refused or could not be reached.
    #[error(transparent)]
    Sync(#[from] SyncError),
    /// A scanned code names another server than the one entered; the app
    /// asks whether to use `server` and signs in there.
    #[error("the code is for another server")]
    OtherServer { server: String },
    #[error("this device is not signed in")]
    NotSignedIn,
    #[error("no such flight")]
    NoSuchFlight,
    /// A file of the synchronisation or the flights folder could not be read or written.
    #[error("local files: {0}")]
    Storage(String),
}

impl From<std::io::Error> for SkySyncError {
    fn from(error: std::io::Error) -> Self {
        SkySyncError::Storage(error.to_string())
    }
}
