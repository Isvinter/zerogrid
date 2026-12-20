//! The body data of the scope's owner, one row per owner, and the key that
//! encrypts it for the server.
//!
//! The row is plain on the device. `rev` counts local changes; the entry is
//! changed while `rev > server_rev`. Neither the profile nor the key shows in
//! a `Debug` output or an error text.

use rusqlite::{OptionalExtension, params};
use uuid::Uuid;

use core_track::BodyProfile;

use crate::scope::Scope;
use crate::sync::{local_change, not_hopeless};
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// The most extra load a tour can carry, in grams (100 kg).
pub const MAX_EXTRA_LOAD_G: u32 = 100_000;

/// The body data as stored.
#[derive(Clone, PartialEq)]
pub struct BodyRow {
    pub profile: BodyProfile,
    pub updated_at_ms: i64,
    /// Changed here since the server had it (`rev > server_rev`).
    pub changed: bool,
    /// What the server last named for the entry.
    pub server_mark: Option<String>,
    /// An entry of the server that could not be read, kept as it came.
    pub held_json: Option<String>,
}

impl std::fmt::Debug for BodyRow {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("BodyRow")
            .field("changed", &self.changed)
            .finish_non_exhaustive()
    }
}

/// The ids of the changed body data to send (at most the one of the scope).
pub(crate) fn changed_body(scope: Scope) -> String {
    format!(
        "SELECT e.id FROM body_profiles e
         WHERE e.rev > e.server_rev AND {} AND {}
         ORDER BY e.updated_at, e.id",
        scope.syncs("e.owner"),
        not_hopeless("e")
    )
}

/// The ids of the changed body data that wait for a round (at most the one of
/// the scope): not those that wait for the password instead, as the account
/// has no key here, or the server holds an entry of another key and the key
/// here may not replace it (it is not fresh).
///
/// This approximates `step` in core-app's `sync/profile.rs`, which compares
/// key marks storage cannot compute. It differs where the server's entry is
/// of another key but is not held here: the key was replaced by one that is
/// not fresh (the password given offline) after the entry of the old key had
/// been read. `step` asks for the password; this counts the body as waiting.
/// It also counts body data held back for an entry of a newer format, which
/// `step` leaves alone until the app is updated.
pub(crate) fn waiting_body(scope: Scope) -> String {
    format!(
        "SELECT e.id FROM body_profiles e JOIN accounts a ON a.user_id = e.owner
         WHERE e.rev > e.server_rev AND {} AND {}
             AND a.profile_key IS NOT NULL
             AND (e.held_json IS NULL OR a.profile_key_fresh <> 0)",
        scope.syncs("e.owner"),
        not_hopeless("e")
    )
}

/// json, updated_at, changed, server_mark, held_json.
type RawBody = (String, i64, bool, Option<String>, Option<String>);

fn unreadable() -> StorageError {
    // No detail: a parse error may quote the value.
    StorageError::Corrupt("the stored body data cannot be read".into())
}

fn to_json(profile: &BodyProfile) -> Result<String, StorageError> {
    serde_json::to_string(&profile.clone().normalized()).map_err(|_| unreadable())
}

impl Storage {
    /// The body data of the scope; `None` if there are none. Stored data that
    /// cannot be read is an error (`is_damage`), not "none", so that it is
    /// not overwritten unseen.
    pub fn body(&self) -> Result<Option<BodyRow>, StorageError> {
        let sql = format!(
            "SELECT json, updated_at, rev > server_rev, server_mark, held_json
             FROM body_profiles WHERE {}",
            self.scope.owns("owner")
        );
        let raw: Option<RawBody> = self
            .conn
            .query_row(&sql, [], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .optional()?;
        let Some((json, updated_at_ms, changed, server_mark, held_json)) = raw else {
            return Ok(None);
        };
        let profile: BodyProfile = serde_json::from_str(&json).map_err(|_| unreadable())?;
        Ok(Some(BodyRow {
            profile: profile.normalized(),
            updated_at_ms,
            changed,
            server_mark,
            held_json,
        }))
    }

    /// Stores the body data as a local change.
    pub fn save_body(&mut self, profile: &BodyProfile, now_ms: i64) -> Result<(), StorageError> {
        let json = to_json(profile)?;
        let scope = self.scope;
        let tx = atomic(&mut self.conn)?;
        let sql = format!(
            "UPDATE body_profiles SET json = ?1, {} WHERE {}",
            local_change("?2"),
            scope.owns("owner")
        );
        if tx.execute(&sql, params![json, now_ms])? == 0 {
            let owner = scope.new_owner(&tx)?;
            tx.execute(
                "INSERT INTO body_profiles (id, owner, json, updated_at) VALUES (?1, ?2, ?3, ?4)",
                params![owner.unwrap_or(Uuid::nil()), owner, json, now_ms],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Takes over the body data of the server, which named it `mark`; not a
    /// change here, and a held entry is dropped. With `keep_changed` the row
    /// stays changed (or becomes so) as `profile` is a merged result that the
    /// server does not have yet.
    pub fn put_server_body(
        &mut self,
        profile: &BodyProfile,
        updated_at_ms: i64,
        mark: &str,
        keep_changed: bool,
    ) -> Result<(), StorageError> {
        let json = to_json(profile)?;
        let scope = self.scope;
        let user = scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let sql = format!(
            "UPDATE body_profiles SET json = ?1, updated_at = ?2, server_mark = ?3,
                 held_json = NULL,
                 rev = CASE WHEN ?4 THEN MAX(rev, server_rev + 1) ELSE rev END,
                 server_rev = CASE WHEN ?4 THEN server_rev ELSE rev END
             WHERE {}",
            scope.owns("owner")
        );
        if tx.execute(&sql, params![json, updated_at_ms, mark, keep_changed])? == 0 {
            tx.execute(
                "INSERT INTO body_profiles
                     (id, owner, json, updated_at, rev, server_rev, server_mark)
                 VALUES (?1, ?1, ?2, ?3, 1, ?4, ?5)",
                params![user, json, updated_at_ms, i64::from(!keep_changed), mark],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Keeps an entry of the server that cannot be read (`mark` is what the
    /// server named for it). Without a row of its own a row with empty body
    /// data that counts as sent is made to hold it.
    pub fn hold_server_body(&mut self, item_json: &str, mark: &str) -> Result<(), StorageError> {
        let scope = self.scope;
        let user = scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let sql = format!(
            "UPDATE body_profiles SET held_json = ?1, server_mark = ?2 WHERE {}",
            scope.owns("owner")
        );
        if tx.execute(&sql, params![item_json, mark])? == 0 {
            tx.execute(
                "INSERT INTO body_profiles
                     (id, owner, json, updated_at, rev, server_rev, server_mark, held_json)
                 VALUES (?1, ?1, ?2, 0, 1, 1, ?3, ?4)",
                params![user, to_json(&BodyProfile::new())?, mark, item_json],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The server has `rev` of the body data under `mark`: the row counts as
    /// unchanged if `rev` is still the current one; what the server is known
    /// to have never goes down. A held entry is dropped.
    pub fn mark_body_sent(&mut self, rev: i64, mark: &str) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE body_profiles SET server_rev = MAX(server_rev, MIN(?1, rev)), server_mark = ?2,
                 held_json = NULL
             WHERE {}",
            self.scope.owns("owner")
        );
        match self.conn.execute(&sql, params![rev, mark])? {
            0 => Err(StorageError::NotFound(self.scope.sync_owner()?)),
            _ => Ok(()),
        }
    }

    /// What the server has of the body data is no entry this device can use
    /// (deleted, or unreadable) under `mark` (`None`: no mark can be read):
    /// the server's mark is noted, a held entry dropped. The body data here
    /// and whether they are changed stay as they are. Nothing without a row.
    pub fn note_server_body(&mut self, mark: Option<&str>) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE body_profiles SET server_mark = ?1, held_json = NULL WHERE {}",
            self.scope.owns("owner")
        );
        self.conn.execute(&sql, params![mark])?;
        Ok(())
    }

    /// A password changed at the server: the new check value and the new,
    /// fresh key of the account `user` are stored, and its body data (if
    /// any) count as changed so that they go up sealed with that key. All or
    /// nothing; [`StorageError::NotFound`] without the account. Whatever the
    /// scope.
    pub fn store_new_password(
        &mut self,
        user: Uuid,
        verifier: &str,
        key: &[u8],
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            "UPDATE accounts SET verifier = ?2, profile_key = ?3, profile_key_fresh = 1
             WHERE user_id = ?1",
            params![user, verifier, key],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(user));
        }
        tx.execute(
            &format!(
                "UPDATE body_profiles SET {} WHERE owner = ?1",
                local_change("?2")
            ),
            params![user, now_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Sets the extra load of a tour in grams (`None` removes it) as a local
    /// change of the tour. [`StorageError::NotFound`] if it is no live tour of
    /// the scope; [`StorageError::Invalid`] above 100 kg.
    pub fn set_extra_load(
        &mut self,
        track: Uuid,
        grams: Option<u32>,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        if grams.is_some_and(|g| g > MAX_EXTRA_LOAD_G) {
            return Err(StorageError::Invalid("extra load above 100 kg".into()));
        }
        let sql = format!(
            "UPDATE tracks SET extra_load_g = ?2, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
            local_change("?3"),
            self.scope.owns("owner")
        );
        match self.conn.execute(&sql, params![track, grams, now_ms])? {
            0 => Err(StorageError::NotFound(track)),
            _ => Ok(()),
        }
    }

    /// The key of the body data of an account and whether it is fresh (made
    /// or changed here); `None` if there is none. Whatever the scope.
    pub fn profile_key(&self, user: Uuid) -> Result<Option<(Vec<u8>, bool)>, StorageError> {
        let found: Option<(Option<Vec<u8>>, bool)> = self
            .conn
            .query_row(
                "SELECT profile_key, profile_key_fresh FROM accounts WHERE user_id = ?1",
                [user],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        Ok(found.and_then(|(key, fresh)| key.map(|key| (key, fresh))))
    }

    /// Stores the key of an account. [`StorageError::NotFound`] without the account.
    pub fn set_profile_key(
        &mut self,
        user: Uuid,
        key: &[u8],
        fresh: bool,
    ) -> Result<(), StorageError> {
        match self.conn.execute(
            "UPDATE accounts SET profile_key = ?2, profile_key_fresh = ?3 WHERE user_id = ?1",
            params![user, key, fresh],
        )? {
            0 => Err(StorageError::NotFound(user)),
            _ => Ok(()),
        }
    }

    /// The key is no longer fresh. [`StorageError::NotFound`] without the account.
    pub fn settle_profile_key(&mut self, user: Uuid) -> Result<(), StorageError> {
        match self.conn.execute(
            "UPDATE accounts SET profile_key_fresh = 0 WHERE user_id = ?1",
            [user],
        )? {
            0 => Err(StorageError::NotFound(user)),
            _ => Ok(()),
        }
    }
}
