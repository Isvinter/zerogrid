//! Settings each account of the device has for itself. They are not
//! synchronised.

use core_storage::{Scope, Storage, StorageError};
use uuid::Uuid;

use crate::app::now_ms;

/// The settings key of `base` for `scope`: `base` itself for the entries
/// without owner, with `:` and the id for an account; `None` signed out.
pub(crate) fn key(base: &str, scope: Scope) -> Option<String> {
    match scope {
        Scope::Unowned => Some(base.to_owned()),
        Scope::Owner(user) => Some(format!("{base}:{}", user.simple())),
        Scope::Nobody => None,
    }
}

/// The setting `base` of the scope's account, `None` signed out.
///
/// An account without one of its own takes over that of the entries without
/// owner if every entry it is about is the account's (at least one); `owners`
/// gives theirs, whatever the scope. Otherwise it stays where it is.
pub(crate) fn read(
    storage: &mut Storage,
    base: &str,
    owners: fn(&Storage) -> Result<Vec<Option<Uuid>>, StorageError>,
) -> Result<Option<String>, StorageError> {
    let scope = storage.scope();
    let Some(key) = key(base, scope) else {
        return Ok(None);
    };
    let own = storage.setting(&key)?;
    let Scope::Owner(user) = scope else {
        return Ok(own);
    };
    if own.is_some() {
        return Ok(own);
    }
    let moved = storage.transaction(|storage| {
        if storage.setting(&key)?.is_some() {
            return Ok(None);
        }
        let Some(old) = storage.setting(base)? else {
            return Ok(None);
        };
        let owners = owners(storage)?;
        if owners.is_empty() || owners.iter().any(|owner| *owner != Some(user)) {
            return Ok(None);
        }
        storage.set_setting(&key, &old, now_ms())?;
        storage.delete_setting(base)?;
        Ok::<_, StorageError>(Some(old))
    });
    moved.map_err(|aborted| aborted.error)
}
