//! Synchronisation of tours, flights, routes and packing in Base: what the page asks of it and what it is
//! told. The core runs the rounds by itself; these commands only read its
//! state or ask for a round now. Base never pauses the core and never says
//! the connection is metered (`sync_pause`, `sync_set_unmetered` are Trail's).
//!
//! Listener calls arrive on a thread of the core: [`tours_event`] and
//! [`routes_event`] only build a payload, nothing here calls back into the app.

use std::collections::HashMap;

use core_app::{App, SyncState, SyncStatus, Unsynced};
use serde::Serialize;
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::account::run_read;
use crate::error::CommandResult;
use crate::share::blocking;

/// Sent with the [`SyncStatus`] whenever the state of the synchronisation changes.
pub const STATUS_EVENT: &str = "sync:status";
/// Sent with [`ToursTaken`] when a round took tours from the server.
pub const TOURS_EVENT: &str = "sync:tours";

/// The tours and flights a round took from the server (changed, new, deleted,
/// or files arrived; a flight also when one of its recordings did). Only those
/// of the signed-in account: the runner syncs no other.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToursTaken {
    pub tracks: Vec<Uuid>,
}

pub fn tours_event(tracks: &[Uuid]) -> ToursTaken {
    ToursTaken {
        tracks: tracks.to_vec(),
    }
}

/// Sent with [`RoutesTaken`] when a round took routes from the server.
pub const ROUTES_EVENT: &str = "sync:routes";

/// The routes a round took from the server (changed, new, deleted, or their
/// plan arrived). Only routes of the signed-in account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RoutesTaken {
    pub routes: Vec<Uuid>,
}

pub fn routes_event(routes: &[Uuid]) -> RoutesTaken {
    RoutesTaken {
        routes: routes.to_vec(),
    }
}

/// Sent with [`MessagesTaken`] when a round took messages, read marks or
/// contacts from the server.
pub const MESSAGES_EVENT: &str = "sync-messages";

/// The chats (ids as `chat_id` builds them) a round took messages or read
/// marks for; empty if only the contacts changed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MessagesTaken {
    pub chats: Vec<Uuid>,
}

pub fn messages_event(chats: &[Uuid]) -> MessagesTaken {
    MessagesTaken {
        chats: chats.to_vec(),
    }
}

/// Sent without content when a round took gear, packing modules or packing
/// lists from the server: the pages that show them read them again.
pub const PACK_EVENT: &str = "sync:pack";

/// The phase, the problem of the last round and what is still to do.
#[tauri::command]
pub async fn sync_status(handle: AppHandle) -> CommandResult<SyncStatus> {
    blocking(handle, |handle| {
        Ok(run_read(&handle.state::<App>(), |app| app.sync_status())?)
    })
    .await
}

/// A round as soon as possible; also retries files that failed.
#[tauri::command]
pub async fn sync_now(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| {
        handle.state::<App>().sync_now();
        Ok(())
    })
    .await
}

/// The state of every tour, flight and route of the open account, by its id.
#[tauri::command]
pub async fn sync_states(handle: AppHandle) -> CommandResult<HashMap<Uuid, SyncState>> {
    blocking(handle, |handle| {
        Ok(run_read(&handle.state::<App>(), |app| app.sync_states())?)
    })
    .await
}

/// What of the open account is not at the server yet.
#[tauri::command]
pub async fn account_unsynced(handle: AppHandle) -> CommandResult<Unsynced> {
    blocking(handle, |handle| {
        Ok(run_read(&handle.state::<App>(), |app| {
            app.account_unsynced()
        })?)
    })
    .await
}

#[cfg(test)]
mod tests {
    use core_app::{SyncPhase, SyncProblem};
    use core_storage::SyncBacklog;

    use super::*;

    #[test]
    fn status_serialises_in_snake_case() {
        let status = SyncStatus {
            phase: SyncPhase::Retrying,
            last_ok_ms: Some(1_700_000_000_000),
            problem: Some(SyncProblem::Unreachable),
            backlog: SyncBacklog {
                entries: 2,
                uploads: 1,
                downloads: 0,
                elsewhere: 3,
                problems: 0,
            },
            held_back: 4,
        };
        assert_eq!(
            serde_json::to_value(&status).unwrap(),
            serde_json::json!({
                "phase": "retrying",
                "last_ok_ms": 1_700_000_000_000_i64,
                "problem": "unreachable",
                "backlog": {
                    "entries": 2, "uploads": 1, "downloads": 0, "elsewhere": 3, "problems": 0
                },
                "held_back": 4,
            })
        );
    }

    #[test]
    fn the_tours_event_names_the_tracks() {
        let id = Uuid::from_u128(7);
        assert_eq!(
            serde_json::to_value(tours_event(&[id])).unwrap(),
            serde_json::json!({ "tracks": [id.to_string()] })
        );
    }

    #[test]
    fn the_routes_event_names_the_routes() {
        let id = Uuid::from_u128(8);
        assert_eq!(ROUTES_EVENT, "sync:routes");
        assert_eq!(PACK_EVENT, "sync:pack");
        assert_eq!(MESSAGES_EVENT, "sync-messages");
        assert_eq!(
            serde_json::to_value(messages_event(&[id])).unwrap(),
            serde_json::json!({ "chats": [id.to_string()] })
        );
        assert_eq!(
            serde_json::to_value(messages_event(&[])).unwrap(),
            serde_json::json!({ "chats": [] })
        );
        assert_eq!(
            serde_json::to_value(routes_event(&[id])).unwrap(),
            serde_json::json!({ "routes": [id.to_string()] })
        );
    }

    #[test]
    fn states_are_keyed_by_track_in_snake_case() {
        let id = Uuid::from_u128(9);
        let states = HashMap::from([(id, SyncState::Incomplete)]);
        assert_eq!(
            serde_json::to_value(&states).unwrap(),
            serde_json::json!({ id.to_string(): "incomplete" })
        );
    }
}
