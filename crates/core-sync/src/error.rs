//! What can go wrong when talking to a server. No variant holds an address,
//! a password, a code or a token.

use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum SyncError {
    #[error("the server address is not valid")]
    BadAddress,
    #[error("the server cannot be reached")]
    Unreachable,
    #[error("the address does not belong to a ZeroGrid server")]
    NotAServer,
    #[error("the server has no accounts")]
    AccountsOff,
    #[error("wrong login name or password")]
    WrongCredentials,
    #[error("the code is not valid")]
    InvalidCode,
    #[error("the code has expired")]
    ExpiredCode,
    #[error("the password is too weak")]
    WeakPassword,
    #[error("too many attempts, try again in {retry_after_s} s")]
    TooManyAttempts { retry_after_s: u64 },
    /// The server no longer knows this device.
    #[error("this device is signed out")]
    SignedOut,
    #[error("the account is disabled")]
    Disabled,
    #[error("not found")]
    NotFound,
    /// The server is older or newer than this app understands.
    #[error("the server version is not supported")]
    Unsupported,
    #[error("the server answered with status {0}")]
    Server(u16),
    /// The server has accounts but no synchronisation (older server).
    #[error("the server does not synchronise")]
    NoSync,
    /// A device clock is more than a day ahead.
    #[error("the clock of this device is more than a day ahead")]
    ClockAhead,
    #[error("the checksum of the file does not match")]
    ChecksumMismatch,
    #[error("the server has no space left")]
    ServerFull,
    #[error("the file is too large")]
    TooLarge,
    /// The live sharing was ended or replaced: reports of it are not taken.
    #[error("the live sharing is over")]
    LiveEnded,
    /// No recipient of a live sharing can see it any more.
    #[error("none of the recipients can see it")]
    NoRecipient,
    /// The app id is not the one the server wakes.
    #[error("the server wakes another app")]
    WrongTopic,
    /// Stopped because the caller asked for it.
    #[error("stopped on request")]
    Cancelled,
    /// A local file could not be read or written.
    #[error("a local file could not be read or written")]
    LocalFile,
    /// A fetched file could not be written: this device has no space left.
    #[error("this device has no space left")]
    DeviceFull,
}
