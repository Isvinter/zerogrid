//! What the app tells of the synchronisation: its phase, the problem of the
//! last round, and how the outcome of a round maps to them.

use core_storage::{Scope, SyncBacklog};
use core_sync::error::SyncError;
use core_sync::round::RoundError;
use serde::Serialize;

use super::store::DEVICE_FULL;
use crate::AppError;
use crate::app::Shared;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncPhase {
    /// No account is open, or it has no access.
    Off,
    Idle,
    Running,
    /// The last round failed; the next one is scheduled.
    Retrying,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncProblem {
    Unreachable,
    NotAServer,
    NoSync,
    NoServerAddress,
    OtherServer,
    SignedOut,
    Disabled,
    Clock,
    ServerFull,
    DeviceFull,
    Unsupported,
    Internal,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SyncStatus {
    pub phase: SyncPhase,
    /// When the last round of the open account ended well, in milliseconds since the epoch.
    pub last_ok_ms: Option<i64>,
    pub problem: Option<SyncProblem>,
    pub backlog: SyncBacklog,
    /// Photos and voice notes that wait for Wi-Fi.
    pub held_back: u64,
}

/// The problem a failed round shows.
pub(crate) fn problem_of(error: &RoundError) -> SyncProblem {
    match error {
        RoundError::Store(e) if e.0 == DEVICE_FULL => SyncProblem::DeviceFull,
        RoundError::Store(_) => SyncProblem::Internal,
        RoundError::Sync(e) => match e {
            SyncError::Unreachable => SyncProblem::Unreachable,
            SyncError::NotAServer => SyncProblem::NotAServer,
            // A server without accounts or without sync cannot do it.
            SyncError::AccountsOff | SyncError::NoSync => SyncProblem::NoSync,
            SyncError::SignedOut => SyncProblem::SignedOut,
            SyncError::Disabled => SyncProblem::Disabled,
            SyncError::ClockAhead => SyncProblem::Clock,
            SyncError::ServerFull => SyncProblem::ServerFull,
            SyncError::DeviceFull => SyncProblem::DeviceFull,
            SyncError::Unsupported => SyncProblem::Unsupported,
            SyncError::BadAddress
            | SyncError::WrongCredentials
            | SyncError::InvalidCode
            | SyncError::ExpiredCode
            | SyncError::WeakPassword
            | SyncError::TooManyAttempts { .. }
            | SyncError::NotFound
            | SyncError::Server(_)
            | SyncError::ChecksumMismatch
            | SyncError::TooLarge
            | SyncError::Cancelled
            | SyncError::LiveEnded
            | SyncError::NoRecipient
            | SyncError::WrongTopic
            | SyncError::LocalFile => SyncProblem::Internal,
        },
    }
}

/// The status as it is now: the phase and problem the runner keeps, for the
/// open account. Without one, or without its access, the phase is `Off`
/// whatever the runner said last. Takes the runner's state and then the
/// app's lock, one after the other, never both.
pub(super) fn status_now(shared: &Shared) -> Result<SyncStatus, AppError> {
    let (phase, problem, held_back) = shared.sync.snapshot();
    let inner = shared.inner();
    let Scope::Owner(user) = inner.storage.scope() else {
        return Ok(off(None));
    };
    let Some(row) = inner.storage.account(user)? else {
        return Ok(off(None));
    };
    let backlog = inner.storage.sync_backlog()?;
    let (phase, problem) = match row.token {
        Some(_) => (phase, problem),
        None => (SyncPhase::Off, Some(SyncProblem::SignedOut)),
    };
    Ok(SyncStatus {
        phase,
        last_ok_ms: row.last_sync_at,
        problem,
        backlog,
        held_back,
    })
}

fn off(problem: Option<SyncProblem>) -> SyncStatus {
    SyncStatus {
        phase: SyncPhase::Off,
        last_ok_ms: None,
        problem,
        backlog: SyncBacklog::default(),
        held_back: 0,
    }
}
