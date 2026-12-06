//! Several recordings of one flight. A recording that may be of a flight that
//! is there already waits until the pilot has answered. [`settle`] decides
//! which question to ask, or that there is none and it is a flight of its own.
//!
//! Every change that can matter for that settles in its own transaction, see
//! [`settled`].

use std::cmp::Reverse;
use std::path::Path;

use core_storage::{FlightRow, RecordingRow, Storage, StorageError, SyncKind, TrackState};
use flight_core::flight_recording::FlightRecording;
use uuid::Uuid;

use super::import::{apply_recording, create_flight, data_of, read_original};
use super::logbook::{edited, next_edit};
use super::{duration_s, flight_detail, flight_span, recording_info};
use crate::app::{Shared, now_ms};
use crate::{App, AppError};

impl App {
    /// Answers whether a recording is of the flight its question names.
    /// Returns the flight it is in now: that one, or one of its own.
    /// [`AppError::FlightQuestionChanged`] if this is not asked (any more),
    /// [`AppError::FlightFile`] if its original is needed but missing.
    pub fn answer_flight_question(
        &self,
        recording: Uuid,
        flight: Uuid,
        same: bool,
    ) -> Result<Uuid, AppError> {
        let data_dir = &self.shared.data_dir;
        let answered = self.shared.change_recordings(|storage| {
            let row = storage
                .recording(recording)?
                .filter(|row| row.waiting && row.asked == Some(flight))
                .ok_or(AppError::FlightQuestionChanged)?;
            if !is_usable(&row) {
                // Damaged since. Settling takes the question back.
                return Ok(None);
            }
            if !same {
                storage.set_apart(recording, flight, now_ms())?;
                return own_flight(storage, data_dir, &row).map(Some);
            }
            if !can_be_opened(storage, flight)? {
                return Ok(None);
            }
            join(storage, data_dir, row, flight)?;
            // Photos and notes that moved along may be damaged.
            if !can_be_opened(storage, flight)? {
                let error = format!("flight {flight} with recording {recording}");
                return Err(StorageError::Corrupt(error).into());
            }
            Ok(Some(flight))
        });
        answered?.ok_or(AppError::FlightQuestionChanged)
    }

    /// Gives a flight its track and data from another of its recordings.
    pub fn choose_recording(&self, flight: Uuid, recording: Uuid) -> Result<(), AppError> {
        let data_dir = &self.shared.data_dir;
        self.shared.change_recordings(|storage| {
            let (_, row) = recording_of(storage, flight, recording)?;
            choose(storage, data_dir, flight, &row)?;
            edited(storage, flight)
        })
    }

    /// Makes a new flight from one recording of a flight, which keeps all
    /// else. If it was the chosen one, the oldest one left is chosen. The last
    /// one can only leave a flight that was entered by hand.
    pub fn detach_recording(&self, flight: Uuid, recording: Uuid) -> Result<Uuid, AppError> {
        let data_dir = &self.shared.data_dir;
        self.shared.change_recordings(|storage| {
            let (from, row) = recording_of(storage, flight, recording)?;
            let was_chosen = from.active == Some(recording);
            let next = if was_chosen {
                let all = storage.recordings_of(flight)?;
                all.into_iter().find(|other| other.id != recording)
            } else {
                None
            };
            if was_chosen && next.is_none() && !from.by_hand {
                return Err(AppError::FlightInvalid("it is its only recording"));
            }
            let original = read_original(data_dir, &row)?;
            storage.set_apart(recording, flight, now_ms())?;
            // Before the edit below: prefilled from the flight edited before.
            let new = create_flight(storage, &row, &original, true, now_ms())?;
            match &next {
                Some(next) => choose(storage, data_dir, flight, next)?,
                None if was_chosen => apply_recording(storage, flight, None, now_ms())?,
                None => {}
            }
            edited(storage, flight)?;
            Ok(new)
        })
    }

    /// Sets takeoff and landing of a recording, within it and with at least
    /// two points; `None` goes back to the detected ones.
    pub fn set_recording_times(
        &self,
        flight: Uuid,
        recording: Uuid,
        times: Option<(i64, i64)>,
    ) -> Result<(), AppError> {
        let data_dir = &self.shared.data_dir;
        self.shared.change_recordings(|storage| {
            let (of, mut row) = recording_of(storage, flight, recording)?;
            if let Some((start_ms, end_ms)) = times
                && !(row.first_ms <= start_ms && start_ms < end_ms && end_ms <= row.last_ms)
            {
                return Err(AppError::FlightInvalid(
                    "takeoff and landing must be in order and within the recording",
                ));
            }
            row.corrected = times;
            storage.update_recording(&row, now_ms())?;
            if of.active == Some(recording) {
                choose(storage, data_dir, flight, &row)?;
            } else if times.is_some() {
                data_of(&row, &read_original(data_dir, &row)?)?;
            }
            edited(storage, flight)
        })
    }

    /// Lets an unconfirmed flight count, unless it may be one that is there
    /// already: then it stays unconfirmed until that question is answered.
    pub fn confirm_flight(&self, flight: Uuid) -> Result<(), AppError> {
        self.shared.change_recordings(|storage| {
            storage.track(flight)?;
            let row = storage
                .flight(flight)?
                .filter(|row| !row.confirmed)
                .ok_or(AppError::FlightInvalid("not an unconfirmed flight"))?;
            let recording = match row.active {
                Some(active) => storage.recording(active)?,
                None => None,
            };
            let recording = recording
                .filter(|recording| recording.flight == Some(flight) && !recording.deleted)
                .ok_or(AppError::FlightInvalid("it has no recording"))?;
            if !recording.waiting {
                storage.update_recording(
                    &RecordingRow {
                        waiting: true,
                        ..recording
                    },
                    now_ms(),
                )?;
            }
            Ok(())
        })
    }
}

impl Shared {
    fn change_recordings<T>(
        &self,
        work: impl FnOnce(&mut Storage) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let _files = self.flight_files();
        settled(&self.data_dir, &mut self.inner().storage, work)
    }

    /// Settles when the app is opened, e.g. because an original is back; what
    /// goes wrong is only reported.
    pub(crate) fn settle_flights(&self) {
        let _files = self.flight_files();
        let mut inner = self.inner();
        let waits = |storage: &Storage| {
            let recordings = storage.readable_recordings()?;
            Ok::<_, AppError>(recordings.iter().any(|row| row.waiting))
        };
        let result = match waits(&inner.storage) {
            Ok(false) => Ok(()),
            Ok(true) => settled(&self.data_dir, &mut inner.storage, |_| Ok(())),
            Err(e) => Err(e),
        };
        drop(inner);
        if let Err(e) = result {
            let message = format!("could not check the waiting flights: {e}");
            self.listener.on_error(&message);
        }
    }
}

/// Does `work` and settles what follows from it, in one transaction that
/// lasts. Whoever calls this holds `Shared::flight_files`.
pub(crate) fn settled<T>(
    data_dir: &Path,
    storage: &mut Storage,
    work: impl FnOnce(&mut Storage) -> Result<T, AppError>,
) -> Result<T, AppError> {
    storage.lasting(|storage| {
        let done = storage.transaction(|storage| {
            let value = work(storage)?;
            settle(storage, data_dir, now_ms())?;
            Ok(value)
        });
        done.map_err(|aborted| aborted.error)
    })
}

/// Decides every waiting recording anew, oldest first. Runs inside the
/// caller's transaction. One that overlaps an older one is not asked about as
/// long as that has a question, or waits for such a one itself. If there is no
/// flight to ask about, it becomes one of its own. If that is impossible, as
/// its original cannot be read, it waits without a question and blocks no
/// other, just like one that is not usable. Rows that cannot be read count
/// for nothing.
pub(crate) fn settle(storage: &mut Storage, data_dir: &Path, now_ms: i64) -> Result<(), AppError> {
    // Ends, as each new flight leaves one fewer that waits.
    while settle_once(storage, data_dir, now_ms)? {}
    Ok(())
}

/// Ends with the first new flight, as older ones may be of it and block the
/// others then. Returns whether there is one.
fn settle_once(storage: &mut Storage, data_dir: &Path, now_ms: i64) -> Result<bool, AppError> {
    let mut blocking: Vec<(i64, i64)> = Vec::new();
    let recordings = storage.readable_recordings()?;
    for row in recordings.into_iter().filter(|row| row.waiting) {
        let span = row.times();
        let is_usable = is_usable(&row);
        let is_blocked = is_usable && blocking.iter().any(|b| overlaps_enough(*b, span));
        let mut asked = None;
        if is_usable && !is_blocked {
            asked = candidate(storage, &row)?;
            if asked.is_none() && become_flight(storage, data_dir, &row, now_ms)? {
                return Ok(true);
            }
        }
        if asked != row.asked {
            storage.update_recording(&RecordingRow { asked, ..row }, now_ms)?;
        }
        if asked.is_some() || is_blocked {
            blocking.push(span);
        }
    }
    Ok(false)
}

/// At least half of the shorter one; spans are (start_ms, end_ms).
pub(crate) fn overlaps_enough(a: (i64, i64), b: (i64, i64)) -> bool {
    let length = |span: (i64, i64)| span.1.saturating_sub(span.0);
    let overlap = overlap_ms(a, b);
    // The same as twice the overlap, which could be too large.
    overlap > 0 && overlap >= length(a).min(length(b)).saturating_sub(overlap)
}

/// Not positive if they only touch or lie apart.
fn overlap_ms(a: (i64, i64), b: (i64, i64)) -> i64 {
    a.1.min(b.1).saturating_sub(a.0.max(b.0))
}

/// Whether a flight with this recording could be opened; its values can be
/// read, but may make no sense.
fn is_usable(row: &RecordingRow) -> bool {
    let (start_ms, end_ms) = row.times();
    duration_s(start_ms, end_ms).is_some() && recording_info(row, None).is_ok()
}

/// The flight to ask about: of those that overlap enough the one that does
/// most, then the one that began earlier, then the one with the smaller id.
fn candidate(storage: &Storage, row: &RecordingRow) -> Result<Option<Uuid>, AppError> {
    let recordings = storage.readable_recordings()?;
    let mut found = Vec::new();
    for flight in storage.readable_flights()? {
        let id = flight.track_id;
        let Some(span) = flight_span(&flight, &recordings).filter(|_| flight.confirmed) else {
            continue;
        };
        if overlaps_enough(span, row.times())
            && !storage.is_apart(row.id, id)?
            && can_be_opened(storage, id)?
        {
            found.push((Reverse(overlap_ms(span, row.times())), span.0, id));
        }
    }
    Ok(found.into_iter().min().map(|(_, _, id)| id))
}

/// Whether a flight is in the list and nothing of it is damaged, so that the
/// pilot can see what is asked.
fn can_be_opened(storage: &Storage, id: Uuid) -> Result<bool, AppError> {
    let open = || {
        let is_listed = storage.track(id)?.state == TrackState::Finished;
        let track = storage.load_track(id)?;
        storage.list_media(id)?;
        Ok(flight_detail(storage, id, &track)?.is_some() && is_listed)
    };
    match open() {
        Err(AppError::Storage(e)) if e.is_damage() => Ok(false),
        opened => opened,
    }
}

/// Makes a waiting recording a flight of its own, or confirms the one it has.
/// Returns whether that was possible; otherwise nothing changes.
fn become_flight(
    storage: &mut Storage,
    data_dir: &Path,
    row: &RecordingRow,
    now_ms: i64,
) -> Result<bool, AppError> {
    if let Some(id) = row.flight {
        return match storage.flight(id) {
            Ok(Some(flight)) => confirm(storage, row, flight).map(|()| true),
            Ok(None) => Ok(false),
            Err(e) if e.is_damage() => Ok(false),
            Err(e) => Err(e.into()),
        };
    }
    let Ok(original) = read_original(data_dir, row) else {
        return Ok(false);
    };
    if data_of(row, &original).is_err() {
        return Ok(false);
    }
    create_flight(storage, row, &original, true, now_ms)?;
    Ok(true)
}

/// Like [`become_flight`], but says what went wrong. Returns the flight.
fn own_flight(
    storage: &mut Storage,
    data_dir: &Path,
    row: &RecordingRow,
) -> Result<Uuid, AppError> {
    let Some(id) = row.flight else {
        let original = read_original(data_dir, row)?;
        return create_flight(storage, row, &original, true, now_ms());
    };
    let flight = storage
        .flight(id)?
        .ok_or(AppError::FlightInvalid("not a flight"))?;
    confirm(storage, row, flight)?;
    Ok(id)
}

fn confirm(storage: &mut Storage, row: &RecordingRow, flight: FlightRow) -> Result<(), AppError> {
    storage.update_recording(
        &RecordingRow {
            waiting: false,
            asked: None,
            ..row.clone()
        },
        now_ms(),
    )?;
    storage.put_flight(&FlightRow {
        confirmed: true,
        edited_at: next_edit(storage)?,
        ..flight
    })?;
    Ok(())
}

/// Adds a waiting recording to a flight, which keeps its choice if it has
/// one. If the recording has an unconfirmed flight, its photos and notes move
/// along, and what is left of it is deleted.
fn join(
    storage: &mut Storage,
    data_dir: &Path,
    row: RecordingRow,
    flight: Uuid,
) -> Result<(), AppError> {
    let shell = row.flight;
    let row = RecordingRow {
        flight: Some(flight),
        waiting: false,
        asked: None,
        ..row
    };
    if let Some(shell) = shell {
        storage.move_media(shell, flight, now_ms())?;
    }
    // First, as the recordings of a deleted flight are deleted with it.
    storage.update_recording(&row, now_ms())?;
    if let Some(shell) = shell {
        if !storage.recording_ids_of(shell)?.is_empty() {
            return Err(AppError::FlightInvalid("it has more than one recording"));
        }
        storage.delete_track(shell, now_ms())?;
    }
    let joined = storage.flight(flight)?;
    if joined.is_some_and(|joined| joined.active.is_none()) {
        choose(storage, data_dir, flight, &row)?;
    }
    edited(storage, flight)
}

/// The recording `gone` of `flight` was deleted elsewhere and has left it.
/// The flight keeps its other recordings; if `gone` gave it its track, the
/// oldest one left whose original can be read gives it now, as with
/// [`App::detach_recording`], or none does. One entered by hand stays, also
/// without a track. Whatever changes counts as a local change of the flight.
/// Returns `false` if nothing is left to keep it: it is to be deleted. Runs
/// inside a transaction.
pub(crate) fn without_recording(
    storage: &mut Storage,
    data_dir: &Path,
    flight: Uuid,
    gone: Uuid,
    now_ms: i64,
) -> Result<bool, AppError> {
    let Some(row) = storage.flight(flight)? else {
        return Ok(true);
    };
    if storage.recordings_of(flight)?.is_empty() && !row.by_hand {
        return Ok(false);
    }
    if row.active == Some(gone) {
        choose_next(storage, data_dir, flight, now_ms)?;
    }
    // Its recordings are part of its entry.
    match storage.touch_synced(SyncKind::Flight, flight, now_ms) {
        Ok(()) | Err(StorageError::NotFound(_)) => Ok(true),
        Err(e) => Err(e.into()),
    }
}

/// Gives a flight whose chosen recording left it its track from the oldest
/// one left that can give it (see [`next_readable`]), or none. Runs inside a
/// transaction.
fn choose_next(
    storage: &mut Storage,
    data_dir: &Path,
    flight: Uuid,
    now_ms: i64,
) -> Result<(), AppError> {
    let next = next_readable(storage, data_dir, flight)?;
    let chosen = next.as_ref().map(|(next, original)| (next, original));
    apply_recording(storage, flight, chosen, now_ms)
}

/// The oldest recording of a flight whose original can be read and give it
/// its track, with what the original says.
pub(crate) fn next_readable(
    storage: &Storage,
    data_dir: &Path,
    flight: Uuid,
) -> Result<Option<(RecordingRow, FlightRecording)>, AppError> {
    let left = storage.recordings_of(flight)?;
    Ok(left.into_iter().find_map(|next| {
        let original = read_original(data_dir, &next).ok()?;
        data_of(&next, &original).ok()?;
        Some((next, original))
    }))
}

fn choose(
    storage: &mut Storage,
    data_dir: &Path,
    flight: Uuid,
    row: &RecordingRow,
) -> Result<(), AppError> {
    let original = read_original(data_dir, row)?;
    apply_recording(storage, flight, Some((row, &original)), now_ms())
}

/// A confirmed flight and one of its recordings.
fn recording_of(
    storage: &Storage,
    flight: Uuid,
    recording: Uuid,
) -> Result<(FlightRow, RecordingRow), AppError> {
    storage.track(flight)?;
    let row = storage
        .flight(flight)?
        .filter(|row| row.confirmed)
        .ok_or(AppError::FlightInvalid("not a confirmed flight"))?;
    let recording = storage
        .recording(recording)?
        .filter(|recording| recording.flight == Some(flight) && !recording.deleted)
        .ok_or(AppError::FlightInvalid(
            "the recording is of another flight",
        ))?;
    Ok((row, recording))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_the_shorter_one() {
        let (min, max) = (i64::MIN, i64::MAX);
        let cases = [
            ((0, 100), (50, 400), true),
            ((0, 100), (51, 400), false),
            ((0, 101), (51, 400), false),
            ((0, 100), (20, 30), true),
            ((0, 100), (0, 100), true),
            ((0, 100), (100, 200), false),
            ((0, 100), (200, 300), false),
            // Empty, or the wrong way round.
            ((50, 50), (0, 100), false),
            ((50, 50), (50, 50), false),
            ((100, 0), (0, 100), false),
            ((100, 0), (100, 0), false),
            ((min, max), (0, 100), true),
            ((min, max), (min, max), true),
            ((max, min), (min, max), false),
            ((min, min + 1), (max - 1, max), false),
            ((min, 0), (0, max), false),
            ((max, max), (min, max), false),
        ];
        for (a, b, enough) in cases {
            assert_eq!(overlaps_enough(a, b), enough, "{a:?} {b:?}");
            assert_eq!(overlaps_enough(b, a), enough, "{b:?} {a:?}");
        }
    }
}
