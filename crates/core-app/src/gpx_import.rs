//! Importing GPX files. A recording whose points all have a time gets its
//! tour's id from them, so that Base knows it when the file comes again.

use std::collections::HashSet;

use core_gpx::parse_gpx;
use core_storage::{Presence, Scope, Storage, TrackRecord};
use core_track::{Activity, Track, tour_values};
use serde::Serialize;
use uuid::Uuid;

use crate::app::{no_flight, now_ms};
use crate::{App, AppError, ImportMode};

/// Namespace of [`gpx_recording_id`]; never to be changed.
const RECORDING_NAMESPACE: Uuid = Uuid::from_u128(0x6f1d_8a52_c3b7_4e09_9a41_27d5_b8e6_130c);

/// What came of one GPX file.
#[derive(Debug, Serialize)]
pub struct GpxImport {
    pub imported: Vec<TrackRecord>,
    /// Recordings that were there already; nothing was changed.
    pub known: Vec<Uuid>,
    /// Recordings whose tour was deleted here; only with `ImportMode::Default`.
    pub deleted: Vec<Uuid>,
}

/// The tracks of a GPX document, each with its activity: `activity`, or else
/// the type named in the file. Refuses the whole document if one of them has
/// none, or is or holds a flight.
pub(crate) fn read_tracks(
    xml: &str,
    activity: Option<Activity>,
) -> Result<Vec<(Track, Activity)>, AppError> {
    if let Some(activity) = activity {
        no_flight(activity)?;
    }
    let doc = parse_gpx(xml)?;
    // A section the file names as a flight, too.
    if doc
        .tracks
        .iter()
        .flat_map(|t| &t.segments)
        .any(|s| s.activity == Some(Activity::Flight))
    {
        return Err(AppError::FlightActivity);
    }
    doc.tracks
        .into_iter()
        .map(|track| {
            let activity = activity.or(track.activity);
            let activity = activity.ok_or(AppError::ActivityRequired)?;
            Ok((track, activity))
        })
        .collect()
}

/// `track` as the tour of `activity` it is stored as, for its values.
/// Sections named in the file keep their activity.
pub(crate) fn typed(track: &Track, activity: Activity) -> Track {
    Track {
        activity: Some(activity),
        ..track.clone()
    }
}

/// The id of a recording, from the time and place of its points alone; `None`
/// unless every point has a time and there are at least two.
pub fn gpx_recording_id(track: &Track) -> Option<Uuid> {
    let mut bytes = Vec::new();
    let mut points = 0;
    for point in track.segments.iter().flat_map(|s| &s.points) {
        bytes.extend(point.time_ms?.to_le_bytes());
        // In 1e-7 degrees, which fits: at most 1.8e9.
        for degrees in [point.lat, point.lon] {
            bytes.extend(((degrees * 1e7).round() as i32).to_le_bytes());
        }
        points += 1;
    }
    (points >= 2).then(|| Uuid::new_v5(&RECORDING_NAMESPACE, &bytes))
}

/// What Base has of a recording.
enum Found {
    Known(Uuid),
    Deleted(Uuid),
    /// Nothing: its tour is made under this id.
    Absent(Uuid),
}

/// Looks for a tour of the scope of `storage` under both ids it can have: an
/// account's tours get one made from the recording and the account, so that
/// no other account of a device can take it; one imported before there was
/// an account has that of the recording alone.
fn find(storage: &Storage, recording: Uuid) -> Result<Found, AppError> {
    let own = match storage.scope() {
        Scope::Owner(user) => Some(Uuid::new_v5(&recording, user.as_bytes())),
        Scope::Unowned | Scope::Nobody => None,
    };
    let mut deleted = None;
    for id in [own, Some(recording)].into_iter().flatten() {
        match storage.track_presence(id)? {
            Presence::Live => return Ok(Found::Known(id)),
            Presence::Deleted => deleted = deleted.or(Some(id)),
            Presence::Absent => {}
        }
    }
    Ok(match deleted {
        Some(id) => Found::Deleted(id),
        None => Found::Absent(own.unwrap_or(recording)),
    })
}

/// When a new tour of `track` counts as made and last changed: at its last
/// point, so that a change or deletion of the same tour on another device,
/// not fetched yet, wins the synchronisation.
fn time_of(track: &Track, now: i64) -> i64 {
    let points = track.segments.iter().flat_map(|s| &s.points);
    let last = points.filter_map(|p| p.time_ms).max();
    last.map_or(now, |last| last.min(now))
}

/// Stores what of `tracks` is not there; runs in one transaction.
fn store(
    storage: &mut Storage,
    tracks: &[(Track, Activity)],
    mode: ImportMode,
) -> Result<GpxImport, AppError> {
    let mut taken = GpxImport {
        imported: Vec::new(),
        known: Vec::new(),
        deleted: Vec::new(),
    };
    // A recording that is twice in the file counts once.
    let mut seen = HashSet::new();
    let now = now_ms();
    for (track, activity) in tracks {
        let activity = *activity;
        // Not needed for a recording that is skipped.
        let values = || tour_values(&typed(track, activity));
        let Some(recording) = gpx_recording_id(track) else {
            let id = storage.import_track(track, activity, &values(), now)?;
            taken.imported.push(storage.track(id)?);
            continue;
        };
        if !seen.insert(recording) {
            continue;
        }
        let (id, at) = match find(storage, recording)? {
            Found::Known(id) => {
                taken.known.push(id);
                continue;
            }
            Found::Deleted(id) if mode != ImportMode::Recreate => {
                taken.deleted.push(id);
                continue;
            }
            Found::Deleted(id) => {
                // As for a tour package (see `tour_import`).
                storage.delete_transfer_declined(id)?;
                storage.purge_track(id)?;
                // Newer than the deletion, on every device.
                (id, now)
            }
            Found::Absent(id) => (id, time_of(track, now)),
        };
        let sections: Vec<Uuid> = (0..track.segments.len())
            .map(|index| Uuid::new_v5(&id, &(index as u32).to_le_bytes()))
            .collect();
        storage.import_track_with_ids(id, &sections, track, activity, &values(), at)?;
        taken.imported.push(storage.track(id)?);
    }
    Ok(taken)
}

impl App {
    /// Imports the tracks of a GPX document that are not there yet, as
    /// [`App::import_gpx`] does: a recording that is there stays as it is, and
    /// one whose tour was deleted comes back only with
    /// [`ImportMode::Recreate`]; [`ImportMode::ReplaceTrack`] behaves as
    /// [`ImportMode::Default`]. Stores all of them or nothing.
    pub fn take_gpx(
        &self,
        xml: &str,
        activity: Option<Activity>,
        mode: ImportMode,
    ) -> Result<GpxImport, AppError> {
        let tracks = read_tracks(xml, activity)?;
        let mut inner = self.shared.inner();
        let taken = inner
            .storage
            .transaction(|storage| store(storage, &tracks, mode))
            .map_err(|aborted| aborted.error)?;
        if !taken.imported.is_empty() {
            self.shared.changed_locally();
        }
        Ok(taken)
    }
}

#[cfg(test)]
mod tests;
