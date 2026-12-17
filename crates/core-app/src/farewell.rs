//! Signing out that the server has not heard of yet.
//!
//! Signing out never waits for the server. Without a connection the server
//! would keep the device for good and go on waking it, so Trail notes the
//! access it gave up and has the server forget the device later, see
//! [`App::finish_sign_outs`]. The access serves nothing else any more; it is
//! kept like that of an account and goes as soon as the server has answered.

use core_storage::Storage;
use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::wire::AppKind;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app::{Inner, now_ms};
use crate::{App, AppError};

/// Settings key of the list of [`Farewell`]s, JSON.
const SETTING: &str = "account.farewells";
/// After this long a server counts as gone, and the access is not kept.
const KEPT_MS: i64 = 90 * 24 * 60 * 60 * 1000;

/// A device its server still knows. Never printed: it holds the access.
#[derive(Serialize, Deserialize)]
pub(crate) struct Farewell {
    server: String,
    device: Uuid,
    token: String,
    since_ms: i64,
}

impl Farewell {
    /// Asks `server` to forget `device` right now. Returns what is left to do
    /// later, if it did not hear it.
    pub(crate) fn say(server: &str, device: Uuid, token: &str) -> Option<Farewell> {
        let farewell = Farewell {
            server: server.to_owned(),
            device,
            token: token.to_owned(),
            since_ms: now_ms(),
        };
        (!farewell.heard()).then_some(farewell)
    }

    /// Whether the server no longer knows the device now.
    fn heard(&self) -> bool {
        let Ok(client) = AccountClient::new(&self.server) else {
            return true;
        };
        matches!(
            client.remove_device(&self.token, self.device),
            Ok(()) | Err(SyncError::SignedOut | SyncError::NotFound)
        )
    }
}

/// Notes `farewell` for later, in Trail only: no other app asks again.
pub(crate) fn note(inner: &mut Inner, farewell: Option<Farewell>) -> Result<(), AppError> {
    let Some(farewell) = farewell else {
        return Ok(());
    };
    if inner.account_state.kind() != AppKind::Trail {
        return Ok(());
    }
    let mut open = list(&inner.storage)?;
    open.push(farewell);
    store(&mut inner.storage, &open)
}

/// An unreadable list counts as empty.
fn list(storage: &Storage) -> Result<Vec<Farewell>, AppError> {
    let text = storage.setting(SETTING)?;
    Ok(text
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

fn store(storage: &mut Storage, open: &[Farewell]) -> Result<(), AppError> {
    match serde_json::to_string(open) {
        Ok(text) if !open.is_empty() => Ok(storage.set_setting(SETTING, &text, now_ms())?),
        _ => Ok(storage.delete_setting(SETTING)?),
    }
}

impl App {
    /// Has the servers forget this device where an earlier signing out did
    /// not reach them. Returns whether all of them know now; call it again
    /// later if not. Asks nobody if nothing is open. Blocks until the
    /// servers answered or failed; no lock is held meanwhile.
    pub fn finish_sign_outs(&self) -> Result<bool, AppError> {
        let open = list(&self.shared.inner().storage)?;
        if open.is_empty() {
            return Ok(true);
        }
        let oldest = now_ms() - KEPT_MS;
        let done: Vec<Uuid> = open
            .iter()
            .filter(|farewell| farewell.since_ms < oldest || farewell.heard())
            .map(|farewell| farewell.device)
            .collect();
        // Read again: another signing out may have come meanwhile.
        let storage = &mut self.shared.inner().storage;
        let mut open = list(storage)?;
        open.retain(|farewell| !done.contains(&farewell.device));
        store(storage, &open)?;
        Ok(open.is_empty())
    }
}
