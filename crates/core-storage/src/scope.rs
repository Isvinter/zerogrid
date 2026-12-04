//! Whose entries the storage sees. Tracks, routes, recordings, paired devices
//! and uploads carry an owner; what hangs on a track (sections, points, media,
//! the flight of the log, answered pairs) belongs to the track's owner.
//!
//! Every query of these tables takes its condition from [`Scope::owns`] or
//! [`Scope::owns_track`], the one place that turns a scope into SQL.

use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use uuid::Uuid;

use crate::{Storage, StorageError};

/// Whose entries the storage sees and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Entries of no account: a device that never signed in.
    Unowned,
    Owner(Uuid),
    /// Signed out: reads find nothing, creating fails with `StorageError::NoOwner`.
    Nobody,
}

impl Scope {
    /// SQL condition that the owner in `column` is the one of this scope.
    ///
    /// The owner is written into the SQL, not bound as a parameter, so it can
    /// be added to any statement without renumbering its parameters. It is
    /// the hex of a UUID, never text from outside.
    pub(crate) fn owns(self, column: &str) -> String {
        match self {
            Scope::Unowned => format!("{column} IS NULL"),
            Scope::Owner(user) => format!("{column} IS x'{}'", user.simple()),
            Scope::Nobody => "0".into(),
        }
    }

    /// SQL condition that the track whose id is in `column` belongs to this
    /// scope, deleted tracks included.
    pub(crate) fn owns_track(self, column: &str) -> String {
        format!(
            "{column} IN (SELECT id FROM tracks WHERE {})",
            self.owns("owner")
        )
    }

    /// SQL condition that the track whose id is in `column` is not one of
    /// another owner: it belongs to this scope or does not exist.
    pub(crate) fn not_foreign_track(self, column: &str) -> String {
        format!(
            "{column} NOT IN (SELECT id FROM tracks WHERE NOT ({}))",
            self.owns("owner")
        )
    }

    /// The owner new entries get.
    pub(crate) fn new_owner(self) -> Result<Option<Uuid>, StorageError> {
        match self {
            Scope::Unowned => Ok(None),
            Scope::Owner(user) => Ok(Some(user)),
            Scope::Nobody => Err(StorageError::NoOwner),
        }
    }
}

/// Entries that belong to no account, as offered to the first one that signs in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct OwnedCounts {
    pub tours: u64,
    pub routes: u64,
    pub flights: u64,
}

/// The tables whose rows carry an owner of their own.
const OWNED_TABLES: [&str; 5] = [
    "tracks",
    "routes",
    "flight_recordings",
    "transfer_devices",
    "transfer_uploads",
];

/// Sets the scope back when dropped, also on a panic.
struct Restore<'a> {
    storage: &'a mut Storage,
    old: Scope,
}

impl Drop for Restore<'_> {
    fn drop(&mut self) {
        self.storage.scope = self.old;
    }
}

impl Storage {
    /// The scope all lists and lookups see; `Unowned` after `open`.
    pub fn scope(&self) -> Scope {
        self.scope
    }

    pub fn set_scope(&mut self, scope: Scope) {
        self.scope = scope;
    }

    /// Runs `f` under another scope and restores the old one, also on error.
    pub fn with_scope<T>(&mut self, scope: Scope, f: impl FnOnce(&mut Storage) -> T) -> T {
        let restore = Restore {
            old: self.scope,
            storage: self,
        };
        restore.storage.scope = scope;
        f(&mut *restore.storage)
    }

    /// Not deleted, finished entries without owner; `flights` are tracks of the
    /// activity flight, `tours` the others. Whatever the scope.
    pub fn unowned_counts(&self) -> Result<OwnedCounts, StorageError> {
        let count = |sql: &str| -> Result<u64, StorageError> {
            let n: i64 = self.conn.query_row(sql, [], |row| row.get(0))?;
            u64::try_from(n).map_err(|_| StorageError::Corrupt("negative count".into()))
        };
        let tracks = "SELECT COUNT(*) FROM tracks
             WHERE owner IS NULL AND deleted_at IS NULL AND state = 'finished'";
        Ok(OwnedCounts {
            tours: count(&format!("{tracks} AND activity <> 'flight'"))?,
            routes: count(
                "SELECT COUNT(*) FROM routes WHERE owner IS NULL AND deleted_at IS NULL",
            )?,
            flights: count(&format!("{tracks} AND activity = 'flight'"))?,
        })
    }

    /// Gives every entry without owner (all five tables, deleted ones too) to
    /// `owner`, in one transaction. Whatever the scope.
    pub fn claim_unowned(&mut self, owner: Uuid) -> Result<(), StorageError> {
        let tx = crate::transaction::atomic(&mut self.conn)?;
        for table in OWNED_TABLES {
            tx.execute(
                &format!("UPDATE {table} SET owner = ?1 WHERE owner IS NULL"),
                [owner],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Fails with [`StorageError::OtherOwner`] if `table` has a row `id` of
    /// another owner than the scope's. `table` is one of [`OWNED_TABLES`].
    pub(crate) fn refuse_foreign(&self, table: &str, id: Uuid) -> Result<(), StorageError> {
        let sql = format!(
            "SELECT 1 FROM {table} WHERE id = ?1 AND NOT ({})",
            self.scope.owns("owner")
        );
        let foreign: Option<i64> = self
            .conn
            .query_row(&sql, params![id], |row| row.get(0))
            .optional()?;
        match foreign {
            Some(_) => Err(StorageError::OtherOwner),
            None => Ok(()),
        }
    }
}
