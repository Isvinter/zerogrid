use std::sync::Arc;

use core_app::{AppListener, RecordingStatus, SyncStatus, TransferEvent};
use core_location::{Fix, SourceStatus};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use uuid::Uuid;

use crate::account::Viewer;

/// Forwards what happens in the core to the frontend as Tauri events.
pub struct EventForwarder {
    app: AppHandle,
    /// Whose entries the page shows.
    viewer: Arc<Viewer>,
}

impl EventForwarder {
    pub fn new(app: AppHandle, viewer: Arc<Viewer>) -> Self {
        Self { app, viewer }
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
    /// it is for the account whose entries the page shows.
    fn on_transfer(&self, event: &TransferEvent) {
        if crate::transfer::shown(event, self.viewer.scope()) {
            self.emit("transfer:event", event.clone());
        }
    }

    /// Called from the thread of the synchronisation: only emits.
    fn on_sync(&self, status: &SyncStatus) {
        self.emit(crate::sync::STATUS_EVENT, status.clone());
    }

    /// The runner syncs only the signed-in account, so this is always for
    /// what the page shows.
    fn on_sync_tours(&self, tracks: &[Uuid]) {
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

    fn on_error(&self, message: &str) {
        eprintln!("error: {message}");
        self.emit("app:error", message.to_owned());
    }
}
