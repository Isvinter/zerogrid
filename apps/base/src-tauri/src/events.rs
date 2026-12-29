use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use core_app::{App, AppListener, RecordingStatus, SyncPhase, SyncStatus, TransferEvent};
use core_location::{Fix, SourceStatus};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::account::Viewer;
use crate::photo_labels::commands::read_tours_in_background;

/// Forwards what happens in the core to the frontend as Tauri events.
pub struct EventForwarder {
    app: AppHandle,
    /// Whose entries the page shows.
    viewer: Arc<Viewer>,
    /// The last status told was of a running round.
    syncing: AtomicBool,
}

impl EventForwarder {
    pub fn new(app: AppHandle, viewer: Arc<Viewer>) -> Self {
        Self {
            app,
            viewer,
            syncing: AtomicBool::new(false),
        }
    }

    fn emit(&self, event: &str, payload: impl Serialize + Clone) {
        if let Err(e) = self.app.emit(event, payload) {
            eprintln!("error: cannot emit {event}: {e}");
        }
    }
}

impl AppListener for EventForwarder {
    fn on_position(&self, fix: &Fix) {
        self.emit("location:fix", *fix);
    }

    fn on_recording(&self, status: &RecordingStatus) {
        self.emit("recording:update", status.clone());
    }

    fn on_source_status(&self, status: &SourceStatus) {
        self.emit("location:status", status.clone());
    }

    fn on_region_progress(&self, progress: &core_maps::Progress) {
        self.emit("regions:progress", progress.clone());
    }

    /// May be called from server and import threads: only passes it on, if
    /// it is for the account whose entries the page shows. A tour that
    /// arrived also starts the refresh of the tour values in the background.
    fn on_transfer(&self, event: &TransferEvent) {
        if crate::transfer::shown(event, self.viewer.scope()) {
            if matches!(event, TransferEvent::Received { .. }) {
                crate::stats::refresh_in_background(&self.app);
                read_tours_in_background(&self.app);
            }
            self.emit("transfer:event", event.clone());
        }
    }

    /// Called from the thread of the synchronisation: only emits, and when
    /// a round ended starts the refresh of the tour values in the background.
    fn on_sync(&self, status: &SyncStatus) {
        let running = status.phase == SyncPhase::Running;
        if self.syncing.swap(running, Ordering::Relaxed) && !running {
            crate::stats::refresh_in_background(&self.app);
        }
        self.emit(crate::sync::STATUS_EVENT, status.clone());
    }

    /// The runner syncs only the signed-in account, so this is always for
    /// what the page shows.
    fn on_sync_tours(&self, tracks: &[Uuid]) {
        read_tours_in_background(&self.app);
        self.emit(crate::sync::TOURS_EVENT, crate::sync::tours_event(tracks));
    }

    /// As `on_sync_tours`: always for the account the page shows. Only the
    /// sync self-test may hold it back for a while.
    fn on_sync_routes(&self, routes: &[Uuid]) {
        if crate::selftest::hold_routes_event(routes) {
            return;
        }
        self.emit(crate::sync::ROUTES_EVENT, crate::sync::routes_event(routes));
    }

    /// As `on_sync_tours`: always for the account the page shows. Nothing to
    /// name: the pages read gear, modules and the open list again.
    fn on_sync_pack(&self) {
        self.emit(crate::sync::PACK_EVENT, ());
    }

    /// As `on_sync_tours`: always for the account the page shows. The list
    /// may be empty (only the contacts changed). Pictures converted from what
    /// another device deleted go.
    fn on_sync_messages(&self, chats: &[Uuid]) {
        // Not there yet while the core is being opened.
        if let Some(core) = self.app.try_state::<App>() {
            crate::media::forget_messages(&core);
        }
        self.emit(
            crate::sync::MESSAGES_EVENT,
            crate::sync::messages_event(chats),
        );
    }

    /// As `on_sync_tours`: always for the account the page shows. Nothing to
    /// name: the page reads them again, and no place travels with the event.
    fn on_live_positions(&self) {
        self.emit(crate::live::POSITIONS_EVENT, ());
    }

    /// Always for the account the page shows (it is the open one). Nothing to
    /// name: the pages read the body data and the open tour again.
    fn on_body_changed(&self) {
        self.emit(crate::body::CHANGED_EVENT, ());
    }

    fn on_error(&self, message: &str) {
        eprintln!("error: {message}");
        self.emit("app:error", message.to_owned());
    }
}
