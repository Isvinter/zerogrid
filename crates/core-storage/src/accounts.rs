//! The accounts that signed in on this device. Not seen through a scope: the
//! app needs all of them to offer a choice. The device access (`token`) and
//! the local check value of the password (`verifier`) never show in `Debug`.
//! The key of the body data is no field of the row, so it cannot show either
//! (see `body`).

use std::fmt;

use rusqlite::{OptionalExtension, Row, params};
use uuid::Uuid;

use crate::{Storage, StorageError};

/// An account that signed in on this device.
#[derive(Clone, PartialEq, Eq)]
pub struct AccountRow {
    pub user_id: Uuid,
    pub login: String,
    pub display: String,
    /// Address of the server the account belongs to.
    pub server: String,
    /// This device as the server knows it.
    pub device_id: Uuid,
    /// The device access; `None` after it was withdrawn.
    pub token: Option<String>,
    /// Checks the password while the server cannot be reached.
    pub verifier: Option<String>,
    /// Where the synchronisation stopped.
    pub cursor: i64,
    pub added_at: i64,
    pub last_login_at: Option<i64>,
    /// When the last synchronisation round finished.
    pub last_sync_at: Option<i64>,
    /// What this device has learnt to synchronise for the account: 1 tours,
    /// 2 also routes. 1 unless raised, see [`Storage::raise_sync_level`].
    pub sync_level: u32,
}

impl fmt::Debug for AccountRow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted = |secret: &Option<String>| secret.as_ref().map(|_| "[redacted]");
        f.debug_struct("AccountRow")
            .field("user_id", &self.user_id)
            .field("login", &self.login)
            .field("display", &self.display)
            .field("server", &self.server)
            .field("device_id", &self.device_id)
            .field("token", &redacted(&self.token))
            .field("verifier", &redacted(&self.verifier))
            .field("cursor", &self.cursor)
            .field("added_at", &self.added_at)
            .field("last_login_at", &self.last_login_at)
            .field("last_sync_at", &self.last_sync_at)
            .field("sync_level", &self.sync_level)
            .finish()
    }
}

const ACCOUNT_COLUMNS: &str = "user_id, login, display, server, device_id, token, verifier, cursor,
    added_at, last_login_at, last_sync_at, sync_level";

fn account_of(row: &Row<'_>) -> rusqlite::Result<AccountRow> {
    Ok(AccountRow {
        user_id: row.get(0)?,
        login: row.get(1)?,
        display: row.get(2)?,
        server: row.get(3)?,
        device_id: row.get(4)?,
        token: row.get(5)?,
        verifier: row.get(6)?,
        cursor: row.get(7)?,
        added_at: row.get(8)?,
        last_login_at: row.get(9)?,
        last_sync_at: row.get(10)?,
        sync_level: row.get(11)?,
    })
}

impl Storage {
    /// Stores an account, replacing the one with the same `user_id`.
    pub fn save_account(&mut self, row: &AccountRow) -> Result<(), StorageError> {
        self.conn.execute(
            // An upsert, not a replace: the key of the body data (see `body`) is
            // not part of the row and stays.
            &format!(
                "INSERT INTO accounts ({ACCOUNT_COLUMNS})
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)
                 ON CONFLICT (user_id) DO UPDATE SET
                    login = excluded.login, display = excluded.display,
                    server = excluded.server, device_id = excluded.device_id,
                    token = excluded.token, verifier = excluded.verifier,
                    cursor = excluded.cursor, added_at = excluded.added_at,
                    last_login_at = excluded.last_login_at, last_sync_at = excluded.last_sync_at,
                    sync_level = excluded.sync_level"
            ),
            params![
                row.user_id,
                row.login,
                row.display,
                row.server,
                row.device_id,
                row.token,
                row.verifier,
                row.cursor,
                row.added_at,
                row.last_login_at,
                row.last_sync_at,
                row.sync_level
            ],
        )?;
        Ok(())
    }

    pub fn account(&self, user: Uuid) -> Result<Option<AccountRow>, StorageError> {
        let sql = format!("SELECT {ACCOUNT_COLUMNS} FROM accounts WHERE user_id = ?1");
        Ok(self.conn.query_row(&sql, [user], account_of).optional()?)
    }

    /// Sets where the synchronisation of an account stopped.
    pub fn set_account_cursor(&mut self, user: Uuid, cursor: i64) -> Result<(), StorageError> {
        self.update_account(user, "cursor", cursor)
    }

    /// Sets when the last synchronisation round of an account finished.
    pub fn set_account_synced_at(&mut self, user: Uuid, at_ms: i64) -> Result<(), StorageError> {
        self.update_account(user, "last_sync_at", at_ms)
    }

    /// `column` is a name from this module, never text from outside.
    fn update_account(&mut self, user: Uuid, column: &str, value: i64) -> Result<(), StorageError> {
        let sql = format!("UPDATE accounts SET {column} = ?2 WHERE user_id = ?1");
        match self.conn.execute(&sql, params![user, value])? {
            0 => Err(StorageError::NotFound(user)),
            _ => Ok(()),
        }
    }

    /// All accounts, the first added first.
    pub fn list_accounts(&self) -> Result<Vec<AccountRow>, StorageError> {
        let sql = format!("SELECT {ACCOUNT_COLUMNS} FROM accounts ORDER BY added_at, user_id");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], account_of)?;
        Ok(rows.collect::<Result<_, _>>()?)
    }
}
