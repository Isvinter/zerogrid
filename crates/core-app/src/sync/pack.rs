//! Gear, packing modules and packing lists between the storage and the
//! server: the entry of a changed one (`Store::changed`) and the server's
//! state written into its row (`Store::take`). None of them has files.
//!
//! What the user set on a module or a list travels as the JSON it is stored
//! as, and the server's text is stored as it came once it reads as this
//! version's: a newer field that this version does not know stays. A list's
//! parent is its route, and its id is derived from the route's, so that two
//! devices that start a list for the same route write the same entry.

use core_pack::{
    Category, GearInput, LIST_FORMAT, ListData, MODULE_FORMAT, ModuleData, ModuleInput, check_gear,
    check_module,
};
use core_storage::{
    PutSynced, Storage, StorageError, SyncGear, SyncKind, SyncMark, SyncPackList, SyncPackModule,
    pack_list_id,
};
use core_sync::content::{
    GEAR_FORMAT, GearData, PACK_LIST_FORMAT, PACK_MODULE_FORMAT, PackListData, PackModuleData,
};
use core_sync::items::{Item, KIND_GEAR, KIND_PACK_LIST, KIND_PACK_MODULE, reason};
use core_sync::store::{LocalItem, Took};
use serde_json::Value;
use uuid::Uuid;

use super::entry::{Context, Draft, Taken, not_taken, skipped_if_refused, took};

fn corrupt(e: serde_json::Error) -> StorageError {
    StorageError::Corrupt(e.to_string())
}

/// The entry of `id` without data, as a deleted one is sent.
fn item(kind: &str, id: Uuid, updated_at_ms: i64, deleted: bool, format: u32) -> Item {
    Item {
        kind: kind.into(),
        id,
        parent: None,
        updated_at_ms,
        deleted,
        format,
        data: Value::Null,
        files: Vec::new(),
    }
}

fn ready(item: Item, mark: SyncMark) -> Draft {
    Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    })
}

/// Stored JSON as it is sent. Text that is no JSON cannot be sent: the
/// entry gets a problem at its `rev` and is left out until it changes again
/// ([`StorageError::NotFound`]).
fn stored_json(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
    json: &str,
) -> Result<Value, StorageError> {
    match serde_json::from_str(json) {
        Ok(value) => Ok(value),
        Err(_) => {
            storage.set_sync_problem(id, mark.rev, reason::INVALID)?;
            Err(StorageError::NotFound(id))
        }
    }
}

/// The entry of a changed piece of gear as it goes to the server.
pub(super) fn draft_gear(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let gear = storage.sync_gear(id)?;
    let mut item = item(KIND_GEAR, id, gear.updated_at_ms, gear.deleted, GEAR_FORMAT);
    if !gear.deleted {
        let data = GearData {
            name: gear.name,
            category: gear.category,
            weight_g: gear.weight_g,
            worn: gear.worn,
            created_at_ms: gear.created_at_ms,
        };
        item.data = serde_json::to_value(data).map_err(corrupt)?;
    }
    Ok(ready(item, mark))
}

/// The entry of a changed packing module as it goes to the server.
pub(super) fn draft_pack_module(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let module = storage.sync_pack_module(id)?;
    let mut item = item(
        KIND_PACK_MODULE,
        id,
        module.updated_at_ms,
        module.deleted,
        PACK_MODULE_FORMAT,
    );
    if !module.deleted {
        let data = PackModuleData {
            module: stored_json(storage, id, mark, &module.data_json)?,
            name: module.name,
            created_at_ms: module.created_at_ms,
        };
        item.data = serde_json::to_value(data).map_err(corrupt)?;
    }
    Ok(ready(item, mark))
}

/// The entry of a changed packing list as it goes to the server, its route
/// as its parent, also when it is deleted.
pub(super) fn draft_pack_list(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let list = storage.sync_pack_list(id)?;
    let mut item = item(
        KIND_PACK_LIST,
        id,
        list.updated_at_ms,
        list.deleted,
        PACK_LIST_FORMAT,
    );
    item.parent = Some(list.route);
    if !list.deleted {
        let data = PackListData {
            list: stored_json(storage, id, mark, &list.data_json)?,
            created_at_ms: list.created_at_ms,
        };
        item.data = serde_json::to_value(data).map_err(corrupt)?;
    }
    Ok(ready(item, mark))
}

/// What a `put_server_*` call came to: refused writing is not taken.
fn taken(
    storage: &mut Storage,
    kind: SyncKind,
    remote: &Item,
    mark: Option<SyncMark>,
    put: Result<PutSynced, StorageError>,
) -> Result<Taken, StorageError> {
    match skipped_if_refused(put)? {
        Some(put) => Ok(Taken::only(took(put))),
        None => not_taken(storage, kind, remote.id, mark),
    }
}

/// The gear of the server's state, if this version can read it: its
/// category is one it knows and it passes the checks of a new piece.
fn gear_of(remote: &Item) -> Option<SyncGear> {
    let data: GearData = serde_json::from_value(remote.data.clone()).ok()?;
    let input = GearInput {
        name: data.name.clone(),
        category: Category::parse(&data.category)?,
        weight_g: data.weight_g,
        worn: data.worn,
    };
    check_gear(input).ok()?;
    Some(SyncGear {
        id: remote.id,
        name: data.name,
        category: data.category,
        weight_g: data.weight_g,
        worn: data.worn,
        created_at_ms: data.created_at_ms,
        updated_at_ms: remote.updated_at_ms,
        deleted: false,
    })
}

/// Takes the server's state of a piece of gear whose `rev` here is `seen`,
/// checked by the caller.
pub(super) fn take_gear(
    storage: &mut Storage,
    _cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let gear = if remote.deleted {
        // Nothing to delete here.
        if mark.is_none() {
            return Ok(Taken::only(Took::Skipped));
        }
        SyncGear {
            deleted: true,
            updated_at_ms: remote.updated_at_ms,
            ..storage.sync_gear(remote.id)?
        }
    } else {
        match gear_of(remote) {
            Some(gear) => gear,
            None => return not_taken(storage, SyncKind::Gear, remote.id, mark),
        }
    };
    let put = storage.put_server_gear(&gear, mark.map(|m| m.rev));
    taken(storage, SyncKind::Gear, remote, mark, put)
}

/// The packing module of the server's state, if this version can read it:
/// its data are of a format it knows and pass the checks of a new module.
fn module_of(remote: &Item) -> Option<SyncPackModule> {
    let data: PackModuleData = serde_json::from_value(remote.data.clone()).ok()?;
    let module: ModuleData = serde_json::from_value(data.module.clone()).ok()?;
    if module.format > MODULE_FORMAT {
        return None;
    }
    let input = ModuleInput {
        name: data.name.clone(),
        conditions: module.conditions,
        items: module.items,
    };
    check_module(input).ok()?;
    Some(SyncPackModule {
        id: remote.id,
        name: data.name,
        data_json: serde_json::to_string(&data.module).ok()?,
        created_at_ms: data.created_at_ms,
        updated_at_ms: remote.updated_at_ms,
        deleted: false,
    })
}

/// Takes the server's state of a packing module whose `rev` here is `seen`,
/// checked by the caller.
pub(super) fn take_pack_module(
    storage: &mut Storage,
    _cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let module = if remote.deleted {
        if mark.is_none() {
            return Ok(Taken::only(Took::Skipped));
        }
        SyncPackModule {
            deleted: true,
            updated_at_ms: remote.updated_at_ms,
            ..storage.sync_pack_module(remote.id)?
        }
    } else {
        match module_of(remote) {
            Some(module) => module,
            None => return not_taken(storage, SyncKind::PackModule, remote.id, mark),
        }
    };
    let put = storage.put_server_pack_module(&module, mark.map(|m| m.rev));
    taken(storage, SyncKind::PackModule, remote, mark, put)
}

/// The packing list of the server's state, if this version can read it: it
/// names its route, its id is the one derived from the route's, and its data
/// are of a format it knows. Its route need not be here.
fn list_of(remote: &Item) -> Option<SyncPackList> {
    let route = remote.parent?;
    if remote.id != pack_list_id(route) {
        return None;
    }
    let data: PackListData = serde_json::from_value(remote.data.clone()).ok()?;
    let list: ListData = serde_json::from_value(data.list.clone()).ok()?;
    if list.format > LIST_FORMAT {
        return None;
    }
    Some(SyncPackList {
        id: remote.id,
        route,
        data_json: serde_json::to_string(&data.list).ok()?,
        created_at_ms: data.created_at_ms,
        updated_at_ms: remote.updated_at_ms,
        deleted: false,
    })
}

/// Takes the server's state of a packing list whose `rev` here is `seen`,
/// checked by the caller. A live list of a route deleted here goes with it
/// (see [`Storage::put_server_pack_list`]).
pub(super) fn take_pack_list(
    storage: &mut Storage,
    _cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let list = if remote.deleted {
        if mark.is_none() {
            return Ok(Taken::only(Took::Skipped));
        }
        SyncPackList {
            deleted: true,
            updated_at_ms: remote.updated_at_ms,
            ..storage.sync_pack_list(remote.id)?
        }
    } else {
        match list_of(remote) {
            Some(list) => list,
            None => return not_taken(storage, SyncKind::PackList, remote.id, mark),
        }
    };
    let put = storage.put_server_pack_list(&list, mark.map(|m| m.rev));
    taken(storage, SyncKind::PackList, remote, mark, put)
}
