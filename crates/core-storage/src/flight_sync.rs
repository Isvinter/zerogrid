//! What only the synchronisation of flight recordings and of the flight log
//! needs of the storage: a flight as the server sees it, the server's state
//! taken over without counting as a change, and the state of each flight.
//!
//! A recording is an entry of its own: its `rev` rises only when it is
//! deleted or made anew, `server_rev` is the `rev` the server has, and its
//! time is `updated_at`, or the end of the recording (`last_ms`) while that is
//! 0, so that the same file has the same time on every device. A flight's
//! mark is its track's (`rev`, `synced_rev`, `updated_at`, `deleted_at`); it
//! changes locally with what the log says of it, its recordings, their times
//! and its answers (see `flights`). Media of flights are synchronised as
//! those of a tour, with the flight as their parent (see `sync`). The rules
//! of scopes are those of `sync`.
//!
//! A recording whose server state was taken before its file arrived has no
//! row yet: its account awaits it (`sync_awaited`), which lets the rows of
//! its files be stored and fetched until the row is made with the file. A
//! state that cannot be taken here is kept there as a problem of the account.

use std::collections::HashMap;

use core_track::TrackStats;
use rusqlite::{Connection, OptionalExtension, params};
use uuid::Uuid;

use crate::flights::{
    FLIGHT_COLUMNS, FlightRow, RECORDING_COLUMNS, RecordingRow, flight_of, launch_columns,
    recording_of,
};
use crate::scope::{Scope, refuse_foreign};
use crate::storage::stats_to_json;
use crate::sync::{PutSynced, SyncState, TIE_MEDIA, local_change, not_hopeless};
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// A flight as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncFlight {
    pub id: Uuid,
    pub name: String,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub row: FlightRow,
    /// Its live recordings, sorted by id.
    pub recordings: Vec<RecordingRow>,
    /// Sorted.
    pub apart: Vec<Uuid>,
    /// The server's state that waits for recordings to arrive, as stored.
    pub pending: Option<String>,
}

/// SQL of the time of a recording; `prefix` is its alias with a dot, or empty.
pub(crate) fn recording_time(prefix: &str) -> String {
    format!("CASE WHEN {prefix}updated_at = 0 THEN {prefix}last_ms ELSE {prefix}updated_at END")
}

/// The SET clause that makes a recording for which the SQL condition
/// `flipped` holds (its deletion changes) a change at `now`: `rev` goes up,
/// and the time is `now` but always after the one before.
pub(crate) fn recording_change(flipped: &str, now: &str) -> String {
    format!(
        "rev = rev + ({flipped}),
         updated_at = CASE WHEN {flipped} THEN MAX({now}, {} + 1) ELSE updated_at END",
        recording_time("")
    )
}

/// SQL condition that a track (no alias) is a live flight of the scope.
pub(crate) fn live_flight(scope: Scope) -> String {
    format!(
        "activity = 'flight' AND deleted_at IS NULL AND {}",
        scope.owns("owner")
    )
}

/// The flight `track` changes locally at `now_ms`, if it is a live one of the scope.
pub(crate) fn change_flight(
    conn: &Connection,
    scope: Scope,
    track: Uuid,
    now_ms: i64,
) -> Result<(), StorageError> {
    conn.execute(
        &format!(
            "UPDATE tracks SET {} WHERE id = ?1 AND {}",
            local_change("?2"),
            live_flight(scope)
        ),
        params![track, now_ms],
    )?;
    Ok(())
}

/// SQL condition that a track (no alias) is a synchronised flight of the
/// scope, deleted ones included: of the activity flight, with a row of the log.
pub(crate) fn synced_flight(scope: Scope) -> String {
    format!(
        "activity = 'flight' AND id IN (SELECT track_id FROM flights) AND {}",
        scope.syncs("owner")
    )
}

/// The ids of the synchronised flights of the scope, deleted ones included.
fn synced_flights(scope: Scope) -> String {
    format!("SELECT id FROM tracks WHERE {}", synced_flight(scope))
}

/// The ids of the changed recordings to send, deleted ones included, by time.
pub(crate) fn changed_recordings(scope: Scope) -> String {
    format!(
        "SELECT r.id FROM flight_recordings r
         WHERE r.rev > r.server_rev AND {} AND {}
         ORDER BY {}, r.id",
        scope.syncs("r.owner"),
        not_hopeless("r"),
        recording_time("r.")
    )
}

/// The ids of the changed flights to send, deleted ones included, by time.
pub(crate) fn changed_flights(scope: Scope) -> String {
    format!(
        "SELECT t.id FROM tracks t
         WHERE t.rev > t.synced_rev AND t.id IN ({}) AND {}
         ORDER BY t.updated_at, t.id",
        synced_flights(scope),
        not_hopeless("t")
    )
}

/// SQL condition that a recording of `alias` is not at the server: changed
/// here, or its file held here and not at the server.
fn recording_unsent(alias: &str) -> String {
    format!(
        "({alias}.rev > {alias}.server_rev OR EXISTS (SELECT 1 FROM sync_files f
             WHERE f.item_id = {alias}.id AND f.held <> 0 AND f.at_server = 0))"
    )
}

/// Counts the live flights of the scope that are not at the server, by
/// themselves or with a recording of theirs.
pub(crate) fn unsent_flights(scope: Scope) -> String {
    format!(
        "SELECT COUNT(*) FROM tracks t
         WHERE t.deleted_at IS NULL AND t.activity = 'flight' AND {}
         AND (t.rev > t.synced_rev OR EXISTS (SELECT 1 FROM flight_recordings r
             WHERE r.track_id = t.id AND {}))",
        scope.syncs("t.owner"),
        recording_unsent("r")
    )
}

/// Changed flights and recordings whose time is after `limit` get `now_ms`
/// (and a deleted flight as its time of deletion, so do the media deleted
/// with it), counting as changed. Returns how many.
pub(crate) fn restamp_flights(
    conn: &Connection,
    scope: Scope,
    now_ms: i64,
    limit: i64,
) -> Result<usize, StorageError> {
    let ahead = format!(
        "rev > synced_rev AND updated_at > ?2 AND id IN ({})",
        synced_flights(scope)
    );
    let deleted_ahead: Vec<(Uuid, i64)> = {
        let mut stmt = conn.prepare(&format!(
            "SELECT id, deleted_at FROM tracks WHERE deleted_at IS NOT NULL AND {ahead}"
        ))?;
        let rows = stmt.query_map(params![now_ms, limit], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.collect::<Result<_, _>>()?
    };
    for (id, deleted_at) in deleted_ahead {
        conn.execute(TIE_MEDIA, params![id, deleted_at, now_ms])?;
    }
    let flights = conn.execute(
        &format!(
            "UPDATE tracks SET updated_at = ?1, rev = rev + 1,
                 deleted_at = CASE WHEN deleted_at IS NULL THEN NULL ELSE ?1 END
             WHERE {ahead}"
        ),
        params![now_ms, limit],
    )?;
    let recordings = conn.execute(
        &format!(
            "UPDATE flight_recordings SET updated_at = ?1, rev = rev + 1
             WHERE rev > server_rev AND {} > ?2 AND {}",
            recording_time(""),
            scope.syncs("owner")
        ),
        params![now_ms, limit],
    )?;
    Ok(flights + recordings)
}

/// Adds the state of every live synchronised flight of the scope. Its
/// recordings are those whose row names it, deleted ones included; their
/// files those of the live ones. The worst wins: `Error` with a problem of
/// the flight or a recording at its `rev` or a failed file; `Waiting` while
/// the flight or a recording is changed or a file is held here and not at
/// the server; `Incomplete` while the server's state waits for recordings or
/// a file is neither here nor fetched yet; else `Synced`.
pub(crate) fn flight_states(
    conn: &Connection,
    scope: Scope,
    states: &mut HashMap<Uuid, SyncState>,
) -> Result<(), StorageError> {
    let recordings = "SELECT r.id FROM flight_recordings r WHERE r.track_id = t.id";
    let live_files = "SELECT 1 FROM sync_files f JOIN flight_recordings r ON r.id = f.item_id
         WHERE r.track_id = t.id AND r.deleted = 0";
    let sql = format!(
        "SELECT t.id,
             EXISTS (SELECT 1 FROM sync_problems p WHERE p.item_id = t.id AND p.rev = t.rev)
             OR EXISTS (SELECT 1 FROM sync_problems p JOIN flight_recordings r
                 ON r.id = p.item_id AND r.rev = p.rev WHERE r.track_id = t.id)
             OR EXISTS ({live_files} AND f.failed <> 0),
             t.rev > t.synced_rev
             OR EXISTS ({recordings} AND r.rev > r.server_rev)
             OR EXISTS ({live_files} AND f.held <> 0 AND f.at_server = 0),
             l.pending_json IS NOT NULL
             OR EXISTS ({live_files} AND f.held = 0 AND (f.wanted > 0 OR f.at_server = 0))
         FROM tracks t JOIN flights l ON l.track_id = t.id
         WHERE t.deleted_at IS NULL AND t.activity = 'flight' AND {}",
        scope.syncs("t.owner")
    );
    let mut stmt = conn.prepare(&sql)?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?))
    })?;
    for row in rows {
        let (id, error, waiting, incomplete): (Uuid, bool, bool, bool) = row?;
        let state = if error {
            SyncState::Error
        } else if waiting {
            SyncState::Waiting
        } else if incomplete {
            SyncState::Incomplete
        } else {
            SyncState::Synced
        };
        states.insert(id, state);
    }
    Ok(())
}

/// At level 3, in the transaction that raises it: deleted flights,
/// recordings and media of flights of `user` that were never at the server
/// count as synchronised.
pub(crate) fn forget_unsent_flight_deletions(
    conn: &Connection,
    user: Uuid,
) -> Result<(), StorageError> {
    conn.execute(
        "UPDATE track_media SET synced_rev = rev
         WHERE deleted_at IS NOT NULL AND synced_rev = 0 AND track_id IN
             (SELECT id FROM tracks WHERE activity = 'flight' AND owner = ?1)",
        [user],
    )?;
    conn.execute(
        "UPDATE tracks SET synced_rev = rev
         WHERE deleted_at IS NOT NULL AND synced_rev = 0 AND activity = 'flight'
         AND owner = ?1",
        [user],
    )?;
    conn.execute(
        "UPDATE flight_recordings SET server_rev = rev
         WHERE deleted <> 0 AND server_rev = 0 AND owner = ?1",
        [user],
    )?;
    Ok(())
}

impl Storage {
    /// A recording of the scope, deleted ones included.
    /// [`StorageError::NotFound`] if the scope synchronises no such recording.
    pub fn sync_recording(&self, id: Uuid) -> Result<RecordingRow, StorageError> {
        let sql = format!(
            "SELECT {RECORDING_COLUMNS} FROM flight_recordings WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        self.conn
            .query_row(&sql, [id], recording_of)
            .optional()?
            .ok_or(StorageError::NotFound(id))?
    }

    /// Marks a live recording whose `rev` is still `seen` as deleted at `updated_at_ms`; synchronised.
    /// It leaves its flight; the flight itself is not touched.
    ///
    /// Like taking a route, its `rev` rises by one and is what the server
    /// has. [`PutSynced::Changed`] if its `rev` is not `seen`; nothing is
    /// written then. [`StorageError::NotFound`] if the scope synchronises no
    /// such recording.
    pub fn put_server_recording_deleted(
        &mut self,
        id: Uuid,
        updated_at_ms: i64,
        seen: i64,
    ) -> Result<PutSynced, StorageError> {
        self.scope.sync_owner()?;
        let synced = self.scope.syncs("owner");
        let tx = atomic(&mut self.conn)?;
        let rev: Option<i64> = tx
            .query_row(
                &format!("SELECT rev FROM flight_recordings WHERE id = ?1 AND {synced}"),
                [id],
                |row| row.get(0),
            )
            .optional()?;
        match rev {
            None => return Err(StorageError::NotFound(id)),
            Some(rev) if rev != seen => return Ok(PutSynced::Changed),
            Some(_) => {}
        }
        tx.execute(
            "UPDATE flight_recordings SET deleted = 1, waiting = 0, asked = NULL,
                 track_id = NULL, updated_at = ?2, rev = rev + 1, server_rev = rev + 1
             WHERE id = ?1",
            params![id, updated_at_ms],
        )?;
        tx.commit()?;
        Ok(PutSynced::Done)
    }

    /// A flight as it is sent, deleted ones included; [`StorageError::NotFound`]
    /// if the scope synchronises no such flight.
    pub fn sync_flight(&self, id: Uuid) -> Result<SyncFlight, StorageError> {
        type Track = (Option<String>, i64, i64, bool, Option<String>);
        let sql = format!(
            "SELECT t.name, t.created_at, t.updated_at, t.deleted_at IS NOT NULL,
                 f.pending_json
             FROM tracks t JOIN flights f ON f.track_id = t.id
             WHERE t.id = ?1 AND t.activity = 'flight' AND {}",
            self.scope.syncs("t.owner")
        );
        let found: Option<Track> = self
            .conn
            .query_row(&sql, [id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                ))
            })
            .optional()?;
        let (name, created_at, updated_at, deleted, pending) =
            found.ok_or(StorageError::NotFound(id))?;
        let row = self.conn.query_row(
            &format!("SELECT {FLIGHT_COLUMNS} FROM flights f WHERE f.track_id = ?1"),
            [id],
            flight_of,
        )??;
        let recordings = {
            let mut stmt = self.conn.prepare(&format!(
                "SELECT {RECORDING_COLUMNS} FROM flight_recordings
                 WHERE track_id = ?1 AND deleted = 0 AND {} ORDER BY id",
                self.scope.syncs("owner")
            ))?;
            let rows = stmt.query_map([id], recording_of)?;
            rows.map(|row| row?).collect::<Result<Vec<_>, _>>()?
        };
        // Answers about recordings of another account here are none of this one's.
        let apart = {
            let mut stmt = self.conn.prepare(&format!(
                "SELECT recording_id FROM flight_apart WHERE track_id = ?1 AND recording_id NOT IN
                     (SELECT id FROM flight_recordings WHERE NOT ({}))
                 ORDER BY recording_id",
                self.scope.syncs("owner")
            ))?;
            let rows = stmt.query_map([id], |row| row.get(0))?;
            rows.collect::<Result<Vec<Uuid>, _>>()?
        };
        Ok(SyncFlight {
            id,
            name: name.unwrap_or_default(),
            created_at_ms: created_at,
            updated_at_ms: updated_at,
            deleted,
            row,
            recordings,
            apart,
            pending,
        })
    }

    /// Creates the flight with this id (an empty track of the activity flight, its row) if it is
    /// absent, and writes name, creation time, row fields, deletion and `pending` if the track's
    /// `rev` is still `seen` (`None`: absent). Never recordings, `active` or points. Not yet
    /// synchronised: the caller places recordings in the same transaction and ends with `set_synced`.
    ///
    /// An empty name is no name. A new flight has `rev` 1; a known one keeps its `rev`, `active`,
    /// `data_json` and `edited_at`. A deletion does to the track and its media
    /// what deleting a flight here does, at the server's time, but leaves its
    /// recordings: their own entries delete them. A deleted flight that lives
    /// again brings back the media deleted with it and reports
    /// [`PutSynced::Revived`]. [`PutSynced::Changed`] if the flight changed
    /// since it was seen; nothing is written then.
    /// [`StorageError::OtherOwner`] if the id is another owner's,
    /// [`StorageError::Invalid`] if the row is of another track or the id is
    /// a track that is no flight.
    pub fn put_server_flight(
        &mut self,
        flight: &SyncFlight,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let scope = self.scope;
        let id = flight.id;
        if flight.row.track_id != id {
            return Err(StorageError::Invalid(format!(
                "the row of flight {id} names track {}",
                flight.row.track_id
            )));
        }
        let deleted_at = flight.deleted.then_some(flight.updated_at_ms);
        let stats = stats_to_json(&TrackStats::default())?;
        let tx = atomic(&mut self.conn)?;
        refuse_foreign(&tx, scope, "tracks", id)?;
        type Current = (i64, Option<i64>, String);
        let current: Option<Current> = tx
            .query_row(
                &format!(
                    "SELECT rev, deleted_at, activity FROM tracks WHERE id = ?1 AND {}",
                    scope.syncs("owner")
                ),
                [id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()?;
        if current.as_ref().is_some_and(|c| c.2 != "flight") {
            return Err(StorageError::Invalid(format!("track {id} is no flight")));
        }
        let put = match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO tracks (id, name, activity, state, stats_json, created_at,
                         updated_at, deleted_at, owner)
                     VALUES (?1, NULLIF(?2, ''), 'flight', 'finished', ?3, ?4, ?5, ?6, ?7)",
                    params![
                        id,
                        flight.name,
                        stats,
                        flight.created_at_ms,
                        flight.updated_at_ms,
                        deleted_at,
                        owner
                    ],
                )?;
                PutSynced::Done
            }
            (Some((rev, was_deleted, _)), Some(seen)) if rev == seen => {
                tx.execute(
                    "UPDATE tracks SET name = NULLIF(?2, ''), created_at = ?3, updated_at = ?4,
                         deleted_at = ?5
                     WHERE id = ?1",
                    params![
                        id,
                        flight.name,
                        flight.created_at_ms,
                        flight.updated_at_ms,
                        deleted_at
                    ],
                )?;
                match (was_deleted, deleted_at) {
                    (None, Some(deleted_at)) => {
                        // Deleted with it, without a change: they live again with it.
                        tx.execute(
                            "UPDATE track_media SET deleted_at = ?2
                             WHERE track_id = ?1 AND deleted_at IS NULL",
                            params![id, deleted_at],
                        )?;
                        tx.execute("DELETE FROM transfer_sent WHERE tour_id = ?1", [id])?;
                        PutSynced::Done
                    }
                    (Some(was_deleted), None) => {
                        tx.execute(
                            "UPDATE track_media SET deleted_at = NULL,
                                 synced_rev = CASE WHEN synced_rev = rev - 1
                                     THEN rev ELSE synced_rev END
                             WHERE track_id = ?1 AND deleted_at = ?2",
                            params![id, was_deleted],
                        )?;
                        PutSynced::Revived
                    }
                    (Some(was_deleted), Some(deleted_at)) => {
                        tx.execute(TIE_MEDIA, params![id, was_deleted, deleted_at])?;
                        PutSynced::Done
                    }
                    (None, None) => PutSynced::Done,
                }
            }
            _ => return Ok(PutSynced::Changed),
        };
        let row = &flight.row;
        let (launch, launch_text) = launch_columns(&row.fields.launch);
        let hand = row.hand.as_ref();
        let values = params![
            id,
            row.by_hand,
            row.confirmed,
            hand.map(|h| h.date.as_str()),
            hand.and_then(|h| h.start_ms),
            hand.and_then(|h| h.duration_s),
            row.fields.pilot,
            row.fields.glider,
            launch,
            launch_text,
            row.fields.takeoff_site,
            row.fields.landing_site,
            flight.pending,
            row.edited_at
        ];
        // A known row keeps `active`, `data_json` and `edited_at`.
        let updated = tx.execute(
            "UPDATE flights SET by_hand = ?2, confirmed = ?3, date = ?4, start_ms = ?5,
                 duration_s = ?6, pilot = ?7, glider = ?8, launch = ?9, launch_text = ?10,
                 takeoff_site = ?11, landing_site = ?12, pending_json = ?13
             WHERE track_id = ?1",
            rusqlite::params_from_iter(values.iter().take(13).copied()),
        )?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO flights (track_id, by_hand, confirmed, date, start_ms, duration_s,
                     pilot, glider, launch, launch_text, takeoff_site, landing_site,
                     pending_json, edited_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14)",
                values,
            )?;
        }
        tx.commit()?;
        Ok(put)
    }

    /// Stores the server's state that waits for recordings, or forgets it;
    /// no change of the flight. [`StorageError::NotFound`] if the scope
    /// synchronises no such flight.
    pub fn set_flight_pending(
        &mut self,
        id: Uuid,
        pending: Option<&str>,
    ) -> Result<(), StorageError> {
        self.scope.sync_owner()?;
        let sql = format!(
            "UPDATE flights SET pending_json = ?2 WHERE track_id = ?1 AND {}",
            self.scope.syncs_track("track_id")
        );
        match self.conn.execute(&sql, params![id, pending])? {
            0 => Err(StorageError::NotFound(id)),
            _ => Ok(()),
        }
    }

    /// The answers "not of this flight" of the flight `id` become `apart`, as
    /// the server's state names them; no change of the flight. Answers about
    /// recordings of another account here stay as they are.
    /// [`StorageError::NotFound`] if the scope synchronises no such flight.
    pub fn replace_flight_apart(&mut self, id: Uuid, apart: &[Uuid]) -> Result<(), StorageError> {
        let scope = self.scope;
        scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        let found: bool = tx.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM tracks WHERE id = ?1 AND {})",
                synced_flight(scope)
            ),
            [id],
            |row| row.get(0),
        )?;
        if !found {
            return Err(StorageError::NotFound(id));
        }
        let foreign = |column: &str| {
            format!(
                "{column} IN (SELECT id FROM flight_recordings WHERE NOT ({}))",
                scope.syncs("owner")
            )
        };
        tx.execute(
            &format!(
                "DELETE FROM flight_apart WHERE track_id = ?1 AND NOT {}",
                foreign("recording_id")
            ),
            [id],
        )?;
        for recording in apart {
            tx.execute(
                &format!(
                    "INSERT OR IGNORE INTO flight_apart (recording_id, track_id)
                     SELECT ?1, ?2 WHERE NOT {}",
                    foreign("?1")
                ),
                params![recording, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Flights of the scope with a waiting server state.
    ///
    /// Only live ones, sorted by id.
    pub fn flights_pending(&self) -> Result<Vec<Uuid>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT f.track_id FROM flights f JOIN tracks t ON t.id = f.track_id
             WHERE f.pending_json IS NOT NULL AND t.deleted_at IS NULL AND {}
             ORDER BY f.track_id",
            self.scope.syncs("t.owner")
        ))?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Remembers that the scope's account awaits the recording `id`, whose
    /// server state was taken before its file arrived: rows of its files may
    /// be stored, and its own row is made with the file, named `file_name`. A
    /// problem stored for it is forgotten. [`StorageError::OtherOwner`] if
    /// `id` is a recording of another account here, [`StorageError::Invalid`]
    /// if it is a recording of the scope; nothing is written then.
    pub fn await_recording(&mut self, id: Uuid, file_name: &str) -> Result<(), StorageError> {
        let scope = self.scope;
        let owner = scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        refuse_foreign(&tx, scope, "flight_recordings", id)?;
        if is_recording(&tx, id)? {
            return Err(StorageError::Invalid(format!("{id} is a recording here")));
        }
        tx.execute(
            "INSERT OR REPLACE INTO sync_awaited (item_id, owner, file_name, problem)
             VALUES (?1, ?2, ?3, NULL)",
            params![id, owner, file_name],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The name of the file of the recording `id` the scope awaits; `None`
    /// if it awaits none (or one with a problem).
    pub fn awaited_recording(&self, id: Uuid) -> Result<Option<String>, StorageError> {
        let sql = format!(
            "SELECT file_name FROM sync_awaited WHERE item_id = ?1 AND problem IS NULL AND {}",
            self.scope.syncs("owner")
        );
        Ok(self
            .conn
            .query_row(&sql, [id], |row| row.get(0))
            .optional()?)
    }

    /// Remembers that the server's state of the recording `id`, which is not
    /// a recording of the scope, cannot be taken here, and why (`reason`);
    /// it counts as a problem, and its file is not fetched. Rows of files and
    /// problems that belong to a recording or to an account that awaits it
    /// stay. [`StorageError::Invalid`] if it is a recording of the scope.
    pub fn set_awaited_problem(&mut self, id: Uuid, reason: &str) -> Result<(), StorageError> {
        let scope = self.scope;
        let owner = scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        if owns_recording(&tx, scope, id)? {
            return Err(StorageError::Invalid(format!("{id} is a recording here")));
        }
        forget_awaited_files(&tx, owner, id)?;
        tx.execute(
            "INSERT OR REPLACE INTO sync_awaited (item_id, owner, file_name, problem)
             VALUES (?1, ?2, '', ?3)",
            params![id, owner, reason],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The scope no longer awaits the recording `id`, with or without a
    /// problem. Rows of its files and problems go too, unless they belong to
    /// a recording or to another account that awaits it.
    pub fn forget_awaited_recording(&mut self, id: Uuid) -> Result<(), StorageError> {
        let owner = self.scope.sync_owner()?;
        let tx = atomic(&mut self.conn)?;
        forget_awaited_files(&tx, owner, id)?;
        tx.execute(
            "DELETE FROM sync_awaited WHERE item_id = ?1 AND owner = ?2",
            params![id, owner],
        )?;
        tx.commit()?;
        Ok(())
    }
}

/// Whether `id` is a recording of anybody here.
fn is_recording(conn: &Connection, id: Uuid) -> Result<bool, StorageError> {
    Ok(conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM flight_recordings WHERE id = ?1)",
        [id],
        |row| row.get(0),
    )?)
}

/// Whether `id` is a recording of `scope`.
fn owns_recording(conn: &Connection, scope: Scope, id: Uuid) -> Result<bool, StorageError> {
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM flight_recordings WHERE id = ?1 AND {})",
        scope.owns("owner")
    );
    Ok(conn.query_row(&sql, [id], |row| row.get(0))?)
}

/// Deletes the rows of files and problems of the recording `id` that
/// `owner` awaits, unless `id` is a recording here or another account awaits
/// it without a problem: they are stored by id alone.
fn forget_awaited_files(conn: &Connection, owner: Uuid, id: Uuid) -> Result<(), StorageError> {
    if is_recording(conn, id)? {
        return Ok(());
    }
    let others: bool = conn.query_row(
        "SELECT EXISTS (SELECT 1 FROM sync_awaited
             WHERE item_id = ?1 AND owner <> ?2 AND problem IS NULL)",
        params![id, owner],
        |row| row.get(0),
    )?;
    if others {
        return Ok(());
    }
    conn.execute("DELETE FROM sync_files WHERE item_id = ?1", [id])?;
    conn.execute("DELETE FROM sync_problems WHERE item_id = ?1", [id])?;
    Ok(())
}
