//! What the synchronisation of gear, packing modules and packing lists needs
//! of the storage: the entries as the server sees them, which of them changed,
//! and the server's state taken over without counting as a change.
//!
//! The `rev` the server has of such an entry is its `server_rev`; the three
//! kinds have no files. A deleted entry that was never at the server
//! (`server_rev = 0`) is never sent. A live packing list is sent only while
//! its route lives here and is at the server; one whose route is not here
//! yet is stored all the same and shows once the route arrives. The rules of
//! scopes are those of `sync`.

use rusqlite::{Connection, OptionalExtension, ToSql, params, params_from_iter};
use uuid::Uuid;

use crate::pack::delete_list_of_route;
use crate::scope::{Scope, refuse_foreign};
use crate::sync::{PutSynced, local_change, not_hopeless};
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// The tables of the three kinds.
const PACK_TABLES: [&str; 3] = ["gear", "pack_modules", "pack_lists"];

/// A piece of gear as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncGear {
    pub id: Uuid,
    pub name: String,
    pub category: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

/// A packing module as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPackModule {
    pub id: Uuid,
    pub name: String,
    pub data_json: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

/// A packing list as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncPackList {
    pub id: Uuid,
    pub route: Uuid,
    pub data_json: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
}

/// SQL condition that the row of `alias` is to be sent: changed here, and
/// live or deleted after the server had it.
fn to_send(alias: &str) -> String {
    format!(
        "{alias}.rev > {alias}.server_rev
         AND ({alias}.deleted_at IS NULL OR {alias}.server_rev > 0)"
    )
}

/// The ids of the changed rows of `table` (gear or modules) to send, by time.
pub(crate) fn changed_entries(table: &str, scope: Scope) -> String {
    format!(
        "SELECT e.id FROM {table} e
         WHERE {} AND {} AND {}
         ORDER BY e.updated_at, e.id",
        to_send("e"),
        scope.syncs("e.owner"),
        not_hopeless("e")
    )
}

/// SQL condition that the route of the list of `alias` lives in `scope`.
fn route_lives(alias: &str, scope: Scope) -> String {
    format!(
        "EXISTS (SELECT 1 FROM routes r
             WHERE r.id = {alias}.route_id AND r.deleted_at IS NULL AND {})",
        scope.syncs("r.owner")
    )
}

/// SQL condition that the route of the list of `alias` lives in `scope` and
/// the server has it: until then the server refuses the list.
fn route_at_server(alias: &str, scope: Scope) -> String {
    format!(
        "EXISTS (SELECT 1 FROM routes r
             WHERE r.id = {alias}.route_id AND r.deleted_at IS NULL AND r.server_rev > 0
             AND {})",
        scope.syncs("r.owner")
    )
}

/// The ids of the changed packing lists to send, by time: live ones only
/// while their route lives here and is at the server.
pub(crate) fn changed_lists(scope: Scope) -> String {
    format!(
        "SELECT l.id FROM pack_lists l
         WHERE {} AND (l.deleted_at IS NOT NULL OR {}) AND {} AND {}
         ORDER BY l.updated_at, l.id",
        to_send("l"),
        route_at_server("l", scope),
        scope.syncs("l.owner"),
        not_hopeless("l")
    )
}

/// Counts the live packing lists of the scope changed since the server last
/// had them, whose route lives here.
pub(crate) fn unsent_lists(scope: Scope) -> String {
    format!(
        "SELECT COUNT(*) FROM pack_lists l
         WHERE l.deleted_at IS NULL AND l.rev > l.server_rev AND {} AND {}",
        route_lives("l", scope),
        scope.syncs("l.owner")
    )
}

/// Like `restamp_routes`, for the three kinds. Returns how many.
pub(crate) fn restamp_pack(
    conn: &Connection,
    scope: Scope,
    now_ms: i64,
    limit: i64,
) -> Result<usize, StorageError> {
    let mut restamped = 0;
    for table in PACK_TABLES {
        restamped += conn.execute(
            &format!(
                "UPDATE {table} SET updated_at = ?1, rev = rev + 1,
                     deleted_at = CASE WHEN deleted_at IS NULL THEN NULL ELSE ?1 END
                 WHERE rev > server_rev AND updated_at > ?2 AND {}",
                scope.syncs("owner")
            ),
            params![now_ms, limit],
        )?;
    }
    Ok(restamped)
}

/// Deleted entries of the three kinds in `scope` that were never at the
/// server count as synchronised. No `rev` and no time changes.
pub(crate) fn forget_unsent_pack_deletions(
    conn: &Connection,
    scope: Scope,
) -> Result<(), StorageError> {
    for table in PACK_TABLES {
        conn.execute(
            &format!(
                "UPDATE {table} SET server_rev = rev
                 WHERE deleted_at IS NOT NULL AND server_rev = 0 AND {}",
                scope.syncs("owner")
            ),
            [],
        )?;
    }
    Ok(())
}

/// On reaching level 4 for `user`: live packing lists whose route is deleted
/// here are deleted as a local change at the route's time of deletion (left
/// by a version that did not delete them with their route), then deletions
/// never sent count as synchronised. Lists whose route is not here stay.
pub(crate) fn start_pack_sync(conn: &Connection, user: Uuid) -> Result<(), StorageError> {
    let scope = Scope::Owner(user);
    let deleted_route = "(SELECT r.deleted_at FROM routes r WHERE r.id = pack_lists.route_id)";
    conn.execute(
        &format!(
            "UPDATE pack_lists SET deleted_at = MAX({deleted_route}, updated_at + 1), {}
             WHERE deleted_at IS NULL AND {}
             AND route_id IN (SELECT id FROM routes WHERE deleted_at IS NOT NULL)",
            local_change(deleted_route),
            scope.syncs("owner")
        ),
        [],
    )?;
    forget_unsent_pack_deletions(conn, scope)
}

/// An entry of the server as written to `table`: its own columns, then the
/// times and the deletion every kind has.
struct ServerEntry<'a> {
    table: &'static str,
    id: Uuid,
    columns: &'a [(&'static str, &'a dyn ToSql)],
    created_at_ms: i64,
    updated_at_ms: i64,
    deleted: bool,
}

impl Storage {
    /// A piece of gear as it is sent, deleted ones included;
    /// [`StorageError::NotFound`] if the scope synchronises no such piece.
    pub fn sync_gear(&self, id: Uuid) -> Result<SyncGear, StorageError> {
        let sql = format!(
            "SELECT name, category, weight_g, worn, created_at, updated_at, deleted_at IS NOT NULL
             FROM gear WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncGear {
                    id,
                    name: row.get(0)?,
                    category: row.get(1)?,
                    weight_g: row.get(2)?,
                    worn: row.get(3)?,
                    created_at_ms: row.get(4)?,
                    updated_at_ms: row.get(5)?,
                    deleted: row.get(6)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// Like [`Storage::sync_gear`], for a packing module.
    pub fn sync_pack_module(&self, id: Uuid) -> Result<SyncPackModule, StorageError> {
        let sql = format!(
            "SELECT name, data_json, created_at, updated_at, deleted_at IS NOT NULL
             FROM pack_modules WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncPackModule {
                    id,
                    name: row.get(0)?,
                    data_json: row.get(1)?,
                    created_at_ms: row.get(2)?,
                    updated_at_ms: row.get(3)?,
                    deleted: row.get(4)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// Like [`Storage::sync_gear`], for a packing list, whether its route is here or not.
    pub fn sync_pack_list(&self, id: Uuid) -> Result<SyncPackList, StorageError> {
        let sql = format!(
            "SELECT route_id, data_json, created_at, updated_at, deleted_at IS NOT NULL
             FROM pack_lists WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncPackList {
                    id,
                    route: row.get(0)?,
                    data_json: row.get(1)?,
                    created_at_ms: row.get(2)?,
                    updated_at_ms: row.get(3)?,
                    deleted: row.get(4)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// Takes the server's state of a piece of gear if its `rev` is still
    /// `seen` (`None`: absent); counts as synchronised.
    ///
    /// An unknown piece is created at `rev` 1. A known one gets `rev + 1`,
    /// which is also its `server_rev`; its `created_at` stays the earlier of
    /// both, its time and deletion are the server's. A deleted one that lives
    /// again is [`PutSynced::Done`]: nothing hangs on it.
    /// [`PutSynced::Changed`] if it changed since it was seen; nothing is
    /// written then. [`StorageError::OtherOwner`] if the id is another
    /// owner's, [`StorageError::NoOwner`] without an account.
    pub fn put_server_gear(
        &mut self,
        gear: &SyncGear,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let entry = ServerEntry {
            table: "gear",
            id: gear.id,
            columns: &[
                ("name", &gear.name),
                ("category", &gear.category),
                ("weight_g", &gear.weight_g),
                ("worn", &gear.worn),
            ],
            created_at_ms: gear.created_at_ms,
            updated_at_ms: gear.updated_at_ms,
            deleted: gear.deleted,
        };
        self.put_server_entry(&entry, seen, |_| Ok(()), |_| Ok(()))
    }

    /// Like [`Storage::put_server_gear`], for a packing module.
    pub fn put_server_pack_module(
        &mut self,
        module: &SyncPackModule,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let entry = ServerEntry {
            table: "pack_modules",
            id: module.id,
            columns: &[("name", &module.name), ("data_json", &module.data_json)],
            created_at_ms: module.created_at_ms,
            updated_at_ms: module.updated_at_ms,
            deleted: module.deleted,
        };
        self.put_server_entry(&entry, seen, |_| Ok(()), |_| Ok(()))
    }

    /// Like [`Storage::put_server_gear`], for a packing list. Written also
    /// while its route is not here; it shows once the route lives here. A
    /// live list of a route deleted here is deleted with it in the same
    /// transaction, as a local change at the route's time of deletion, as if
    /// it had been here when the route was deleted.
    /// [`StorageError::Invalid`] if another list is stored under its route.
    pub fn put_server_pack_list(
        &mut self,
        list: &SyncPackList,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let entry = ServerEntry {
            table: "pack_lists",
            id: list.id,
            columns: &[("route_id", &list.route), ("data_json", &list.data_json)],
            created_at_ms: list.created_at_ms,
            updated_at_ms: list.updated_at_ms,
            deleted: list.deleted,
        };
        let scope = self.scope;
        let check = |tx: &Connection| {
            let other: Option<Uuid> = tx
                .query_row(
                    "SELECT id FROM pack_lists WHERE route_id = ?1 AND id <> ?2",
                    params![list.route, list.id],
                    |row| row.get(0),
                )
                .optional()?;
            match other {
                Some(other) => Err(StorageError::Invalid(format!(
                    "route {} has the packing list {other}, not {}",
                    list.route, list.id
                ))),
                None => Ok(()),
            }
        };
        let after = |tx: &Connection| {
            let route_deleted: Option<Option<i64>> = tx
                .query_row(
                    &format!(
                        "SELECT deleted_at FROM routes WHERE id = ?1 AND {}",
                        scope.syncs("owner")
                    ),
                    [list.route],
                    |row| row.get(0),
                )
                .optional()?;
            match route_deleted {
                Some(Some(deleted_at)) => delete_list_of_route(tx, scope, list.route, deleted_at),
                _ => Ok(()),
            }
        };
        self.put_server_entry(&entry, seen, check, after)
    }

    /// The rules of [`Storage::put_server_gear`] for any of the three kinds;
    /// `check` runs in the transaction before anything is written, `after`
    /// once the entry is written, before the transaction is committed.
    fn put_server_entry(
        &mut self,
        entry: &ServerEntry,
        seen: Option<i64>,
        check: impl FnOnce(&Connection) -> Result<(), StorageError>,
        after: impl FnOnce(&Connection) -> Result<(), StorageError>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let scope = self.scope;
        let table = entry.table;
        let deleted_at = entry.deleted.then_some(entry.updated_at_ms);
        let tx = atomic(&mut self.conn)?;
        refuse_foreign(&tx, scope, table, entry.id)?;
        let current: Option<i64> = tx
            .query_row(
                &format!(
                    "SELECT rev FROM {table} WHERE id = ?1 AND {}",
                    scope.syncs("owner")
                ),
                [entry.id],
                |row| row.get(0),
            )
            .optional()?;
        let insert = match (current, seen) {
            (None, None) => true,
            (Some(rev), Some(seen)) if rev == seen => false,
            _ => return Ok(PutSynced::Changed),
        };
        check(&tx)?;
        // ?1 id, ?2 owner, then the own columns, then the times and the deletion.
        let mut values: Vec<&dyn ToSql> = vec![&entry.id, &owner];
        values.extend(entry.columns.iter().map(|(_, value)| *value));
        let at = values.len();
        values.extend([
            &entry.created_at_ms as &dyn ToSql,
            &entry.updated_at_ms,
            &deleted_at,
        ]);
        let (created, updated, deleted) = (at + 1, at + 2, at + 3);
        let sql = if insert {
            let names: Vec<&str> = entry.columns.iter().map(|(name, _)| *name).collect();
            let marks: Vec<String> = (3..=values.len()).map(|n| format!("?{n}")).collect();
            format!(
                "INSERT INTO {table} (id, owner, {}, created_at, updated_at, deleted_at,
                     rev, server_rev)
                 VALUES (?1, ?2, {}, 1, 1)",
                names.join(", "),
                marks.join(", ")
            )
        } else {
            let set: Vec<String> = entry
                .columns
                .iter()
                .enumerate()
                .map(|(i, (name, _))| format!("{name} = ?{}", i + 3))
                .collect();
            format!(
                "UPDATE {table} SET {}, created_at = MIN(created_at, ?{created}),
                     updated_at = ?{updated}, deleted_at = ?{deleted},
                     rev = rev + 1, server_rev = rev + 1
                 WHERE id = ?1 AND owner = ?2",
                set.join(", ")
            )
        };
        tx.execute(&sql, params_from_iter(values))?;
        after(&tx)?;
        tx.commit()?;
        Ok(PutSynced::Done)
    }
}
