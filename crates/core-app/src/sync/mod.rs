//! Synchronisation of tours with the server of the account: the store a
//! round of `core_sync` works on, see `store.rs`.

mod entry;
mod files;
mod store;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use core_storage::{Storage, StorageError};
use core_sync::items::ROLE_POINTS;
use core_sync::round::{Policy, Report, RoundError, run_round};
use core_sync::store::StoreError;
use core_sync::sync_client::SyncClient;
use core_sync::wire::AppKind;
use uuid::Uuid;

pub(crate) use store::AppStore;

use crate::App;

/// Whether the points of a tour are not on this device yet: the server's
/// state of it names points this device does not hold.
pub(crate) fn points_not_here(storage: &Storage, track: Uuid) -> Result<bool, StorageError> {
    Ok(storage
        .sync_file(track, ROLE_POINTS)?
        .is_some_and(|row| !row.held))
}

impl App {
    /// One round for the account `user` with its stored access, whoever is
    /// signed in; files above `max_file_bytes` count as too large. For tests,
    /// until the app runs rounds itself.
    #[doc(hidden)]
    pub fn sync_round_for_tests(
        &self,
        user: Uuid,
        policy: Policy,
        max_file_bytes: u64,
    ) -> Result<Report, RoundError> {
        let (row, kind) = {
            let inner = self.shared.inner();
            (inner.storage.account(user), inner.account_state.kind())
        };
        let row = row.map_err(|e| StoreError(e.to_string()))?;
        let row = row.ok_or_else(|| StoreError("the account is not on this device".into()))?;
        let token = row
            .token
            .ok_or_else(|| StoreError("the account has no access".into()))?;
        let client = SyncClient::new(&row.server, &token)?;
        let mut store = AppStore::new(Arc::clone(&self.shared), user, kind == AppKind::Base)
            .with_file_limit(max_file_bytes);
        let cancel = AtomicBool::new(false);
        run_round(&client, &mut store, policy, &cancel, &mut |_| {})
    }
}
