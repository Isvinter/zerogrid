//! Flights of the flight log and the recordings (IGC files) that belong to
//! them. A flight is a track of the activity `flight` plus a row here; this
//! module only stores rows and knows no rules about them.

use std::collections::HashMap;
use std::str::FromStr;

use core_track::Activity;
use rusqlite::{OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::flight_sync::{change_flight, live_flight, recording_change};
use crate::scope::{Scope, refuse_foreign};
use crate::sync::local_change;
use crate::transaction::atomic;
use crate::{Storage, StorageError};

/// How a flight began.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "text", rename_all = "snake_case")]
pub enum Launch {
    Hill,
    Winch,
    Other(String),
}

/// What the pilot says about a flight.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlightFields {
    pub pilot: Option<String>,
    pub glider: Option<String>,
    pub launch: Option<Launch>,
    pub takeoff_site: Option<String>,
    pub landing_site: Option<String>,
}

/// When a flight happened, as entered by hand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandTime {
    /// `YYYY-MM-DD`.
    pub date: String,
    pub start_ms: Option<i64>,
    pub duration_s: Option<u32>,
}

/// A flight of the log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlightRow {
    /// The track of the flight.
    pub track_id: Uuid,
    pub by_hand: bool,
    pub confirmed: bool,
    /// Exists exactly if the date is set.
    pub hand: Option<HandTime>,
    pub fields: FlightFields,
    /// The recording that gives the flight its track.
    pub active: Option<Uuid>,
    pub data_json: Option<String>,
    pub edited_at: i64,
}

/// An IGC file that belongs to a flight or waits for an answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingRow {
    pub id: Uuid,
    pub sha256: [u8; 32],
    /// The flight it belongs to (column `track_id`).
    pub flight: Option<Uuid>,
    pub waiting: bool,
    /// The flight it was asked about.
    pub asked: Option<Uuid>,
    pub deleted: bool,
    pub file_name: String,
    pub device: Option<String>,
    pub pilot: Option<String>,
    pub glider: Option<String>,
    pub damaged: u32,
    pub first_ms: i64,
    pub last_ms: i64,
    pub detected_start_ms: i64,
    pub detected_end_ms: i64,
    pub note: String,
    /// Start and end set by the pilot (columns `start_ms`, `end_ms`).
    pub corrected: Option<(i64, i64)>,
    /// Order of arrival; assigned by the database.
    pub seq: i64,
}

impl RecordingRow {
    /// Start and end of the flight: corrected if set, else detected.
    pub fn times(&self) -> (i64, i64) {
        self.corrected
            .unwrap_or((self.detected_start_ms, self.detected_end_ms))
    }
}

pub(crate) const FLIGHT_COLUMNS: &str =
    "f.track_id, f.by_hand, f.confirmed, f.date, f.start_ms, f.duration_s,
    f.pilot, f.glider, f.launch, f.launch_text, f.takeoff_site, f.landing_site, f.active,
    f.data_json, f.edited_at";

/// The flights of live tracks of the scope.
fn flight_live(scope: Scope) -> String {
    format!(
        "FROM flights f JOIN tracks t ON t.id = f.track_id
         WHERE t.deleted_at IS NULL AND {}",
        scope.owns("t.owner")
    )
}

pub(crate) const RECORDING_COLUMNS: &str =
    "id, sha256, track_id, waiting, asked, deleted, file_name, device,
    pilot, glider, damaged, first_ms, last_ms, detected_start_ms, detected_end_ms, note,
    start_ms, end_ms, seq";

fn corrupt(what: &str) -> StorageError {
    StorageError::Corrupt(format!("`{what}` in the flight tables"))
}

pub(crate) fn launch_columns(launch: &Option<Launch>) -> (Option<&'static str>, Option<&str>) {
    match launch {
        None => (None, None),
        Some(Launch::Hill) => (Some("hill"), None),
        Some(Launch::Winch) => (Some("winch"), None),
        Some(Launch::Other(text)) => (Some("other"), Some(text)),
    }
}

fn launch_of(kind: Option<String>, text: Option<String>) -> Result<Option<Launch>, StorageError> {
    Ok(match (kind.as_deref(), text) {
        (None, None) => None,
        (Some("hill"), None) => Some(Launch::Hill),
        (Some("winch"), None) => Some(Launch::Winch),
        (Some("other"), Some(text)) => Some(Launch::Other(text)),
        _ => return Err(corrupt("launch")),
    })
}

pub(crate) fn flight_of(row: &Row<'_>) -> Result<Result<FlightRow, StorageError>, rusqlite::Error> {
    let date: Option<String> = row.get(3)?;
    let start_ms: Option<i64> = row.get(4)?;
    let duration_s: Option<i64> = row.get(5)?;
    let launch: Option<String> = row.get(8)?;
    let launch_text: Option<String> = row.get(9)?;
    let built = (|| {
        let duration_s = duration_s
            .map(|d| u32::try_from(d).map_err(|_| corrupt("duration_s")))
            .transpose()?;
        Ok(FlightRow {
            track_id: row.get(0)?,
            by_hand: row.get(1)?,
            confirmed: row.get(2)?,
            hand: date.map(|date| HandTime {
                date,
                start_ms,
                duration_s,
            }),
            fields: FlightFields {
                pilot: row.get(6)?,
                glider: row.get(7)?,
                launch: launch_of(launch, launch_text)?,
                takeoff_site: row.get(10)?,
                landing_site: row.get(11)?,
            },
            active: row.get(12)?,
            data_json: row.get(13)?,
            edited_at: row.get(14)?,
        })
    })();
    Ok(built)
}

pub(crate) fn recording_of(
    row: &Row<'_>,
) -> Result<Result<RecordingRow, StorageError>, rusqlite::Error> {
    let sha256: Vec<u8> = row.get(1)?;
    let damaged: i64 = row.get(10)?;
    let start: Option<i64> = row.get(16)?;
    let end: Option<i64> = row.get(17)?;
    let built = (|| {
        Ok(RecordingRow {
            id: row.get(0)?,
            sha256: sha256.try_into().map_err(|_| corrupt("sha256"))?,
            flight: row.get(2)?,
            waiting: row.get(3)?,
            asked: row.get(4)?,
            deleted: row.get(5)?,
            file_name: row.get(6)?,
            device: row.get(7)?,
            pilot: row.get(8)?,
            glider: row.get(9)?,
            damaged: u32::try_from(damaged).map_err(|_| corrupt("damaged"))?,
            first_ms: row.get(11)?,
            last_ms: row.get(12)?,
            detected_start_ms: row.get(13)?,
            detected_end_ms: row.get(14)?,
            note: row.get(15)?,
            corrected: match (start, end) {
                (Some(start), Some(end)) => Some((start, end)),
                (None, None) => None,
                _ => return Err(corrupt("start_ms/end_ms")),
            },
            seq: row.get(18)?,
        })
    })();
    Ok(built)
}

/// The rows that can be read. Those with values that cannot are left out;
/// errors of the database itself are still errors.
pub(crate) fn readable<T>(
    rows: impl Iterator<Item = rusqlite::Result<Result<T, StorageError>>>,
) -> impl Iterator<Item = Result<T, StorageError>> {
    rows.map(|row| row.map_err(StorageError::from).flatten())
        .filter(|row| !row.as_ref().is_err_and(StorageError::is_damage))
}

fn recording_params(row: &RecordingRow) -> [Box<dyn rusqlite::ToSql + '_>; 18] {
    [
        Box::new(row.id),
        Box::new(row.sha256.as_slice()),
        Box::new(row.flight),
        Box::new(row.waiting),
        Box::new(row.asked),
        Box::new(row.deleted),
        Box::new(row.file_name.as_str()),
        Box::new(row.device.as_deref()),
        Box::new(row.pilot.as_deref()),
        Box::new(row.glider.as_deref()),
        Box::new(row.damaged),
        Box::new(row.first_ms),
        Box::new(row.last_ms),
        Box::new(row.detected_start_ms),
        Box::new(row.detected_end_ms),
        Box::new(row.note.as_str()),
        Box::new(row.corrected.map(|c| c.0)),
        Box::new(row.corrected.map(|c| c.1)),
    ]
}

impl Storage {
    /// Stores a flight, replacing the row of the same track; a server's state
    /// that waits for recordings stays. The track must exist and be of the
    /// scope, else [`StorageError::NotFound`].
    ///
    /// If the stored row differs in what the log says (`by_hand`,
    /// `confirmed`, `hand`, a field or `active`), the live track changes
    /// locally at `edited_at`. `data_json` and `edited_at` alone do not.
    pub fn put_flight(&mut self, row: &FlightRow) -> Result<(), StorageError> {
        if self.track_presence(row.track_id)? == crate::Presence::Absent {
            return Err(StorageError::NotFound(row.track_id));
        }
        let (launch, launch_text) = launch_columns(&row.fields.launch);
        let hand = row.hand.as_ref();
        let scope = self.scope;
        let tx = atomic(&mut self.conn)?;
        let values = params![
            row.track_id,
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
            row.active,
            row.edited_at,
            row.data_json
        ];
        // `IS` compares NULL as a value.
        tx.execute(
            &format!(
                "UPDATE tracks SET {} WHERE id = ?1 AND {} AND EXISTS
                     (SELECT 1 FROM flights WHERE track_id = ?1 AND NOT (
                         by_hand IS ?2 AND confirmed IS ?3 AND date IS ?4 AND start_ms IS ?5
                         AND duration_s IS ?6 AND pilot IS ?7 AND glider IS ?8 AND launch IS ?9
                         AND launch_text IS ?10 AND takeoff_site IS ?11 AND landing_site IS ?12
                         AND active IS ?13))",
                local_change("?14"),
                live_flight(scope)
            ),
            rusqlite::params_from_iter(values.iter().take(14).copied()),
        )?;
        // Updated in place, so that `pending_json` stays.
        let updated = tx.execute(
            "UPDATE flights SET by_hand = ?2, confirmed = ?3, date = ?4, start_ms = ?5,
                 duration_s = ?6, pilot = ?7, glider = ?8, launch = ?9, launch_text = ?10,
                 takeoff_site = ?11, landing_site = ?12, active = ?13, edited_at = ?14,
                 data_json = ?15
             WHERE track_id = ?1",
            values,
        )?;
        if updated == 0 {
            tx.execute(
                "INSERT INTO flights (track_id, by_hand, confirmed, date, start_ms,
                     duration_s, pilot, glider, launch, launch_text, takeoff_site, landing_site,
                     active, edited_at, data_json)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                values,
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// The flight of a track that is not deleted.
    pub fn flight(&self, track: Uuid) -> Result<Option<FlightRow>, StorageError> {
        let live = flight_live(self.scope);
        let sql = format!("SELECT {FLIGHT_COLUMNS} {live} AND f.track_id = ?1");
        self.conn
            .query_row(&sql, [track], flight_of)
            .optional()?
            .transpose()
    }

    /// The flights whose tracks are not deleted.
    pub fn flights(&self) -> Result<Vec<FlightRow>, StorageError> {
        let live = flight_live(self.scope);
        let sql = format!("SELECT {FLIGHT_COLUMNS} {live} ORDER BY f.track_id");
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], flight_of)?;
        rows.map(|row| row?).collect()
    }

    /// Like [`Storage::flights`], without those whose row is damaged.
    pub fn readable_flights(&self) -> Result<Vec<FlightRow>, StorageError> {
        let live = flight_live(self.scope);
        let sql = format!("SELECT {FLIGHT_COLUMNS} {live} ORDER BY f.track_id");
        let mut stmt = self.conn.prepare(&sql)?;
        readable(stmt.query_map([], flight_of)?).collect()
    }

    /// The greatest `edited_at` of all flights, deleted and damaged ones
    /// included, as far as it can be read.
    pub fn last_flight_edit(&self) -> Result<Option<i64>, StorageError> {
        let sql = format!(
            "SELECT MAX(edited_at) FROM flights WHERE typeof(edited_at) = 'integer' AND {}",
            self.scope.owns_track("track_id")
        );
        Ok(self.conn.query_row(&sql, [], |row| row.get(0))?)
    }

    /// The flight edited last of those whose row can be read; of equal times
    /// the one with the greater track id.
    pub fn last_edited_flight(&self) -> Result<Option<FlightRow>, StorageError> {
        let live = flight_live(self.scope);
        let sql = format!(
            "SELECT {FLIGHT_COLUMNS} {live}
             ORDER BY f.edited_at DESC, f.track_id DESC"
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let mut rows = readable(stmt.query_map([], flight_of)?);
        rows.next().transpose()
    }

    /// Stores a recording at the end of the order; `row.seq` is ignored.
    /// [`StorageError::OtherOwner`] if the id is taken by another owner's one.
    pub fn add_recording(&mut self, row: &RecordingRow) -> Result<(), StorageError> {
        let tx = atomic(&mut self.conn)?;
        let owner = self.scope.new_owner(&tx)?;
        refuse_foreign(&tx, self.scope, "flight_recordings", row.id)?;
        if let Some(track) = row.flight {
            refuse_foreign(&tx, self.scope, "tracks", track)?;
        }
        let values = recording_params(row);
        let owner: Box<dyn rusqlite::ToSql> = Box::new(owner);
        tx.execute(
            "INSERT INTO flight_recordings (id, sha256, track_id, waiting, asked, deleted,
                 file_name, device, pilot, glider, damaged, first_ms, last_ms,
                 detected_start_ms, detected_end_ms, note, start_ms, end_ms, owner)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                 ?17, ?18, ?19)",
            rusqlite::params_from_iter(values.iter().chain([&owner])),
        )?;
        tx.commit()?;
        Ok(())
    }

    /// Changes a recording by its id; its place in the order stays.
    ///
    /// Deleting it or making it anew is a change of it at `now_ms` (see
    /// `flight_sync`). Moving it to another flight changes both flights
    /// locally at `now_ms`, and setting its times its flight; a question or
    /// waiting changes nothing.
    pub fn update_recording(
        &mut self,
        row: &RecordingRow,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        self.refuse_foreign_flight(row)?;
        let scope = self.scope;
        let tx = atomic(&mut self.conn)?;
        type Stored = (Option<Uuid>, Option<i64>, Option<i64>);
        let stored: Option<Stored> = tx
            .query_row(
                &format!(
                    "SELECT track_id, start_ms, end_ms FROM flight_recordings
                     WHERE id = ?1 AND {}",
                    scope.owns("owner")
                ),
                [row.id],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let (flight, start_ms, end_ms) = stored.ok_or(StorageError::NotFound(row.id))?;
        let values = recording_params(row);
        let now: Box<dyn rusqlite::ToSql> = Box::new(now_ms);
        tx.execute(
            &format!(
                "UPDATE flight_recordings SET sha256 = ?2, track_id = ?3, waiting = ?4,
                     asked = ?5, deleted = ?6, file_name = ?7, device = ?8, pilot = ?9,
                     glider = ?10, damaged = ?11, first_ms = ?12, last_ms = ?13,
                     detected_start_ms = ?14, detected_end_ms = ?15, note = ?16,
                     start_ms = ?17, end_ms = ?18,
                     {}
                 WHERE id = ?1",
                recording_change("deleted IS NOT ?6", "?19")
            ),
            rusqlite::params_from_iter(values.iter().chain([&now])),
        )?;
        let corrected = start_ms.zip(end_ms);
        let mut changed = Vec::new();
        if flight != row.flight {
            changed.extend(flight);
            changed.extend(row.flight);
        } else if corrected != row.corrected {
            changed.extend(row.flight);
        }
        for track in changed {
            change_flight(&tx, scope, track, now_ms)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Fails with [`StorageError::OtherOwner`] if the flight of `row` is a
    /// track of another owner.
    fn refuse_foreign_flight(&self, row: &RecordingRow) -> Result<(), StorageError> {
        match row.flight {
            Some(track) => self.refuse_foreign("tracks", track),
            None => Ok(()),
        }
    }

    /// A recording, also a deleted one.
    pub fn recording(&self, id: Uuid) -> Result<Option<RecordingRow>, StorageError> {
        let sql = format!(
            "SELECT {RECORDING_COLUMNS} FROM flight_recordings WHERE id = ?1 AND {}",
            self.scope.owns("owner")
        );
        self.conn
            .query_row(&sql, [id], recording_of)
            .optional()?
            .transpose()
    }

    /// The recordings that are not deleted, in the order they were added.
    pub fn recordings(&self) -> Result<Vec<RecordingRow>, StorageError> {
        let sql = format!(
            "SELECT {RECORDING_COLUMNS} FROM flight_recordings WHERE deleted = 0 AND {}
             ORDER BY seq",
            self.scope.owns("owner")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([], recording_of)?;
        rows.map(|row| row?).collect()
    }

    /// Like [`Storage::recordings`], without those whose row is damaged.
    pub fn readable_recordings(&self) -> Result<Vec<RecordingRow>, StorageError> {
        let sql = format!(
            "SELECT {RECORDING_COLUMNS} FROM flight_recordings WHERE deleted = 0 AND {}
             ORDER BY seq",
            self.scope.owns("owner")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        readable(stmt.query_map([], recording_of)?).collect()
    }

    /// The recordings of one flight that are not deleted, in the order they were added.
    pub fn recordings_of(&self, flight: Uuid) -> Result<Vec<RecordingRow>, StorageError> {
        let sql = format!(
            "SELECT {RECORDING_COLUMNS} FROM flight_recordings
             WHERE deleted = 0 AND track_id = ?1 AND {} ORDER BY seq",
            self.scope.owns("owner")
        );
        let mut stmt = self.conn.prepare(&sql)?;
        let rows = stmt.query_map([flight], recording_of)?;
        rows.map(|row| row?).collect()
    }

    /// Every recording and whether it is deleted, whatever else is wrong with
    /// its row. If one of these cannot be read, this is an error, so a
    /// recording that is missing here is certain to have no row.
    pub fn recording_states(&self) -> Result<HashMap<Uuid, bool>, StorageError> {
        self.recording_states_where(&self.scope.owns("owner"))
    }

    /// Like [`Storage::recording_states`], of the recordings of every owner,
    /// whatever the scope. For housekeeping only, such as deciding which
    /// original files are not needed by anyone: never for what is shown.
    pub fn recording_states_of_all_owners(&self) -> Result<HashMap<Uuid, bool>, StorageError> {
        self.recording_states_where("1")
    }

    /// The owners of the flights on this device that are not deleted, each
    /// once, whatever the scope; `None` for flights without owner. Only to
    /// decide which account the start value of the flight log from before
    /// accounts goes to: never for what is shown.
    pub fn flight_owners_of_all_owners(&self) -> Result<Vec<Option<Uuid>>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT owner FROM tracks WHERE activity = 'flight' AND deleted_at IS NULL",
        )?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Like [`Storage::flight_owners_of_all_owners`], of the tours. Only to
    /// decide which account the setting of the tour check from before accounts
    /// goes to: never for what is shown.
    pub fn tour_owners_of_all_owners(&self) -> Result<Vec<Option<Uuid>>, StorageError> {
        let mut stmt = self.conn.prepare(
            "SELECT DISTINCT owner FROM tracks WHERE activity <> 'flight' AND deleted_at IS NULL",
        )?;
        let rows = stmt.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn recording_states_where(&self, condition: &str) -> Result<HashMap<Uuid, bool>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id, deleted FROM flight_recordings WHERE {condition}"
        ))?;
        let rows = stmt.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        rows.map(|row| match row? {
            (id, 0) => Ok((id, false)),
            (id, 1) => Ok((id, true)),
            _ => Err(corrupt("deleted")),
        })
        .collect()
    }

    /// The ids of all recordings of a flight that can be read, also of damaged
    /// and deleted ones, in the order they were added.
    pub fn recording_ids_of(&self, flight: Uuid) -> Result<Vec<Uuid>, StorageError> {
        let mut stmt = self.conn.prepare(&format!(
            "SELECT id FROM flight_recordings WHERE track_id = ?1 AND {} ORDER BY seq",
            self.scope.owns("owner")
        ))?;
        readable(stmt.query_map([flight], |row| Ok(row.get(0).map_err(Into::into)))?).collect()
    }

    /// Remembers that the pilot said a recording is not of this flight; if
    /// that is new, the flight changes locally at `now_ms`. Nothing for a
    /// track of another owner.
    pub fn set_apart(
        &mut self,
        recording: Uuid,
        track: Uuid,
        now_ms: i64,
    ) -> Result<(), StorageError> {
        let scope = self.scope;
        let tx = atomic(&mut self.conn)?;
        let added = tx.execute(
            &format!(
                "INSERT OR IGNORE INTO flight_apart (recording_id, track_id)
                 SELECT ?1, ?2 WHERE {}",
                scope.not_foreign_track("?2")
            ),
            params![recording, track],
        )?;
        if added > 0 {
            change_flight(&tx, scope, track, now_ms)?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Forgets all answers about a recording, but those about tracks of
    /// another owner; each flight that had one changes locally at `now_ms`.
    pub fn clear_apart(&mut self, recording: Uuid, now_ms: i64) -> Result<(), StorageError> {
        let scope = self.scope;
        let tx = atomic(&mut self.conn)?;
        let condition = format!(
            "recording_id = ?1 AND {}",
            scope.not_foreign_track("track_id")
        );
        let tracks: Vec<Uuid> = {
            let mut stmt = tx.prepare(&format!(
                "SELECT track_id FROM flight_apart WHERE {condition}"
            ))?;
            let rows = stmt.query_map([recording], |row| row.get(0))?;
            rows.collect::<Result<_, _>>()?
        };
        tx.execute(
            &format!("DELETE FROM flight_apart WHERE {condition}"),
            [recording],
        )?;
        for track in tracks {
            change_flight(&tx, scope, track, now_ms)?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn is_apart(&self, recording: Uuid, track: Uuid) -> Result<bool, StorageError> {
        let found: Option<i64> = self
            .conn
            .query_row(
                &format!(
                    "SELECT 1 FROM flight_apart WHERE recording_id = ?1 AND track_id = ?2 AND {}",
                    self.scope.not_foreign_track("track_id")
                ),
                params![recording, track],
                |row| row.get(0),
            )
            .optional()?;
        Ok(found.is_some())
    }

    /// The activities of each live track, rests left out; the track's own one
    /// if no section is left. In the order of the sections, each only once.
    /// Tracks whose own activity cannot be read are left out.
    pub fn track_activities(&self) -> Result<HashMap<Uuid, Vec<Activity>>, StorageError> {
        let mut result = HashMap::new();
        let mut tracks = self.conn.prepare(&format!(
            "SELECT id, activity FROM tracks WHERE deleted_at IS NULL AND {}",
            self.scope.owns("owner")
        ))?;
        let own = tracks.query_map([], |row| Ok(Ok((row.get(0)?, row.get(1)?))))?;
        let own: Vec<(Uuid, String)> = readable(own).collect::<Result<_, _>>()?;
        let mut sections = self.conn.prepare(
            "SELECT activity FROM track_segments
             WHERE track_id = ?1 AND COALESCE(reason, '') <> 'rest' ORDER BY seq",
        )?;
        for (id, track_activity) in own {
            let Ok(track_activity) = Activity::from_str(&track_activity) else {
                continue;
            };
            let stored: Vec<Option<String>> = sections
                .query_map([id], |row| Ok(row.get(0).unwrap_or_default()))?
                .collect::<Result<_, _>>()?;
            let mut found = Vec::new();
            for activity in stored {
                // An unknown or unreadable value reads like NULL.
                let activity = activity
                    .and_then(|a| Activity::from_str(&a).ok())
                    .unwrap_or(track_activity);
                if !found.contains(&activity) {
                    found.push(activity);
                }
            }
            if found.is_empty() {
                found.push(track_activity);
            }
            result.insert(id, found);
        }
        Ok(result)
    }
}
