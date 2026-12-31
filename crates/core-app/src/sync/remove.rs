//! Removing an account with everything it owns from this device.
//!
//! In this order: a call and the own live position end, the round stops, the server
//! forgets this device (Trail tells it later if it cannot be reached; only at
//! the account's own address), then the rows go in one transaction with the
//! account and the scope changes under the same lock, then the files that only
//! those rows named. If it fails before the transaction, nothing is removed and it can
//! be repeated. Once the rows are gone, a file that could not be deleted
//! stays behind unnamed; nothing else of the account is left to repeat it
//! for.

use std::fs;

use core_storage::{Scope, Storage, StorageError};
use uuid::Uuid;

use super::files::SYNC_DIR;
use super::message_files;
use crate::accounts::address_in;
use crate::farewell::{self, Farewell};
use crate::flights::files;
use crate::media::remove_media_files_named;
use crate::{App, AppError, outdoor_folders, tour_check};

impl App {
    /// Removes the open account with everything it owns from this device and signs the device out
    /// at the server (best effort). Afterwards nobody is signed in. Not while a recording runs:
    /// [`AppError::RecordingActive`].
    pub fn remove_account_from_device(&self) -> Result<(), AppError> {
        let user = {
            let inner = self.shared.inner();
            let Scope::Owner(user) = inner.storage.scope() else {
                return Err(AppError::NotSignedIn);
            };
            if inner.recording_track().is_some() {
                return Err(AppError::RecordingActive);
            }
            user
        };
        let _no_calls = self.shared.calls.end_before_sign_out();
        self.end_live_before_sign_out();
        // No round starts until the account is gone; a running one stops.
        let _hold = self.shared.sync.hold();
        let (row, address) = {
            let inner = self.shared.inner();
            let row = inner.storage.account(user)?.ok_or(AppError::NotSignedIn)?;
            (row, address_in(&inner.storage, inner.account_state.kind())?)
        };
        // Not to an address the access was not issued for.
        let token = row.token.as_ref().filter(|_| row.server == address);
        let unheard = token.and_then(|token| Farewell::say(&row.server, row.device_id, token));

        let data_dir = &self.shared.data_dir;
        {
            let _files = self.shared.flight_files();
            let mut inner = self.shared.inner();
            // Changed meanwhile: whoever is open now stays.
            if inner.storage.scope() != Scope::Owner(user) {
                return Err(AppError::NotSignedIn);
            }
            if inner.recording_track().is_some() {
                return Err(AppError::RecordingActive);
            }
            let tracks = inner.storage.list_tracks()?;
            let (media, recordings) = purge(&mut inner.storage, user)?;
            let scope = match inner.storage.list_accounts()?.is_empty() {
                true => Scope::Unowned,
                false => Scope::Nobody,
            };
            self.shared.forget_live(&mut inner, user);
            self.switch_scope(&mut inner, scope);
            // The rows are gone already: a failure here must not stop the rest.
            let _ = farewell::note(&mut inner, unheard);
            // Only once no row names them.
            remove_media_files_named(data_dir, &media);
            files::remove_unused(data_dir, &mut inner.storage, &recordings);
            message_files::remove_all(data_dir, user);
            for track in &tracks {
                self.shared.delete_package(track.id);
            }
        }
        self.shared.live_changed();
        remove_partial_downloads(&data_dir.join(SYNC_DIR));
        Ok(())
    }
}

/// Removes the rows of `user`, and what it said about its tours and photo folders with
/// them.
fn purge(storage: &mut Storage, user: Uuid) -> Result<(Vec<String>, Vec<Uuid>), StorageError> {
    let purged = storage.transaction(|storage| {
        let scope = Scope::Owner(user);
        let keys = [
            tour_check::settings_key(scope),
            outdoor_folders::settings_key(scope),
        ];
        for key in keys.into_iter().flatten() {
            storage.delete_setting(&key)?;
        }
        storage.purge_owner(user)
    });
    purged.map_err(|aborted| aborted.error)
}

/// Deletes the files of downloads not yet complete: `.part` files and their copies.
fn remove_partial_downloads(dir: &std::path::Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.as_encoded_bytes();
        let partial = name.ends_with(b".part") || name.ends_with(b".copy");
        // Not what a link points to.
        if partial && entry.file_type().is_ok_and(|kind| kind.is_file()) {
            let _ = fs::remove_file(entry.path());
        }
    }
}
