//! Saved routes between the storage and the server: the entry of a route
//! with its plan file (`Store::changed`) and the server's state written into
//! its rows (`Store::take`), and a fetched plan taken in
//! (`Store::downloaded`). A route with its plan is shaped like a track with
//! its points: one small file that every device always fetches.

use std::path::Path;

use core_storage::{PutSynced, Storage, StorageError, SyncFile, SyncKind, SyncMark, SyncRoute};
use core_sync::content::{ROUTE_FORMAT, RouteData};
use core_sync::items::{FileRef, Item, KIND_ROUTE, ROLE_PLAN, sha_from_hex};
use core_sync::plan_file::{MAX_PLAN_BYTES, decode_plan, encode_plan};
use core_sync::store::{LocalItem, Took};
use uuid::Uuid;

use super::entry::{
    Context, Draft, Taken, atomically, held_file, not_taken, skipped_if_refused, took,
};
use super::files::{file_ref, sha_of};
use super::store::MISSING_FILE;
use crate::routes::check_plan;

/// The plan file of a route as it is stored; `None` while its plan is not here.
pub(super) fn route_plan_file(
    storage: &Storage,
    route: Uuid,
) -> Result<Option<Vec<u8>>, StorageError> {
    Ok(storage
        .sync_route_plan(route)?
        .map(|plan| encode_plan(&plan)))
}

/// The entry of a changed route as it goes to the server. A live route
/// whose plan is neither here nor named by the server's state cannot be
/// sent: it gets a problem and is left out ([`StorageError::NotFound`]).
pub(super) fn draft_route(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let route = storage.sync_route(id)?;
    let mut item = Item {
        kind: KIND_ROUTE.into(),
        id,
        parent: None,
        updated_at_ms: route.updated_at_ms,
        deleted: route.deleted,
        format: ROUTE_FORMAT,
        data: serde_json::Value::Null,
        files: Vec::new(),
    };
    if !route.deleted {
        let Some(plan) = plan_ref(storage, id)? else {
            storage.set_sync_problem(id, mark.rev, MISSING_FILE)?;
            return Err(StorageError::NotFound(id));
        };
        let data = RouteData {
            name: route.name,
            profile: route.profile,
            distance_m: route.distance_m,
            ascent_m: route.ascent_m,
            created_at_ms: route.created_at_ms,
            taken_from: None,
        };
        item.data = serde_json::to_value(data).map_err(|e| StorageError::Corrupt(e.to_string()))?;
        item.files.push(plan);
    }
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// The plan file of a route: encoded anew and kept as held, unless the plan
/// of the server's state is not here yet; then that one is named, so that a
/// change of the name does not take the plan away. `None` without either.
fn plan_ref(storage: &mut Storage, id: Uuid) -> Result<Option<FileRef>, StorageError> {
    let prev = storage.sync_file(id, ROLE_PLAN)?;
    if let Some(prev) = prev.as_ref().filter(|prev| !prev.held) {
        return Ok(Some(file_ref(ROLE_PLAN, &prev.sha256, prev.size)));
    }
    let Some(bytes) = route_plan_file(storage, id)? else {
        return Ok(None);
    };
    let sha256 = sha_of(&bytes);
    let size = bytes.len() as u64;
    storage.put_sync_file(&held_file(id, ROLE_PLAN, sha256, size, prev.as_ref()))?;
    Ok(Some(file_ref(ROLE_PLAN, &sha256, size)))
}

/// Takes the server's state of a route whose `rev` here is `seen`, checked
/// by the caller, with the row of its plan in the same transaction. Its
/// plan itself arrives with the file (see `AppStore::downloaded`); until
/// then a route keeps the plan it had.
pub(super) fn take_route(
    storage: &mut Storage,
    _cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let id = remote.id;
    let seen = mark.map(|m| m.rev);
    let (route, plan) = if remote.deleted {
        // Nothing to delete here.
        if mark.is_none() {
            return Ok(Taken::only(Took::Skipped));
        }
        let route = SyncRoute {
            deleted: true,
            updated_at_ms: remote.updated_at_ms,
            ..storage.sync_route(id)?
        };
        (route, None)
    } else {
        let data = serde_json::from_value::<RouteData>(remote.data.clone()).ok();
        let plan = remote.files.iter().find(|f| f.role == ROLE_PLAN);
        let (Some(data), Some(plan)) = (data, plan) else {
            return not_taken(storage, SyncKind::Route, id, mark);
        };
        let route = SyncRoute {
            id,
            name: data.name,
            profile: data.profile,
            distance_m: data.distance_m,
            ascent_m: data.ascent_m,
            created_at_ms: data.created_at_ms,
            updated_at_ms: remote.updated_at_ms,
            deleted: false,
            has_plan: false,
            // Not read yet: the origin here stays.
            taken_from: None,
        };
        (route, Some(plan))
    };
    let written = atomically(storage, |storage| {
        let Some(put) = skipped_if_refused(storage.put_server_route(&route, seen))? else {
            return Ok(None);
        };
        // A deletion or a revival dropped the row of the plan already.
        if put != PutSynced::Changed
            && let Some(plan) = plan
        {
            take_plan(storage, id, plan)?;
        }
        Ok(Some(put))
    })?;
    match written {
        Some(put) => Ok(Taken::only(took(put))),
        None => not_taken(storage, SyncKind::Route, id, mark),
    }
}

/// Brings the row of the plan of route `id` in line with the plan the
/// server's state names. The same file: only whether the server has it.
/// Another or a new one: not held, always wanted; the plan here stays until
/// the new one arrives. Without a row, a plan here that is the named file
/// (the same route on two devices before their first round) is held, not
/// fetched.
fn take_plan(storage: &mut Storage, id: Uuid, named: &FileRef) -> Result<(), StorageError> {
    // Refused before: see `entry::well_formed_files`.
    let Some(sha256) = sha_from_hex(&named.sha256) else {
        return Ok(());
    };
    let prev = storage.sync_file(id, ROLE_PLAN)?;
    if let Some(prev) = prev {
        if prev.sha256 != sha256 {
            storage.put_sync_file(&wanted_plan(id, sha256, named, Some(&prev)))?;
        } else if prev.at_server != named.present {
            storage.put_sync_file(&SyncFile {
                at_server: named.present,
                ..prev
            })?;
        }
        return Ok(());
    }
    let here = route_plan_file(storage, id)?;
    let same_here =
        here.is_some_and(|bytes| bytes.len() as u64 == named.size && sha_of(&bytes) == sha256);
    let row = match same_here {
        true => SyncFile {
            at_server: named.present,
            ..held_file(id, ROLE_PLAN, sha256, named.size, None)
        },
        false => wanted_plan(id, sha256, named, None),
    };
    storage.put_sync_file(&row)
}

/// The row of a plan that is to be fetched: plans are small and every
/// device fetches them.
fn wanted_plan(id: Uuid, sha256: [u8; 32], named: &FileRef, prev: Option<&SyncFile>) -> SyncFile {
    SyncFile {
        item: id,
        role: ROLE_PLAN.to_owned(),
        sha256,
        size: named.size,
        held: false,
        at_server: named.present,
        wanted: prev.map_or(1, |prev| prev.wanted.max(1)),
        failed: false,
    }
}

/// The largest plan file that is fetched and read: a packed plan is not
/// larger than the largest plan unpacked, with room for the packing.
pub(super) const MAX_PLAN_FILE_BYTES: u64 = MAX_PLAN_BYTES as u64 + (1 << 20);

/// The text of a fetched plan file, if it reads as a plan the planner can
/// work on; `None` for a file that is no plan file or no such plan.
pub(super) fn read_plan_file(part: &Path) -> Option<String> {
    // Not read into memory first: its length is whatever was sent.
    if std::fs::metadata(part).ok()?.len() > MAX_PLAN_FILE_BYTES {
        return None;
    }
    let text = decode_plan(&std::fs::read(part).ok()?).ok()?;
    let value = serde_json::from_str::<serde_json::Value>(&text).ok()?;
    check_plan(&value).ok()?;
    Some(text)
}

/// Writes the fetched `plan` into the route of the not held `row`, if the
/// route's `rev` is still `seen`; the row is held then. Without a `plan`
/// the row fails, to be tried again after "Jetzt abgleichen", and the plan
/// here stays as it is. Returns whether the route took the plan; a route
/// that changed meanwhile is left for the next round.
pub(super) fn take_arrived_plan(
    storage: &mut Storage,
    row: &SyncFile,
    seen: i64,
    plan: Option<&str>,
) -> Result<bool, StorageError> {
    atomically(storage, |storage| {
        let Some(plan) = plan else {
            if storage
                .sync_mark(SyncKind::Route, row.item)?
                .is_none_or(|mark| mark.rev != seen)
            {
                return Ok(false);
            }
            storage.put_sync_file(&SyncFile {
                failed: true,
                ..row.clone()
            })?;
            return Ok(false);
        };
        if !storage.set_server_plan(row.item, plan, seen)? {
            return Ok(false);
        }
        storage.put_sync_file(&SyncFile {
            held: true,
            failed: false,
            ..row.clone()
        })?;
        Ok(true)
    })
}
