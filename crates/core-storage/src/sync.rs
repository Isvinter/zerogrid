//! What the synchronisation of tours, routes, flights and packing needs of
//! the storage: which entries changed, the server's state taken over without
//! counting as a change, the files of entries, problems, and the state of each
//! tour, route and flight. What only routes need is in `route_sync`, what only
//! flights and their recordings need in `flight_sync`, what only gear,
//! packing modules and packing lists need in `pack_sync`, what only messages
//! and read marks need in `message_sync`, the files of messages are in
//! `message_files`.
//!
//! Synchronised are finished tracks that are no flights, with their media,
//! saved routes, flight recordings and flights of the log with their media,
//! gear, packing modules and packing lists, messages and read marks.
//! Only an account's entries are synchronised: under
//! `Scope::Unowned` and `Scope::Nobody` lists are empty, lookups find nothing
//! and writes fail with `StorageError::NoOwner`. Files and problems belong to
//! the owner of the track or route of their entry. This module only stores
//! what it is told about files; it never touches one.

use std::collections::{HashMap, HashSet};
use std::str::FromStr;

use core_track::{Activity, Segment, SegmentReason, TrackPoint, TrackStats};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::Serialize;
use uuid::Uuid;

use crate::body::{changed_body, waiting_body};
use crate::flight_sync::{
    changed_flights, changed_recordings, flight_states, recording_time, restamp_flights,
    synced_flight, unsent_flights,
};
use crate::media::{MEDIA_COLUMNS, RawMedia};
use crate::message_files::file_counts;
use crate::message_sync::{
    changed_chat_states, changed_message_parts, changed_messages, refused, unsent_messages,
};
use crate::pack_sync::{
    changed_entries, changed_lists, forget_unsent_pack_deletions, restamp_pack, unsent_lists,
};
use crate::route_sync::{changed_routes, restamp_routes, route_states, unsent_routes};
use crate::scope::{Scope, refuse_foreign};
use crate::storage::{insert_points, insert_segment, stats_to_json};
use crate::transaction::atomic;
use crate::{MediaRecord, Storage, StorageError};

/// How far an entry's time may be ahead of the clock before it is restamped.
const DAY_MS: i64 = 86_400_000;

/// The SET clause of every local change of a track, medium or route at the time in
/// the SQL expression `now`: `rev` goes up, and the time is `now` but always
/// after the one before, so a change on a device whose clock is behind still
/// wins against the state it changed.
pub(crate) fn local_change(now: &str) -> String {
    format!("updated_at = MAX({now}, updated_at + 1), rev = rev + 1")
}

/// What a synchronised entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncKind {
    Track,
    Media,
    Route,
    /// A flight recording (IGC file).
    Recording,
    /// A flight of the log; its mark is its track's.
    Flight,
    /// A piece of gear.
    Gear,
    PackModule,
    /// The packing list of a route.
    PackList,
    /// A message; the copy of the scope's owner (every account holds its own
    /// under the same id).
    Message,
    /// A photo or note of a tour in a message; per account as its message.
    MessagePart,
    /// How far an account has read a conversation.
    ChatState,
    /// The body data of an account; one entry, the id is the user id.
    Profile,
}

/// Where an entry stands in the synchronisation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SyncMark {
    pub rev: i64,
    /// The `rev` the server has; `rev > synced_rev` while changed here. For
    /// a route this is its `server_rev`, not its `synced_rev` (taken over
    /// from the desktop); for a recording its `server_rev`.
    pub synced_rev: i64,
    /// For a recording its `updated_at`, or the end of the recording while that is 0.
    pub updated_at_ms: i64,
    pub deleted: bool,
}

/// A track as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncTrack {
    pub id: Uuid,
    pub name: Option<String>,
    pub activity: Activity,
    pub ended_at_ms: Option<i64>,
    pub stats: Option<TrackStats>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    pub deleted: bool,
    /// The sections in order: id, own activity, why it began. An activity or
    /// reason this version does not know reads as `None` and `Start`.
    pub sections: Vec<(Uuid, Option<Activity>, SegmentReason)>,
    /// The JSON of the values of the sections, passed on as it is stored and
    /// stored as it is given: values of newer rules must travel unchanged
    /// through a build that cannot read them. `None` if there are none.
    pub values: Option<String>,
    /// The name of the sender, for a tour taken from a message. The state of
    /// the server may name none although there is one, as apps that do not
    /// know it leave it out.
    pub taken_from: Option<String>,
    /// Whether it counts in statistics and records; of a state of the server
    /// only if that names an origin.
    pub counts: bool,
    /// Extra load carried on the tour in grams; `None` for none. Taken from
    /// the server's state like the name: a state without it has none.
    pub extra_load_g: Option<u32>,
}

/// A medium as the synchronisation sees it, deleted ones included.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncMedia {
    /// `record.file` as stored.
    pub record: MediaRecord,
    pub deleted: bool,
}

/// A file of an entry: what the server names for it and where its bytes are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncFile {
    pub item: Uuid,
    pub role: String,
    pub sha256: [u8; 32],
    pub size: u64,
    pub held: bool,
    pub at_server: bool,
    /// 0 no, 1 when the network allows, 2 also over mobile data.
    pub wanted: u8,
    pub failed: bool,
}

/// The outcome of taking over the server's state of an entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PutSynced {
    Done,
    /// The entry changed since it was seen; nothing was written.
    Changed,
    /// A deleted entry lives again; what hangs on it must be fetched anew.
    Revived,
}

/// The synchronisation state of a tour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncState {
    Synced,
    /// Something of it is still to be sent.
    Waiting,
    /// A file of it is neither here nor fetched yet.
    Incomplete,
    /// The server refused something of it, or a file could not be fetched.
    Error,
}

/// What is still to be done.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct SyncBacklog {
    /// Entries to send.
    pub entries: u64,
    pub uploads: u64,
    pub downloads: u64,
    /// Files neither here nor at the server yet (another device still has to upload them).
    pub elsewhere: u64,
    /// Entries the server refused at their `rev`, and files that failed.
    pub problems: u64,
}

/// What of an account is not at the server.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Unsynced {
    pub tours: u64,
    pub media: u64,
    pub routes: u64,
    pub flights: u64,
    /// Live gear, packing modules and packing lists changed since the
    /// server last had them; lists only while their route lives here.
    pub gear: u64,
    pub modules: u64,
    pub lists: u64,
    /// Live messages changed since the server last had them, and own ones,
    /// also deleted, with a part or a file here that is not at the server.
    pub messages: u64,
    /// The body data here are not safely at the server: see [`Storage::unsynced`].
    pub body: bool,
}

/// The ids of the tracks that are synchronised in `scope`, deleted ones included.
fn synced_tracks(scope: Scope) -> String {
    format!(
        "SELECT id FROM tracks
         WHERE state = 'finished' AND activity <> 'flight' AND {}",
        scope.syncs("owner")
    )
}

/// Like [`synced_tracks`], without deleted ones.
fn live_tracks(scope: Scope) -> String {
    format!("{} AND deleted_at IS NULL", synced_tracks(scope))
}

/// The ids of the tracks whose media are synchronised in `scope`, deleted
/// ones included: the tours of [`synced_tracks`] and the flights of the log.
fn synced_parents(scope: Scope) -> String {
    format!(
        "SELECT id FROM tracks
         WHERE ((state = 'finished' AND activity <> 'flight')
             OR (activity = 'flight' AND id IN (SELECT track_id FROM flights)))
         AND {}",
        scope.syncs("owner")
    )
}

/// Like [`synced_parents`], without deleted ones.
fn live_parents(scope: Scope) -> String {
    format!("{} AND deleted_at IS NULL", synced_parents(scope))
}

/// SQL condition that the entry in `column` is a live synchronised track,
/// a live medium of one or of a live flight, a live route, a live recording
/// or one awaited.
fn live_item(scope: Scope, column: &str) -> String {
    format!(
        "({column} IN ({}) OR {column} IN
            (SELECT id FROM track_media WHERE deleted_at IS NULL AND track_id IN ({}))
         OR {column} IN (SELECT id FROM routes WHERE deleted_at IS NULL AND {owns})
         OR {column} IN (SELECT id FROM flight_recordings WHERE deleted = 0 AND {owns})
         OR {})",
        live_tracks(scope),
        live_parents(scope),
        scope.awaits(column),
        owns = scope.syncs("owner")
    )
}

/// SQL condition that the entry of `alias` has no problem that would make
/// sending it again futile.
pub(crate) fn not_hopeless(alias: &str) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM sync_problems p
             WHERE p.item_id = {alias}.id AND p.rev = {alias}.rev
             AND p.reason IN ('invalid', 'missing_file'))"
    )
}

/// The ids of the changed tracks to send, by time.
fn changed_tracks(scope: Scope) -> String {
    format!(
        "SELECT t.id FROM tracks t
         WHERE t.rev > t.synced_rev AND t.id IN ({}) AND {}
         ORDER BY t.updated_at, t.id",
        synced_tracks(scope),
        not_hopeless("t")
    )
}

/// The ids of the changed media of tours and flights to send, by time.
/// Those of a deleted track are deleted with it and do not go up on their own.
fn changed_media(scope: Scope) -> String {
    format!(
        "SELECT m.id FROM track_media m
         WHERE m.rev > m.synced_rev AND m.track_id IN ({}) AND {}
         ORDER BY m.updated_at, m.id",
        live_parents(scope),
        not_hopeless("m")
    )
}

/// Where the entries of a kind are stored.
struct Entry {
    table: &'static str,
    /// The column of the `rev` the server has.
    server_rev: &'static str,
    /// SQL of the time of a row.
    time: String,
    /// SQL condition that a row is deleted.
    deleted: &'static str,
    /// SQL condition that a row is synchronised in the scope.
    synced: String,
}

fn entry_table(kind: SyncKind, scope: Scope) -> Entry {
    let (table, server_rev, synced) = match kind {
        SyncKind::Track => ("tracks", "synced_rev", scope.syncs("owner")),
        SyncKind::Media => ("track_media", "synced_rev", scope.syncs_track("track_id")),
        SyncKind::Route => ("routes", "server_rev", scope.syncs("owner")),
        SyncKind::Recording => ("flight_recordings", "server_rev", scope.syncs("owner")),
        SyncKind::Flight => ("tracks", "synced_rev", synced_flight(scope)),
        SyncKind::Gear => ("gear", "server_rev", scope.syncs("owner")),
        SyncKind::PackModule => ("pack_modules", "server_rev", scope.syncs("owner")),
        SyncKind::PackList => ("pack_lists", "server_rev", scope.syncs("owner")),
        // The owner in the condition picks the scope's copy of a message.
        SyncKind::Message => ("messages", "server_rev", scope.syncs("owner")),
        SyncKind::MessagePart => ("message_parts", "server_rev", scope.syncs("owner")),
        SyncKind::ChatState => ("chat_states", "server_rev", scope.syncs("owner")),
        SyncKind::Profile => ("body_profiles", "server_rev", scope.syncs("owner")),
    };
    let (time, deleted) = match kind {
        SyncKind::Recording => (recording_time(""), "deleted <> 0"),
        SyncKind::MessagePart | SyncKind::ChatState | SyncKind::Profile => {
            ("updated_at".into(), "0")
        }
        _ => ("updated_at".into(), "deleted_at IS NOT NULL"),
    };
    Entry {
        table,
        server_rev,
        time,
        deleted,
        synced,
    }
}

const FILE_COLUMNS: &str = "item_id, role, sha256, size, held, at_server, wanted, failed";

type RawFile = (Uuid, String, Vec<u8>, i64, bool, bool, i64, bool);

fn read_file(row: &Row<'_>) -> rusqlite::Result<RawFile> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
    ))
}

fn file_of(raw: RawFile) -> Result<SyncFile, StorageError> {
    let corrupt = |what: &str| StorageError::Corrupt(format!("`{what}` of a synchronised file"));
    let (item, role, sha256, size, held, at_server, wanted, failed) = raw;
    Ok(SyncFile {
        item,
        role,
        sha256: sha256.try_into().map_err(|_| corrupt("sha256"))?,
        size: u64::try_from(size).map_err(|_| corrupt("size"))?,
        held,
        at_server,
        wanted: u8::try_from(wanted).map_err(|_| corrupt("wanted"))?,
        failed,
    })
}

fn count(conn: &Connection, sql: &str) -> Result<u64, StorageError> {
    let n: i64 = conn.query_row(sql, [], |row| row.get(0))?;
    u64::try_from(n).map_err(|_| StorageError::Corrupt("negative count".into()))
}

impl Storage {
    /// Entries with local changes, at most `limit`, without those in `skip`,
    /// parents before children: changed recordings first, then flights, then
    /// tracks, deleted ones of these included, then changed media of live
    /// tracks, then changed routes, deleted ones included, then changed gear,
    /// packing modules and packing lists (see `pack_sync`), each by time,
    /// then changed messages, the parts of messages the server has, and read
    /// marks (see `message_sync`).
    /// An entry the server refused at its `rev` as invalid or for a missing
    /// file is left out until it changes again; a message or part refused for
    /// any reason too.
    pub fn sync_changed(
        &self,
        limit: usize,
        skip: &HashSet<Uuid>,
    ) -> Result<Vec<(SyncKind, Uuid)>, StorageError> {
        let mut out = Vec::new();
        for (kind, sql) in [
            (SyncKind::Recording, changed_recordings(self.scope)),
            (SyncKind::Flight, changed_flights(self.scope)),
            (SyncKind::Track, changed_tracks(self.scope)),
            (SyncKind::Media, changed_media(self.scope)),
            (SyncKind::Route, changed_routes(self.scope)),
            (SyncKind::Gear, changed_entries("gear", self.scope)),
            (
                SyncKind::PackModule,
                changed_entries("pack_modules", self.scope),
            ),
            (SyncKind::PackList, changed_lists(self.scope)),
            (SyncKind::Message, changed_messages(self.scope)),
            (SyncKind::MessagePart, changed_message_parts(self.scope)),
            (SyncKind::ChatState, changed_chat_states(self.scope)),
            (SyncKind::Profile, changed_body(self.scope)),
        ] {
            let mut stmt = self.conn.prepare(&sql)?;
            let mut rows = stmt.query([])?;
            while out.len() < limit {
                let Some(row) = rows.next()? else { break };
                let id: Uuid = row.get(0)?;
                if !skip.contains(&id) {
                    out.push((kind, id));
                }
            }
        }
        Ok(out)
    }

    /// Where an entry stands, deleted ones included; `None` if there is none.
    pub fn sync_mark(&self, kind: SyncKind, id: Uuid) -> Result<Option<SyncMark>, StorageError> {
        let Entry {
            table,
            server_rev,
            time,
            deleted,
            synced,
        } = entry_table(kind, self.scope);
        let sql = format!(
            "SELECT rev, {server_rev}, {time}, {deleted} FROM {table} WHERE id = ?1 AND {synced}"
        );
        let mark = self.conn.query_row(&sql, [id], |row| {
            Ok(SyncMark {
                rev: row.get(0)?,
                synced_rev: row.get(1)?,
                updated_at_ms: row.get(2)?,
                deleted: row.get(3)?,
            })
        });
        Ok(mark.optional()?)
    }

    /// A track as it is sent, deleted ones included.
    pub fn sync_track(&self, id: Uuid) -> Result<SyncTrack, StorageError> {
        type RawTrack = (
            Option<String>,
            String,
            Option<i64>,
            Option<String>,
            i64,
            i64,
            bool,
            Option<String>,
            Option<String>,
            bool,
            Option<u32>,
        );
        let sql = format!(
            "SELECT name, activity, ended_at, stats_json, created_at, updated_at,
                 deleted_at IS NOT NULL, sections_json, taken_from, counts, extra_load_g
             FROM tracks WHERE id = ?1 AND {}",
            self.scope.syncs("owner")
        );
        let raw: Option<RawTrack> = self
            .conn
            .query_row(&sql, [id], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                    row.get(10)?,
                ))
            })
            .optional()?;
        let (
            name,
            activity,
            ended_at,
            stats_json,
            created_at,
            updated_at,
            deleted,
            sections_json,
            taken_from,
            counts,
            extra_load_g,
        ) = raw.ok_or(StorageError::NotFound(id))?;
        let stats = stats_json
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| StorageError::Corrupt(format!("statistics of track {id}: {e}")))?;
        let mut stmt = self.conn.prepare(
            "SELECT id, activity, reason FROM track_segments WHERE track_id = ?1 ORDER BY seq",
        )?;
        let rows = stmt.query_map([id], |row| {
            let activity: Option<String> = row.get(1)?;
            let reason: Option<String> = row.get(2)?;
            Ok((
                row.get(0)?,
                activity.and_then(|a| Activity::from_str(&a).ok()),
                reason
                    .and_then(|r| SegmentReason::from_str(&r).ok())
                    .unwrap_or_default(),
            ))
        })?;
        Ok(SyncTrack {
            id,
            name,
            activity: Activity::from_str(&activity)
                .map_err(|e| StorageError::Corrupt(e.to_string()))?,
            ended_at_ms: ended_at,
            stats,
            created_at_ms: created_at,
            updated_at_ms: updated_at,
            deleted,
            sections: rows.collect::<Result<_, _>>()?,
            values: sections_json,
            taken_from,
            counts,
            extra_load_g,
        })
    }

    /// A medium as it is sent, deleted ones included.
    pub fn sync_media(&self, id: Uuid) -> Result<SyncMedia, StorageError> {
        let sql = format!(
            "SELECT {MEDIA_COLUMNS}, deleted_at IS NOT NULL FROM track_media
             WHERE id = ?1 AND {}",
            self.scope.syncs_track("track_id")
        );
        let raw = self
            .conn
            .query_row(&sql, [id], |row| Ok((RawMedia::read(row)?, row.get(15)?)))
            .optional()?;
        let (raw, deleted) = raw.ok_or(StorageError::NotFound(id))?;
        Ok(SyncMedia {
            record: raw.into_record()?,
            deleted,
        })
    }

    /// Writes the server's state if the row's `rev` is still `seen`; false otherwise. Never a change.
    ///
    /// An unknown track (`seen` is `None`) is created finished, with its
    /// sections but no points, at `rev` 1. A known one gets the content and
    /// time; its `rev` stays and counts as synchronised. Sections that are
    /// gone lose their points, and their media move to the whole track
    /// without a change. A deletion leaves the media rows as they are; when a
    /// deleted track lives again, so do the media deleted with it. The section
    /// values become the ones sent, none included, and count as not checked
    /// on this device. A state without an origin leaves the origin here, and
    /// with it whether the track counts, as it is.
    /// [`StorageError::OtherOwner`] if the id is another owner's.
    pub fn put_synced_track(
        &mut self,
        track: &SyncTrack,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        let owner = self.scope.sync_owner()?;
        let scope = self.scope;
        let mut ids = HashSet::new();
        if !track.sections.iter().all(|s| ids.insert(s.0)) {
            return Err(StorageError::Invalid(format!(
                "a section of track {} is named twice",
                track.id
            )));
        }
        let stats = track.stats.as_ref().map(stats_to_json).transpose()?;
        let values = track.values.as_deref();
        let deleted_at = track.deleted.then_some(track.updated_at_ms);
        let tx = atomic(&mut self.conn)?;
        refuse_foreign(&tx, scope, "tracks", track.id)?;
        let current: Option<(i64, Option<i64>)> = tx
            .query_row(
                &format!(
                    "SELECT rev, deleted_at FROM tracks WHERE id = ?1 AND {}",
                    scope.syncs("owner")
                ),
                [track.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let put = match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO tracks (id, name, activity, state, ended_at, stats_json,
                         created_at, updated_at, deleted_at, rev, synced_rev, owner,
                         sections_json, taken_from, counts, extra_load_g)
                     VALUES (?1, ?2, ?3, 'finished', ?4, ?5, ?6, ?7, ?8, 1, 1, ?9, ?10, ?11,
                         ?12, ?13)",
                    params![
                        track.id,
                        track.name,
                        track.activity.as_str(),
                        track.ended_at_ms,
                        stats,
                        track.created_at_ms,
                        track.updated_at_ms,
                        deleted_at,
                        owner,
                        values,
                        track.taken_from,
                        track.counts,
                        track.extra_load_g
                    ],
                )?;
                PutSynced::Done
            }
            (Some((rev, was_deleted)), Some(seen)) if rev == seen => {
                tx.execute(
                    "UPDATE tracks SET name = ?2, activity = ?3, ended_at = ?4, stats_json = ?5,
                         created_at = ?6, updated_at = ?7, deleted_at = ?8, synced_rev = rev,
                         sections_json = ?9, sections_checked = NULL,
                         taken_from = COALESCE(?10, taken_from),
                         counts = CASE WHEN ?10 IS NULL THEN counts ELSE ?11 END,
                         extra_load_g = ?12
                     WHERE id = ?1",
                    params![
                        track.id,
                        track.name,
                        track.activity.as_str(),
                        track.ended_at_ms,
                        stats,
                        track.created_at_ms,
                        track.updated_at_ms,
                        deleted_at,
                        values,
                        track.taken_from,
                        track.counts,
                        track.extra_load_g
                    ],
                )?;
                match (was_deleted, deleted_at) {
                    (Some(was_deleted), None) => {
                        // The deletion raised `rev` by one; a medium with no
                        // other unsent change counts as synchronised, one
                        // changed before (or added and never sent) still goes up.
                        tx.execute(
                            "UPDATE track_media SET deleted_at = NULL,
                                 synced_rev = CASE WHEN synced_rev = rev - 1
                                     THEN rev ELSE synced_rev END
                             WHERE track_id = ?1 AND deleted_at = ?2",
                            params![track.id, was_deleted],
                        )?;
                        PutSynced::Revived
                    }
                    (Some(was_deleted), Some(deleted_at)) => {
                        // Still deleted, at another time: the media deleted
                        // with it keep its time, so that they live again with it.
                        tx.execute(TIE_MEDIA, params![track.id, was_deleted, deleted_at])?;
                        PutSynced::Done
                    }
                    (None, _) => PutSynced::Done,
                }
            }
            _ => return Ok(PutSynced::Changed),
        };
        put_sections(&tx, track)?;
        tx.commit()?;
        Ok(put)
    }

    /// Like [`Storage::put_synced_track`], for a medium. Its track must be
    /// there, deleted or not, else [`StorageError::NotFound`]; a section that
    /// is not one of that track reads as the whole track. The file is left
    /// as it is, see [`Storage::set_synced_media_file`].
    pub fn put_synced_media(
        &mut self,
        media: &SyncMedia,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        self.scope.sync_owner()?;
        let scope = self.scope;
        let m = &media.record;
        let deleted_at = media.deleted.then_some(m.updated_at_ms);
        let tx = atomic(&mut self.conn)?;
        let foreign: Option<i64> = tx
            .query_row(
                &format!(
                    "SELECT 1 FROM track_media WHERE id = ?1 AND NOT ({})",
                    scope.syncs_track("track_id")
                ),
                [m.id],
                |row| row.get(0),
            )
            .optional()?;
        if foreign.is_some() {
            return Err(StorageError::OtherOwner);
        }
        let track: Option<i64> = tx
            .query_row(
                &format!(
                    "SELECT 1 FROM tracks WHERE id = ?1 AND {}",
                    scope.syncs("owner")
                ),
                [m.track_id],
                |row| row.get(0),
            )
            .optional()?;
        if track.is_none() {
            return Err(StorageError::NotFound(m.track_id));
        }
        let segment = match m.segment_id {
            Some(segment) => tx
                .query_row(
                    "SELECT id FROM track_segments WHERE id = ?1 AND track_id = ?2",
                    params![segment, m.track_id],
                    |row| row.get::<_, Uuid>(0),
                )
                .optional()?,
            None => None,
        };
        let current: Option<(i64, bool)> = tx
            .query_row(
                "SELECT rev, deleted_at IS NOT NULL FROM track_media WHERE id = ?1",
                [m.id],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )
            .optional()?;
        let values = params![
            m.id,
            m.track_id,
            segment,
            m.kind.as_str(),
            m.source.as_str(),
            m.time_ms,
            m.lat,
            m.lon,
            m.text,
            m.transcribed,
            m.created_at_ms,
            m.updated_at_ms,
            deleted_at,
            m.original_name
        ];
        let put = match (current, seen) {
            (None, None) => {
                tx.execute(
                    "INSERT INTO track_media (id, track_id, segment_id, kind, source, time_ms,
                         lat, lon, text, transcribed, created_at, updated_at, deleted_at,
                         original_name, rev, synced_rev)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, 1, 1)",
                    values,
                )?;
                PutSynced::Done
            }
            (Some((rev, was_deleted)), Some(seen)) if rev == seen => {
                tx.execute(
                    "UPDATE track_media SET track_id = ?2, segment_id = ?3, kind = ?4,
                         source = ?5, time_ms = ?6, lat = ?7, lon = ?8, text = ?9,
                         transcribed = ?10, created_at = ?11, updated_at = ?12,
                         deleted_at = ?13, original_name = ?14, synced_rev = rev
                     WHERE id = ?1",
                    values,
                )?;
                match was_deleted && !media.deleted {
                    true => PutSynced::Revived,
                    false => PutSynced::Done,
                }
            }
            _ => return Ok(PutSynced::Changed),
        };
        tx.commit()?;
        Ok(put)
    }

    /// The server has `rev` of an entry: `synced_rev` becomes it, but never
    /// more than the entry's own `rev`, so a newer change stays. Its problem
    /// is forgotten; that of a message or part is in its own row.
    pub fn set_synced(&mut self, kind: SyncKind, id: Uuid, rev: i64) -> Result<(), StorageError> {
        let Entry {
            table,
            server_rev,
            synced,
            ..
        } = entry_table(kind, self.scope);
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            &format!("UPDATE {table} SET {server_rev} = MIN(?2, rev) WHERE id = ?1 AND {synced}"),
            params![id, rev],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id));
        }
        match kind {
            SyncKind::Message | SyncKind::MessagePart => {
                tx.execute(
                    &format!(
                        "UPDATE {table} SET problem = NULL, problem_rev = NULL
                         WHERE id = ?1 AND {synced}"
                    ),
                    [id],
                )?;
            }
            SyncKind::ChatState | SyncKind::Profile => {}
            _ => {
                tx.execute("DELETE FROM sync_problems WHERE item_id = ?1", [id])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// The points of all sections, in their order; no change of `rev` or `updated_at`.
    pub fn replace_synced_points(
        &mut self,
        track: Uuid,
        sections: &[Vec<TrackPoint>],
    ) -> Result<(), StorageError> {
        let scope = self.scope;
        let tx = atomic(&mut self.conn)?;
        let found: Option<i64> = tx
            .query_row(
                &format!(
                    "SELECT 1 FROM tracks WHERE id = ?1 AND {}",
                    scope.syncs("owner")
                ),
                [track],
                |row| row.get(0),
            )
            .optional()?;
        if found.is_none() {
            return Err(StorageError::NotFound(track));
        }
        let segments: Vec<Uuid> = {
            let mut stmt =
                tx.prepare("SELECT id FROM track_segments WHERE track_id = ?1 ORDER BY seq")?;
            let rows = stmt.query_map([track], |row| row.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        if segments.len() != sections.len() {
            return Err(StorageError::Invalid(format!(
                "points of {} sections for {} sections",
                sections.len(),
                segments.len()
            )));
        }
        for (segment, points) in segments.iter().zip(sections) {
            tx.execute("DELETE FROM track_points WHERE segment_id = ?1", [segment])?;
            insert_points(&tx, *segment, 0, points)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Sets the file of a medium without marking it changed.
    pub fn set_synced_media_file(
        &mut self,
        id: Uuid,
        file: Option<&str>,
    ) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE track_media SET file = ?2 WHERE id = ?1 AND {}",
            self.scope.syncs_track("track_id")
        );
        match self.conn.execute(&sql, params![id, file])? {
            0 => Err(StorageError::NotFound(id)),
            _ => Ok(()),
        }
    }

    pub fn sync_file(&self, item: Uuid, role: &str) -> Result<Option<SyncFile>, StorageError> {
        let sql = format!(
            "SELECT {FILE_COLUMNS} FROM sync_files WHERE item_id = ?1 AND role = ?2 AND {}",
            self.scope.syncs_item("item_id")
        );
        let raw = self
            .conn
            .query_row(&sql, params![item, role], read_file)
            .optional()?;
        raw.map(file_of).transpose()
    }

    /// Stores a file of an entry, replacing the one of the same role.
    /// [`StorageError::NotFound`] if there is no such entry.
    pub fn put_sync_file(&mut self, file: &SyncFile) -> Result<(), StorageError> {
        let size = i64::try_from(file.size)
            .map_err(|_| StorageError::Invalid(format!("file size {}", file.size)))?;
        let sql = format!(
            "INSERT OR REPLACE INTO sync_files ({FILE_COLUMNS})
             SELECT ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8 WHERE {}",
            self.scope.syncs_item("?1")
        );
        let stored = self.conn.execute(
            &sql,
            params![
                file.item,
                file.role,
                file.sha256.as_slice(),
                size,
                file.held,
                file.at_server,
                file.wanted,
                file.failed
            ],
        )?;
        match stored {
            0 => Err(StorageError::NotFound(file.item)),
            _ => Ok(()),
        }
    }

    pub fn delete_sync_file(&mut self, item: Uuid, role: &str) -> Result<(), StorageError> {
        self.conn.execute(
            &format!(
                "DELETE FROM sync_files WHERE item_id = ?1 AND role = ?2 AND {}",
                self.scope.syncs_item("item_id")
            ),
            params![item, role],
        )?;
        Ok(())
    }

    pub fn sync_files_by_sha(&self, sha256: &[u8; 32]) -> Result<Vec<SyncFile>, StorageError> {
        self.files_where("sha256 = ?1", params![sha256.as_slice()])
    }

    /// Files this device holds and the server lacks.
    /// Files of deleted entries are left out; they come back with their entry.
    pub fn sync_uploads(&self) -> Result<Vec<SyncFile>, StorageError> {
        self.files_where(&uploads(self.scope), [])
    }

    /// Files wanted here that the server holds and that did not fail.
    pub fn sync_downloads(&self) -> Result<Vec<SyncFile>, StorageError> {
        self.files_where(DOWNLOADS, [])
    }

    fn files_where(
        &self,
        condition: &str,
        params: impl rusqlite::Params,
    ) -> Result<Vec<SyncFile>, StorageError> {
        let sql = format!(
            "SELECT {FILE_COLUMNS} FROM sync_files WHERE {condition} AND {}
             ORDER BY item_id, role",
            self.scope.syncs_item("item_id")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map(params, read_file)?;
        rows.map(|raw| file_of(raw?)).collect()
    }

    /// Wants the files of a track's media (Trail: the tour was opened), `wanted` at least `level`;
    /// those that failed, and the track's points if they failed, are tried again.
    /// Returns how many rows were raised or cleared; deleted media are left out.
    pub fn want_track_files(&mut self, track: Uuid, level: u8) -> Result<u64, StorageError> {
        let tx = atomic(&mut self.conn)?;
        let raised = tx.execute(
            &format!(
                "UPDATE sync_files SET wanted = MAX(wanted, ?2), failed = 0
                 WHERE (wanted < ?2 OR failed <> 0) AND item_id IN
                     (SELECT id FROM track_media
                      WHERE track_id = ?1 AND deleted_at IS NULL AND {})",
                self.scope.syncs_track("track_id")
            ),
            params![track, level],
        )?;
        let points = tx.execute(
            &format!(
                "UPDATE sync_files SET failed = 0
                 WHERE failed <> 0 AND item_id = ?1 AND role = 'points' AND {}",
                self.scope.syncs_item("item_id")
            ),
            [track],
        )?;
        tx.commit()?;
        Ok((raised + points) as u64)
    }

    /// Remembers that the server refused an entry at `rev`, and why.
    pub fn set_sync_problem(
        &mut self,
        item: Uuid,
        rev: i64,
        reason: &str,
    ) -> Result<(), StorageError> {
        let stored = self.conn.execute(
            &format!(
                "INSERT OR REPLACE INTO sync_problems (item_id, rev, reason)
                 SELECT ?1, ?2, ?3 WHERE {}",
                self.scope.syncs_item("?1")
            ),
            params![item, rev, reason],
        )?;
        match stored {
            0 => Err(StorageError::NotFound(item)),
            _ => Ok(()),
        }
    }

    /// Marks an entry changed without changing its content (`rev + 1`, time as for any change),
    /// so that it is read and sent anew.
    pub fn touch_synced(
        &mut self,
        kind: SyncKind,
        id: Uuid,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let Entry {
            table,
            time,
            synced,
            ..
        } = entry_table(kind, self.scope);
        // As `local_change`, from the time of the entry.
        let sql = format!(
            "UPDATE {table} SET updated_at = MAX(?2, {time} + 1), rev = rev + 1
             WHERE id = ?1 AND {synced}"
        );
        match self.conn.execute(&sql, params![id, now_ms])? {
            0 => Err(StorageError::NotFound(id)),
            _ => Ok(()),
        }
    }

    /// Before the first round of an account on this device: deletions never
    /// sent count as synchronised and are not sent. These are deleted tracks
    /// and media with `synced_rev` 0, and all media of such tracks. A tour
    /// deleted here before the account was used comes back from another
    /// device that still has it, instead of being deleted there. So are
    /// deleted gear, packing modules and packing lists with `server_rev` 0.
    /// No `rev` and no time changes. [`StorageError::NoOwner`] without an owner.
    pub fn mark_unsent_deletions_synced(&mut self) -> Result<(), StorageError> {
        self.scope.sync_owner()?;
        let synced = synced_tracks(self.scope);
        let parents = synced_parents(self.scope);
        let tx = atomic(&mut self.conn)?;
        // The media first: afterwards their track no longer reads as unsent.
        tx.execute(
            &format!(
                "UPDATE track_media SET synced_rev = rev WHERE synced_rev <> rev AND track_id IN
                     (SELECT id FROM tracks WHERE deleted_at IS NOT NULL AND synced_rev = 0
                      AND id IN ({parents}))"
            ),
            [],
        )?;
        tx.execute(
            &format!(
                "UPDATE track_media SET synced_rev = rev
                 WHERE deleted_at IS NOT NULL AND synced_rev = 0 AND track_id IN ({parents})"
            ),
            [],
        )?;
        tx.execute(
            &format!(
                "UPDATE tracks SET synced_rev = rev
                 WHERE deleted_at IS NOT NULL AND synced_rev = 0 AND id IN ({synced})"
            ),
            [],
        )?;
        forget_unsent_pack_deletions(&tx, self.scope)?;
        tx.commit()?;
        Ok(())
    }

    /// Lets every failed file be tried again, those of messages included.
    pub fn clear_failed_files(&mut self) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        tx.execute(
            &format!(
                "UPDATE sync_files SET failed = 0 WHERE failed <> 0 AND {}",
                self.scope.syncs_item("item_id")
            ),
            [],
        )?;
        tx.execute(
            &format!(
                "UPDATE message_files SET failed = 0 WHERE failed <> 0 AND {}",
                self.scope.syncs("owner")
            ),
            [],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Entries whose time is more than a day after `now_ms` get `now_ms` and count as changed.
    /// Only entries not sent since their last change. A deleted track gets it
    /// as its time of deletion too, and so do the media deleted with it
    /// (without a change); a medium deleted on its own keeps its time of
    /// deletion, which only serves to tell these apart. A deleted route or
    /// flight gets it as its time of deletion too (so do the media deleted
    /// with the flight), and so does deleted gear, a deleted packing module
    /// or list. Returns how many entries were restamped.
    pub fn restamp_future(&mut self, now_ms: i64) -> Result<u64, StorageError> {
        let scope = self.scope;
        let limit = now_ms.saturating_add(DAY_MS);
        let ahead = "rev > synced_rev AND updated_at > ?2";
        let tx = atomic(&mut self.conn)?;
        // First the media deleted with a track whose time of deletion moves:
        // they keep the track's, so that they live again with it.
        tx.execute(
            &format!(
                "UPDATE track_media SET deleted_at = ?1 WHERE deleted_at IS NOT NULL AND EXISTS
                     (SELECT 1 FROM tracks t WHERE t.id = track_media.track_id
                      AND t.deleted_at = track_media.deleted_at
                      AND t.rev > t.synced_rev AND t.updated_at > ?2 AND t.id IN ({}))",
                synced_tracks(scope)
            ),
            params![now_ms, limit],
        )?;
        let tracks = tx.execute(
            &format!(
                "UPDATE tracks SET updated_at = ?1, rev = rev + 1,
                     deleted_at = CASE WHEN deleted_at IS NULL THEN NULL ELSE ?1 END
                 WHERE {ahead} AND id IN ({})",
                synced_tracks(scope)
            ),
            params![now_ms, limit],
        )?;
        // The time of deletion of a medium only ever follows its track's. One
        // deleted with its track is not sent on its own: its `rev` stays, so
        // that a revival can still tell its deletion was its only change.
        let media = tx.execute(
            &format!(
                "UPDATE track_media SET updated_at = ?1, rev = rev + CASE
                     WHEN deleted_at IS NOT NULL AND deleted_at =
                         (SELECT t.deleted_at FROM tracks t WHERE t.id = track_media.track_id)
                     THEN 0 ELSE 1 END
                 WHERE {ahead} AND track_id IN ({})",
                synced_parents(scope)
            ),
            params![now_ms, limit],
        )?;
        let routes = restamp_routes(&tx, scope, now_ms, limit)?;
        let flights = restamp_flights(&tx, scope, now_ms, limit)?;
        let pack = restamp_pack(&tx, scope, now_ms, limit)?;
        tx.commit()?;
        Ok((tracks + media + routes + flights + pack) as u64)
    }

    /// State of every synchronised track of the scope (no flights), its media
    /// included, of every live route with a plan or a file row, and of every
    /// live flight, its recordings included (see `flight_states`). Deleted
    /// tracks, routes and flights have none. The worst wins: `Error`,
    /// `Waiting`, `Incomplete`, `Synced`.
    pub fn sync_states(&self) -> Result<HashMap<Uuid, SyncState>, StorageError> {
        let scope = self.scope;
        let mut states = HashMap::new();
        let worse = |states: &mut HashMap<Uuid, SyncState>, track: Uuid, state: SyncState| {
            if let Some(current) = states.get_mut(&track)
                && rank(state) > rank(*current)
            {
                *current = state;
            }
        };
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, rev > synced_rev FROM tracks WHERE id IN ({})",
            live_tracks(scope)
        ))?;
        for row in stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))? {
            let (id, changed): (Uuid, bool) = row?;
            let state = match changed {
                true => SyncState::Waiting,
                false => SyncState::Synced,
            };
            states.insert(id, state);
        }
        route_states(&self.conn, scope, &mut states)?;
        flight_states(&self.conn, scope, &mut states)?;
        // Problems at the current `rev`, of the track or any of its media.
        let problems = format!(
            "SELECT t.id FROM tracks t JOIN sync_problems p ON p.item_id = t.id AND p.rev = t.rev
             WHERE t.id IN ({live})
             UNION ALL
             SELECT m.track_id FROM track_media m
                 JOIN sync_problems p ON p.item_id = m.id AND p.rev = m.rev
             WHERE m.track_id IN ({parents})",
            live = live_tracks(scope),
            parents = live_parents(scope)
        );
        let mut stmt = self.conn.prepare(&problems)?;
        for track in stmt.query_map([], |row| row.get(0))? {
            worse(&mut states, track?, SyncState::Error);
        }
        let mut stmt = self.conn.prepare(&format!(
            "SELECT track_id FROM track_media
             WHERE deleted_at IS NULL AND rev > synced_rev AND track_id IN ({})",
            live_parents(scope)
        ))?;
        for track in stmt.query_map([], |row| row.get(0))? {
            worse(&mut states, track?, SyncState::Waiting);
        }
        // The files of the track and of its live media, and of the route.
        let mut stmt = self.conn.prepare(&format!(
            "SELECT COALESCE(m.track_id, f.item_id), f.held, f.at_server, f.wanted, f.failed
             FROM sync_files f LEFT JOIN track_media m ON m.id = f.item_id
             WHERE {}",
            live_item(scope, "f.item_id")
        ))?;
        let rows = stmt.query_map([], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get::<_, i64>(3)?,
                row.get(4)?,
            ))
        })?;
        for row in rows {
            let (track, held, at_server, wanted, failed): (Uuid, bool, bool, i64, bool) = row?;
            let state = if failed {
                SyncState::Error
            } else if held && !at_server {
                SyncState::Waiting
            } else if (!held && wanted > 0) || (!held && !at_server) {
                SyncState::Incomplete
            } else {
                SyncState::Synced
            };
            worse(&mut states, track, state);
        }
        Ok(states)
    }

    /// What is still to be done, for the scope.
    pub fn sync_backlog(&self) -> Result<SyncBacklog, StorageError> {
        let scope = self.scope;
        let files = |condition: &str| {
            let sql = format!(
                "SELECT COUNT(*) FROM sync_files WHERE {condition} AND {}",
                scope.syncs_item("item_id")
            );
            count(&self.conn, &sql)
        };
        let entries =
            |select: String| count(&self.conn, &format!("SELECT COUNT(*) FROM ({select})"));
        let problems = count(
            &self.conn,
            &format!(
                "SELECT COUNT(*) FROM sync_problems p WHERE {} AND (
                     EXISTS (SELECT 1 FROM tracks t WHERE t.id = p.item_id AND t.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM track_media m WHERE m.id = p.item_id AND m.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM routes r WHERE r.id = p.item_id AND r.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM flight_recordings r
                         WHERE r.id = p.item_id AND r.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM gear g WHERE g.id = p.item_id AND g.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM pack_modules m
                         WHERE m.id = p.item_id AND m.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM pack_lists l
                         WHERE l.id = p.item_id AND l.rev = p.rev)
                     OR EXISTS (SELECT 1 FROM body_profiles b
                         WHERE b.id = p.item_id AND b.rev = p.rev))",
                scope.syncs_item("p.item_id")
            ),
        )?;
        let refused_recordings = count(
            &self.conn,
            &format!(
                "SELECT COUNT(*) FROM sync_awaited WHERE problem IS NOT NULL AND {}",
                scope.syncs("owner")
            ),
        )?;
        let of_messages = file_counts(scope);
        Ok(SyncBacklog {
            entries: entries(changed_recordings(scope))?
                + entries(changed_flights(scope))?
                + entries(changed_tracks(scope))?
                + entries(changed_media(scope))?
                + entries(changed_routes(scope))?
                + entries(changed_entries("gear", scope))?
                + entries(changed_entries("pack_modules", scope))?
                + entries(changed_lists(scope))?
                + entries(changed_messages(scope))?
                + entries(changed_message_parts(scope))?
                + entries(changed_chat_states(scope))?
                + entries(waiting_body(scope))?,
            uploads: files(&uploads(scope))? + count(&self.conn, &of_messages.uploads)?,
            // Files of deleted entries come back with their entry, see `AppStore::downloads`.
            downloads: files(&format!("{DOWNLOADS} AND {}", live_item(scope, "item_id")))?
                + count(&self.conn, &of_messages.downloads)?,
            elsewhere: files(&format!(
                "held = 0 AND at_server = 0 AND {}",
                live_item(scope, "item_id")
            ))? + count(&self.conn, &of_messages.elsewhere)?,
            problems: problems
                + refused_recordings
                + count(&self.conn, &refused("messages", scope))?
                + count(&self.conn, &refused("message_parts", scope))?
                + files("failed <> 0")?
                + count(&self.conn, &of_messages.failed)?,
        })
    }

    /// What of the scope's owner is not at the server.
    /// Tours, media (of tours and flights) and routes count while live and changed, or while a file
    /// of theirs is held here and not at the server; a route also while its
    /// plan is here and has no file row yet. A live flight counts while it is
    /// changed, or one of its recordings is changed or has its file here and
    /// not at the server. Live gear, modules and packing lists count while
    /// changed since the server last had them, lists only while their route
    /// lives here; so do live messages. A message of the owner also counts
    /// while a part or a file of it here is not at the server, even deleted:
    /// its recipient is still owed it.
    ///
    /// The body data count (`body`) while there are some here and they are
    /// not safely at the server: changed here, or the account has no key
    /// here, or an entry of the server is held here (of another key or
    /// format), or the server's entry is not known to be of the key here:
    /// its mark is none or not `own_mark`, the mark of the key here (`None`
    /// if there is no usable key). Body data that cannot be read count too.
    pub fn unsynced(&self, own_mark: Option<&str>) -> Result<Unsynced, StorageError> {
        let scope = self.scope;
        let owns = scope.syncs("owner");
        let unsent = |alias: &str| {
            format!(
                "({alias}.rev > {alias}.synced_rev OR EXISTS (SELECT 1 FROM sync_files f
                     WHERE f.item_id = {alias}.id AND f.held <> 0 AND f.at_server = 0))"
            )
        };
        let tours = "SELECT id FROM tracks WHERE deleted_at IS NULL AND activity <> 'flight'";
        // Tours and the flights of the log.
        let parents = format!(
            "SELECT id FROM tracks WHERE deleted_at IS NULL
             AND (activity <> 'flight' OR id IN (SELECT track_id FROM flights)) AND {owns}"
        );
        Ok(Unsynced {
            tours: count(
                &self.conn,
                &format!(
                    "SELECT COUNT(*) FROM tracks t WHERE t.id IN ({tours} AND {owns}) AND {}",
                    unsent("t")
                ),
            )?,
            media: count(
                &self.conn,
                &format!(
                    "SELECT COUNT(*) FROM track_media m
                     WHERE m.deleted_at IS NULL AND m.track_id IN ({parents}) AND {}",
                    unsent("m")
                ),
            )?,
            routes: count(&self.conn, &unsent_routes(scope))?,
            flights: count(&self.conn, &unsent_flights(scope))?,
            gear: count(&self.conn, &unsent_entries("gear", scope))?,
            modules: count(&self.conn, &unsent_entries("pack_modules", scope))?,
            lists: count(&self.conn, &unsent_lists(scope))?,
            messages: count(&self.conn, &unsent_messages(scope))?,
            body: self.body_unsynced(own_mark)?,
        })
    }

    /// `body` of [`Storage::unsynced`].
    fn body_unsynced(&self, own_mark: Option<&str>) -> Result<bool, StorageError> {
        let Scope::Owner(user) = self.scope else {
            return Ok(false);
        };
        let row = match self.body() {
            Ok(Some(row)) => row,
            Ok(None) => return Ok(false),
            // Removal loses them as well; better said once too often.
            Err(e) if e.is_damage() => return Ok(true),
            Err(e) => return Err(e),
        };
        // A row made only to hold an entry of the server has no body data.
        if row.profile == core_track::BodyProfile::new() {
            return Ok(false);
        }
        let has_key = self.profile_key(user)?.is_some();
        let own_at_server = match (row.server_mark.as_deref(), own_mark) {
            (Some(server), Some(own)) => server == own,
            _ => false,
        };
        Ok(row.changed || !has_key || row.held_json.is_some() || !own_at_server)
    }

    /// Removes everything `owner` owns and the account row; returns the media files (relative paths)
    /// and the ids of the flight recordings whose files may be unused now.
    /// Whatever the scope; entries of other owners and without owner stay.
    pub fn purge_owner(&mut self, owner: Uuid) -> Result<(Vec<String>, Vec<Uuid>), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let tracks = "SELECT id FROM tracks WHERE owner = ?1";
        let media = format!("SELECT id FROM track_media WHERE track_id IN ({tracks})");
        let routes = "SELECT id FROM routes WHERE owner = ?1";
        let entries = format!(
            "item_id IN ({tracks}) OR item_id IN ({media}) OR item_id IN ({routes})
             OR item_id IN (SELECT id FROM flight_recordings WHERE owner = ?1)
             OR item_id IN (SELECT id FROM gear WHERE owner = ?1)
             OR item_id IN (SELECT id FROM pack_modules WHERE owner = ?1)
             OR item_id IN (SELECT id FROM pack_lists WHERE owner = ?1)
             OR item_id IN (SELECT id FROM body_profiles WHERE owner = ?1)
             OR (item_id IN (SELECT item_id FROM sync_awaited WHERE owner = ?1)
                 AND item_id NOT IN (SELECT id FROM flight_recordings)
                 AND item_id NOT IN (SELECT item_id FROM sync_awaited
                     WHERE owner <> ?1 AND problem IS NULL))"
        );
        let files: Vec<String> = {
            let mut stmt = tx.prepare(&format!(
                "SELECT DISTINCT file FROM track_media
                 WHERE file IS NOT NULL AND track_id IN ({tracks}) ORDER BY file"
            ))?;
            let rows = stmt.query_map([owner], |row| row.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        let recordings: Vec<Uuid> = {
            let mut stmt =
                tx.prepare("SELECT id FROM flight_recordings WHERE owner = ?1 ORDER BY seq")?;
            let rows = stmt.query_map([owner], |row| row.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        let statements = [
            format!("DELETE FROM sync_files WHERE {entries}"),
            format!("DELETE FROM sync_problems WHERE {entries}"),
            format!("DELETE FROM transfer_sent WHERE tour_id IN ({tracks})"),
            format!("DELETE FROM transfer_declined WHERE tour_id IN ({tracks})"),
            format!(
                "DELETE FROM flight_apart WHERE track_id IN ({tracks})
                     OR recording_id IN (SELECT id FROM flight_recordings WHERE owner = ?1)"
            ),
            format!("DELETE FROM flights WHERE track_id IN ({tracks})"),
            format!("DELETE FROM track_media WHERE track_id IN ({tracks})"),
            format!(
                "DELETE FROM track_points WHERE segment_id IN
                     (SELECT id FROM track_segments WHERE track_id IN ({tracks}))"
            ),
            format!("DELETE FROM track_segments WHERE track_id IN ({tracks})"),
            "DELETE FROM tracks WHERE owner = ?1".into(),
            "DELETE FROM flight_recordings WHERE owner = ?1".into(),
            "DELETE FROM sync_awaited WHERE owner = ?1".into(),
            "DELETE FROM routes WHERE owner = ?1".into(),
            "DELETE FROM gear WHERE owner = ?1".into(),
            "DELETE FROM pack_modules WHERE owner = ?1".into(),
            "DELETE FROM pack_lists WHERE owner = ?1".into(),
            "DELETE FROM contacts WHERE owner = ?1".into(),
            "DELETE FROM message_files WHERE owner = ?1".into(),
            "DELETE FROM message_parts WHERE owner = ?1".into(),
            "DELETE FROM messages WHERE owner = ?1".into(),
            "DELETE FROM chat_states WHERE owner = ?1".into(),
            "DELETE FROM body_profiles WHERE owner = ?1".into(),
            "DELETE FROM transfer_uploads WHERE owner = ?1".into(),
            "DELETE FROM transfer_devices WHERE owner = ?1".into(),
            "DELETE FROM accounts WHERE user_id = ?1".into(),
        ];
        for sql in &statements {
            tx.execute(sql, [owner])?;
        }
        tx.commit()?;
        Ok((files, recordings))
    }
}

/// Moves the media of track `?1` deleted with it at `?2` to its new time of
/// deletion `?3`, without a change.
pub(crate) const TIE_MEDIA: &str =
    "UPDATE track_media SET deleted_at = ?3 WHERE track_id = ?1 AND deleted_at = ?2";

/// Counts the live rows of `table` in `scope` changed since the server last
/// had them. `table` is a table with an owner and `rev` and `server_rev`.
fn unsent_entries(table: &str, scope: Scope) -> String {
    format!(
        "SELECT COUNT(*) FROM {table}
         WHERE deleted_at IS NULL AND rev > server_rev AND {}",
        scope.syncs("owner")
    )
}

/// SQL condition of files held here, not at the server, of live entries.
fn uploads(scope: Scope) -> String {
    format!(
        "held <> 0 AND at_server = 0 AND {}",
        live_item(scope, "item_id")
    )
}

/// Files wanted here that the server holds and that did not fail.
const DOWNLOADS: &str = "wanted > 0 AND held = 0 AND at_server <> 0 AND failed = 0";

fn rank(state: SyncState) -> u8 {
    match state {
        SyncState::Synced => 0,
        SyncState::Incomplete => 1,
        SyncState::Waiting => 2,
        SyncState::Error => 3,
    }
}

/// Makes the sections of a stored track those of `track`, in its order.
/// Sections that are gone lose their points, and their media move to the
/// whole track without a change; kept ones keep their points.
fn put_sections(tx: &Connection, track: &SyncTrack) -> Result<(), StorageError> {
    let old: Vec<Uuid> = {
        let mut stmt = tx.prepare("SELECT id FROM track_segments WHERE track_id = ?1")?;
        let rows = stmt.query_map([track.id], |row| row.get(0))?;
        rows.collect::<Result<_, _>>()?
    };
    for segment in &old {
        if !track.sections.iter().any(|s| s.0 == *segment) {
            tx.execute("DELETE FROM track_points WHERE segment_id = ?1", [segment])?;
            tx.execute(
                "UPDATE track_media SET segment_id = NULL WHERE segment_id = ?1",
                [segment],
            )?;
            tx.execute("DELETE FROM track_segments WHERE id = ?1", [segment])?;
        }
    }
    // Free the positions so kept sections can move without clashing.
    tx.execute(
        "UPDATE track_segments SET seq = -seq - 1 WHERE track_id = ?1",
        [track.id],
    )?;
    for (seq, (id, activity, reason)) in track.sections.iter().enumerate() {
        if old.contains(id) {
            tx.execute(
                "UPDATE track_segments SET seq = ?2, activity = ?3, reason = ?4 WHERE id = ?1",
                params![
                    id,
                    seq as i64,
                    activity.map(Activity::as_str),
                    reason.as_str()
                ],
            )?;
        } else {
            let segment = Segment {
                points: Vec::new(),
                activity: *activity,
                reason: *reason,
            };
            insert_segment(tx, *id, track.id, seq, &segment, track.updated_at_ms)?;
        }
    }
    Ok(())
}
