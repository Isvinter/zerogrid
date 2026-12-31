use std::collections::HashMap;
use std::path::Path;
use std::str::FromStr;

use core_track::{
    Activity, RulesVersion, Segment, SegmentReason, TourSections, TourValues, Track, TrackPoint,
    TrackStats,
};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::StorageError;
use crate::flight_sync::recording_change;
use crate::flights::readable;
use crate::migrations::{MIGRATIONS, migrate, schema_version};
use crate::pack::delete_list_of_route;
use crate::route_sync::PLAN_ROLE;
use crate::scope::{Scope, refuse_foreign};
use crate::sync::local_change;
use crate::transaction::atomic;

/// Life cycle of a track.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackState {
    Recording,
    Paused,
    Finished,
}

impl TrackState {
    fn as_str(self) -> &'static str {
        match self {
            TrackState::Recording => "recording",
            TrackState::Paused => "paused",
            TrackState::Finished => "finished",
        }
    }

    fn parse(s: &str) -> Result<Self, StorageError> {
        match s {
            "recording" => Ok(TrackState::Recording),
            "paused" => Ok(TrackState::Paused),
            "finished" => Ok(TrackState::Finished),
            other => Err(StorageError::Corrupt(format!(
                "unknown track state `{other}`"
            ))),
        }
    }
}

/// A track without its points.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackRecord {
    pub id: Uuid,
    pub name: Option<String>,
    pub activity: Activity,
    pub state: TrackState,
    /// Time of the first point.
    pub started_at_ms: Option<i64>,
    /// Time the recording was finished, or of the last point of an imported track.
    pub ended_at_ms: Option<i64>,
    /// Statistics cached when the track was finished or imported.
    pub stats: Option<TrackStats>,
    /// Section values stored with `stats`; `None` if there are none or they
    /// cannot be read.
    pub sections: Option<TourSections>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    /// Incremented on every change; basis for synchronisation.
    pub rev: i64,
    /// The name of the sender, for a tour taken from a message.
    #[serde(default)]
    pub taken_from: Option<String>,
    /// Whether it counts in statistics and records.
    #[serde(default = "counted")]
    pub counts: bool,
    /// Extra load carried on the tour in grams; `None` for none.
    #[serde(default)]
    pub extra_load_g: Option<u32>,
}

fn counted() -> bool {
    true
}

/// Whether a track or route is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    Absent,
    Live,
    /// Only its tombstone is left.
    Deleted,
}

/// Handle to the application database.
pub struct Storage {
    pub(crate) conn: Connection,
    /// Whose entries are seen, see [`Scope`].
    pub(crate) scope: Scope,
}

const TRACK_COLUMNS: &str = "
    t.id, t.name, t.activity, t.state, t.ended_at, t.stats_json, t.created_at, t.updated_at, t.rev,
    (SELECT MIN(p.time_ms) FROM track_points p
       JOIN track_segments s ON s.id = p.segment_id WHERE s.track_id = t.id),
    t.sections_json, t.taken_from, t.counts, t.extra_load_g";

fn finished_tracks(scope: Scope) -> String {
    format!(
        "SELECT {TRACK_COLUMNS} FROM tracks t
         WHERE t.deleted_at IS NULL AND t.state = 'finished' AND {}
         ORDER BY t.created_at DESC, t.id DESC",
        scope.owns("t.owner")
    )
}

impl Storage {
    /// Schema version this build reads and writes.
    pub const CURRENT_SCHEMA_VERSION: u32 = MIGRATIONS.len() as u32;

    /// Opens (and if necessary creates or migrates) the database file.
    pub fn open(path: &Path) -> Result<Self, StorageError> {
        Self::init(Connection::open(path)?)
    }

    /// Opens a private in-memory database, for tests.
    pub fn open_in_memory() -> Result<Self, StorageError> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self, StorageError> {
        // WAL keeps the database consistent if the process dies mid-write; with
        // synchronous=NORMAL at most the last few points before a power loss are lost.
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", true)?;
        migrate(&mut conn)?;
        Ok(Self {
            conn,
            scope: Scope::Unowned,
        })
    }

    pub fn schema_version(&self) -> Result<u32, StorageError> {
        schema_version(&self.conn)
    }

    // --- tracks -----------------------------------------------------------

    pub fn create_track(
        &mut self,
        name: Option<&str>,
        activity: Activity,
        state: TrackState,
        now_ms: i64,
    ) -> Result<Uuid, StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        let id = Uuid::now_v7();
        let ended_at = (state == TrackState::Finished).then_some(now_ms);
        tx.execute(
            "INSERT INTO tracks (id, name, activity, state, ended_at, created_at, updated_at, owner)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
            params![
                id,
                name,
                activity.as_str(),
                state.as_str(),
                ended_at,
                now_ms,
                owner
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Stores a complete track, e.g. from a GPX import, as finished.
    pub fn import_track(
        &mut self,
        track: &Track,
        activity: Activity,
        values: &TourValues,
        now_ms: i64,
    ) -> Result<Uuid, StorageError> {
        let id = Uuid::now_v7();
        let segment_ids: Vec<Uuid> = track.segments.iter().map(|_| Uuid::now_v7()).collect();
        self.import_track_with_ids(id, &segment_ids, track, activity, values, now_ms)?;
        Ok(id)
    }

    /// Stores a complete track as finished under the given ids, e.g. from an
    /// imported package. `segment_ids` holds one id per segment of `track`.
    /// [`StorageError::OtherOwner`] if the id is taken by another owner's track.
    pub fn import_track_with_ids(
        &mut self,
        id: Uuid,
        segment_ids: &[Uuid],
        track: &Track,
        activity: Activity,
        values: &TourValues,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        check_segment_ids(segment_ids, track)?;
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        refuse_foreign(&tx, self.scope, "tracks", id)?;
        tx.execute(
            "INSERT INTO tracks (id, name, activity, state, ended_at, stats_json, sections_json,
                 created_at, updated_at, owner)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?8, ?9)",
            params![
                id,
                track.name,
                activity.as_str(),
                TrackState::Finished.as_str(),
                last_point_time(track),
                stats_to_json(&values.stats)?,
                sections_to_json(&values.sections)?,
                now_ms,
                owner
            ],
        )?;
        for (seq, (segment, segment_id)) in track.segments.iter().zip(segment_ids).enumerate() {
            insert_segment(&tx, *segment_id, id, seq, segment, now_ms)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Whether a track with this id is stored, deleted (tombstone) or not.
    pub fn track_presence(&self, id: Uuid) -> Result<Presence, StorageError> {
        self.presence_where("tracks", id, &self.scope.owns("owner"))
    }

    /// Like [`Storage::track_presence`], for a track of any owner, whatever the
    /// scope. For housekeeping only, such as keeping the files a track of
    /// another owner still needs: never for what is shown or sent.
    pub fn track_presence_of_all_owners(&self, id: Uuid) -> Result<Presence, StorageError> {
        self.presence_where("tracks", id, "1")
    }

    fn presence_where(
        &self,
        table: &str,
        id: Uuid,
        condition: &str,
    ) -> Result<Presence, StorageError> {
        let deleted: Option<bool> = self
            .conn
            .query_row(
                &format!(
                    "SELECT deleted_at IS NOT NULL FROM {table} WHERE id = ?1 AND {condition}"
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(match deleted {
            None => Presence::Absent,
            Some(false) => Presence::Live,
            Some(true) => Presence::Deleted,
        })
    }

    /// The activity stored for a track, also of a deleted one. `None` if there
    /// is no such track or its activity is not known to this version.
    pub fn stored_activity(&self, id: Uuid) -> Result<Option<Activity>, StorageError> {
        let stored: Option<String> = self
            .conn
            .query_row(
                &format!(
                    "SELECT activity FROM tracks WHERE id = ?1 AND {}",
                    self.scope.owns("owner")
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?;
        Ok(stored.and_then(|a| Activity::from_str(&a).ok()))
    }

    /// The state stored for a track that is not deleted, whatever else of it
    /// can be read; `None` if there is none.
    pub fn stored_state(&self, id: Uuid) -> Result<Option<TrackState>, StorageError> {
        let sql = format!(
            "SELECT state FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND {}",
            self.scope.owns("owner")
        );
        let stored: Option<String> = self
            .conn
            .query_row(&sql, [id], |row| row.get(0))
            .optional()?;
        stored.map(|state| TrackState::parse(&state)).transpose()
    }

    /// Whether a track, also a deleted one, was taken over from a message,
    /// whatever else of it can be read.
    pub fn is_taken_over(&self, id: Uuid) -> Result<bool, StorageError> {
        let sql = format!(
            "SELECT taken_from IS NOT NULL FROM tracks WHERE id = ?1 AND {}",
            self.scope.owns("owner")
        );
        let taken: Option<bool> = self
            .conn
            .query_row(&sql, [id], |row| row.get(0))
            .optional()?;
        Ok(taken.unwrap_or(false))
    }

    /// Removes a track with its segments, points and media for good, leaving
    /// no tombstone. Only meant to create it anew under the same id. Does
    /// nothing to a track of another owner.
    pub fn purge_track(&mut self, id: Uuid) -> Result<(), StorageError> {
        if self.track_presence(id)? == Presence::Absent {
            return Ok(());
        }
        let tx = atomic(&mut self.conn)?;
        // What the synchronisation stored of it and of its media would name
        // files of the purged entries.
        for table in ["sync_files", "sync_problems"] {
            tx.execute(
                &format!(
                    "DELETE FROM {table} WHERE item_id = ?1
                         OR item_id IN (SELECT id FROM track_media WHERE track_id = ?1)"
                ),
                [id],
            )?;
        }
        tx.execute("DELETE FROM track_media WHERE track_id = ?1", [id])?;
        tx.execute(
            "DELETE FROM track_points WHERE segment_id IN
                 (SELECT id FROM track_segments WHERE track_id = ?1)",
            [id],
        )?;
        tx.execute("DELETE FROM track_segments WHERE track_id = ?1", [id])?;
        tx.execute("DELETE FROM tracks WHERE id = ?1", [id])?;
        tx.commit()?;
        Ok(())
    }

    /// Replaces the segments and points of a track by those of `new`, under
    /// the given ids, and updates its statistics and section values (to be
    /// checked again) and, if `new` names one, its activity. Media of segments
    /// that are gone move to the whole track.
    pub fn replace_segments(
        &mut self,
        track: Uuid,
        segment_ids: &[Uuid],
        new: &Track,
        values: &TourValues,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        check_segment_ids(segment_ids, new)?;
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            &format!(
                "UPDATE tracks SET stats_json = ?2, sections_json = ?6, sections_checked = NULL,
                 ended_at = ?3, activity = COALESCE(?5, activity), {}
                 WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?4"),
                self.scope.owns("owner")
            ),
            params![
                track,
                stats_to_json(&values.stats)?,
                last_point_time(new),
                now_ms,
                new.activity.map(Activity::as_str),
                sections_to_json(&values.sections)?
            ],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(track));
        }
        let old: Vec<Uuid> = {
            let mut stmt = tx.prepare("SELECT id FROM track_segments WHERE track_id = ?1")?;
            let rows = stmt.query_map([track], |row| row.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        for segment in &old {
            tx.execute("DELETE FROM track_points WHERE segment_id = ?1", [segment])?;
            if !segment_ids.contains(segment) {
                tx.execute(
                    &format!(
                        "UPDATE track_media SET segment_id = NULL, {} WHERE segment_id = ?1",
                        local_change("?2")
                    ),
                    params![segment, now_ms],
                )?;
                tx.execute("DELETE FROM track_segments WHERE id = ?1", [segment])?;
            }
        }
        // Free the positions so kept segments can move without clashing.
        tx.execute(
            "UPDATE track_segments SET seq = -seq - 1 WHERE track_id = ?1",
            [track],
        )?;
        for (seq, (segment, segment_id)) in new.segments.iter().zip(segment_ids).enumerate() {
            if old.contains(segment_id) {
                tx.execute(
                    "UPDATE track_segments SET seq = ?2, activity = ?3, reason = ?4 WHERE id = ?1",
                    params![
                        segment_id,
                        seq as i64,
                        segment.activity.map(Activity::as_str),
                        segment.reason.as_str()
                    ],
                )?;
                insert_points(&tx, *segment_id, 0, &segment.points)?;
            } else {
                insert_segment(&tx, *segment_id, track, seq, segment, now_ms)?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Starts a new segment of a track; points are appended to segments.
    pub fn begin_segment(
        &mut self,
        track: Uuid,
        activity: Activity,
        reason: SegmentReason,
        now_ms: i64,
    ) -> Result<Uuid, StorageError> {
        self.require_track(track)?;
        let id = Uuid::now_v7();
        self.conn.execute(
            "INSERT INTO track_segments (id, track_id, seq, created_at, activity, reason)
             SELECT ?1, ?2, COALESCE(MAX(seq), -1) + 1, ?3, ?4, ?5
             FROM track_segments WHERE track_id = ?2",
            params![id, track, now_ms, activity.as_str(), reason.as_str()],
        )?;
        Ok(id)
    }

    /// Changes the activity of one segment (by position) and marks the track changed.
    pub fn set_segment_activity(
        &mut self,
        track: Uuid,
        seq: usize,
        activity: Activity,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let owns = self.scope.owns("owner");
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            &format!(
                "UPDATE track_segments SET activity = ?3 WHERE track_id = ?1 AND seq = ?2
                 AND EXISTS (SELECT 1 FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND {owns})"
            ),
            params![track, seq as i64, activity.as_str()],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(track));
        }
        tx.execute(
            &format!("UPDATE tracks SET {} WHERE id = ?1", local_change("?2")),
            params![track, now_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Appends one point. Durable as soon as the call returns.
    pub fn append_point(&mut self, segment: Uuid, point: &TrackPoint) -> Result<(), StorageError> {
        self.append_points(segment, std::slice::from_ref(point))
    }

    /// Appends several points atomically.
    pub fn append_points(
        &mut self,
        segment: Uuid,
        points: &[TrackPoint],
    ) -> Result<(), StorageError> {
        let owns = self.scope.owns_track("s.track_id");
        let tx = atomic(&mut self.conn)?;
        let next_seq: Option<i64> = tx
            .query_row(
                &format!(
                    "SELECT (SELECT COALESCE(MAX(seq), -1) + 1 FROM track_points WHERE segment_id = s.id)
                     FROM track_segments s WHERE s.id = ?1 AND {owns}"
                ),
                [segment],
                |row| row.get(0),
            )
            .optional()?;
        let next_seq = next_seq.ok_or(StorageError::NotFound(segment))?;
        insert_points(&tx, segment, next_seq, points)?;
        tx.commit()?;
        Ok(())
    }

    pub fn set_track_state(
        &mut self,
        track: Uuid,
        state: TrackState,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let ended_at = (state == TrackState::Finished).then_some(now_ms);
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET state = ?2, ended_at = ?3, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?4"),
                self.scope.owns("owner")
            ),
            params![track, state.as_str(), ended_at, now_ms],
        )
    }

    /// Sets the activity of a track and the statistics and section values
    /// computed for it; the section values are to be checked again.
    pub fn set_track_activity(
        &mut self,
        track: Uuid,
        activity: Activity,
        values: &TourValues,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET activity = ?2, stats_json = ?3, sections_json = ?5,
                 sections_checked = NULL, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?4"),
                self.scope.owns("owner")
            ),
            params![
                track,
                activity.as_str(),
                stats_to_json(&values.stats)?,
                now_ms,
                sections_to_json(&values.sections)?
            ],
        )
    }

    /// Stores recomputed statistics and section values of a track, a change
    /// to be synchronised, and marks them as checked under the stamp `checked`.
    pub fn set_tour_values(
        &mut self,
        track: Uuid,
        values: &TourValues,
        checked: i64,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET stats_json = ?2, sections_json = ?3, sections_checked = ?4, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?5"),
                self.scope.owns("owner")
            ),
            params![
                track,
                stats_to_json(&values.stats)?,
                sections_to_json(&values.sections)?,
                checked,
                now_ms
            ],
        )
    }

    /// Marks the section values of a track as checked under the stamp
    /// `checked`. Knowledge of this device only: not a change of the track.
    pub fn set_sections_checked(&mut self, track: Uuid, checked: i64) -> Result<(), StorageError> {
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET sections_checked = ?2
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                self.scope.owns("owner")
            ),
            params![track, checked],
        )
    }

    /// Whether the stored section values of a track come from rules newer
    /// than this build's ([`RulesVersion::is_newer`]), whatever their shape.
    pub fn sections_of_newer_rules(&self, track: Uuid) -> Result<bool, StorageError> {
        let json: Option<String> = self
            .conn
            .query_row(
                &format!(
                    "SELECT sections_json FROM tracks WHERE id = ?1 AND {}",
                    self.scope.owns("owner")
                ),
                [track],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StorageError::NotFound(track))?;
        Ok(json.is_some_and(|json| {
            serde_json::from_str::<RulesVersion>(&json).is_ok_and(RulesVersion::is_newer)
        }))
    }

    /// Finished tours (no flights) whose section values are missing, were not
    /// checked under the stamp `stamp`, or come from rules older than `rules`
    /// (checked or not), oldest first.
    pub fn tours_to_check(&self, stamp: i64, rules: u32) -> Result<Vec<Uuid>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id FROM tracks
             WHERE deleted_at IS NULL AND state = 'finished' AND activity <> 'flight'
               AND (sections_json IS NULL OR sections_checked IS NOT ?1
                    OR (CASE WHEN json_valid(sections_json)
                             THEN json_extract(sections_json, '$.v') END) < ?2)
               AND {}
             ORDER BY created_at, id",
            self.scope.owns("owner")
        ))?;
        let rows = stmt.query_map(params![stamp, rules], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The finished tours (no flights), whatever else is wrong with their rows.
    pub fn finished_tours(&self) -> Result<Vec<Uuid>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id FROM tracks
             WHERE deleted_at IS NULL AND state = 'finished' AND activity <> 'flight' AND {}",
            self.scope.owns("owner")
        ))?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The number of sections of each finished track that is not deleted,
    /// rests included; what [`TourSections::fits`] wants.
    pub fn segment_counts(&self) -> Result<HashMap<Uuid, usize>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT t.id, COUNT(s.id) FROM tracks t
             LEFT JOIN track_segments s ON s.track_id = t.id
             WHERE t.deleted_at IS NULL AND t.state = 'finished' AND {}
             GROUP BY t.id",
            self.scope.owns("t.owner")
        ))?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get::<_, i64>(1)?)))?;
        rows.map(|row| {
            let (id, n) = row?;
            let n =
                usize::try_from(n).map_err(|_| StorageError::Corrupt("negative count".into()))?;
            Ok((id, n))
        })
        .collect()
    }

    pub fn rename_track(
        &mut self,
        track: Uuid,
        name: &str,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET name = ?2, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?3"),
                self.scope.owns("owner")
            ),
            params![track, name, now_ms],
        )
    }

    /// Notes that a tour just stored was taken from a message of `from`, and
    /// whether it counts in statistics and records. Part of its creation: no
    /// change of its own.
    pub fn set_track_taken(
        &mut self,
        track: Uuid,
        from: &str,
        counts: bool,
    ) -> Result<(), StorageError> {
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET taken_from = ?2, counts = ?3
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                self.scope.owns("owner")
            ),
            params![track, from, counts],
        )
    }

    /// Sets whether a tour taken from a message counts in statistics and records.
    pub fn set_track_counts(
        &mut self,
        track: Uuid,
        counts: bool,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        self.update_track(
            track,
            &format!(
                "UPDATE tracks SET counts = ?2, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?3"),
                self.scope.owns("owner")
            ),
            params![track, counts, now_ms],
        )
    }

    /// Marks a track as deleted. The row stays as a tombstone for synchronisation.
    /// Its photos and notes and the recordings of a flight are marked deleted with it.
    pub fn delete_track(&mut self, track: Uuid, now_ms: i64) -> Result<(), StorageError> {
        let owns = self.scope.owns("owner");
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            &format!(
                "UPDATE tracks SET deleted_at = ?2, {}
                 WHERE id = ?1 AND deleted_at IS NULL AND {owns}",
                local_change("?2")
            ),
            params![track, now_ms],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(track));
        }
        tx.execute(
            &format!(
                "UPDATE track_media SET deleted_at = ?2, {}
                 WHERE track_id = ?1 AND deleted_at IS NULL",
                local_change("?2")
            ),
            params![track, now_ms],
        )?;
        tx.execute(
            &format!(
                "UPDATE flight_recordings SET deleted = 1, waiting = 0, asked = NULL, {}
                 WHERE track_id = ?1",
                recording_change("deleted = 0", "?2")
            ),
            params![track, now_ms],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Ids and deletion times of deleted tracks.
    pub fn deleted_tracks(&self) -> Result<Vec<(Uuid, i64)>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, deleted_at FROM tracks WHERE deleted_at IS NOT NULL AND {}
             ORDER BY deleted_at",
            self.scope.owns("owner")
        ))?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn track(&self, id: Uuid) -> Result<TrackRecord, StorageError> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks t WHERE t.id = ?1 AND t.deleted_at IS NULL AND {}",
            self.scope.owns("t.owner")
        );
        let raw = self.conn.query_row(&sql, [id], RawTrack::read).optional()?;
        raw.ok_or(StorageError::NotFound(id))?.into_record()
    }

    /// All tracks that are not deleted, newest first.
    pub fn list_tracks(&self) -> Result<Vec<TrackRecord>, StorageError> {
        let mut stmt = self.conn.prepare(&finished_tracks(self.scope))?;
        let rows = stmt.query_map([], RawTrack::read)?;
        rows.map(|raw| raw?.into_record()).collect()
    }

    /// Like [`Storage::list_tracks`], but names and statistics that cannot be
    /// read are `None`, and tracks with other such values are left out.
    pub fn readable_tracks(&self) -> Result<Vec<TrackRecord>, StorageError> {
        let mut stmt = self.conn.prepare(&finished_tracks(self.scope))?;
        let rows = stmt.query_map([], |row| {
            Ok(RawTrack::read_required(row)?.into_readable(row))
        })?;
        readable(rows).collect()
    }

    /// The track that was being recorded when the app last stopped, if any.
    pub fn open_recording(&self) -> Result<Option<TrackRecord>, StorageError> {
        let sql = format!(
            "SELECT {TRACK_COLUMNS} FROM tracks t
             WHERE t.deleted_at IS NULL AND t.state <> 'finished' AND {}
             ORDER BY t.created_at DESC LIMIT 1",
            self.scope.owns("t.owner")
        );
        let raw = self.conn.query_row(&sql, [], RawTrack::read).optional()?;
        raw.map(RawTrack::into_record).transpose()
    }

    /// Loads a track with all its points.
    pub fn load_track(&self, id: Uuid) -> Result<Track, StorageError> {
        let record = self.track(id)?;
        let mut segments = Vec::new();
        let mut segment_stmt = self.conn.prepare(
            "SELECT id, activity, reason FROM track_segments WHERE track_id = ?1 ORDER BY seq",
        )?;
        let mut point_stmt = self.conn.prepare(
            "SELECT lat, lon, ele, time_ms, h_accuracy_m, speed_mps
             FROM track_points WHERE segment_id = ?1 ORDER BY seq",
        )?;
        let segment_rows: Vec<(Uuid, Option<String>, Option<String>)> = segment_stmt
            .query_map([id], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?
            .collect::<Result<_, _>>()?;
        for (segment_id, activity, reason) in segment_rows {
            let points = point_stmt
                .query_map([segment_id], |row| {
                    Ok(TrackPoint {
                        lat: row.get(0)?,
                        lon: row.get(1)?,
                        ele: row.get(2)?,
                        time_ms: row.get(3)?,
                        h_accuracy_m: row.get::<_, Option<f64>>(4)?.map(|v| v as f32),
                        speed_mps: row.get::<_, Option<f64>>(5)?.map(|v| v as f32),
                    })
                })?
                .collect::<Result<_, _>>()?;
            // Unknown or missing values read like NULL: the track's activity, `start`.
            segments.push(Segment {
                points,
                activity: activity.and_then(|a| Activity::from_str(&a).ok()),
                reason: reason
                    .and_then(|r| SegmentReason::from_str(&r).ok())
                    .unwrap_or_default(),
            });
        }
        Ok(Track {
            name: record.name,
            activity: Some(record.activity),
            segments,
        })
    }

    pub(crate) fn require_track(&self, id: Uuid) -> Result<(), StorageError> {
        let found: Option<i64> = self
            .conn
            .query_row(
                &format!(
                    "SELECT 1 FROM tracks WHERE id = ?1 AND deleted_at IS NULL AND {}",
                    self.scope.owns("owner")
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?;
        found.map(|_| ()).ok_or(StorageError::NotFound(id))
    }

    /// Runs an update of one row; [`StorageError::NotFound`] if it changed none.
    pub(crate) fn update_track(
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

    // --- routes ----------------------------------------------------------

    /// Stores a planned route and returns its id.
    pub fn save_route(
        &mut self,
        name: &str,
        profile: &str,
        distance_m: f64,
        ascent_m: Option<f64>,
        plan_json: &str,
        now_ms: i64,
    ) -> Result<Uuid, StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        let id = Uuid::now_v7();
        tx.execute(
            "INSERT INTO routes (id, name, profile, distance_m, ascent_m, plan_json, created_at,
                 updated_at, owner)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8)",
            params![
                id, name, profile, distance_m, ascent_m, plan_json, now_ms, owner
            ],
        )?;
        tx.commit()?;
        Ok(id)
    }

    /// Stores a route under the given id, e.g. one taken from a message of
    /// `taken_from`. [`StorageError::OtherOwner`] if the id is taken by
    /// another owner's route.
    #[allow(clippy::too_many_arguments)]
    pub fn import_route_with_id(
        &mut self,
        id: Uuid,
        name: &str,
        profile: &str,
        distance_m: f64,
        ascent_m: Option<f64>,
        plan_json: &str,
        taken_from: Option<&str>,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        refuse_foreign(&tx, self.scope, "routes", id)?;
        tx.execute(
            "INSERT INTO routes (id, name, profile, distance_m, ascent_m, plan_json, created_at,
                 updated_at, owner, taken_from)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, ?8, ?9)",
            params![
                id, name, profile, distance_m, ascent_m, plan_json, now_ms, owner, taken_from
            ],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Whether a route with this id is stored, deleted (tombstone) or not.
    pub fn route_presence(&self, id: Uuid) -> Result<Presence, StorageError> {
        self.presence_where("routes", id, &self.scope.owns("owner"))
    }

    /// Puts a new plan into a saved route, keeping its id. The plan is now
    /// this device's own: the file row of the plan goes, so that it is
    /// hashed anew when it is sent.
    #[allow(clippy::too_many_arguments)]
    pub fn replace_route(
        &mut self,
        id: Uuid,
        name: &str,
        profile: &str,
        distance_m: f64,
        ascent_m: Option<f64>,
        plan_json: &str,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let sql = format!(
            "UPDATE routes SET name = ?2, profile = ?3, distance_m = ?4, ascent_m = ?5,
                 plan_json = ?6, {}
             WHERE id = ?1 AND deleted_at IS NULL AND {}",
            local_change("?7"),
            self.scope.owns("owner")
        );
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            &sql,
            params![id, name, profile, distance_m, ascent_m, plan_json, now_ms],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id));
        }
        drop_plan_row(&tx, id)?;
        tx.commit()?;
        Ok(())
    }

    /// The saved routes, newest first. A route whose plan is not here yet is left out.
    pub fn list_routes(&self) -> Result<Vec<RouteRecord>, StorageError> {
        let mut statement = self.conn.prepare(&format!(
            "SELECT id, name, profile, distance_m, ascent_m, created_at, updated_at, rev,
                 taken_from
             FROM routes
             WHERE deleted_at IS NULL AND plan_json <> '' AND {}
             ORDER BY created_at DESC, id DESC",
            self.scope.owns("owner")
        ))?;
        let rows = statement.query_map([], |row| {
            Ok(RouteRecord {
                id: row.get(0)?,
                name: row.get(1)?,
                profile: row.get(2)?,
                distance_m: row.get(3)?,
                ascent_m: row.get(4)?,
                created_at_ms: row.get(5)?,
                updated_at_ms: row.get(6)?,
                rev: row.get(7)?,
                taken_from: row.get(8)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// The plan of a saved route as it was stored; [`StorageError::NotFound`]
    /// while it is not here yet.
    pub fn route_plan(&self, id: Uuid) -> Result<String, StorageError> {
        self.conn
            .query_row(
                &format!(
                    "SELECT plan_json FROM routes
                     WHERE id = ?1 AND deleted_at IS NULL AND plan_json <> '' AND {}",
                    self.scope.owns("owner")
                ),
                [id],
                |row| row.get(0),
            )
            .optional()?
            .ok_or(StorageError::NotFound(id))
    }

    pub fn rename_route(&mut self, id: Uuid, name: &str, now_ms: i64) -> Result<(), StorageError> {
        self.update_route(
            id,
            &format!(
                "UPDATE routes SET name = ?2, {}
                 WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?3"),
                self.scope.owns("owner")
            ),
            params![id, name, now_ms],
        )
    }

    /// Marks a route as deleted. The row stays as a tombstone for synchronisation.
    pub fn delete_route(&mut self, id: Uuid, now_ms: i64) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let changed = tx.execute(
            &format!(
                "UPDATE routes SET deleted_at = MAX(?2, updated_at + 1), {}
                 WHERE id = ?1 AND deleted_at IS NULL AND {}",
                local_change("?2"),
                self.scope.owns("owner")
            ),
            params![id, now_ms],
        )?;
        if changed == 0 {
            return Err(StorageError::NotFound(id));
        }
        // The packing list of the route goes with it.
        delete_list_of_route(&tx, self.scope, id, now_ms)?;
        tx.commit()?;
        Ok(())
    }

    /// The synchronisation state of a route, deleted ones included.
    pub fn route_sync(&self, id: Uuid) -> Result<Option<RouteSync>, StorageError> {
        Ok(self
            .conn
            .query_row(
                &format!(
                    "SELECT rev, synced_rev, source_rev, deleted_at IS NOT NULL FROM routes
                     WHERE id = ?1 AND {}",
                    self.scope.owns("owner")
                ),
                [id],
                |row| {
                    Ok(RouteSync {
                        rev: row.get(0)?,
                        synced_rev: row.get(1)?,
                        source_rev: row.get(2)?,
                        deleted: row.get(3)?,
                    })
                },
            )
            .optional()?)
    }

    /// Stores a route taken over from another device under its id: inserted
    /// at `rev` 1, or replaced (and restored if deleted) with `rev` bumped and
    /// a time after the one before. Afterwards it counts as taken over
    /// (`synced_rev`), and as a local change for the server; the file row of
    /// its plan goes. [`StorageError::OtherOwner`] if the id is taken by
    /// another owner's route.
    pub fn put_synced_route(
        &mut self,
        id: Uuid,
        route: &SyncedRoute<'_>,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        refuse_foreign(&tx, self.scope, "routes", id)?;
        tx.execute(
            &format!(
                "INSERT INTO routes (id, name, profile, distance_m, ascent_m, plan_json, created_at,
                                     updated_at, rev, synced_rev, source_rev, owner)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?7, 1, 1, ?8, ?9)
                 ON CONFLICT (id) DO UPDATE SET
                     name = excluded.name, profile = excluded.profile,
                     distance_m = excluded.distance_m, ascent_m = excluded.ascent_m,
                     plan_json = excluded.plan_json, {},
                     deleted_at = NULL, synced_rev = rev + 1,
                     source_rev = excluded.source_rev",
                local_change("excluded.updated_at")
            ),
            params![
                id,
                route.name,
                route.profile,
                route.distance_m,
                route.ascent_m,
                route.plan_json,
                now_ms,
                route.source_rev,
                owner
            ],
        )?;
        drop_plan_row(&tx, id)?;
        tx.commit()?;
        Ok(())
    }

    fn update_route(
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

    // --- settings ---------------------------------------------------------

    pub fn setting(&self, key: &str) -> Result<Option<String>, StorageError> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&mut self, key: &str, value: &str, now_ms: i64) -> Result<(), StorageError> {
        self.conn.execute(
            "INSERT INTO settings (key, value, updated_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET value = excluded.value, updated_at = excluded.updated_at",
            params![key, value, now_ms],
        )?;
        Ok(())
    }

    /// Removes the setting `key`; nothing happens if there is none.
    pub fn delete_setting(&mut self, key: &str) -> Result<(), StorageError> {
        self.conn
            .execute("DELETE FROM settings WHERE key = ?1", [key])?;
        Ok(())
    }
}

/// Removes the file row of the plan of route `id`: the plan here is this
/// device's own now.
fn drop_plan_row(conn: &Connection, id: Uuid) -> Result<(), StorageError> {
    conn.execute(
        "DELETE FROM sync_files WHERE item_id = ?1 AND role = ?2",
        params![id, PLAN_ROLE],
    )?;
    Ok(())
}

fn check_segment_ids(segment_ids: &[Uuid], track: &Track) -> Result<(), StorageError> {
    if segment_ids.len() == track.segments.len() {
        Ok(())
    } else {
        Err(StorageError::Invalid(format!(
            "{} segment ids for {} segments",
            segment_ids.len(),
            track.segments.len()
        )))
    }
}

fn last_point_time(track: &Track) -> Option<i64> {
    track
        .segments
        .iter()
        .flat_map(|s| &s.points)
        .filter_map(|p| p.time_ms)
        .max()
}

pub(crate) fn insert_segment(
    tx: &Connection,
    id: Uuid,
    track: Uuid,
    seq: usize,
    segment: &Segment,
    now_ms: i64,
) -> Result<(), StorageError> {
    tx.execute(
        "INSERT INTO track_segments (id, track_id, seq, created_at, activity, reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![
            id,
            track,
            seq as i64,
            now_ms,
            segment.activity.map(Activity::as_str),
            segment.reason.as_str()
        ],
    )?;
    insert_points(tx, id, 0, &segment.points)
}

pub(crate) fn insert_points(
    conn: &Connection,
    segment: Uuid,
    first_seq: i64,
    points: &[TrackPoint],
) -> Result<(), StorageError> {
    let mut stmt = conn.prepare_cached(
        "INSERT INTO track_points (segment_id, seq, time_ms, lat, lon, ele, h_accuracy_m, speed_mps)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )?;
    for (i, p) in points.iter().enumerate() {
        stmt.execute(params![
            segment,
            first_seq + i as i64,
            p.time_ms,
            p.lat,
            p.lon,
            p.ele,
            p.h_accuracy_m.map(f64::from),
            p.speed_mps.map(f64::from),
        ])?;
    }
    Ok(())
}

pub(crate) fn stats_to_json(stats: &TrackStats) -> Result<String, StorageError> {
    serde_json::to_string(stats).map_err(|e| StorageError::Corrupt(e.to_string()))
}

pub(crate) fn sections_to_json(sections: &TourSections) -> Result<String, StorageError> {
    serde_json::to_string(sections).map_err(|e| StorageError::Corrupt(e.to_string()))
}

/// Section values from their stored JSON; `None` if missing or unreadable.
fn read_sections(row: &Row<'_>) -> Option<TourSections> {
    let json: Option<String> = row.get(10).unwrap_or_default();
    json.and_then(|json| serde_json::from_str(&json).ok())
}

/// Row of the `tracks` table before validation.
struct RawTrack {
    id: Uuid,
    name: Option<String>,
    activity: String,
    state: String,
    ended_at: Option<i64>,
    stats_json: Option<String>,
    created_at: i64,
    updated_at: i64,
    rev: i64,
    started_at: Option<i64>,
    /// Read leniently, see [`read_sections`].
    sections: Option<TourSections>,
    taken_from: Option<String>,
    counts: bool,
    extra_load_g: Option<u32>,
}

impl RawTrack {
    fn read(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            name: row.get(1)?,
            stats_json: row.get(5)?,
            ..Self::read_required(row)?
        })
    }

    /// Without name and statistics; section values as far as they can be read.
    fn read_required(row: &Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            name: None,
            activity: row.get(2)?,
            state: row.get(3)?,
            ended_at: row.get(4)?,
            stats_json: None,
            created_at: row.get(6)?,
            updated_at: row.get(7)?,
            rev: row.get(8)?,
            started_at: row.get(9)?,
            sections: read_sections(row),
            taken_from: row.get(11)?,
            counts: row.get(12)?,
            extra_load_g: row.get(13)?,
        })
    }

    /// The record with name and statistics from `row`, as far as they can be read.
    fn into_readable(self, row: &Row<'_>) -> Result<TrackRecord, StorageError> {
        let stats: Option<String> = row.get(5).unwrap_or_default();
        Ok(TrackRecord {
            name: row.get(1).unwrap_or_default(),
            stats: stats.and_then(|json| serde_json::from_str(&json).ok()),
            ..self.into_record()?
        })
    }

    fn into_record(self) -> Result<TrackRecord, StorageError> {
        let stats = self
            .stats_json
            .map(|json| serde_json::from_str(&json))
            .transpose()
            .map_err(|e| StorageError::Corrupt(format!("statistics of track {}: {e}", self.id)))?;
        Ok(TrackRecord {
            id: self.id,
            name: self.name,
            activity: Activity::from_str(&self.activity)
                .map_err(|e| StorageError::Corrupt(e.to_string()))?,
            state: TrackState::parse(&self.state)?,
            started_at_ms: self.started_at,
            ended_at_ms: self.ended_at,
            stats,
            sections: self.sections,
            created_at_ms: self.created_at,
            updated_at_ms: self.updated_at,
            rev: self.rev,
            taken_from: self.taken_from,
            counts: self.counts,
            extra_load_g: self.extra_load_g,
        })
    }
}

/// What decides whether a route changed since it was taken over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RouteSync {
    pub rev: i64,
    /// The `rev` at the last takeover; equal to `rev` while unchanged here.
    pub synced_rev: i64,
    /// The `rev` of the other device's version; `None` if made on this device.
    pub source_rev: Option<i64>,
    pub deleted: bool,
}

/// A route as another device hands it over.
pub struct SyncedRoute<'a> {
    pub name: &'a str,
    pub profile: &'a str,
    pub distance_m: f64,
    pub ascent_m: Option<f64>,
    pub plan_json: &'a str,
    pub source_rev: i64,
}

/// A saved route as shown in lists; the plan itself is loaded separately.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RouteRecord {
    pub id: Uuid,
    pub name: String,
    /// Routing profile, as named by `core-routing`.
    pub profile: String,
    pub distance_m: f64,
    pub ascent_m: Option<f64>,
    pub created_at_ms: i64,
    pub updated_at_ms: i64,
    /// Counts the changes of the route, starting at 1.
    pub rev: i64,
    /// The name of the sender, for a route taken from a message.
    pub taken_from: Option<String>,
}
