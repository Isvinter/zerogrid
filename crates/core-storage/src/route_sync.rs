//! What only the synchronisation of routes needs of the storage: a route as
//! the server sees it, the server's state and its plan taken over without
//! counting as a change, and raising what an account synchronises.
//!
//! The `rev` the server has of a route is its `server_rev`; `synced_rev` and
//! `source_rev` of routes belong to the takeover from the desktop and are
//! never touched here. A route the server named whose plan is not here yet
//! has `plan_json = ''`: it is synchronised, but not listed until its plan
//! arrives. The rules of scopes are those of `sync`.

use std::collections::HashMap;

use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::flight_sync::forget_unsent_flight_deletions;
use crate::pack::delete_list_of_route;
use crate::pack_sync::start_pack_sync;
use crate::scope::{Scope, refuse_foreign};
use crate::sync::{PutSynced, SyncState, not_hopeless};
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// The role of the file that holds the plan of a route.
pub(crate) const PLAN_ROLE: &str = "plan";

/// A route as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncRoute {
    pub id: Uuid,
    pub name: String,
    pub profile: String,
    pub distance_m: f64,
    pub ascent_m: Option<f64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    /// The plan is stored here; false while it is still to be fetched.
    pub has_plan: bool,
    /// The name of the sender, for a route taken from a message. The state
    /// of the server may name none although there is one, as apps that do
    /// not know it leave it out.
    pub taken_from: Option<String>,
}

/// SQL condition that the route of `alias` has a file row of its plan that
/// meets `condition` (on `f`).
fn plan_row(alias: &str, condition: &str) -> String {
    format!(
        "EXISTS (SELECT 1 FROM sync_files f
             WHERE f.item_id = {alias}.id AND f.role = '{PLAN_ROLE}' AND {condition})"
    )
}

/// SQL condition that the plan of the route of `alias` is here and not at
/// the server: its row says so, or there is no row yet.
fn plan_unsent(alias: &str) -> String {
    format!(
        "({} OR ({alias}.plan_json <> '' AND NOT {}))",
        plan_row(alias, "f.held <> 0 AND f.at_server = 0"),
        plan_row(alias, "1")
    )
}

/// The ids of the changed routes to send, deleted ones included, by time.
pub(crate) fn changed_routes(scope: Scope) -> String {
    format!(
        "SELECT r.id FROM routes r
         WHERE r.rev > r.server_rev AND {} AND {}
         ORDER BY r.updated_at, r.id",
        scope.syncs("r.owner"),
        not_hopeless("r")
    )
}

/// Counts the live routes of the scope that are changed here or whose plan
/// is here and not at the server.
pub(crate) fn unsent_routes(scope: Scope) -> String {
    format!(
        "SELECT COUNT(*) FROM routes r
         WHERE r.deleted_at IS NULL AND {} AND (r.rev > r.server_rev OR {})",
        scope.syncs("r.owner"),
        plan_unsent("r")
    )
}

/// Changed routes whose time is after `limit` get `now_ms` (and a deleted
/// one as its time of deletion), counting as changed. Returns how many.
pub(crate) fn restamp_routes(
    conn: &Connection,
    scope: Scope,
    now_ms: i64,
    limit: i64,
) -> Result<usize, StorageError> {
    Ok(conn.execute(
        &format!(
            "UPDATE routes SET updated_at = ?1, rev = rev + 1,
                 deleted_at = CASE WHEN deleted_at IS NULL THEN NULL ELSE ?1 END
             WHERE rev > server_rev AND updated_at > ?2 AND {}",
            scope.syncs("owner")
        ),
        params![now_ms, limit],
    )?)
}

/// Adds the state of every live route of the scope with a plan or a file
/// row, before its files are looked at: `Error` with a problem at its `rev`,
/// `Waiting` while changed or while its plan is here without a row,
/// `Incomplete` while its plan is not here, else `Synced`. The file loop of
/// `sync_states` then adds `Waiting` for a held row not at the server.
pub(crate) fn route_states(
    conn: &Connection,
    scope: Scope,
    states: &mut HashMap<Uuid, SyncState>,
) -> Result<(), StorageError> {
    let sql = format!(
        "SELECT r.id, r.rev > r.server_rev, r.plan_json <> '', {},
             EXISTS (SELECT 1 FROM sync_problems p WHERE p.item_id = r.id AND p.rev = r.rev)
         FROM routes r
         WHERE r.deleted_at IS NULL AND {}
         AND (r.plan_json <> '' OR EXISTS (SELECT 1 FROM sync_files f WHERE f.item_id = r.id))",
        plan_row("r", "1"),
        scope.syncs("r.owner")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get(0)?,
            row.get(1)?,
            row.get(2)?,
            row.get(3)?,
            row.get(4)?,
        ))
    })?;
    for row in rows {
        let (id, changed, has_plan, has_row, problem): (Uuid, bool, bool, bool, bool) = row?;
        let state = if problem {
            SyncState::Error
        } else if changed || (has_plan && !has_row) {
            SyncState::Waiting
        } else if !has_plan {
            SyncState::Incomplete
        } else {
            SyncState::Synced
        };
        states.insert(id, state);
    }
    Ok(())
}

impl Storage {
    /// A route as it is sent, deleted ones included; [`StorageError::NotFound`]
    /// if the scope synchronises no such route.
    pub fn sync_route(&self, id: Uuid) -> Result<SyncRoute, StorageError> {
        let sql = format!(
            "SELECT name, profile, distance_m, ascent_m, created_at, updated_at,
                 deleted_at IS NOT NULL, plan_json <> '', taken_from
             FROM routes WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], |row| {
                Ok(SyncRoute {
                    id,
                    name: row.get(0)?,
                    profile: row.get(1)?,
                    distance_m: row.get(2)?,
                    ascent_m: row.get(3)?,
                    created_at_ms: row.get(4)?,
                    updated_at_ms: row.get(5)?,
                    deleted: row.get(6)?,
                    has_plan: row.get(7)?,
                    taken_from: row.get(8)?,
                })
            })
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    /// The stored plan text of a route, deleted ones included; `None` while it is not here.
    /// [`StorageError::NotFound`] if the scope synchronises no such route.
    pub fn sync_route_plan(&self, id: Uuid) -> Result<Option<String>, StorageError> {
        let sql = format!(
            "SELECT plan_json FROM routes WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        let plan: String = self
            .conn
            .query_row(&sql, [id], |row| row.get(0))
            .optional()?
            .ok_or(StorageError::NotFound(id))?;
        Ok(Some(plan).filter(|plan| !plan.is_empty()))
    }

    /// Takes the server's state if the route's `rev` is still `seen` (`None`: absent). Name, profile,
    /// distance, ascent, times and the deletion; never the plan. Counts as synchronised.
    ///
    /// An unknown route is created at `rev` 1 without a plan. A known one
    /// gets `rev + 1`, which is also its `server_rev`; its `created_at` stays
    /// the earlier of both, and its origin if the server names none. A deleted route that lives again loses its plan
    /// and reports [`PutSynced::Revived`]. Taking a deletion or a revival
    /// also drops the file row of the plan. Taking a deletion deletes the
    /// route's live packing list as a local change. [`PutSynced::Changed`] if the
    /// route changed since it was seen; nothing is written then.
    /// [`StorageError::OtherOwner`] if the id is another owner's.
    pub fn put_server_route(
        &mut self,
        route: &SyncRoute,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let scope = self.scope;
        let deleted_at = route.deleted.then_some(route.updated_at_ms);
        let tx = atomic(&mut self.conn)?;
        refuse_foreign(&tx, scope, "routes", route.id)?;
        let current: Option<(i64, bool)> = tx
            .query_row(
                &format!(
                    "SELECT rev, deleted_at IS NOT NULL FROM routes WHERE id = ?1 AND {}",
                    scope.syncs("owner")
                ),
                [route.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let put = match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO routes (id, name, profile, distance_m, ascent_m, plan_json,
                         created_at, updated_at, deleted_at, rev, server_rev, owner,
                         taken_from)
                     VALUES (?1, ?2, ?3, ?4, ?5, '', ?6, ?7, ?8, 1, 1, ?9, ?10)",
                    params![
                        route.id,
                        route.name,
                        route.profile,
                        route.distance_m,
                        route.ascent_m,
                        route.created_at_ms,
                        route.updated_at_ms,
                        deleted_at,
                        owner,
                        route.taken_from
                    ],
                )?;
                PutSynced::Done
            }
            (Some((rev, was_deleted)), Some(seen)) if rev == seen => {
                let revived = was_deleted && !route.deleted;
                tx.execute(
                    "UPDATE routes SET name = ?2, profile = ?3, distance_m = ?4, ascent_m = ?5,
                         created_at = MIN(created_at, ?6), updated_at = ?7, deleted_at = ?8,
                         plan_json = CASE WHEN ?9 THEN '' ELSE plan_json END,
                         taken_from = COALESCE(?10, taken_from),
                         rev = rev + 1, server_rev = rev + 1
                     WHERE id = ?1",
                    params![
                        route.id,
                        route.name,
                        route.profile,
                        route.distance_m,
                        route.ascent_m,
                        route.created_at_ms,
                        route.updated_at_ms,
                        deleted_at,
                        revived,
                        route.taken_from
                    ],
                )?;
                // A revived route has no plan here, and a deleted one needs
                // none: the row of its plan goes with it, so that nothing
                // reads as held or to upload. What the server names is
                // written anew by the caller.
                if revived || route.deleted {
                    tx.execute(
                        "DELETE FROM sync_files WHERE item_id = ?1 AND role = ?2",
                        params![route.id, PLAN_ROLE],
                    )?;
                }
                match revived {
                    true => PutSynced::Revived,
                    false => PutSynced::Done,
                }
            }
            _ => return Ok(PutSynced::Changed),
        };
        // Its packing list goes with it, as a change of this device, also one
        // that came before the route; a revived route leaves it deleted.
        if route.deleted {
            delete_list_of_route(&tx, scope, route.id, route.updated_at_ms)?;
        }
        tx.commit()?;
        Ok(put)
    }

    /// The fetched plan of a route whose `rev` is still `seen`; no change of `rev` or `updated_at`.
    /// `Ok(false)` if the route changed meanwhile.
    /// [`StorageError::NotFound`] if the scope synchronises no such route,
    /// [`StorageError::Invalid`] for an empty plan.
    pub fn set_server_plan(
        &mut self,
        id: Uuid,
        plan_json: &str,
        seen: i64,
    ) -> Result<bool, StorageError> {
        self.scope.sync_owner()?;
        if plan_json.is_empty() {
            return Err(StorageError::Invalid(format!("empty plan of route {id}")));
        }
        let synced = self.scope.syncs("owner");
        let tx = atomic(&mut self.conn)?;
        let set = tx.execute(
            &format!("UPDATE routes SET plan_json = ?2 WHERE id = ?1 AND rev = ?3 AND {synced}"),
            params![id, plan_json, seen],
        )?;
        if set == 0 {
            let found: Option<i64> = tx
                .query_row(
                    &format!("SELECT 1 FROM routes WHERE id = ?1 AND {synced}"),
                    [id],
                    |row| row.get(0),
                )
                .optional()?;
            return match found {
                Some(_) => Ok(false),
                None => Err(StorageError::NotFound(id)),
            };
        }
        tx.commit()?;
        Ok(true)
    }

    /// Sets the level and, in the same transaction, the cursor to 0 and every
    /// deleted route that was never at the server (`server_rev = 0`) to
    /// synchronised. Nothing if the level is reached.
    ///
    /// On reaching level 3, deleted flights (`synced_rev = 0`) and deleted
    /// recordings (`server_rev = 0`) that were never at the server count as
    /// synchronised too. On reaching level 4, live packing lists of deleted
    /// routes are deleted as a local change, and deleted gear, packing
    /// modules and packing lists never at the server count as synchronised;
    /// lists whose route is not here stay. Level 5 (messages and read marks)
    /// and level 6 (their attachments) have nothing to clean up. Like the
    /// other calls on accounts, whatever the scope: only the entries of
    /// `user` count. [`StorageError::NotFound`] if there is no such account.
    pub fn raise_sync_level(&mut self, user: Uuid, level: u32) -> Result<bool, StorageError> {
        let tx = atomic(&mut self.conn)?;
        let current: Option<u32> = tx
            .query_row(
                "SELECT sync_level FROM accounts WHERE user_id = ?1",
                [user],
                |row| row.get(0),
            )
            .optional()?;
        let current = current.ok_or(StorageError::NotFound(user))?;
        if current >= level {
            return Ok(false);
        }
        tx.execute(
            "UPDATE accounts SET sync_level = ?2, cursor = 0 WHERE user_id = ?1",
            params![user, level],
        )?;
        // Deleted here before this device synchronised routes: one another
        // device still has comes back instead of being deleted there.
        tx.execute(
            "UPDATE routes SET server_rev = rev
             WHERE deleted_at IS NOT NULL AND server_rev = 0 AND owner = ?1",
            [user],
        )?;
        if current < 3 && level >= 3 {
            forget_unsent_flight_deletions(&tx, user)?;
        }
        if current < 4 && level >= 4 {
            start_pack_sync(&tx, user)?;
        }
        tx.commit()?;
        Ok(true)
    }
}
