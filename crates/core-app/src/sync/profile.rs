//! The body data of an account between this device and the server (kind
//! `profile`, one entry per account, its id the user id). The entry is sealed
//! with the key derived from the password (see `body/crypt.rs`); the server
//! sees only its version, the mark of the key, the nonce and the ciphertext.
//!
//! Devices with an old and a new key must not destroy each other's data:
//! whether the body data go up, wait, or wait for the password is decided by
//! [`step`] alone. An entry of the server is never taken whole: it is merged
//! with the body data here (`BodyProfile::merged`), so no weight history is
//! lost, and goes up again if the merge differs from it.

use core_storage::{BodyRow, Scope, Storage, StorageError, SyncKind};
use core_sync::content::{PROFILE_FORMAT, ProfileData};
use core_sync::items::{Item, KIND_PROFILE};
use core_sync::store::{LocalItem, Took};
use core_track::BodyProfile;
use uuid::Uuid;

use super::entry::Taken;
use crate::AppError;
use crate::body::BodySync;
use crate::body::crypt::{self, OpenError, ProfileKey};

/// What becomes of the body data of an account in a round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Step {
    /// They go up (in place of the entry of the server).
    Send,
    /// Nothing to send, or the server's state is not known in this round yet.
    Wait,
    /// The key is missing, or the server holds an entry of another key that
    /// this one may not replace: the password is needed.
    AskPassword,
    /// The server's entry is of another key, and there is nothing here to
    /// put in its place.
    Unreadable,
}

/// The decision of the spec. `local`: there are body data here; `changed`:
/// changed here since the server had them; `own`: the mark of the key here;
/// `fresh`: see `Storage::profile_key`; `server`: the mark of the entry of the
/// server as fetched in this round (`Some(None)`: fetched, there is none;
/// `None`: not fetched yet).
pub(super) fn step(
    local: bool,
    changed: bool,
    own: Option<&str>,
    fresh: bool,
    server: Option<Option<&str>>,
) -> Step {
    let Some(own) = own else {
        return Step::AskPassword;
    };
    let Some(server) = server else {
        return Step::Wait;
    };
    match server {
        None => send_if(changed),
        Some(mark) if mark == own => send_if(changed),
        // The password was changed elsewhere: only a key just made from the
        // password checked by the server may replace that entry.
        Some(_) if !fresh => Step::AskPassword,
        Some(_) if local => Step::Send,
        Some(_) => Step::Unreadable,
    }
}

fn send_if(changed: bool) -> Step {
    match changed {
        true => Step::Send,
        false => Step::Wait,
    }
}

/// Whether there are body data here: a row made only to hold an entry of the
/// server has none.
pub(crate) fn has_data(profile: &BodyProfile) -> bool {
    *profile != BodyProfile::new()
}

/// The key of the body data of `user` on this device and whether it is
/// fresh; a stored key of the wrong length counts as none.
fn key_of(storage: &Storage, user: Uuid) -> Result<Option<(ProfileKey, bool)>, StorageError> {
    let stored = storage.profile_key(user)?;
    Ok(stored.and_then(|(bytes, fresh)| ProfileKey::from_bytes(&bytes).map(|key| (key, fresh))))
}

/// The mark of the key of the body data of `user` on this device; `None`
/// without a usable key.
pub(crate) fn own_mark(storage: &Storage, user: Uuid) -> Result<Option<String>, StorageError> {
    Ok(key_of(storage, user)?.map(|(key, _)| key.mark()))
}

/// Whether an entry of the server is of a format newer than this app's: it
/// is never replaced from here, see [`step_of`].
fn is_newer(item: &Item) -> bool {
    let v = item.data.get("v").and_then(serde_json::Value::as_u64);
    item.format > PROFILE_FORMAT || v.is_some_and(|v| v > u64::from(PROFILE_FORMAT))
}

/// Whether the row holds an entry of the server of a newer format.
fn holds_newer(row: &BodyRow) -> bool {
    let held = row.held_json.as_deref();
    held.and_then(|json| serde_json::from_str::<Item>(json).ok())
        .is_some_and(|item| is_newer(&item))
}

/// [`step`] for the stored state; `pulled`: this round fetched the server's
/// state, which the row then holds (`server_mark`). An entry of a newer
/// format at the server makes it wait whatever the step: this app does not
/// overwrite what it cannot read, until it is updated; the body data here
/// stay and count.
fn step_of(row: Option<&BodyRow>, key: Option<&(ProfileKey, bool)>, pulled: bool) -> Step {
    if row.is_some_and(holds_newer) {
        return Step::Wait;
    }
    let own = key.map(|(key, _)| key.mark());
    let server = pulled.then(|| row.and_then(|row| row.server_mark.as_deref()));
    step(
        row.is_some_and(|row| has_data(&row.profile)),
        row.is_some_and(|row| row.changed),
        own.as_deref(),
        key.is_some_and(|(_, fresh)| *fresh),
        server,
    )
}

/// How the body data of the storage's scope stand for the person, `row`
/// being its body data: as of the server's state last fetched.
pub(crate) fn body_sync(
    storage: &Storage,
    row: Option<&BodyRow>,
) -> Result<BodySync, StorageError> {
    let Scope::Owner(user) = storage.scope() else {
        return Ok(BodySync::DeviceOnly);
    };
    let key = key_of(storage, user)?;
    Ok(match step_of(row, key.as_ref(), true) {
        Step::Send | Step::Wait => BodySync::Ready,
        Step::AskPassword => BodySync::NeedsPassword,
        Step::Unreadable => BodySync::Unreadable,
    })
}

/// The body data here, `None` also if they cannot be read: then the
/// server's copy is the one that can be.
fn readable_body(storage: &Storage) -> Result<Option<BodyRow>, StorageError> {
    match storage.body() {
        Ok(row) => Ok(row),
        Err(e) if e.is_damage() => Ok(None),
        Err(e) => Err(e),
    }
}

/// Takes the opened entry `server` of the server, `remote` being its
/// envelope: merged with the body data here (`local`). If the merge differs
/// from the entry, the row stays changed with a time after the entry's, so
/// that it goes up and wins.
fn take_opened(
    storage: &mut Storage,
    local: Option<&BodyRow>,
    remote: &Item,
    mark: &str,
    server: BodyProfile,
    now_ms: i64,
) -> Result<(), StorageError> {
    let server = server.normalized();
    let merged = match local {
        Some(row) if has_data(&row.profile) => row.profile.merged(&server),
        _ => server.clone(),
    };
    let keep = merged != server;
    let at = match (keep, local) {
        (false, _) => remote.updated_at_ms,
        (true, local) => now_ms
            .max(remote.updated_at_ms.saturating_add(1))
            .max(local.map_or(0, |row| row.updated_at_ms.saturating_add(1))),
    };
    storage.put_server_body(&merged, at, mark, keep)
}

/// The envelope of an entry of the server held here and its sealed data;
/// `None` for one of a newer format.
fn held_item(json: &str) -> Option<(Item, ProfileData)> {
    let item: Item = serde_json::from_str(json).ok()?;
    if is_newer(&item) {
        return None;
    }
    let data = serde_json::from_value(item.data.clone()).ok()?;
    Some((item, data))
}

/// Opens the entry of the server held here (it could not be read when it
/// came) if `key` opens it: it is merged with the body data here. Returns
/// whether it did.
pub(crate) fn open_held(
    storage: &mut Storage,
    user: Uuid,
    key: &ProfileKey,
    now_ms: i64,
) -> Result<bool, StorageError> {
    let Some(row) = storage.body()? else {
        return Ok(false);
    };
    let Some((remote, data)) = row.held_json.as_deref().and_then(held_item) else {
        return Ok(false);
    };
    match crypt::open(key, user, &data) {
        Ok(profile) => {
            take_opened(storage, Some(&row), &remote, &data.key, profile, now_ms)?;
            Ok(true)
        }
        Err(OpenError::OtherKey | OpenError::Damaged) => Ok(false),
    }
}

/// Takes the server's state of the body data of `user`, whose `rev` here is
/// the one seen, checked by the caller. A pending change here is never
/// counted as sent by it:
/// - an entry of a newer format is held and never replaced from here;
/// - one of another key, or without a key here, is held until the password
///   is given;
/// - a deleted one, or one that cannot be read under this key's mark or
///   under no readable mark, leaves the body data here alone, which then
///   take its place (see [`unusable`]).
pub(super) fn take(
    storage: &mut Storage,
    user: Uuid,
    remote: &Item,
    now_ms: i64,
) -> Result<Taken, StorageError> {
    if remote.id != user {
        return Ok(Taken::only(Took::Skipped));
    }
    if remote.deleted {
        unusable(storage, user, remote, None, now_ms)?;
        return Ok(Taken::only(Took::Skipped));
    }
    let data = serde_json::from_value::<ProfileData>(remote.data.clone()).ok();
    if is_newer(remote) {
        let mark = data.as_ref().map_or("", |data| data.key.as_str());
        hold(storage, remote, mark)?;
        return Ok(Taken::only(Took::Done));
    }
    let Some(data) = data else {
        unusable(storage, user, remote, None, now_ms)?;
        return Ok(Taken::only(Took::Done));
    };
    let opened = match key_of(storage, user)? {
        Some((key, _)) => crypt::open(&key, user, &data),
        None => Err(OpenError::OtherKey),
    };
    match opened {
        Ok(profile) => {
            let local = readable_body(storage)?;
            take_opened(storage, local.as_ref(), remote, &data.key, profile, now_ms)?;
        }
        Err(OpenError::OtherKey) => hold(storage, remote, &data.key)?,
        // `open` tells another key first: this is this key's mark.
        Err(OpenError::Damaged) => unusable(storage, user, remote, Some(&data.key), now_ms)?,
    }
    Ok(Taken::only(Took::Done))
}

/// Keeps `remote` as it came, the server having named it `mark`.
fn hold(storage: &mut Storage, remote: &Item, mark: &str) -> Result<(), StorageError> {
    let json = serde_json::to_string(remote).map_err(|e| StorageError::Corrupt(e.to_string()))?;
    storage.hold_server_body(&json, mark)
}

/// The server's entry `remote` is of no use (deleted, or damaged under the
/// mark `mark` of this key or under none that can be read): that mark is
/// noted, and body data here count as changed, with a time after the
/// entry's, so that they take its place. Nothing here is lost.
fn unusable(
    storage: &mut Storage,
    user: Uuid,
    remote: &Item,
    mark: Option<&str>,
    now_ms: i64,
) -> Result<(), StorageError> {
    storage.note_server_body(mark)?;
    if readable_body(storage)?.is_some_and(|row| has_data(&row.profile)) {
        let at = now_ms.max(remote.updated_at_ms.saturating_add(1));
        storage.touch_synced(SyncKind::Profile, user, at)?;
    }
    Ok(())
}

/// After this round fetched the server's state: an entry held here opens if
/// the key here opens it; the key is no longer fresh once the server has no
/// entry or one of this key; and body data that [`step`] sends although they
/// did not change here (a fresh key in place of another one) count as
/// changed, with a time after the held entry's.
pub(super) fn after_pull(
    storage: &mut Storage,
    user: Uuid,
    now_ms: i64,
) -> Result<(), StorageError> {
    let Some((key, mut fresh)) = key_of(storage, user)? else {
        return Ok(());
    };
    let row = match storage.body() {
        Ok(row) => row,
        // What the server has is not known well enough to settle the key:
        // it may hold an entry of another key that is not held here.
        Err(e) if e.is_damage() => return Ok(()),
        Err(e) => return Err(e),
    };
    let Some(mut row) = row else {
        if fresh {
            storage.settle_profile_key(user)?;
        }
        return Ok(());
    };
    if row.held_json.is_some() && open_held(storage, user, &key, now_ms)? {
        let Some(opened) = readable_body(storage)? else {
            return Ok(());
        };
        row = opened;
    }
    let own = key.mark();
    if fresh && row.server_mark.as_deref().is_none_or(|mark| mark == own) {
        storage.settle_profile_key(user)?;
        fresh = false;
    }
    if !row.changed && step_of(Some(&row), Some(&(key, fresh)), true) == Step::Send {
        let held_at = row.held_json.as_deref().and_then(held_item);
        let at = held_at.map_or(now_ms, |(item, _)| {
            now_ms.max(item.updated_at_ms.saturating_add(1))
        });
        storage.touch_synced(SyncKind::Profile, user, at)?;
    }
    Ok(())
}

/// The entry of the body data of `user` as it goes to the server, and the
/// mark of its key; `None` unless [`step`] says to send them. `pulled`: this
/// round fetched the server's state. Body data here that cannot be read do
/// not go.
pub(super) fn draft(
    storage: &Storage,
    user: Uuid,
    pulled: bool,
) -> Result<Option<(LocalItem, String)>, AppError> {
    let Some(mark) = storage.sync_mark(SyncKind::Profile, user)? else {
        return Ok(None);
    };
    let Some(row) = readable_body(storage)? else {
        return Ok(None);
    };
    let key = key_of(storage, user)?;
    if step_of(Some(&row), key.as_ref(), pulled) != Step::Send {
        return Ok(None);
    }
    let Some((key, _)) = key else {
        return Ok(None);
    };
    let data = crypt::seal(&key, user, &row.profile)?;
    let key_mark = data.key.clone();
    let item = Item {
        kind: KIND_PROFILE.into(),
        id: user,
        parent: None,
        updated_at_ms: row.updated_at_ms,
        deleted: false,
        format: PROFILE_FORMAT,
        data: serde_json::to_value(&data).map_err(|_| crate::TransferError::Internal)?,
        files: Vec::new(),
    };
    Ok(Some((
        LocalItem {
            item,
            rev: mark.rev,
        },
        key_mark,
    )))
}

/// The server took the body data of `user` at `rev`, sealed with the key of
/// `mark`: unchanged if `rev` is still the current one, and the key is no
/// longer fresh if it is still the one they were sealed with.
pub(super) fn accepted(
    storage: &mut Storage,
    user: Uuid,
    rev: i64,
    mark: &str,
) -> Result<(), StorageError> {
    match storage.mark_body_sent(rev, mark) {
        Ok(()) => {}
        Err(StorageError::NotFound(_)) => return Ok(()),
        Err(e) => return Err(e),
    }
    if key_of(storage, user)?.is_some_and(|(key, _)| key.mark() == mark) {
        storage.settle_profile_key(user)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "own";
    const OTHER: &str = "other";

    #[test]
    fn step_table() {
        use Step::*;
        let bools = [false, true];
        // Without a key: always the password, whatever else.
        for (local, changed, fresh) in bools
            .iter()
            .flat_map(|&a| bools.iter().flat_map(move |&b| bools.map(|c| (a, b, c))))
        {
            for server in [None, Some(None), Some(Some(OWN)), Some(Some(OTHER))] {
                assert_eq!(step(local, changed, None, fresh, server), AskPassword);
            }
            // The server's state not fetched in this round: wait.
            assert_eq!(step(local, changed, Some(OWN), fresh, None), Wait);
            // No entry or one of this key: sent if changed.
            for server in [Some(None), Some(Some(OWN))] {
                let want = if changed { Send } else { Wait };
                assert_eq!(step(local, changed, Some(OWN), fresh, server), want);
            }
            // Another key, and this one is not fresh: the password.
            assert_eq!(
                step(local, changed, Some(OWN), false, Some(Some(OTHER))),
                AskPassword
            );
            // Another key, this one fresh: replaced with the data here, if any.
            let want = if local { Send } else { Unreadable };
            assert_eq!(
                step(local, changed, Some(OWN), true, Some(Some(OTHER))),
                want
            );
        }
    }
}
