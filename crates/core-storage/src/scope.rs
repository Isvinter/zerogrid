//! Whose entries the storage sees. Tracks, routes, recordings, paired devices,
//! uploads, gear, packing modules and packing lists carry an owner; what hangs
//! on a track (sections, points, media, the flight of the log, answered pairs)
//! belongs to the track's owner. Contacts, messages and read marks always have
//! an owner; a message is keyed by its owner and its id, as every account
//! holds its own copy (see `messages`).
//!
//! Every query of these tables takes its condition from [`Scope::owns`] or
//! [`Scope::owns_track`], the one place that turns a scope into SQL; what is
//! synchronised from [`Scope::syncs`] and its relatives.

use rusqlite::{Connection, OptionalExtension, params};
use serde::Serialize;
use uuid::Uuid;

use crate::{Storage, StorageError};

/// Whose entries the storage sees and writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scope {
    /// Entries of no account: a device that never signed in. Creating fails
    /// with `StorageError::NoOwner` once the device has an account.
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

    /// Like [`Scope::owns`], for what is synchronised: only the entries of an
    /// account are, so under `Unowned` and `Nobody` nothing is.
    pub(crate) fn syncs(self, column: &str) -> String {
        match self {
            Scope::Owner(_) => self.owns(column),
            Scope::Unowned | Scope::Nobody => "0".into(),
        }
    }

    /// Like [`Scope::owns_track`], for what is synchronised.
    pub(crate) fn syncs_track(self, column: &str) -> String {
        format!(
            "{column} IN (SELECT id FROM tracks WHERE {})",
            self.syncs("owner")
        )
    }

    /// SQL condition that the entry whose id is in `column`, a track, a
    /// medium, a route, a flight recording, a piece of gear, a packing module,
    /// a packing list or body data, is synchronised in this scope. The files and
    /// problems of an entry belong to the owner of its track, route,
    /// recording or packing entry; those of a recording that is not here yet
    /// to the account that awaits it (see [`Scope::awaits`]).
    pub(crate) fn syncs_item(self, column: &str) -> String {
        format!(
            "({column} IN (SELECT id FROM tracks WHERE {owns}) OR {column} IN
                (SELECT id FROM track_media WHERE {}) OR {column} IN
                (SELECT id FROM routes WHERE {owns}) OR {column} IN
                (SELECT id FROM flight_recordings WHERE {owns}) OR {column} IN
                (SELECT id FROM gear WHERE {owns}) OR {column} IN
                (SELECT id FROM pack_modules WHERE {owns}) OR {column} IN
                (SELECT id FROM pack_lists WHERE {owns}) OR {column} IN
                (SELECT id FROM body_profiles WHERE {owns}) OR {})",
            self.syncs_track("track_id"),
            self.awaits(column),
            owns = self.syncs("owner"),
        )
    }

    /// SQL condition that the id in `column` is a recording the scope awaits
    /// without a problem and that is no recording of anybody on this device:
    /// its file is fetched, and its row is made with the file. One whose id is
    /// a recording of another account is never one of this scope, as files and
    /// problems are stored by id alone.
    pub(crate) fn awaits(self, column: &str) -> String {
        format!(
            "({column} IN (SELECT item_id FROM sync_awaited WHERE problem IS NULL AND {})
              AND {column} NOT IN (SELECT id FROM flight_recordings))",
            self.syncs("owner")
        )
    }

    /// The account whose entries are synchronised; `StorageError::NoOwner`
    /// under `Unowned` and `Nobody`.
    pub(crate) fn sync_owner(self) -> Result<Uuid, StorageError> {
        match self {
            Scope::Owner(user) => Ok(user),
            Scope::Unowned | Scope::Nobody => Err(StorageError::NoOwner),
        }
    }

    /// The owner new entries get. `conn` is the transaction of the create.
    ///
    /// Once the device has an account, nothing more is created without
    /// owner: the first sign-in gave all such entries to its account, and one
    /// created after that would be nobody's and offered to the next account
    /// that signs in. This is an import that read its owner before that sign-in
    /// (`StorageError::NoOwner`); tried again, it reads the new one. Checked in
    /// the transaction of the create, so a claim cannot come in between.
    pub(crate) fn new_owner(self, conn: &Connection) -> Result<Option<Uuid>, StorageError> {
        match self {
            Scope::Unowned => {
                let accounts: bool =
                    conn.query_row("SELECT EXISTS (SELECT 1 FROM accounts)", [], |row| {
                        row.get(0)
                    })?;
                match accounts {
                    true => Err(StorageError::NoOwner),
                    false => Ok(None),
                }
            }
            Scope::Owner(user) => Ok(Some(user)),
            Scope::Nobody => Err(StorageError::NoOwner),
        }
    }
}

/// Entries that belong to no account, as offered to the first one that signs in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct OwnedCounts {
    pub tours: u64,
    pub routes: u64,
    pub flights: u64,
    pub gear: u64,
    pub modules: u64,
}

/// The tables whose rows carry an owner of their own.
const OWNED_TABLES: [&str; 8] = [
    "tracks",
    "routes",
    "flight_recordings",
    "transfer_devices",
    "transfer_uploads",
    "gear",
    "pack_modules",
    "pack_lists",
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
    /// activity flight, `tours` the others; `gear` and `modules` the pieces of
    /// gear and packing modules not deleted. Whatever the scope.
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
            gear: count("SELECT COUNT(*) FROM gear WHERE owner IS NULL AND deleted_at IS NULL")?,
            modules: count(
                "SELECT COUNT(*) FROM pack_modules WHERE owner IS NULL AND deleted_at IS NULL",
            )?,
        })
    }

    /// Gives every entry without owner (all tables with an owner, deleted ones
    /// too) to `owner`, in one transaction. Whatever the scope. The body data
    /// without owner goes along if the account has none.
    pub fn claim_unowned(&mut self, owner: Uuid) -> Result<(), StorageError> {
        let tx = crate::transaction::atomic(&mut self.conn)?;
        for table in OWNED_TABLES {
            tx.execute(
                &format!("UPDATE {table} SET owner = ?1 WHERE owner IS NULL"),
                [owner],
            )?;
        }
        // The body data goes with the user id as its id, if the account has
        // none yet; otherwise it stays with nobody.
        tx.execute(
            "UPDATE body_profiles SET owner = ?1, id = ?1
             WHERE owner IS NULL AND NOT EXISTS (SELECT 1 FROM body_profiles WHERE id = ?1)",
            [owner],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Fails with [`StorageError::OtherOwner`] if `table` has a row `id` of
    /// another owner than the scope's. `table` is one of [`OWNED_TABLES`].
    pub(crate) fn refuse_foreign(&self, table: &str, id: Uuid) -> Result<(), StorageError> {
        refuse_foreign(&self.conn, self.scope, table, id)
    }
}

/// [`Storage::refuse_foreign`] in `conn`, such as a transaction, for `scope`.
pub(crate) fn refuse_foreign(
    conn: &Connection,
    scope: Scope,
    table: &str,
    id: Uuid,
) -> Result<(), StorageError> {
    let sql = format!(
        "SELECT 1 FROM {table} WHERE id = ?1 AND NOT ({})",
        scope.owns("owner")
    );
    let foreign: Option<i64> = conn
        .query_row(&sql, params![id], |row| row.get(0))
        .optional()?;
    match foreign {
        Some(_) => Err(StorageError::OtherOwner),
        None => Ok(()),
    }
}
