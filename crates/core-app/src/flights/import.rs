//! Taking in IGC files. Each file is one recording, whose id comes from its
//! content, and a file that is known changes nothing.

use std::path::Path;

use core_maps::RegionStore;
use core_storage::{
    Aborted, FlightRow, Presence, RecordingRow, Scope, Storage, StorageError, SyncKind,
};
use core_track::{Activity, Segment, Track, TrackPoint, TrackStats};
use flight_core::flight_data::{FlightData, altitude_source, flight_data};
use flight_core::flight_recording::FlightRecording;
use flight_core::flight_times::{DetectedTimes, TimesNote, detect};
use flight_core::terrain::Terrain;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use core_transfer::recording_id;

use super::files::{self, MAX_IGC_BYTES};
use super::logbook::{next_edit, prefilled};
use super::same::{settle, settled};
use super::{duration_s, flight_id_of, section_id_of};
use crate::app::{Shared, now_ms};
use crate::transfer::wire::sha256;
use crate::{App, AppError};

/// Names of a file, of its device, pilot and glider are only shown; more of
/// them than this is not kept.
const MAX_NAME_CHARS: usize = 200;

/// What to do with a file whose flight was deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightMode {
    /// Report it.
    Default,
    /// Make a new flight from it, with nothing of the deleted one.
    Recreate,
}

/// Outcome of [`App::import_flight`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum FlightImport {
    Imported {
        flight: Uuid,
    },
    /// It is stored, but may be of a flight that is there already.
    Waiting {
        recording: Uuid,
    },
    /// The same file is there already; nothing changed, but if its original
    /// was missing, it may be in a flight now. `None` while it has none.
    Known {
        flight: Option<Uuid>,
    },
    /// Its flight, which began at `start_ms`, was deleted; nothing was stored.
    Deleted {
        recording: Uuid,
        start_ms: i64,
    },
}

/// The terrain of the installed regions; unknown where it cannot be read.
struct RegionTerrain<'a>(&'a RegionStore);

impl Terrain for RegionTerrain<'_> {
    fn elevation_m(&self, lat_deg: f64, lon_deg: f64) -> Option<f64> {
        let elevation = self.0.elevation(lat_deg, lon_deg).ok()?;
        elevation.map(f64::from)
    }
}

impl App {
    /// Imports an IGC file as a flight and keeps it unchanged. Files that
    /// cannot be flights are refused and leave nothing behind:
    /// [`AppError::FlightRecording`], [`AppError::FlightTooLarge`].
    /// [`AppError::FlightFile`] if it cannot be read or kept. A missing or
    /// changed original is replaced when its file is imported again.
    pub fn import_flight(&self, path: &Path, mode: FlightMode) -> Result<FlightImport, AppError> {
        let bytes = files::read(path).map_err(|e| files::file_error(path.display(), &e))?;
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        self.import_flight_bytes(&bytes, &name, mode)
    }

    /// Like [`App::import_flight`]. `file_name` is only shown, never used as
    /// a path.
    pub fn import_flight_bytes(
        &self,
        bytes: &[u8],
        file_name: &str,
        mode: FlightMode,
    ) -> Result<FlightImport, AppError> {
        import_flight_in(&self.shared, bytes, file_name, mode, None)
    }

    /// The original file of the recording that gives a flight its track.
    /// [`AppError::FlightInvalid`] if there is none, and for tours;
    /// [`AppError::FlightFile`] if it is missing or was changed.
    pub fn export_igc(&self, flight: Uuid) -> Result<Vec<u8>, AppError> {
        let _files = self.shared.flight_files();
        let row = {
            let inner = self.shared.inner();
            let storage = &inner.storage;
            storage.track(flight)?;
            let active = storage.flight(flight)?.and_then(|row| row.active);
            let active = active.ok_or(AppError::FlightInvalid("it has no recording"))?;
            storage
                .recording(active)?
                .filter(|row| row.flight == Some(flight) && !row.deleted)
                .ok_or_else(|| {
                    StorageError::Corrupt(format!("flight {flight} lacks its recording"))
                })?
        };
        files::load(&self.shared.data_dir, &row)
    }

    /// Writes what [`App::export_igc`] returns to `target`, in place of a
    /// file there. [`AppError::FlightExportFolder`] if that is in
    /// the folder of the originals, however the path is written; [`AppError::Export`]
    /// if it cannot be written, and then what was there is still there.
    pub fn export_igc_to(&self, flight: Uuid, target: &Path) -> Result<(), AppError> {
        let bytes = self.export_igc(flight)?;
        files::export(&self.shared.data_dir, target, &bytes)
    }
}

/// What [`App::import_flight_bytes`] does, seeing the entries of `owner`;
/// `None`: those of the scope of the app. A file whose recording is one of
/// another owner is refused (`StorageError::OtherOwner`), and nothing of it
/// is deleted.
pub(crate) fn import_flight_in(
    shared: &Shared,
    bytes: &[u8],
    file_name: &str,
    mode: FlightMode,
    owner: Option<Scope>,
) -> Result<FlightImport, AppError> {
    // May take long; without any lock.
    let (row, recording) = read_flight(shared, bytes, file_name)?;
    let id = row.id;
    let data_dir = &shared.data_dir;

    let _files = shared.flight_files();
    let known = shared.inner_as(owner).storage.recording(id)?;
    if let Some(known) = &known
        && let Some(import) = without_change(known, &row, mode)?
    {
        if !known.deleted && files::load(data_dir, known).is_err() {
            files::store(data_dir, id, bytes)?;
            // It may have waited for its original.
            let mut inner = shared.inner_as(owner);
            let storage = &mut inner.storage;
            settled(data_dir, storage, |_| Ok(()))?;
            // Read anew for the server: a problem for its missing original is over.
            match storage.touch_synced(SyncKind::Recording, id, now_ms()) {
                Ok(()) => shared.changed_locally(),
                // Without an account.
                Err(StorageError::NotFound(_)) => {}
                Err(e) => return Err(e.into()),
            }
            let now = storage.recording(id)?.filter(|now| !now.deleted);
            let flight = now.and_then(|now| now.flight);
            return Ok(FlightImport::Known { flight });
        }
        // Whoever is told it is known may delete the file it has.
        if matches!(import, FlightImport::Known { .. }) {
            make_lasting(shared, id)?;
        }
        return Ok(import);
    }

    // One that is there already may belong to a flight of another database,
    // or to an import that failed but was stored after all.
    let is_new_file = !files::exists(data_dir, id);
    let stored = files::store(data_dir, id, bytes).map_err(|error| Aborted {
        error,
        rolled_back: true,
    });
    let stored = stored.and_then(|()| store_row(shared, &row, &recording, known.is_some(), owner));
    let unused = match &stored {
        Ok(import) => matches!(import, FlightImport::Deleted { .. }),
        Err(aborted) => is_new_file && aborted.rolled_back,
    };
    if unused {
        files::remove_unused(data_dir, &mut shared.inner_as(owner).storage, &[id]);
    }
    stored.map_err(|aborted| aborted.error)
}

/// Reads an IGC file and detects its takeoff: the row of its recording, not
/// yet of any flight, and what the file says. May take long; called without
/// any lock. [`AppError::FlightTooLarge`] and [`AppError::FlightRecording`]
/// for files that cannot be flights.
pub(crate) fn read_flight(
    shared: &Shared,
    bytes: &[u8],
    file_name: &str,
) -> Result<(RecordingRow, FlightRecording), AppError> {
    if bytes.len() as u64 > MAX_IGC_BYTES {
        return Err(AppError::FlightTooLarge);
    }
    let recording = FlightRecording::read(bytes)?;
    let times = detect(&recording, &RegionTerrain(shared.maps.store()));
    let row = new_row(bytes, file_name, &recording, times)?;
    Ok((row, recording))
}

/// See [`files::make_lasting`].
fn make_lasting(shared: &Shared, id: Uuid) -> Result<(), AppError> {
    #[cfg(test)]
    {
        let hook = shared.instead_of_lasting.lock().unwrap().take();
        if let Some(hook) = hook {
            return hook();
        }
    }
    files::make_lasting(&shared.data_dir, id)
}

/// The outcome for the file of `row` if its recording, `known`, stays as it
/// is. `None` if it is to be made anew.
fn without_change(
    known: &RecordingRow,
    row: &RecordingRow,
    mode: FlightMode,
) -> Result<Option<FlightImport>, AppError> {
    if known.sha256 != row.sha256 {
        let error = format!("{} is the id of another file", row.id);
        return Err(AppError::FlightFile(error));
    }
    Ok(match mode {
        _ if !known.deleted => Some(FlightImport::Known {
            flight: known.flight,
        }),
        FlightMode::Default => Some(FlightImport::Deleted {
            recording: known.id,
            start_ms: known.times().0,
        }),
        FlightMode::Recreate => None,
    })
}

/// The row of a file, not yet of any flight. It waits to be settled, unless
/// it may be no flight at all.
fn new_row(
    bytes: &[u8],
    file_name: &str,
    recording: &FlightRecording,
    times: DetectedTimes,
) -> Result<RecordingRow, AppError> {
    let sha256 = sha256(bytes);
    let note = match serde_json::to_value(times.note) {
        Ok(serde_json::Value::String(note)) => note,
        other => return Err(StorageError::Invalid(format!("note {other:?}")).into()),
    };
    // Windows separates folders by a backslash.
    let name = file_name.rsplit(['/', '\\']).next().unwrap_or_default();
    let cut = |text: &str| text.chars().take(MAX_NAME_CHARS).collect::<String>();
    Ok(RecordingRow {
        id: recording_id(&sha256),
        sha256,
        flight: None,
        waiting: times.note != TimesNote::MarkedNoTakeoff,
        asked: None,
        deleted: false,
        file_name: cut(name),
        device: recording.device.as_deref().map(cut),
        pilot: recording.pilot.as_deref().map(cut),
        glider: recording.glider.as_deref().map(cut),
        damaged: recording.damaged,
        first_ms: recording.points[0].time_ms,
        last_ms: recording.points[recording.points.len() - 1].time_ms,
        detected_start_ms: times.start_ms,
        detected_end_ms: times.end_ms,
        note,
        corrected: None,
        seq: 0,
    })
}

/// Stores a recording, whose file is written, and settles it if it waits;
/// otherwise it gets an unconfirmed flight. It takes the place of the deleted
/// one if `recreate`. Another app may have changed the recording since it was
/// looked for: nothing is stored if it is live now, or deleted unless
/// `recreate`. Everything lasts through a power failure, or nothing is stored.
fn store_row(
    shared: &Shared,
    row: &RecordingRow,
    recording: &FlightRecording,
    recreate: bool,
    owner: Option<Scope>,
) -> Result<FlightImport, Aborted<AppError>> {
    let mode = if recreate {
        FlightMode::Recreate
    } else {
        FlightMode::Default
    };
    #[cfg(test)]
    {
        let hook = shared.before_flight.lock().unwrap().take();
        if let Some(hook) = hook {
            hook();
        }
    }
    let mut inner = shared.inner_as(owner);
    let store = |storage: &mut Storage| {
        if let Some(known) = storage.recording(row.id)? {
            if let Some(import) = without_change(&known, row, mode)? {
                return Ok(import);
            }
            storage.clear_apart(row.id, now_ms())?;
            storage.update_recording(row, now_ms())?;
        } else {
            storage.add_recording(row)?;
        }
        if !row.waiting {
            create_flight(storage, row, recording, false, now_ms())?;
        }
        settle(storage, &shared.data_dir, now_ms())?;
        #[cfg(test)]
        {
            let hook = shared.before_commit.lock().unwrap().take();
            if let Some(hook) = hook {
                hook(storage);
            }
        }
        if !files::exists(&shared.data_dir, row.id) {
            return Err(AppError::FlightFile(format!("{} is gone", row.id)));
        }
        let stored = storage.recording(row.id)?;
        Ok(match stored.and_then(|stored| stored.flight) {
            Some(flight) => FlightImport::Imported { flight },
            None => FlightImport::Waiting { recording: row.id },
        })
    };
    let stored = inner
        .storage
        .lasting(|storage| Ok::<_, AppError>(storage.transaction(store)));
    // Otherwise it did not even begin.
    stored.unwrap_or_else(|error| {
        Err(Aborted {
            error,
            rolled_back: true,
        })
    })
}

/// Makes a flight of its own for a stored recording. Runs inside a
/// transaction. The flight's id is [`flight_id_of`] the recording, so that
/// every device that makes it gets the same one, unless a track of any owner
/// has that id already (also a deleted one); then it is a new one.
pub(crate) fn create_flight(
    storage: &mut Storage,
    row: &RecordingRow,
    recording: &FlightRecording,
    confirmed: bool,
    now_ms: i64,
) -> Result<Uuid, AppError> {
    let fields = prefilled(storage, row.pilot.as_deref(), row.glider.as_deref())?;
    let (track, stats) = (Track::default(), TrackStats::default());
    let fixed = flight_id_of(row.id);
    let flight = match storage.track_presence_of_all_owners(fixed)? {
        Presence::Absent => {
            storage.import_track_with_ids(fixed, &[], &track, Activity::Flight, &stats, now_ms)?;
            fixed
        }
        Presence::Live | Presence::Deleted => {
            storage.import_track(&track, Activity::Flight, &stats, now_ms)?
        }
    };
    let edited_at = next_edit(storage)?;
    storage.put_flight(&FlightRow {
        track_id: flight,
        by_hand: false,
        confirmed,
        hand: None,
        fields,
        active: None,
        data_json: None,
        edited_at,
    })?;
    let row = RecordingRow {
        flight: Some(flight),
        waiting: false,
        asked: None,
        ..row.clone()
    };
    storage.update_recording(&row, now_ms)?;
    apply_recording(storage, flight, Some((&row, recording)), now_ms)?;
    Ok(flight)
}

/// Gives a flight its track and data from the recording `chosen`, which must
/// be one of its own, between its takeoff and landing. `None` leaves it
/// without a track. Everything else stays. Runs inside a transaction.
pub(crate) fn apply_recording(
    storage: &mut Storage,
    flight: Uuid,
    chosen: Option<(&RecordingRow, &FlightRecording)>,
    now_ms: i64,
) -> Result<(), AppError> {
    let mut row = storage
        .flight(flight)?
        .ok_or(AppError::FlightInvalid("not a flight"))?;
    let mut track = Track::default();
    let mut sections = Vec::new();
    row.active = None;
    row.data_json = None;
    if let Some((chosen, recording)) = chosen {
        let (start_ms, end_ms) = chosen.times();
        let data = data_of(chosen, recording)?;
        let json = serde_json::to_string(&data)
            .map_err(|e| StorageError::Invalid(format!("data of flight {flight}: {e}")))?;
        row.active = Some(chosen.id);
        row.data_json = Some(json);
        track.segments.push(Segment {
            points: points(recording, start_ms, end_ms),
            ..Segment::default()
        });
        // Photos and notes of the section stay with it. A new one has the
        // same id on every device, as their media name it.
        let section = storage.segment_ids(flight)?.first().copied();
        sections.push(section.unwrap_or_else(|| section_id_of(flight)));
    }
    storage.replace_segments(flight, &sections, &track, &TrackStats::default(), now_ms)?;
    storage.put_flight(&row)?;
    Ok(())
}

/// What the original of a recording says. [`AppError::FlightFile`] if it
/// cannot be read.
pub(crate) fn read_original(
    data_dir: &Path,
    row: &RecordingRow,
) -> Result<FlightRecording, AppError> {
    let bytes = files::load(data_dir, row)?;
    FlightRecording::read(&bytes).map_err(|e| AppError::FlightFile(format!("{}: {e}", row.id)))
}

/// The data of the flight between takeoff and landing of its recording.
pub(crate) fn data_of(
    row: &RecordingRow,
    recording: &FlightRecording,
) -> Result<FlightData, AppError> {
    let (start_ms, end_ms) = row.times();
    duration_s(start_ms, end_ms)
        .and_then(|_| flight_data(recording, start_ms, end_ms))
        .ok_or(AppError::FlightInvalid(
            "there are not two points between takeoff and landing",
        ))
}

fn points(recording: &FlightRecording, start_ms: i64, end_ms: i64) -> Vec<TrackPoint> {
    let source = altitude_source(recording);
    let flown = recording
        .points
        .iter()
        .filter(|point| (start_ms..=end_ms).contains(&point.time_ms));
    flown
        .map(|point| TrackPoint {
            ele: source.map(|source| source.altitude_m(point).into()),
            time_ms: Some(point.time_ms),
            ..TrackPoint::new(point.latitude_deg, point.longitude_deg)
        })
        .collect()
}
