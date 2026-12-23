//! The threads beside `calls` that wait for the server: each connection has
//! one that makes it and then reads, and each access to the relay one that
//! fetches it. They hold the app only for moments.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Weak;
use std::time::Duration;

use core_sync::call::TurnAccess;
use core_sync::call_socket;
use core_sync::error::SyncError;
use core_sync::sync_client::SyncClient;
use uuid::Uuid;

use super::Gate;
use super::server::asks;
use super::state::Failure;
use crate::app::Shared;

/// Every step towards a connection takes at most this long, and so does
/// fetching the access: somebody waits.
const LIMIT: Duration = Duration::from_secs(5);

/// Makes the connection `number` and reads until it is over.
pub(super) fn run(shared: &Weak<Shared>, gate: &Gate, number: u64) {
    let served = catch_unwind(AssertUnwindSafe(|| serve(shared, gate, number)));
    let failure = served.unwrap_or(Failure::Broken);
    gate.change(|state, now| state.failed(number, failure, now));
}

/// Returns why the connection is over, or was not made.
fn serve(shared: &Weak<Shared>, gate: &Gate, number: u64) -> Failure {
    let access = shared.upgrade().map(|app| app.call_access());
    let (server, token, known) = match access {
        Some(Ok(Some(access))) => access,
        Some(Ok(None)) => return Failure::Refused,
        Some(Err(_)) | None => return Failure::Broken,
    };
    if !known {
        let Ok(calls) = asks(&server, &token, LIMIT) else {
            return Failure::Broken;
        };
        note(shared, &server, calls);
        if !calls {
            return Failure::Refused;
        }
    }
    if !gate.state().is_line(number) {
        return Failure::Broken;
    }
    let (mut reader, writer) = match call_socket::connect(&server, &token, LIMIT) {
        Ok(halves) => halves,
        Err(SyncError::NotFound) => {
            note(shared, &server, false);
            return Failure::Refused;
        }
        Err(SyncError::SignedOut | SyncError::Disabled) => return Failure::Refused,
        Err(_) => return Failure::Broken,
    };
    let cutter = writer.cutter();
    let mut goes_on = gate.change(|state, now| {
        let taken = state.connected(number, writer, now);
        if taken {
            state.cutter = Some(cutter);
        }
        taken
    });
    while goes_on {
        let Ok(message) = reader.read() else {
            break;
        };
        goes_on = gate.change(|state, now| state.heard(number, message, now));
    }
    Failure::Broken
}

fn note(shared: &Weak<Shared>, server: &str, calls: bool) {
    if let Some(app) = shared.upgrade() {
        // Only asked once more if it cannot be stored.
        let _ = app.note_calls(server, calls);
    }
}

/// Fetches an access to the relay for `call`. The machine always gets an
/// answer, whatever happens here.
pub(super) fn fetch_access(shared: &Weak<Shared>, gate: &Gate, call: Uuid) {
    let access = catch_unwind(AssertUnwindSafe(|| turn_access(shared)));
    let access = access.unwrap_or(Err(SyncError::Unreachable));
    gate.change(|state, now| state.access(call, access, now));
}

fn turn_access(shared: &Weak<Shared>) -> Result<TurnAccess, SyncError> {
    let access = shared.upgrade().map(|app| app.call_access());
    let Some(Ok(Some((server, token, _)))) = access else {
        return Err(SyncError::SignedOut);
    };
    let client = SyncClient::new(&server, &token)?;
    client.with_call_limit(LIMIT).turn_access()
}
