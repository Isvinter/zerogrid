//! The flight log. A flight is a track of the activity `flight` with fields
//! of its own; its recordings (IGC files) give it its line, or it has none
//! and only what was entered by hand.

pub(crate) mod files;
mod import;
#[cfg(test)]
mod import_tests;
mod logbook;
mod same;

use std::collections::HashMap;

use core_storage::{
    FlightFields, FlightRow, HandTime, RecordingRow, Storage, StorageError, TrackRecord,
};
use core_track::{Activity, TourValues, Track, TrackPoint};
use flight_core::flight_data::FlightData;
use flight_core::flight_times::TimesNote;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{App, AppError};

pub use core_transfer::recording_id;
pub use files::{FLIGHTS_DIR, MAX_IGC_BYTES};
pub use import::{FlightImport, FlightMode};
pub(crate) use import::{
    apply_recording, create_flight, data_of, import_flight_in, read_flight, read_original,
};
pub use logbook::{FlightChange, StartValue};
pub(crate) use logbook::{day_of, edited, start_value};
pub(crate) use same::{next_readable, settled, without_recording};

/// The id of the flight a recording gets when it becomes a flight of its own.
pub fn flight_id_of(recording: Uuid) -> Uuid {
    let mut input = b"zerogrid flight\0".to_vec();
    input.extend_from_slice(recording.as_bytes());
    recording_id(&crate::transfer::wire::sha256(&input))
}

/// The id of the section a flight gets with its track, the same on every
/// device that gives it one, so that its photos and notes name it everywhere.
pub(crate) fn section_id_of(flight: Uuid) -> Uuid {
    let mut input = b"zerogrid flight section\0".to_vec();
    input.extend_from_slice(flight.as_bytes());
    recording_id(&crate::transfer::wire::sha256(&input))
}

/// What a flight stores as its values: flights have no statistics and no
/// section values that mean anything.
pub(crate) fn flight_values() -> TourValues {
    TourValues::empty()
}

/// A flight in the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlightEntry {
    pub id: Uuid,
    /// Whether it counts; not if the recording may be no flight at all.
    pub confirmed: bool,
    pub has_track: bool,
    pub start_ms: Option<i64>,
    /// `YYYY-MM-DD` as entered by hand; `None` with a track.
    pub date: Option<String>,
    pub duration_s: Option<u32>,
    pub takeoff_site: Option<String>,
}

/// Asks whether a recording is of a flight that is there already.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FlightQuestion {
    pub recording: Uuid,
    pub label: String,
    pub start_ms: i64,
    pub end_ms: i64,
    pub flight: Uuid,
}

/// Everything the list of tours and flights shows, read at the same moment.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ToursOverview {
    /// As from [`App::list_tracks`], flights included; see
    /// [`App::tours_overview`] for damaged ones.
    pub tracks: Vec<TrackRecord>,
    /// The activities of the sections of each track, rests left out.
    pub activities: HashMap<Uuid, Vec<Activity>>,
    pub flights: Vec<FlightEntry>,
    pub questions: Vec<FlightQuestion>,
    pub start_value: StartValue,
}

/// A recording of a flight.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingInfo {
    pub id: Uuid,
    /// The device, else the name of the file.
    pub label: String,
    /// Whether the flight has its track from it.
    pub active: bool,
    /// Takeoff and landing.
    pub start_ms: i64,
    pub end_ms: i64,
    /// First and last point of the file.
    pub first_ms: i64,
    pub last_ms: i64,
    /// Whether the pilot set takeoff and landing.
    pub corrected: bool,
    pub note: TimesNote,
    /// Damaged lines of the file.
    pub damaged: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FlightProfilePoint {
    pub time_ms: i64,
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
}

/// What a flight has beyond other tracks.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FlightDetail {
    pub entry: FlightEntry,
    pub by_hand: bool,
    /// As entered; with a track it counts only once that is gone.
    pub hand: Option<HandTime>,
    pub fields: FlightFields,
    pub recordings: Vec<RecordingInfo>,
    pub data: Option<FlightData>,
    /// The stored points that have a time.
    pub profile: Vec<FlightProfilePoint>,
    /// The server's state of the flight still waits for recordings to arrive.
    pub pending: bool,
}

impl App {
    /// The tours and flights with all that the list shows. Damaged ones show
    /// what can be read of them; they and questions about them are only left
    /// out if too little can. A damaged starting value is the default.
    pub fn tours_overview(&self) -> Result<ToursOverview, AppError> {
        let mut inner = self.shared.inner();
        let start_value = match start_value(&mut inner.storage) {
            Err(e) if e.is_damage() => StartValue::default(),
            read => read?,
        };
        let storage = &inner.storage;
        let tracks = storage.readable_tracks()?;
        let recordings = storage.readable_recordings()?;
        let rows = storage.readable_flights()?;
        let rows: HashMap<Uuid, &FlightRow> = rows.iter().map(|f| (f.track_id, f)).collect();
        let flights = tracks
            .iter()
            .filter(|track| track.activity == Activity::Flight)
            .map(|track| {
                let row = rows.get(&track.id).copied();
                row.and_then(|row| entry(row, &recordings).ok())
                    .unwrap_or_else(|| damaged_entry(track, row))
            })
            .collect();
        let questions = recordings
            .iter()
            .filter_map(question)
            .filter(|question| tracks.iter().any(|track| track.id == question.flight))
            .collect();
        Ok(ToursOverview {
            activities: storage.track_activities()?,
            flights,
            questions,
            start_value,
            tracks,
        })
    }
}

/// The points of a flight's profile: those with a time, in track order. The
/// profile and the ground below it are both taken from here, so their
/// indices always agree.
pub(crate) fn profile_points(track: &Track) -> impl Iterator<Item = &TrackPoint> {
    track
        .segments
        .iter()
        .flat_map(|s| &s.points)
        .filter(|point| point.time_ms.is_some())
}

/// What a flight has beyond its track; `None` for a tour.
pub(crate) fn flight_detail(
    storage: &Storage,
    id: Uuid,
    track: &Track,
) -> Result<Option<FlightDetail>, AppError> {
    if track.activity != Some(Activity::Flight) {
        return Ok(None);
    }
    let Some(flight) = storage.flight(id)? else {
        return Ok(None);
    };
    let recordings = storage.recordings_of(id)?;
    let data = flight.data_json.as_deref().map(serde_json::from_str);
    let data = data
        .transpose()
        .map_err(|e| StorageError::Corrupt(format!("data of flight {id}: {e}")))?;
    Ok(Some(FlightDetail {
        entry: entry(&flight, &recordings)?,
        recordings: recordings
            .iter()
            .map(|recording| recording_info(recording, flight.active))
            .collect::<Result<_, _>>()?,
        data,
        profile: profile_points(track)
            .filter_map(|point| {
                Some(FlightProfilePoint {
                    time_ms: point.time_ms?,
                    lat: point.lat,
                    lon: point.lon,
                    ele: point.ele,
                })
            })
            .collect(),
        by_hand: flight.by_hand,
        hand: flight.hand,
        fields: flight.fields,
        pending: storage.flights_pending()?.contains(&id),
    }))
}

/// Begin and duration come from the active recording, which must be among
/// `recordings`; without one all times are those entered by hand.
pub(crate) fn entry(
    flight: &FlightRow,
    recordings: &[RecordingRow],
) -> Result<FlightEntry, StorageError> {
    let id = flight.track_id;
    let hand = flight.hand.as_ref();
    let (start_ms, duration_s, date) = match recorded_span(flight, recordings)? {
        Some((start_ms, end_ms)) => (Some(start_ms), duration_s(start_ms, end_ms), None),
        None => (
            hand.and_then(|h| h.start_ms),
            hand.and_then(|h| h.duration_s),
            hand.map(|h| h.date.clone()),
        ),
    };
    Ok(FlightEntry {
        id,
        confirmed: flight.confirmed,
        has_track: flight.active.is_some(),
        start_ms,
        date,
        duration_s,
        takeoff_site: flight.fields.takeoff_site.clone(),
    })
}

/// Takeoff and landing from the active recording, if there is one.
fn recorded_span(
    flight: &FlightRow,
    recordings: &[RecordingRow],
) -> Result<Option<(i64, i64)>, StorageError> {
    let (id, Some(active)) = (flight.track_id, flight.active) else {
        return Ok(None);
    };
    let (start_ms, end_ms) = recordings
        .iter()
        .find(|r| r.id == active && r.flight == Some(id))
        .ok_or_else(|| StorageError::Corrupt(format!("flight {id} lacks its recording")))?
        .times();
    duration_s(start_ms, end_ms)
        .ok_or_else(|| StorageError::Corrupt(format!("times of recording {active}")))?;
    Ok(Some((start_ms, end_ms)))
}

/// Begin and end as in [`entry`], to the millisecond, if both are known.
fn flight_span(flight: &FlightRow, recordings: &[RecordingRow]) -> Option<(i64, i64)> {
    let recorded = recorded_span(flight, recordings).ok()?;
    recorded.or_else(|| {
        let hand = flight.hand.as_ref()?;
        let (start_ms, duration_s) = (hand.start_ms?, hand.duration_s?);
        let end_ms = start_ms.checked_add(i64::from(duration_s) * 1000)?;
        Some((start_ms, end_ms))
    })
}

/// A flight whose recording or row (then `flight` is `None`) cannot be read,
/// with the times of its stored points. It counts unless its row says otherwise.
fn damaged_entry(track: &TrackRecord, flight: Option<&FlightRow>) -> FlightEntry {
    let start_ms = track.started_at_ms;
    FlightEntry {
        id: track.id,
        confirmed: flight.is_none_or(|f| f.confirmed),
        has_track: start_ms.is_some(),
        start_ms,
        date: None,
        duration_s: start_ms
            .zip(track.ended_at_ms)
            .and_then(|(start_ms, end_ms)| duration_s(start_ms, end_ms)),
        takeoff_site: flight.and_then(|f| f.fields.takeoff_site.clone()),
    }
}

/// `None` if the end lies before the start, or far beyond any flight.
fn duration_s(start_ms: i64, end_ms: i64) -> Option<u32> {
    let ms = end_ms.checked_sub(start_ms).filter(|ms| *ms >= 0)?;
    u32::try_from(ms / 1000).ok()
}

fn question(recording: &RecordingRow) -> Option<FlightQuestion> {
    let flight = recording.asked.filter(|_| recording.waiting)?;
    let (start_ms, end_ms) = recording.times();
    Some(FlightQuestion {
        recording: recording.id,
        label: label(recording),
        start_ms,
        end_ms,
        flight,
    })
}

fn recording_info(
    recording: &RecordingRow,
    active: Option<Uuid>,
) -> Result<RecordingInfo, StorageError> {
    let (start_ms, end_ms) = recording.times();
    let note = serde_json::from_value(recording.note.as_str().into())
        .map_err(|e| StorageError::Corrupt(format!("note of recording {}: {e}", recording.id)))?;
    Ok(RecordingInfo {
        id: recording.id,
        label: label(recording),
        active: active == Some(recording.id),
        start_ms,
        end_ms,
        first_ms: recording.first_ms,
        last_ms: recording.last_ms,
        corrected: recording.corrected.is_some(),
        note,
        damaged: recording.damaged,
    })
}

fn label(recording: &RecordingRow) -> String {
    [recording.device.as_deref(), Some(&recording.file_name)]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|name| !name.is_empty())
        .unwrap_or("IGC")
        .to_owned()
}

impl App {
    /// The ground elevation below each point of the flight's profile
    /// ([`FlightDetail::profile`]), same points and order, from the enabled
    /// regions; `None` where they have no data or a tile cannot be read.
    /// Empty for a tour.
    pub fn flight_ground(&self, id: Uuid) -> Result<Vec<Option<f64>>, AppError> {
        let track = {
            let inner = self.shared.inner();
            let track = inner.storage.load_track(id)?;
            if flight_detail_exists(&inner.storage, id, &track)? {
                track
            } else {
                return Ok(Vec::new());
            }
        };
        let store = self.shared.maps.store();
        Ok(profile_points(&track)
            .map(|point| {
                let ground = store.elevation(point.lat, point.lon).ok()?;
                ground.map(f64::from)
            })
            .collect())
    }
}

/// Whether the track is a flight with a row of its own, as for
/// [`flight_detail`].
fn flight_detail_exists(storage: &Storage, id: Uuid, track: &Track) -> Result<bool, AppError> {
    Ok(track.activity == Some(Activity::Flight) && storage.flight(id)?.is_some())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;

    use core_storage::Launch;
    use core_track::{Segment, TrackPoint};
    use serde_json::json;

    use super::*;

    /// Takeoff; the recordings begin 10 s before and end 10 s after the flight.
    const T0: i64 = 1_800_000_000_000;
    const END: i64 = T0 + 600_500;

    struct Quiet;

    impl crate::AppListener for Quiet {
        fn on_position(&self, _: &core_location::Fix) {}
        fn on_recording(&self, _: &crate::RecordingStatus) {}
        fn on_source_status(&self, _: &core_location::SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    fn open(name: &str) -> (App, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("core-app-flights-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
        (app, dir)
    }

    /// Changes the database behind the back of the app.
    fn damage(dir: &std::path::Path, sql: &str, id: Uuid) {
        let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
        assert_eq!(raw.execute(sql, [id]).unwrap(), 1, "{sql}");
    }

    fn hand() -> HandTime {
        HandTime {
            date: "2026-11-08".into(),
            start_ms: None,
            duration_s: Some(60),
        }
    }

    fn point(time_ms: Option<i64>, ele: Option<f64>) -> TrackPoint {
        TrackPoint {
            time_ms,
            ele,
            ..TrackPoint::new(45.5, -20.0)
        }
    }

    fn recording(n: u128, flight: Option<Uuid>) -> RecordingRow {
        RecordingRow {
            id: Uuid::from_u128(n),
            sha256: [n as u8; 32],
            flight,
            waiting: false,
            asked: None,
            deleted: false,
            file_name: format!("{n}.igc"),
            device: None,
            pilot: None,
            glider: None,
            damaged: 0,
            first_ms: T0 - 10_000,
            last_ms: END + 10_000,
            detected_start_ms: T0,
            detected_end_ms: END,
            note: "detected".into(),
            corrected: None,
            seq: 0,
        }
    }

    /// A flight with a line and recording `n`, as an import leaves it.
    fn recorded(app: &App, n: u128, change: impl FnOnce(&mut FlightRow)) -> Uuid {
        let storage = &mut app.shared.inner().storage;
        let points = vec![
            point(Some(T0), Some(1500.0)),
            point(None, None),
            point(Some(END), None),
        ];
        let track = Track {
            segments: vec![Segment {
                points,
                ..Segment::default()
            }],
            ..Track::default()
        };
        let stats = flight_values();
        let id = storage
            .import_track(&track, Activity::Flight, &stats, T0)
            .unwrap();
        storage.add_recording(&recording(n, Some(id))).unwrap();
        let mut row = FlightRow {
            track_id: id,
            by_hand: false,
            confirmed: true,
            hand: None,
            fields: FlightFields::default(),
            active: Some(Uuid::from_u128(n)),
            data_json: None,
            edited_at: 1,
        };
        change(&mut row);
        storage.put_flight(&row).unwrap();
        id
    }

    fn flight(app: &App, id: Uuid) -> FlightDetail {
        app.track_detail(id).unwrap().flight.unwrap()
    }

    fn assert_corrupt<T: std::fmt::Debug>(result: Result<T, AppError>, what: &str) {
        let corrupt = matches!(result, Err(AppError::Storage(StorageError::Corrupt(_))));
        assert!(corrupt, "{what}: {result:?}");
    }

    #[test]
    fn details_come_from_the_stored_rows() {
        let (app, dir) = open("details");
        let data = FlightData {
            start_ms: T0,
            end_ms: END,
            duration_s: 600.5,
            altitude_source: None,
            start_altitude_m: None,
            end_altitude_m: None,
            max_altitude_m: None,
            distance_m: 0.1,
            straight_distance_m: 0.0,
            avg_speed_mps: 0.2,
            climb_source: None,
            max_climb_mps: None,
            min_climb_mps: None,
        };
        let id = recorded(&app, 1, |row| {
            row.by_hand = true;
            row.hand = Some(hand());
            row.fields.takeoff_site = Some("Sonnenkopf".into());
            row.data_json = Some(serde_json::to_string(&data).unwrap());
        });
        let second = RecordingRow {
            device: Some("Vario".into()),
            note: "several_takeoffs".into(),
            corrected: Some((T0 + 1000, T0 + 2000)),
            damaged: 3,
            ..recording(2, Some(id))
        };
        let nameless = RecordingRow {
            device: Some(" ".into()),
            file_name: String::new(),
            ..recording(3, Some(id))
        };
        for row in [&second, &nameless, &recording(4, None)] {
            app.shared.inner().storage.add_recording(row).unwrap();
        }

        let expected = FlightEntry {
            id,
            confirmed: true,
            has_track: true,
            start_ms: Some(T0),
            date: None,
            duration_s: Some(600),
            takeoff_site: Some("Sonnenkopf".into()),
        };
        let detail = flight(&app, id);
        assert_eq!(detail.entry, expected);
        assert_eq!(detail.data, Some(data));
        let profile = [(T0, Some(1500.0)), (END, None)].map(|(time_ms, ele)| FlightProfilePoint {
            time_ms,
            lat: 45.5,
            lon: -20.0,
            ele,
        });
        assert_eq!(detail.profile, profile);
        let first = RecordingInfo {
            id: Uuid::from_u128(1),
            label: "1.igc".into(),
            active: true,
            start_ms: T0,
            end_ms: END,
            first_ms: T0 - 10_000,
            last_ms: END + 10_000,
            corrected: false,
            note: TimesNote::Detected,
            damaged: 0,
        };
        let second = RecordingInfo {
            id: Uuid::from_u128(2),
            label: "Vario".into(),
            active: false,
            start_ms: T0 + 1000,
            end_ms: T0 + 2000,
            corrected: true,
            note: TimesNote::SeveralTakeoffs,
            damaged: 3,
            ..first.clone()
        };
        let third = RecordingInfo {
            id: Uuid::from_u128(3),
            label: "IGC".into(),
            active: false,
            ..first.clone()
        };
        assert_eq!(detail.recordings, [first, second, third]);

        // What is entered by hand is stored, but the recording still counts.
        let later = HandTime {
            date: "2026-11-09".into(),
            ..hand()
        };
        app.change_flight(id, FlightChange::Hand(later.clone()))
            .unwrap();
        let detail = flight(&app, id);
        assert_eq!((detail.hand, detail.entry), (Some(later), expected));
        let overview = app.tours_overview().unwrap();
        assert_eq!(overview.flights, [flight(&app, id).entry]);

        // Without one that was entered by hand, there is nothing to change.
        let imported = recorded(&app, 5, |_| {});
        let error = app.change_flight(imported, FlightChange::Hand(hand()));
        assert_eq!(error.unwrap_err().code(), "flight_invalid");
        assert_eq!(flight(&app, imported).hand, None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unconfirmed_flights_cannot_be_changed() {
        let (app, dir) = open("unconfirmed");
        let id = recorded(&app, 1, |row| {
            row.by_hand = true;
            row.confirmed = false;
        });
        let before = app.track_detail(id).unwrap();
        let row = || app.shared.inner().storage.flight(id).unwrap();
        let row_before = row();
        let changes = [
            FlightChange::Pilot("Alex".into()),
            FlightChange::Launch(None),
            FlightChange::Hand(hand()),
        ];
        for change in changes {
            let error = app.change_flight(id, change).unwrap_err();
            assert_eq!(error.code(), "flight_invalid");
        }
        let error = app.rename_track(id, "Neu").unwrap_err();
        assert_eq!(error.code(), "flight_invalid");
        assert_eq!(app.track_detail(id).unwrap(), before);
        assert_eq!(row(), row_before);

        let entries = app.tours_overview().unwrap().flights;
        assert_eq!(entries, [before.flight.unwrap().entry]);
        assert!(!entries[0].confirmed);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn questions_are_those_asked() {
        let (app, dir) = open("questions");
        let id = app.add_flight(hand()).unwrap();
        let asked = RecordingRow {
            waiting: true,
            asked: Some(id),
            device: Some("Vario".into()),
            corrected: Some((T0 + 1000, T0 + 2000)),
            ..recording(1, None)
        };
        let waiting = RecordingRow {
            waiting: true,
            ..recording(2, None)
        };
        let answered = RecordingRow {
            waiting: false,
            asked: Some(id),
            ..recording(3, Some(id))
        };
        for row in [&asked, &waiting, &answered] {
            app.shared.inner().storage.add_recording(row).unwrap();
        }
        let overview = app.tours_overview().unwrap();
        let expected = FlightQuestion {
            recording: asked.id,
            label: "Vario".into(),
            start_ms: T0 + 1000,
            end_ms: T0 + 2000,
            flight: id,
        };
        assert_eq!(overview.questions, [expected]);
        assert_eq!((overview.tracks.len(), overview.flights.len()), (1, 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_flight_spares_the_others() {
        let (app, dir) = open("damaged");
        let site = |row: &mut FlightRow| row.fields.takeoff_site = Some("Sonnenkopf".into());
        let good = flight(&app, recorded(&app, 100, site)).entry;
        let update_row = |set| format!("UPDATE flights SET {set} WHERE track_id = ?1");
        let update = |set| format!("UPDATE flight_recordings SET {set} WHERE track_id = ?1");
        // What is wrong, and whether the row with the site can still be read.
        let cases = [
            (update_row("data_json = '{'"), true),
            (update("note = 'nonsense'"), true),
            (update("note = ''"), true),
            (update_row("launch = 'glide'"), false),
            (
                update_row("active = x'000102030405060708090a0b0c0d0e0f'"),
                true,
            ),
            (update("start_ms = 5"), true),
            (update("deleted = 1"), true),
            (update("start_ms = 5, end_ms = 4"), true),
            (
                update("start_ms = -9223372036854775807, end_ms = 9223372036854775807"),
                true,
            ),
        ];
        for (n, (sql, has_site)) in (1..).zip(cases) {
            let id = recorded(&app, n, site);
            damage(&dir, &sql, id);
            assert_corrupt(app.track_detail(id), &sql);
            let entries = app.tours_overview().unwrap().flights;
            let expected = FlightEntry {
                id,
                takeoff_site: good.takeoff_site.clone().filter(|_| has_site),
                ..good.clone()
            };
            assert_eq!(entries.len(), 2, "{sql}");
            assert!(entries.contains(&good), "{sql}");
            assert!(entries.contains(&expected), "{sql}: {entries:?}");
            // Others can still be opened and changed, and it can be deleted.
            assert_eq!(flight(&app, good.id).entry, good);
            app.rename_track(good.id, "Gut").unwrap();
            app.delete_track(id).unwrap();
        }

        // Without its row and without a track, only that it exists is left.
        let id = app.add_flight(hand()).unwrap();
        damage(&dir, "DELETE FROM flights WHERE track_id = ?1", id);
        assert_eq!(app.track_detail(id).unwrap().flight, None);
        let expected = FlightEntry {
            id,
            confirmed: true,
            has_track: false,
            start_ms: None,
            date: None,
            duration_s: None,
            takeoff_site: None,
        };
        assert!(app.tours_overview().unwrap().flights.contains(&expected));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_track_of_a_flight_spares_the_others() {
        const TOUR: &str = r#"<gpx><trk><type>hike</type><trkseg><trkpt lat="45.5" lon="-20"/></trkseg></trk></gpx>"#;
        let (app, dir) = open("damaged-track");
        let tour = app.import_gpx(TOUR, None).unwrap().remove(0).id;
        let good = recorded(&app, 1, |_| {});
        let bad = recorded(&app, 2, |_| {});
        for (n, flight) in [(3, good), (4, bad)] {
            let asking = RecordingRow {
                waiting: true,
                asked: Some(flight),
                ..recording(n, None)
            };
            app.shared.inner().storage.add_recording(&asking).unwrap();
        }
        let before = app.tours_overview().unwrap();
        assert_eq!(before.tracks, app.list_tracks().unwrap());
        assert_eq!((before.tracks.len(), before.flights.len()), (3, 2));
        assert_eq!(before.questions.len(), 2);

        // Without its statistics, the flight is still there.
        for value in ["'{'", "CAST(x'ff' AS TEXT)"] {
            let sql = format!("UPDATE tracks SET stats_json = {value} WHERE id = ?1");
            damage(&dir, &sql, bad);
            let mut expected = before.clone();
            for track in expected.tracks.iter_mut().filter(|t| t.id == bad) {
                track.stats = None;
            }
            assert_eq!(app.tours_overview().unwrap(), expected, "{value}");
            assert!(app.list_tracks().is_err(), "{value}");
        }
        let section = "UPDATE track_segments SET activity = CAST(x'ff' AS TEXT)
             WHERE track_id = ?1";
        damage(&dir, section, bad);
        let activities = app.tours_overview().unwrap().activities;
        assert_eq!(activities, before.activities);

        // Without its activity, only it is left out, and the question about it.
        for value in ["'glide'", "CAST(x'ff' AS TEXT)"] {
            let sql = format!("UPDATE tracks SET activity = {value} WHERE id = ?1");
            damage(&dir, &sql, bad);
            let mut expected = before.clone();
            expected.tracks.retain(|track| track.id != bad);
            expected.activities.remove(&bad);
            expected.flights.retain(|flight| flight.id != bad);
            expected.questions.retain(|question| question.flight != bad);
            assert_eq!(app.tours_overview().unwrap(), expected, "{value}");
            assert!(expected.activities.contains_key(&tour));
            assert_eq!(expected.flights[0].id, good);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_damaged_starting_value_leaves_the_list_usable() {
        let (app, dir) = open("start-value");
        let id = app.add_flight(hand()).unwrap();
        let value = StartValue {
            flights: 3,
            minutes: None,
        };
        let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
        for bad in [
            "''",
            "'{'",
            r#"'{"flights":-1,"minutes":null}'"#,
            "CAST(x'ff' AS TEXT)",
        ] {
            app.set_start_value(value).unwrap();
            let sql = format!("UPDATE settings SET value = {bad} WHERE key = 'flight_start_value'");
            assert_eq!(raw.execute(&sql, []).unwrap(), 1);
            let overview = app.tours_overview().unwrap();
            assert_eq!(overview.start_value, StartValue::default(), "{bad}");
            assert_eq!(overview.flights, [flight(&app, id).entry], "{bad}");
            app.set_start_value(value).unwrap();
            assert_eq!(app.tours_overview().unwrap().start_value, value, "{bad}");
        }
        // Trouble with the database itself is no damaged value.
        raw.execute_batch("ALTER TABLE settings RENAME TO gone")
            .unwrap();
        assert_eq!(app.tours_overview().unwrap_err().code(), "storage");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn damaged_flights_do_not_block_new_ones() {
        let (app, dir) = open("new-flights");
        let pilot = |name: &'static str, edited_at| {
            move |row: &mut FlightRow| {
                row.fields.pilot = Some(name.into());
                row.edited_at = edited_at;
            }
        };
        let future = crate::app::now_ms() + 86_400_000;
        let good = recorded(&app, 1, pilot("A", 1));
        let bad = recorded(&app, 2, pilot("B", future));
        let set = "UPDATE flights SET launch = 'glide' WHERE track_id = ?1";
        damage(&dir, set, bad);
        let first = app.add_flight(hand()).unwrap();
        assert_eq!(flight(&app, first).fields.pilot.as_deref(), Some("A"));

        // Without any that can be read, only what the file says is left.
        damage(&dir, set, good);
        damage(&dir, set, first);
        let prefilled = |pilot| {
            let storage = &app.shared.inner().storage;
            logbook::prefilled(storage, pilot, None)
        };
        let expected = FlightFields {
            pilot: Some("Pia".into()),
            ..FlightFields::default()
        };
        assert_eq!(prefilled(Some("Pia")).unwrap(), expected);
        let second = app.add_flight(hand()).unwrap();
        assert_eq!(flight(&app, second).fields, FlightFields::default());

        // Only a table that is not strict can have such a time.
        let raw = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
        raw.execute_batch(
            "CREATE TABLE loose AS SELECT * FROM flights; DROP TABLE flights;
             ALTER TABLE loose RENAME TO flights;",
        )
        .unwrap();
        let set = "UPDATE flights SET edited_at = 'later' WHERE track_id = ?1";
        damage(&dir, set, bad);
        let third = app.add_flight(hand()).unwrap();
        assert_eq!(flight(&app, third).fields, FlightFields::default());

        // Trouble with the database itself is no damaged row.
        raw.execute_batch("ALTER TABLE flights RENAME TO gone")
            .unwrap();
        assert!(prefilled(None).is_err());
        let tracks = app.list_tracks().unwrap().len();
        assert_eq!(app.add_flight(hand()).unwrap_err().code(), "storage");
        assert_eq!(app.list_tracks().unwrap().len(), tracks);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Also if its row cannot be read.
    #[test]
    fn flights_have_no_package() {
        let (app, dir) = open("package");
        let ids = [1, 2].map(|n| recorded(&app, n, |_| {}));
        let set = "UPDATE flights SET launch = 'glide' WHERE track_id = ?1";
        damage(&dir, set, ids[1]);
        for id in ids {
            let error = app.export_tour(id, &dir.join("tour.zip"), 0).unwrap_err();
            assert_eq!(error.code(), "flight_activity");
        }
        let packages = std::fs::read_dir(&dir).unwrap().filter(|entry| {
            let name = entry.as_ref().unwrap().file_name();
            name.to_string_lossy().starts_with("tour.zip")
        });
        assert_eq!(packages.count(), 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn later_edits_win_whatever_the_clock_says() {
        let (app, dir) = open("edits");
        let future = crate::app::now_ms() + 86_400_000;
        let a = recorded(&app, 1, |row| {
            row.edited_at = future;
            row.fields.pilot = Some("A".into());
        });
        let b = app.add_flight(hand()).unwrap();
        let edited = |id| {
            let row = app.shared.inner().storage.flight(id).unwrap();
            row.unwrap().edited_at
        };
        assert_eq!(edited(b), future + 1);
        for (n, id) in (2..).zip([a, b, a]) {
            app.change_flight(id, FlightChange::Glider(format!("{n}")))
                .unwrap();
            assert_eq!(edited(id), future + n);
        }
        app.rename_track(b, "B").unwrap();
        assert_eq!(edited(b), future + 5);

        // The file comes first, unless it names nobody; never for the launch.
        let change = FlightChange::Launch(Some(Launch::Winch));
        app.change_flight(b, change).unwrap();
        let prefilled = |pilot, glider| {
            let storage = &app.shared.inner().storage;
            logbook::prefilled(storage, pilot, glider).unwrap()
        };
        let expected = FlightFields {
            pilot: Some("Pia".into()),
            glider: Some("3".into()),
            launch: Some(Launch::Winch),
            takeoff_site: None,
            landing_site: None,
        };
        assert_eq!(prefilled(Some(" Pia "), Some(" ")), expected);
        let expected = FlightFields {
            pilot: Some("A".into()),
            glider: Some("Schirm".into()),
            ..expected
        };
        assert_eq!(prefilled(None, Some("Schirm")), expected);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn changes_are_named_by_their_field() {
        let cases = [
            (
                json!({"field": "takeoff_site", "value": "Sonnenkopf"}),
                FlightChange::TakeoffSite("Sonnenkopf".into()),
            ),
            (
                json!({"field": "launch", "value": null}),
                FlightChange::Launch(None),
            ),
            (
                json!({"field": "launch", "value": {"kind": "other", "text": "Seil"}}),
                FlightChange::Launch(Some(Launch::Other("Seil".into()))),
            ),
            (
                json!({"field": "hand", "value":
                    {"date": "2026-11-08", "start_ms": null, "duration_s": 60}}),
                FlightChange::Hand(hand()),
            ),
        ];
        for (json, change) in cases {
            assert_eq!(serde_json::to_value(&change).unwrap(), json);
            let read: FlightChange = serde_json::from_value(json).unwrap();
            assert_eq!(read, change);
        }
    }
}
