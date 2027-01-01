//! The photo folders whose photos are always outdoors, for the review of a year. Each
//! account has its own ticks, as with every setting of [`account_setting`].

use std::collections::BTreeSet;

use core_storage::{Scope, Storage, StorageError};
use uuid::Uuid;

use crate::app::{App, now_ms};
use crate::{AppError, account_setting};

/// Settings key holding the ids as JSON.
const SETTINGS_KEY: &str = "outdoor_folders";

impl App {
    /// The ticked folders of the open account; none signed out. Some may be gone.
    pub fn outdoor_folders(&self) -> Result<BTreeSet<Uuid>, AppError> {
        let inner = self.shared.inner();
        match settings_key(inner.storage.scope()) {
            Some(key) => Ok(read(&inner.storage, &key)?),
            None => Ok(BTreeSet::new()),
        }
    }

    /// Signed out it fails with `StorageError::NoOwner`.
    pub fn set_outdoor_folder(&self, folder: Uuid, on: bool) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        let storage = &mut inner.storage;
        let key = settings_key(storage.scope()).ok_or(StorageError::NoOwner)?;
        let mut folders = read(storage, &key)?;
        let changed = match on {
            true => folders.insert(folder),
            false => folders.remove(&folder),
        };
        if changed {
            write(storage, &key, &folders)?;
        }
        Ok(())
    }

    /// The open account gets the ticks made without an account, of those `folders` that
    /// are its own now: which these are, only the list of photo folders knows. Without
    /// an account nothing happens.
    pub fn take_outdoor_folders(&self, folders: &BTreeSet<Uuid>) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        let scope @ Scope::Owner(_) = inner.storage.scope() else {
            return Ok(());
        };
        let (Some(own), Some(nobodys)) = (settings_key(scope), settings_key(Scope::Unowned)) else {
            return Ok(());
        };
        let taken = inner.storage.transaction(|storage| {
            let left = read(storage, &nobodys)?;
            let (taken, left): (BTreeSet<_>, BTreeSet<_>) =
                left.into_iter().partition(|id| folders.contains(id));
            if taken.is_empty() {
                return Ok(());
            }
            let mut ticked = read(storage, &own)?;
            ticked.extend(taken);
            write(storage, &own, &ticked)?;
            write(storage, &nobodys, &left)
        });
        Ok(taken.map_err(|aborted| aborted.error)?)
    }
}

/// `None` signed out.
pub(crate) fn settings_key(scope: Scope) -> Option<String> {
    account_setting::key(SETTINGS_KEY, scope)
}

/// None if they cannot be read.
fn read(storage: &Storage, key: &str) -> Result<BTreeSet<Uuid>, StorageError> {
    let json = storage.setting(key)?.unwrap_or_default();
    Ok(serde_json::from_str(&json).unwrap_or_default())
}

fn write(storage: &mut Storage, key: &str, folders: &BTreeSet<Uuid>) -> Result<(), StorageError> {
    if folders.is_empty() {
        return storage.delete_setting(key);
    }
    let json = serde_json::to_string(folders);
    let json = json.map_err(|e| StorageError::Invalid(format!("ticked photo folders: {e}")))?;
    storage.set_setting(key, &json, now_ms())
}
