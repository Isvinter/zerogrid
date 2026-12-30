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

/// Namespace of [`recording_id`]; never to be changed.
const RECORDING_NAMESPACE: Uuid = Uuid::from_u128(0x6f1d_8a52_c3b7_4e09_9a41_27d5_b8e6_130c);

/// What came of one GPX file.
#[derive(Debug, Serialize)]
pub struct GpxImport {
    pub imported: Vec<TrackRecord>,
    /// Recordings that were there already; nothing was changed.
    pub known: Vec<Uuid>,
    /// Recordings whose tour was deleted here; only with `ImportMode::Default`.
    pub deleted: usize,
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
pub fn recording_id(track: &Track) -> Option<Uuid> {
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

/// Looks for a tour of the scope of `storage` under both ids it can have: that
/// of the recording and, as another account of this device may have that one,
/// one made from it and the own account.
fn find(storage: &Storage, recording: Uuid) -> Result<Found, AppError> {
    let own = match storage.scope() {
        Scope::Owner(user) => Some(Uuid::new_v5(&recording, user.as_bytes())),
        Scope::Unowned | Scope::Nobody => None,
    };
    let mut deleted = None;
    for id in [Some(recording), own].into_iter().flatten() {
        match storage.track_presence(id)? {
            Presence::Live => return Ok(Found::Known(id)),
            Presence::Deleted => deleted = deleted.or(Some(id)),
            Presence::Absent => {}
        }
    }
    if let Some(id) = deleted {
        return Ok(Found::Deleted(id));
    }
    // Here it is another account's, if anybody's.
    let taken = storage.track_presence_of_all_owners(recording)? != Presence::Absent;
    Ok(Found::Absent(own.filter(|_| taken).unwrap_or(recording)))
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
        deleted: 0,
    };
    let mut deleted = HashSet::new();
    let now = now_ms();
    for (track, activity) in tracks {
        let activity = *activity;
        // Not needed for a recording that is skipped.
        let values = || tour_values(&typed(track, activity));
        let Some(recording) = recording_id(track) else {
            let id = storage.import_track(track, activity, &values(), now)?;
            taken.imported.push(storage.track(id)?);
            continue;
        };
        let id = match find(storage, recording)? {
            Found::Known(id) => {
                taken.known.push(id);
                continue;
            }
            Found::Deleted(id) if mode != ImportMode::Recreate => {
                deleted.insert(id);
                continue;
            }
            Found::Deleted(id) => {
                // As for a tour package (see `tour_import`).
                storage.delete_transfer_declined(id)?;
                storage.purge_track(id)?;
                id
            }
            Found::Absent(id) => id,
        };
        let sections: Vec<Uuid> = (0..track.segments.len())
            .map(|index| Uuid::new_v5(&id, &(index as u32).to_le_bytes()))
            .collect();
        storage.import_track_with_ids(id, &sections, track, activity, &values(), now)?;
        taken.imported.push(storage.track(id)?);
    }
    taken.deleted = deleted.len();
    Ok(taken)
}

impl App {
    /// Imports the tracks of a GPX document that are not there yet, as
    /// [`App::import_gpx`] does: a recording that is there stays as it is, and
    /// one whose tour was deleted comes back only with
    /// [`ImportMode::Recreate`]. Stores all of them or nothing.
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
mod tests {
    use std::fmt::Write;
    use std::path::PathBuf;
    use std::sync::Arc;

    use core_location::{Fix, SourceStatus};
    use core_storage::{AccountRow, Storage};
    use core_track::{Segment, TrackPoint};

    use super::*;
    use crate::{AppListener, RecordingStatus};

    struct Quiet;
    impl AppListener for Quiet {
        fn on_position(&self, _: &Fix) {}
        fn on_recording(&self, _: &RecordingStatus) {}
        fn on_source_status(&self, _: &SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    fn new_app(name: &str) -> (App, PathBuf) {
        let dir = std::env::temp_dir().join(format!("core-app-gpx-{name}-{}", Uuid::now_v7()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
        (app, dir)
    }

    /// Adds the account `user` to the device, as a sign-in would.
    fn add_account(dir: &std::path::Path, user: Uuid) {
        let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
        let account = AccountRow {
            user_id: user,
            login: format!("{user}"),
            display: "Emma".into(),
            server: "http://192.0.2.1:8080".into(),
            device_id: Uuid::from_u128(0xd1),
            token: None,
            verifier: None,
            cursor: 0,
            added_at: 1,
            last_login_at: None,
            last_sync_at: None,
            sync_level: 1,
        };
        storage.save_account(&account).unwrap();
    }

    fn switch(app: &App, user: Uuid) {
        crate::testing::open_account(app, user).unwrap();
    }

    /// One `<trk>` of two segments; `timed` gives every point a time.
    fn trk(kind: Option<&str>, timed: bool) -> String {
        let mut xml = String::from("<trk><name>Seeweg</name>");
        if let Some(kind) = kind {
            write!(xml, "<type>{kind}</type>").unwrap();
        }
        for segment in 0..2 {
            xml.push_str("<trkseg>");
            for i in 0..3 {
                let n = segment * 3 + i;
                write!(xml, r#"<trkpt lat="50.{n:04}" lon="10.0">"#).unwrap();
                if timed {
                    write!(xml, "<time>2024-05-01T10:00:{n:02}Z</time>").unwrap();
                }
                xml.push_str("</trkpt>");
            }
            xml.push_str("</trkseg>");
        }
        xml + "</trk>"
    }

    fn gpx(tracks: &[String]) -> String {
        format!(
            r#"<gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1">{}</gpx>"#,
            tracks.concat()
        )
    }

    fn hike() -> String {
        gpx(&[trk(Some("hike"), true)])
    }

    fn take(app: &App, xml: &str, mode: ImportMode) -> GpxImport {
        app.take_gpx(xml, None, mode).unwrap()
    }

    fn recorded(times: &[Option<i64>]) -> Track {
        let points = times
            .iter()
            .enumerate()
            .map(|(i, &time_ms)| TrackPoint {
                time_ms,
                ..TrackPoint::new(50.0 + i as f64 / 1000.0, 10.0)
            })
            .collect();
        Track {
            segments: vec![Segment {
                points,
                ..Segment::default()
            }],
            ..Track::default()
        }
    }

    #[test]
    fn the_same_recording_has_the_same_id() {
        let track = recorded(&[Some(1000), Some(2000), Some(3000)]);
        let id = recording_id(&track).unwrap();
        let mut other = track.clone();
        other.name = Some("Seeweg".into());
        other.activity = Some(Activity::Bike);
        other.segments[0].points[0].ele = Some(12.0);
        let rest = other.segments[0].points.split_off(1);
        other.segments.push(Segment {
            points: rest,
            ..Segment::default()
        });
        assert_eq!(recording_id(&other), Some(id));
        let mut later = track.clone();
        later.segments[0].points[1].time_ms = Some(2001);
        assert_ne!(recording_id(&later), Some(id));
        let mut moved = track.clone();
        moved.segments[0].points[1].lat += 1e-6;
        assert_ne!(recording_id(&moved), Some(id));
    }

    #[test]
    fn a_recording_without_times_has_none() {
        assert_eq!(recording_id(&recorded(&[Some(1), None, Some(3)])), None);
        assert_eq!(recording_id(&recorded(&[Some(1)])), None);
    }

    #[test]
    fn a_file_is_taken_once() {
        let (app, _dir) = new_app("once");
        let first = take(&app, &hike(), ImportMode::Default);
        assert_eq!(first.imported.len(), 1);
        let id = first.imported[0].id;
        app.rename_track(id, "Runde mit Oma").unwrap();
        app.set_track_activity(id, Activity::Bike).unwrap();
        let before = app.track_detail(id).unwrap().record;
        let second = take(&app, &hike(), ImportMode::Default);
        assert!(second.imported.is_empty());
        assert_eq!((second.known, second.deleted), (vec![id], 0));
        assert_eq!(app.list_tracks().unwrap(), vec![before]);
    }

    #[test]
    fn one_file_with_the_same_track_twice_gives_one_tour() {
        let (app, _dir) = new_app("twice");
        let xml = gpx(&[trk(Some("hike"), true), trk(Some("bike"), true)]);
        let taken = take(&app, &xml, ImportMode::Default);
        assert_eq!(taken.imported.len(), 1);
        assert_eq!(taken.known, vec![taken.imported[0].id]);
        assert_eq!(app.list_tracks().unwrap().len(), 1);
    }

    #[test]
    fn a_deleted_tour_comes_back_only_if_wanted() {
        let (app, _dir) = new_app("deleted");
        let id = take(&app, &hike(), ImportMode::Default).imported[0].id;
        let sections = app.section_ids(id).unwrap();
        app.delete_track(id).unwrap();
        let again = take(&app, &hike(), ImportMode::Default);
        assert!(again.imported.is_empty() && again.known.is_empty());
        assert_eq!(again.deleted, 1);
        assert!(app.list_tracks().unwrap().is_empty());
        // The same deleted recording twice in one file is one tour.
        let both = gpx(&[trk(Some("hike"), true), trk(Some("hike"), true)]);
        assert_eq!(take(&app, &both, ImportMode::Default).deleted, 1);
        let back = take(&app, &hike(), ImportMode::Recreate);
        assert_eq!(back.imported.len(), 1);
        assert_eq!((back.imported[0].id, back.deleted), (id, 0));
        assert_eq!(app.section_ids(id).unwrap(), sections);
        assert_eq!(app.list_tracks().unwrap().len(), 1);
    }

    #[test]
    fn without_times_each_import_is_a_tour() {
        let (app, _dir) = new_app("untimed");
        let xml = gpx(&[trk(Some("hike"), false)]);
        for _ in 0..2 {
            let taken = take(&app, &xml, ImportMode::Default);
            assert_eq!((taken.imported.len(), taken.known.len()), (1, 0));
        }
        assert_eq!(app.list_tracks().unwrap().len(), 2);
    }

    #[test]
    fn another_account_gets_an_id_of_its_own() {
        let (app, dir) = new_app("accounts");
        let (emma, oma) = (Uuid::from_u128(0xa), Uuid::from_u128(0xb));
        add_account(&dir, emma);
        add_account(&dir, oma);
        switch(&app, emma);
        let first = take(&app, &hike(), ImportMode::Default).imported.remove(0);
        switch(&app, oma);
        let second = take(&app, &hike(), ImportMode::Default);
        assert_eq!(second.imported.len(), 1);
        let id = second.imported[0].id;
        assert_ne!(id, first.id);
        let again = take(&app, &hike(), ImportMode::Default);
        assert!(again.imported.is_empty());
        assert_eq!(again.known, vec![id]);
        app.delete_track(id).unwrap();
        assert_eq!(take(&app, &hike(), ImportMode::Default).deleted, 1);
        let back = take(&app, &hike(), ImportMode::Recreate);
        assert_eq!(back.imported[0].id, id);
        switch(&app, emma);
        assert_eq!(app.list_tracks().unwrap(), vec![first]);
    }

    #[test]
    fn signed_out_nothing_is_taken() {
        let (app, dir) = new_app("signed-out");
        add_account(&dir, Uuid::from_u128(0xa));
        app.lock().unwrap();
        let refused = app.take_gpx(&hike(), None, ImportMode::Default);
        let expected = app.import_gpx(&hike(), None);
        assert_eq!(
            refused.unwrap_err().to_string(),
            expected.unwrap_err().to_string()
        );
    }

    #[test]
    fn two_devices_make_the_same_tour() {
        let user = Uuid::from_u128(0xa);
        let [a, b] = ["device-a", "device-b"].map(|name| {
            let (app, dir) = new_app(name);
            add_account(&dir, user);
            switch(&app, user);
            let id = take(&app, &hike(), ImportMode::Default).imported[0].id;
            (id, app.section_ids(id).unwrap())
        });
        assert_eq!(a.1.len(), 2);
        assert_eq!(a, b);
    }

    #[test]
    fn a_file_without_sport_stores_nothing() {
        let (app, _dir) = new_app("sport");
        let xml = gpx(&[trk(Some("hike"), true), trk(None, false)]);
        let refused = app.take_gpx(&xml, None, ImportMode::Default);
        assert!(matches!(refused, Err(AppError::ActivityRequired)));
        assert!(app.list_tracks().unwrap().is_empty());
    }
}
