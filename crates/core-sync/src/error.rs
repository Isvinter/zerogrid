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
}
