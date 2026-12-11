//! Gear and packing modules of an owner. The category of a piece of gear and
//! the data of a module are text here; `core-pack` gives them their meaning.
//!
//! Every change counts up `rev` and a delete leaves a tombstone, so that they
//! can be synchronised later like routes.

use rusqlite::{Row, params};
use uuid::Uuid;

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
