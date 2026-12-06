//! The flight log between the storage and the server, in Base only: the
//! entry of a flight (`Store::changed`) and the server's state written into
//! its rows (`Store::take`).
//!
//! The entry of a flight names its recordings, the chosen one, the times the
//! pilot set and the answers "not of this flight"; the files are those of
//! the recordings' own entries. A state taken before all its recordings are
//! here waits at the flight (`pending`) and is placed as they arrive (see
//! [`place_pending`]). Placing recordings the server's state names is no
//! local change, of this flight or of one they leave.
//!
//! Whoever takes or places holds `Shared::flight_files`, taken before the
//! lock of the app.

use std::collections::HashSet;
use std::path::Path;

use core_storage::{
    FlightFields, FlightRow, HandTime, Launch, PutSynced, RecordingRow, Storage, StorageError,
    SyncFlight, SyncKind, SyncMark,
};
use core_sync::content::{HandData, LOGBOOK_FORMAT, LogbookData, RecordingRef};
use core_sync::items::{Item, KIND_FLIGHT};
use core_sync::store::{LocalItem, Took};
use core_track::{Segment, Track, TrackStats};
use uuid::Uuid;

use super::entry::{Context, Draft, Taken, not_taken, skipped_if_refused, took};
use super::recording::storage_error;
use crate::AppError;
use crate::app::now_ms;
use crate::flights::{apply_recording, data_of, next_readable, read_original, section_id_of};
use crate::media::not_held;

fn corrupt(e: serde_json::Error) -> StorageError {
    StorageError::Corrupt(e.to_string())
}

/// The launch as the columns `launch` and `launch_text` store it.
fn launch_columns(launch: Option<&Launch>) -> (Option<String>, Option<String>) {
    match launch {
        None => (None, None),
        Some(Launch::Hill) => (Some("hill".into()), None),
        Some(Launch::Winch) => (Some("winch".into()), None),
        Some(Launch::Other(text)) => (Some("other".into()), Some(text.clone())),
    }
}

/// The launch of the columns; `None` if this version cannot read them.
fn launch_of(launch: Option<&str>, text: Option<&str>) -> Option<Option<Launch>> {
    Some(match (launch, text) {
        (None, None) => None,
        (Some("hill"), None) => Some(Launch::Hill),
        (Some("winch"), None) => Some(Launch::Winch),
        (Some("other"), Some(text)) => Some(Launch::Other(text.to_owned())),
        _ => return None,
    })
}

/// The entry of a changed flight as it goes to the server: what the log says
/// of it, its recordings (sorted by id) with the times the pilot set, the
/// chosen one and its answers (sorted). While a state of the server waits at
/// it, its recordings, the chosen one and its answers are those of that
/// state, so that a change of a field takes no recording away. A deleted one
/// goes without content.
pub(super) fn draft_flight(
    storage: &mut Storage,
    id: Uuid,
    mark: SyncMark,
) -> Result<Draft, StorageError> {
    let flight = storage.sync_flight(id)?;
    let mut item = Item {
        kind: KIND_FLIGHT.into(),
        id,
        parent: None,
        updated_at_ms: flight.updated_at_ms,
        deleted: flight.deleted,
        format: LOGBOOK_FORMAT,
        data: serde_json::Value::Null,
        files: Vec::new(),
    };
    if !flight.deleted {
        let row = &flight.row;
        let (launch, launch_text) = launch_columns(row.fields.launch.as_ref());
        let mut data = LogbookData {
            created_at_ms: flight.created_at_ms,
            name: flight.name.clone(),
            by_hand: row.by_hand,
            confirmed: row.confirmed,
            hand: row.hand.as_ref().map(|hand| HandData {
                date: hand.date.clone(),
                start_ms: hand.start_ms,
                duration_s: hand.duration_s,
            }),
            pilot: row.fields.pilot.clone(),
            glider: row.fields.glider.clone(),
            launch,
            launch_text,
            takeoff_site: row.fields.takeoff_site.clone(),
            landing_site: row.fields.landing_site.clone(),
            active: row.active,
            recordings: flight
                .recordings
                .iter()
                .map(|recording| RecordingRef {
                    id: recording.id,
                    start_ms: recording.corrected.map(|(start, _)| start),
                    end_ms: recording.corrected.map(|(_, end)| end),
                })
                .collect(),
            apart: flight.apart.clone(),
        };
        if let Some(pending) = flight.pending.as_deref().and_then(read_pending) {
            // Those deleted here meanwhile are not its own any more: their
            // own entries delete them.
            let mut recordings = Vec::new();
            for named in pending.recordings {
                if !deleted_here(storage, named.id)? {
                    recordings.push(named);
                }
            }
            data.active = pending
                .active
                .filter(|active| recordings.iter().any(|r| r.id == *active));
            data.recordings = recordings;
            data.apart = pending.apart;
        }
        item.data = serde_json::to_value(data).map_err(corrupt)?;
    }
    Ok(Draft::Ready(LocalItem {
        item,
        rev: mark.rev,
    }))
}

/// Whether the recording `id` is one of the scope that was deleted here.
fn deleted_here(storage: &Storage, id: Uuid) -> Result<bool, StorageError> {
    Ok(storage.recording(id)?.is_some_and(|row| row.deleted))
}

/// A waiting state as stored; `None` if it cannot be read (any more).
fn read_pending(json: &str) -> Option<LogbookData> {
    serde_json::from_str(json).ok()
}

/// What the server's state says of a flight, if this version can take it:
/// its fields can be read, no recording is named twice, and the chosen one is
/// one of them.
fn readable(data: &LogbookData) -> Option<FlightFields> {
    let mut ids = HashSet::new();
    if !data.recordings.iter().all(|r| ids.insert(r.id)) {
        return None;
    }
    if data.active.is_some_and(|active| !ids.contains(&active)) {
        return None;
    }
    Some(FlightFields {
        pilot: data.pilot.clone(),
        glider: data.glider.clone(),
        launch: launch_of(data.launch.as_deref(), data.launch_text.as_deref())?,
        takeoff_site: data.takeoff_site.clone(),
        landing_site: data.landing_site.clone(),
    })
}

/// Takes the server's state of a flight whose `rev` here is `seen`, checked
/// by the caller, in one transaction; whoever calls this holds
/// `Shared::flight_files`.
///
/// A deletion deletes it here as deleting a flight does, at the server's
/// time, but leaves its recordings to their own entries. A live state makes
/// the flight (with an empty track if it is new), takes what the log says
/// and its answers, and waits at it until its recordings are placed (see
/// [`place_pending`]). Then the flight is synchronised at the `rev` it
/// reached: nothing of this counts as a change here.
pub(super) fn take_flight(
    storage: &mut Storage,
    cx: &Context<'_>,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    if remote.deleted {
        return take_deletion(storage, remote, mark);
    }
    let id = remote.id;
    let seen = mark.map(|m| m.rev);
    let data = serde_json::from_value::<LogbookData>(remote.data.clone()).ok();
    let Some((data, fields)) = data.and_then(|data| readable(&data).map(|f| (data, f))) else {
        return not_taken(storage, SyncKind::Flight, id, mark);
    };
    let edited_at = match mark {
        Some(_) => match storage.sync_flight(id) {
            Ok(here) => here.row.edited_at,
            Err(StorageError::NotFound(_)) => remote.updated_at_ms,
            Err(e) => return Err(e),
        },
        None => remote.updated_at_ms,
    };
    let pending = serde_json::to_string(&data).map_err(corrupt)?;
    let flight = SyncFlight {
        id,
        name: data.name.clone(),
        created_at_ms: data.created_at_ms,
        updated_at_ms: remote.updated_at_ms,
        deleted: false,
        row: FlightRow {
            track_id: id,
            by_hand: data.by_hand,
            confirmed: data.confirmed,
            hand: data.hand.as_ref().map(|hand| HandTime {
                date: hand.date.clone(),
                start_ms: hand.start_ms,
                duration_s: hand.duration_s,
            }),
            fields,
            // Placed with the recordings.
            active: None,
            data_json: None,
            edited_at,
        },
        recordings: Vec::new(),
        apart: data.apart.clone(),
        pending: Some(pending),
    };
    let data_dir = cx.data_dir;
    let written = storage.transaction(|storage| {
        let Some(put) = skipped_if_refused(storage.put_server_flight(&flight, seen))? else {
            return Ok(None);
        };
        if put == PutSynced::Changed {
            return Ok(Some(put));
        }
        storage.replace_flight_apart(id, &flight.apart)?;
        place_pending(storage, data_dir, id)?;
        // What the server has, whatever placing raised.
        let mark = storage.sync_mark(SyncKind::Flight, id)?;
        let mark = mark.ok_or(StorageError::NotFound(id))?;
        storage.set_synced(SyncKind::Flight, id, mark.rev)?;
        Ok::<_, AppError>(Some(put))
    });
    match written.map_err(|aborted| storage_error(aborted.error))? {
        Some(put) => Ok(Taken::only(took(put))),
        None => not_taken(storage, SyncKind::Flight, id, mark),
    }
}

/// The server deleted a flight. Not here: nothing to delete. Here: deleted
/// as deleting a flight here does (its media and their files go, fetched
/// again if it lives again), at the server's time; its recordings stay to
/// their own entries.
fn take_deletion(
    storage: &mut Storage,
    remote: &Item,
    mark: Option<SyncMark>,
) -> Result<Taken, StorageError> {
    let id = remote.id;
    let Some(mark) = mark else {
        return Ok(Taken::only(Took::Skipped));
    };
    let flight = SyncFlight {
        deleted: true,
        updated_at_ms: remote.updated_at_ms,
        pending: None,
        ..storage.sync_flight(id)?
    };
    let was_live = !mark.deleted;
    let media = match was_live {
        true => storage.list_media(id)?,
        false => Vec::new(),
    };
    // Lasting: the files must not be gone if it comes back after a power failure.
    let put = storage.lasting(|storage| {
        super::entry::atomically(storage, |storage| {
            let put = skipped_if_refused(storage.put_server_flight(&flight, Some(mark.rev)))?;
            if put.is_some_and(|put| put != PutSynced::Changed) {
                if was_live {
                    for medium in &media {
                        not_held(storage, medium.id)?;
                    }
                }
                storage.set_synced(SyncKind::Flight, id, mark.rev)?;
            }
            Ok(put)
        })
    })?;
    let Some(put) = put else {
        return not_taken(storage, SyncKind::Flight, id, Some(mark));
    };
    if put == PutSynced::Changed || !was_live {
        return Ok(Taken::only(took(put)));
    }
    Ok(Taken {
        took: took(put),
        remove: media.into_iter().filter_map(|m| m.file).collect(),
        package: Some(id),
    })
}

/// Places the recordings a flight's waiting server state names as far as they
/// are here, and gives the flight its track once the chosen one is. Clears
/// the waiting state when all are placed. Runs inside a transaction; whoever
/// calls this holds `Shared::flight_files`.
///
/// Each named recording whose row lives here belongs to this flight
/// afterwards, with the named times, without a question, also if it was in
/// another flight (which keeps the rest) or waited.
/// Recordings of this flight that are not named any more wait again, to be
/// settled after the round. Placing is no local change: a flight that was
/// synchronised before still is afterwards.
pub(super) fn place_pending(
    storage: &mut Storage,
    data_dir: &Path,
    flight: Uuid,
) -> Result<(), AppError> {
    let here = match storage.sync_flight(flight) {
        Ok(here) => here,
        Err(StorageError::NotFound(_)) => return Ok(()),
        Err(e) => return Err(e.into()),
    };
    let Some(pending) = here.pending.as_deref().filter(|_| !here.deleted) else {
        return Ok(());
    };
    let Some(data) = read_pending(pending) else {
        // Not readable (any more): the flight stays as it is.
        storage.set_flight_pending(flight, None)?;
        return Ok(());
    };
    let now = now_ms();
    let mut before = vec![(flight, storage.sync_mark(SyncKind::Flight, flight)?)];
    let mut complete = true;
    let mut retimed = HashSet::new();
    let mut left = Vec::new();
    for named in &data.recordings {
        let Some(row) = storage.recording(named.id)? else {
            complete = false;
            continue;
        };
        // Deleted here: its own entry's deletion holds; nothing to place.
        if row.deleted {
            continue;
        }
        let corrected = named.start_ms.zip(named.end_ms);
        if row.corrected != corrected {
            retimed.insert(row.id);
        }
        let row = match row.flight {
            // One of its own keeps whether it waits and what it is asked
            // (an unconfirmed flight that was confirmed here).
            Some(own) if own == flight => {
                if row.corrected == corrected {
                    continue;
                }
                RecordingRow { corrected, ..row }
            }
            other => {
                if let Some(other) = other {
                    before.push((other, storage.sync_mark(SyncKind::Flight, other)?));
                    left.push((other, row.id));
                }
                RecordingRow {
                    flight: Some(flight),
                    waiting: false,
                    asked: None,
                    corrected,
                    ..row
                }
            }
        };
        storage.update_recording(&row, now)?;
    }
    let named: HashSet<Uuid> = data.recordings.iter().map(|r| r.id).collect();
    for row in storage.recordings_of(flight)? {
        if !named.contains(&row.id) {
            let row = RecordingRow {
                flight: None,
                waiting: true,
                asked: None,
                ..row
            };
            storage.update_recording(&row, now)?;
        }
    }
    // A flight that lost its chosen one takes the next of the rest, as
    // detaching does; one left empty stays.
    for (other, gone) in left {
        if !storage
            .flight(other)?
            .is_some_and(|f| f.active == Some(gone))
        {
            continue;
        }
        match next_readable(storage, data_dir, other)? {
            Some((next, original)) => {
                apply_recording(storage, other, Some((&next, &original)), now)?;
            }
            None => without_points(storage, other, false, now)?,
        }
    }
    // A chosen one deleted here gives no track, as it will leave the flight.
    let active = match data.active {
        Some(active) if deleted_here(storage, active)? => None,
        active => active,
    };
    complete &= place_track(storage, data_dir, flight, active, &retimed, now)?;
    if complete {
        storage.set_flight_pending(flight, None)?;
    }
    for (id, mark) in before {
        if !mark.is_some_and(|mark| mark.rev == mark.synced_rev) {
            continue;
        }
        if let Some(now) = storage.sync_mark(SyncKind::Flight, id)? {
            storage.set_synced(SyncKind::Flight, id, now.rev)?;
        }
    }
    Ok(())
}

/// Gives `flight` its track from the recording `active` if that is one of
/// its own and its original can be read; without one it has none. If the
/// chosen one is not here (yet) or its original cannot be read, the flight
/// keeps the track it has while its chosen recording is still one of its own,
/// else it has none. Returns whether the track is what the state says.
fn place_track(
    storage: &mut Storage,
    data_dir: &Path,
    flight: Uuid,
    active: Option<Uuid>,
    retimed: &HashSet<Uuid>,
    now: i64,
) -> Result<bool, AppError> {
    let row = storage
        .flight(flight)?
        .ok_or(AppError::FlightInvalid("not a flight"))?;
    let own = storage.recordings_of(flight)?;
    let is_own = |id: Uuid| own.iter().any(|r| r.id == id);
    let chosen = active.and_then(|active| own.iter().find(|r| r.id == active));
    let Some(chosen) = chosen else {
        // Without a chosen one, or it is not here yet: then its section is
        // there already for the photos and notes that name it.
        let has_section = !storage.segment_ids(flight)?.is_empty();
        let stale = row
            .active
            .is_some_and(|current| active.is_none() || !is_own(current));
        if stale || (active.is_some() && row.active.is_none() && !has_section) {
            without_points(storage, flight, active.is_some(), now)?;
        }
        return Ok(active.is_none());
    };
    let as_it_is =
        row.active == Some(chosen.id) && !retimed.contains(&chosen.id) && row.data_json.is_some();
    if as_it_is {
        return Ok(true);
    }
    match read_original(data_dir, chosen) {
        Ok(original) => {
            match data_of(chosen, &original) {
                Ok(_) => apply_recording(storage, flight, Some((chosen, &original)), now)?,
                // It cannot give a track; that will not change.
                Err(_) if row.active.is_some() => without_points(storage, flight, false, now)?,
                Err(_) => {}
            }
            Ok(true)
        }
        Err(_) => {
            if row.active.is_some_and(|current| !is_own(current)) {
                without_points(storage, flight, true, now)?;
            }
            Ok(false)
        }
    }
}

/// The section of `flight` here for a medium whose server state names the
/// section `named` (with the id it has on the device that sent it): its first
/// section, made empty if it has none yet; none if `named` is none. Making it
/// is no change of the flight. Runs inside a transaction.
pub(super) fn flight_section(
    storage: &mut Storage,
    flight: Uuid,
    named: Option<Uuid>,
    now: i64,
) -> Result<Option<Uuid>, StorageError> {
    if named.is_none() {
        return Ok(None);
    }
    if let Some(first) = storage.segment_ids(flight)?.first() {
        return Ok(Some(*first));
    }
    let before = storage.sync_mark(SyncKind::Flight, flight)?;
    let section = section_id_of(flight);
    let track = Track {
        segments: vec![Segment::default()],
        ..Track::default()
    };
    storage.replace_segments(flight, &[section], &track, &TrackStats::default(), now)?;
    if before.is_some_and(|mark| mark.rev == mark.synced_rev)
        && let Some(after) = storage.sync_mark(SyncKind::Flight, flight)?
    {
        storage.set_synced(SyncKind::Flight, flight, after.rev)?;
    }
    Ok(Some(section))
}

/// Leaves a flight without a track, as [`apply_recording`] without a
/// recording does, but keeps its section empty, so that its photos and notes
/// stay with it and do not change here; `create`: gives it its section if it
/// has none, as the media of its server state may name it. Runs inside a
/// transaction.
fn without_points(
    storage: &mut Storage,
    flight: Uuid,
    create: bool,
    now: i64,
) -> Result<(), AppError> {
    let mut row = storage
        .flight(flight)?
        .ok_or(AppError::FlightInvalid("not a flight"))?;
    let first = storage.segment_ids(flight)?.first().copied();
    let section = first.or_else(|| create.then(|| section_id_of(flight)));
    let sections: Vec<Uuid> = section.into_iter().collect();
    let track = Track {
        segments: sections.iter().map(|_| Segment::default()).collect(),
        ..Track::default()
    };
    storage.replace_segments(flight, &sections, &track, &TrackStats::default(), now)?;
    row.active = None;
    row.data_json = None;
    storage.put_flight(&row)?;
    Ok(())
}
