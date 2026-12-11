//! Gear and packing modules of an owner. The category of a piece of gear and
//! the data of a module are text here; `core-pack` gives them their meaning.
//!
//! Every change counts up `rev` and a delete leaves a tombstone, so that they
//! are synchronised like routes (see `pack_sync`).

use rusqlite::{Connection, OptionalExtension, Row, params};
use uuid::Uuid;

use crate::scope::Scope;
use crate::sync::local_change;
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// What is written of a piece of gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GearFields<'a> {
    pub name: &'a str,
    pub category: &'a str,
    pub weight_g: Option<u32>,
    /// Worn on the body rather than carried.
    pub worn: bool,
}

/// A stored piece of gear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GearRow {
    pub id: Uuid,
    pub name: String,
    pub category: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
    pub updated_at_ms: i64,
    pub rev: i64,
}

/// A stored packing module; `data_json` as it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRow {
    pub id: Uuid,
    pub name: String,
    pub data_json: String,
    pub updated_at_ms: i64,
    pub rev: i64,
}

/// The packing list of a route; `data_json` as it was given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackListRow {
    pub id: Uuid,
    pub route_id: Uuid,
    pub data_json: String,
    pub updated_at_ms: i64,
    pub rev: i64,
}

/// Namespace of the ids of packing lists: the id of a list is derived from
/// the id of its route, so that every device names it the same.
pub const PACK_LIST_NAMESPACE: Uuid = Uuid::from_u128(0x6f0c1b9e_5d0a_4c7e_9a41_70a3c1e5b2d4);

/// The id of the packing list of `route`.
pub fn pack_list_id(route: Uuid) -> Uuid {
    Uuid::new_v5(&PACK_LIST_NAMESPACE, route.as_bytes())
}

impl Storage {
    /// Stores a new piece of gear and returns its id.
    pub fn save_gear(&mut self, fields: &GearFields, now_ms: i64) -> Result<Uuid, StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        let id = Uuid::now_v7();
        tx.execute(
            "INSERT INTO gear (id, owner, name, category, weight_g, worn, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7)",
            params![
                id,
                owner,
                fields.name,
                fields.category,
                fields.weight_g,
                fields.worn,
                now_ms
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn update_gear(
        &mut self,
        id: Uuid,
        fields: &GearFields,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE gear SET name = ?2, category = ?3, weight_g = ?4, worn = ?5, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
            local_change("?6"),
            self.scope.owns("owner")
        );
        self.change_one(
            id,
            &sql,
            params![
                id,
                fields.name,
                fields.category,
                fields.weight_g,
                fields.worn,
                now_ms
            ],
        )
    }

    /// Marks a piece of gear as deleted. The row stays as a tombstone.
    pub fn delete_gear(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError> {
        self.delete_entry("gear", id, now_ms)
    }

    /// The gear that is not deleted, in the order it was made.
    pub fn list_gear(&self) -> Result<Vec<GearRow>, StorageError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT id, name, category, weight_g, worn, updated_at, rev FROM gear
             WHERE deleted_at IS NULL AND {}
             ORDER BY created_at, id",
            self.scope.owns("owner")
        ))?;
        let rows = statement.query_map([], gear_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Stores a new packing module and returns its id.
    pub fn save_module(
        &mut self,
        name: &str,
        data_json: &str,
        now_ms: i64,
    ) -> Result<Uuid, StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        let id = Uuid::now_v7();
        tx.execute(
            "INSERT INTO pack_modules (id, owner, name, data_json, created_at, updated_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
            params![id, owner, name, data_json, now_ms],
        )?;
        tx.commit()?;
        Ok(id)
    }

    pub fn update_module(
        &mut self,
        id: Uuid,
        name: &str,
        data_json: &str,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE pack_modules SET name = ?2, data_json = ?3, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
            local_change("?4"),
            self.scope.owns("owner")
        );
        self.change_one(id, &sql, params![id, name, data_json, now_ms])
    }

    /// Marks a packing module as deleted. The row stays as a tombstone.
    pub fn delete_module(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError> {
        self.delete_entry("pack_modules", id, now_ms)
    }

    /// The packing modules that are not deleted, in the order they were made.
    pub fn list_modules(&self) -> Result<Vec<ModuleRow>, StorageError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT id, name, data_json, updated_at, rev FROM pack_modules
             WHERE deleted_at IS NULL AND {}
             ORDER BY created_at, id",
            self.scope.owns("owner")
        ))?;
        let rows = statement.query_map([], |row| {
            Ok(ModuleRow {
                id: row.get(0)?,
                name: row.get(1)?,
                data_json: row.get(2)?,
                updated_at_ms: row.get(3)?,
                rev: row.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The live packing list of a live route of this scope. A list whose
    /// route is deleted or not here (yet) is none.
    pub fn pack_list(&self, route: Uuid) -> Result<Option<PackListRow>, StorageError> {
        Ok(self
            .conn
            .query_row(
                &format!("{} AND route_id = ?1", self.live_lists_sql()),
                [route],
                pack_list_row,
            )
            .optional()?)
    }

    /// The live packing lists of the live routes of this scope, in no order.
    pub fn pack_lists(&self) -> Result<Vec<PackListRow>, StorageError> {
        let mut stmt = self.conn.prepare(&self.live_lists_sql())?;
        let rows = stmt.query_map([], pack_list_row)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The query of the live packing lists of live routes of this scope, as
    /// [`pack_list_row`] reads them.
    fn live_lists_sql(&self) -> String {
        format!(
            "SELECT id, route_id, data_json, updated_at, rev FROM pack_lists
             WHERE deleted_at IS NULL AND {}
             AND EXISTS (SELECT 1 FROM routes r
                 WHERE r.id = pack_lists.route_id AND r.deleted_at IS NULL AND {})",
            self.scope.owns("owner"),
            self.scope.owns("r.owner")
        )
    }

    /// Creates the packing list of a route, or changes it, or brings a deleted
    /// one back; one local change. The route must be live and of this scope
    /// ([`StorageError::NotFound`] otherwise); the list has the owner of the
    /// route. [`StorageError::OtherOwner`] if the list row is another owner's.
    pub fn put_pack_list(
        &mut self,
        route: Uuid,
        data_json: &str,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner: Option<Option<Uuid>> = tx
            .query_row(
                &format!(
                    "SELECT owner FROM routes WHERE id = ?1 AND deleted_at IS NULL AND {}",
                    self.scope.owns("owner")
                ),
                [route],
                |row| row.get(0),
            )
            .optional()?;
        let Some(owner) = owner else {
            return Err(StorageError::NotFound(route));
        };
        let id = pack_list_id(route);
        let existing: Option<Option<Uuid>> = tx
            .query_row("SELECT owner FROM pack_lists WHERE id = ?1", [id], |row| {
                row.get(0)
            })
            .optional()?;
        match existing {
            None => {
                tx.execute(
                    "INSERT INTO pack_lists (id, route_id, owner, data_json, created_at, updated_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?5)",
                    params![id, route, owner, data_json, now_ms],
                )?;
            }
            Some(list_owner) if list_owner == owner => {
                tx.execute(
                    &format!(
                        "UPDATE pack_lists SET data_json = ?2, deleted_at = NULL, {} WHERE id = ?1",
                        local_change("?3")
                    ),
                    params![id, data_json, now_ms],
                )?;
            }
            Some(_) => return Err(StorageError::OtherOwner),
        }
        tx.commit()?;
        Ok(())
    }

    /// Marks the packing list of a route as deleted. The row stays as a
    /// tombstone; [`StorageError::NotFound`] (with the id of the list) if the
    /// route has no live one in this scope.
    pub fn delete_pack_list(&mut self, route: Uuid, now_ms: i64) -> Result<(), StorageError> {
        self.delete_entry("pack_lists", pack_list_id(route), now_ms)
    }

    /// Sets `deleted_at` on the live row `id` of `table` in the scope, as a change.
    /// `table` is one of the tables of this module, never text from outside.
    fn delete_entry(&mut self, table: &str, id: Uuid, now_ms: i64) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE {table} SET deleted_at = MAX(?2, updated_at + 1), {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
            local_change("?2"),
            self.scope.owns("owner")
        );
        self.change_one(id, &sql, params![id, now_ms])
    }

    /// Runs an update of one row; [`StorageError::NotFound`] if it changed none.
    fn change_one(
        &mut self,
        id: Uuid,
        sql: &str,
        params: impl rusqlite::Params,
    ) -> Result<(), StorageError> {
        match self.conn.execute(sql, params)? {
            0 => Err(StorageError::NotFound(id)),
            _ => Ok(()),
        }
    }
}

/// Deletes the live packing list of `route` in `scope`, if there is one, as
/// a local change at `now_ms`: it goes with its route, whether the route was
/// deleted here or by the server. `conn` is the transaction of the route's deletion.
pub(crate) fn delete_list_of_route(
    conn: &Connection,
    scope: Scope,
    route: Uuid,
    now_ms: i64,
) -> Result<(), StorageError> {
    conn.execute(
        &format!(
            "UPDATE pack_lists SET deleted_at = MAX(?2, updated_at + 1), {}
             WHERE route_id = ?1 AND deleted_at IS NULL AND {}",
            local_change("?2"),
            scope.owns("owner")
        ),
        params![route, now_ms],
    )?;
    Ok(())
}

fn pack_list_row(row: &Row) -> rusqlite::Result<PackListRow> {
    Ok(PackListRow {
        id: row.get(0)?,
        route_id: row.get(1)?,
        data_json: row.get(2)?,
        updated_at_ms: row.get(3)?,
        rev: row.get(4)?,
    })
}

fn gear_row(row: &Row) -> rusqlite::Result<GearRow> {
    Ok(GearRow {
        id: row.get(0)?,
        name: row.get(1)?,
        category: row.get(2)?,
        weight_g: row.get(3)?,
        worn: row.get(4)?,
        updated_at_ms: row.get(5)?,
        rev: row.get(6)?,
    })
}
