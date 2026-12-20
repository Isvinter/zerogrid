//! The folder of recorded flights: listing, loading and deleting IGC files.

use std::io;
use std::path::{Path, PathBuf};

use flight_core::flight_recording::FlightRecording;
use flight_core::flight_times::{self, TimesNote};
use flight_core::flightlog::{self, FlightSummary};
use flight_core::geo::distance_m;
use flight_core::igc::{IgcFile, Record};
use flight_core::terrain::Terrain;
use flight_core::time::UtcDateTime;
use serde::Serialize;

use crate::processor::TrackPoint;

/// One file in the flights folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightEntry {
    pub file_name: String,
    /// `None` if the file could not be read as a flight.
    pub summary: Option<SummaryInfo>,
    /// `false` for a session saved without a detected takeoff (see [`NO_TAKEOFF_MARK`]).
    pub takeoff_detected: bool,
}

pub use flight_core::igc::NO_TAKEOFF_MARK;
/// Start of the names of the hidden files that hold a whole session. They start with a
/// dot, so the flight list and the iOS "Files" app leave them out.
const SESSION_PREFIX: &str = ".session-";
/// A session without takeoff is kept as a flight only if it got this far from its first
/// fix ...
const MOVED_DISTANCE_M: f64 = 200.0;
/// ... or changed its GPS altitude by this much; otherwise the pilot only stood around.
const MOVED_ALTITUDE_M: i32 = 50;

/// [`FlightSummary`] in the form the user interface receives.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SummaryInfo {
    /// Start in UTC as `2026-07-28T10:00:00Z`, or `None` if the file has no date.
    /// JavaScript turns this format directly into local time.
    pub start_utc: Option<String>,
    pub duration_s: u32,
    pub fix_count: usize,
    pub start_altitude_m: i32,
    pub max_altitude_m: i32,
    pub track_length_m: f64,
    pub distance_m: f64,
}

impl From<FlightSummary> for SummaryInfo {
    fn from(summary: FlightSummary) -> Self {
        SummaryInfo {
            start_utc: summary.date.map(|date| {
                format!(
                    "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
                    date.year(),
                    date.month(),
                    date.day(),
                    summary.start.hour(),
                    summary.start.minute(),
                    summary.start.second()
                )
            }),
            duration_s: summary.duration_s,
            fix_count: summary.fix_count,
            start_altitude_m: summary.start_altitude_m,
            max_altitude_m: summary.max_altitude_m,
            track_length_m: summary.track_length_m,
            distance_m: summary.distance_m,
        }
    }
}

/// All flights in `dir`, newest first. A missing folder is an empty list.
pub fn list(dir: &Path) -> io::Result<Vec<FlightEntry>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut flights = Vec::new();
    for entry in entries {
        let file_name = entry?.file_name().to_string_lossy().into_owned();
        if !is_flight_file_name(&file_name) {
            continue;
        }
        let file = read(dir, &file_name).ok();
        let summary = file
            .as_ref()
            .and_then(flightlog::summarize)
            .map(SummaryInfo::from);
        let takeoff_detected = file.as_ref().is_none_or(takeoff_detected);
        flights.push(FlightEntry {
            file_name,
            summary,
            takeoff_detected,
        });
    }
    // File names start with date and time, so sorting by name sorts by time.
    flights.sort_by(|a, b| b.file_name.cmp(&a.file_name));
    Ok(flights)
}

/// The track of one flight, for drawing it on the map.
pub fn track(dir: &Path, file_name: &str) -> io::Result<Vec<TrackPoint>> {
    let file = read(dir, file_name)?;
    Ok(file
        .fixes()
        .map(|fix| TrackPoint {
            latitude_deg: fix.latitude_deg,
            longitude_deg: fix.longitude_deg,
            altitude_m: f64::from(flightlog::display_altitude_m(fix)),
        })
        .collect())
}

/// A flight for the 3D replay: the points from takeoff to landing with time and ground.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayFlight {
    pub points: Vec<ReplayPoint>,
    /// The first point is the detected takeoff (it sits on the ground).
    pub start_grounded: bool,
    /// The recording went on after the landing.
    pub end_grounded: bool,
}

/// One point of a [`ReplayFlight`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayPoint {
    /// Unix milliseconds.
    pub time_ms: i64,
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    /// The altitude Sky shows, as [`track`] gives it.
    pub altitude_m: f64,
    /// The ground below, where the terrain knows it.
    pub ground_m: Option<f64>,
}

/// How much later than the landing the recording must go on to count as "went on".
const END_GROUNDED_MARGIN_MS: i64 = 5000;

/// The points of one flight from takeoff to landing, with time and ground, for the 3D
/// replay. The file is read once, by [`FlightRecording`] (the reader Base uses), so
/// times and takeoff/landing are the same as in Base. That reader drops damaged B
/// records, fixes without a 3D fix (when the file has any 3D fix) and fixes whose time
/// does not increase; [`track`] keeps them. So the points are not matched to `track`
/// by index: the altitude is chosen by the rule of `flightlog::display_altitude_m`
/// (GPS where there are 3D fixes, else pressure), which is the same for every fix the
/// recording keeps.
pub fn replay(dir: &Path, file_name: &str, terrain: &dyn Terrain) -> io::Result<ReplayFlight> {
    let bytes = std::fs::read(checked_path(dir, file_name)?)?;
    let recording = FlightRecording::read(&bytes)
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    let (file, _) = IgcFile::parse_lenient(&bytes);
    let has_3d = file.fixes().any(|fix| fix.fix_3d);

    let times = flight_times::detect(&recording, terrain);
    let last_ms = recording.points[recording.points.len() - 1].time_ms;
    let points = recording
        .points
        .iter()
        .filter(|point| point.time_ms >= times.start_ms && point.time_ms <= times.end_ms)
        .map(|point| ReplayPoint {
            time_ms: point.time_ms,
            latitude_deg: point.latitude_deg,
            longitude_deg: point.longitude_deg,
            altitude_m: f64::from(if has_3d {
                point.gps_altitude_m
            } else {
                point.pressure_altitude_m
            }),
            ground_m: terrain.elevation_m(point.latitude_deg, point.longitude_deg),
        })
        .collect();
    Ok(ReplayFlight {
        points,
        start_grounded: times.note == TimesNote::Detected,
        end_grounded: times.end_ms < last_ms - END_GROUNDED_MARGIN_MS,
    })
}

/// Deletes one flight for good.
pub fn delete(dir: &Path, file_name: &str) -> io::Result<()> {
    std::fs::remove_file(checked_path(dir, file_name)?)
}

/// Name of the hidden file that holds the whole session starting at `start`.
pub fn session_file_name(start: UtcDateTime) -> String {
    format!("{SESSION_PREFIX}{}", flightlog::file_name(start))
}

/// Whether the file was saved without a detected takeoff.
pub fn takeoff_detected(file: &IgcFile) -> bool {
    !file
        .records
        .iter()
        .any(|record| matches!(record, Record::Other(text) if text == NO_TAKEOFF_MARK))
}

/// Whether the track got more than [`MOVED_DISTANCE_M`] from its first fix or changed
/// its GPS altitude by more than [`MOVED_ALTITUDE_M`].
pub fn moved(file: &IgcFile) -> bool {
    let mut fixes = file.fixes();
    let Some(first) = fixes.next() else {
        return false;
    };
    let (mut lowest, mut highest) = (first.gps_altitude_m, first.gps_altitude_m);
    for fix in fixes {
        lowest = lowest.min(fix.gps_altitude_m);
        highest = highest.max(fix.gps_altitude_m);
        let far = distance_m(
            first.latitude_deg,
            first.longitude_deg,
            fix.latitude_deg,
            fix.longitude_deg,
        ) > MOVED_DISTANCE_M;
        if far || highest - lowest > MOVED_ALTITUDE_M {
            return true;
        }
    }
    false
}

/// Saves a session that never took off as a flight marked with [`NO_TAKEOFF_MARK`],
/// then removes the session file. The flight is written completely before the session
/// file goes, so the track is never only in neither. Returns the flight's file name.
pub fn keep_session(dir: &Path, session_path: &Path, mut file: IgcFile) -> io::Result<String> {
    let (start, _) = span(&file)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "session without fixes"))?;
    let first_fix = file
        .records
        .iter()
        .position(|record| matches!(record, Record::Fix(_)))
        .unwrap_or(file.records.len());
    file.records
        .insert(first_fix, Record::Other(NO_TAKEOFF_MARK.to_owned()));
    let path = unused_path(dir, &flightlog::file_name(start));
    write_file(&path, &file)?;
    remove_if_present(session_path)?;
    Ok(path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default())
}

/// Deals with session files left over from a session that did not end with "Stopp"
/// (the app was killed or crashed): a session whose flights are saved is removed; one
/// without flights is kept as a marked flight if it moved, removed if not. A file that
/// cannot be read stays where it is. Returns one note per file for the log.
pub fn recover_sessions(dir: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let names: Vec<String> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    let flight_spans: Vec<(UtcDateTime, UtcDateTime)> = names
        .iter()
        .filter(|name| is_flight_file_name(name))
        .filter_map(|name| read(dir, name).ok())
        .filter_map(|file| span(&file))
        .collect();

    let mut notes = Vec::new();
    for name in names
        .iter()
        .filter(|name| name.starts_with(SESSION_PREFIX) && name.ends_with(".igc"))
    {
        let path = dir.join(name);
        let file = match std::fs::read(&path).map(|bytes| IgcFile::parse_bytes(&bytes)) {
            Ok(Ok(file)) => file,
            Ok(Err(error)) => {
                notes.push(format!("kept unreadable session file {name}: {error}"));
                continue;
            }
            Err(error) => {
                notes.push(format!("kept unreadable session file {name}: {error}"));
                continue;
            }
        };
        let note = match span(&file) {
            None => remove_if_present(&path).map(|()| format!("removed empty session {name}")),
            Some((start, end))
                if flight_spans
                    .iter()
                    .any(|&(first, last)| first <= end && start <= last) =>
            {
                remove_if_present(&path)
                    .map(|()| format!("removed session {name}: its flights are saved"))
            }
            Some(_) if moved(&file) => keep_session(dir, &path, file)
                .map(|flight| format!("saved session {name} without takeoff as {flight}")),
            Some(_) => remove_if_present(&path)
                .map(|()| format!("removed session {name}: no flight, no movement")),
        };
        notes.push(note.unwrap_or_else(|error| format!("session file {name}: {error}")));
    }
    notes
}

/// First and last fix of the file in UTC.
fn span(file: &IgcFile) -> Option<(UtcDateTime, UtcDateTime)> {
    let summary = flightlog::summarize(file)?;
    let start = UtcDateTime::new(summary.date?, summary.start);
    Some((start, start.plus_seconds(u64::from(summary.duration_s))))
}

/// Writes the whole file to a temporary file which then replaces `path`. Whatever
/// happens (crash, battery empty), the file on disk is always complete.
pub(crate) fn write_file(path: &Path, file: &IgcFile) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, file.to_string())?;
    std::fs::rename(&temporary, path)
}

/// `dir/name`, or with `-2`, `-3`, ... before the extension if that file exists, so an
/// existing flight is never overwritten.
pub(crate) fn unused_path(dir: &Path, name: &str) -> PathBuf {
    let first = dir.join(name);
    if !first.exists() {
        return first;
    }
    let stem = name.strip_suffix(".igc").unwrap_or(name);
    (2..)
        .map(|number| dir.join(format!("{stem}-{number}.igc")))
        .find(|path| !path.exists())
        .unwrap_or(first)
}

pub(crate) fn remove_if_present(path: &Path) -> io::Result<()> {
    match std::fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

fn read(dir: &Path, file_name: &str) -> io::Result<IgcFile> {
    let bytes = std::fs::read(checked_path(dir, file_name)?)?;
    IgcFile::parse_bytes(&bytes).map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))
}

/// The file names come from the user interface. Accept only plain names of IGC files,
/// so that a name like `../../something` can never reach a file outside the folder.
pub fn is_flight_file_name(name: &str) -> bool {
    name.ends_with(".igc")
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name.contains("..")
}

fn checked_path(dir: &Path, file_name: &str) -> io::Result<PathBuf> {
    if is_flight_file_name(file_name) {
        Ok(dir.join(file_name))
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "not a flight file name",
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_core::igc::{FlightMeta, IgcFix, Record};
    use flight_core::time::{Date, TimeOfDay};

    fn write_flight(dir: &Path, name: &str, day: u8, fixes: u8) {
        let mut file =
            IgcFile::with_header(Date::new(2026, 7, day).unwrap(), &FlightMeta::default());
        for second in 0..fixes {
            file.records.push(Record::Fix(IgcFix {
                time: TimeOfDay::new(10, 0, second).unwrap(),
                latitude_deg: 47.0 + f64::from(second) * 0.001,
                longitude_deg: 11.0,
                fix_3d: true,
                pressure_altitude_m: 1000,
                gps_altitude_m: 1000 + i32::from(second),
                extension: String::new(),
            }));
        }
        std::fs::write(dir.join(name), file.to_string()).unwrap();
    }

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vario-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn flight_file_names() {
        assert!(is_flight_file_name("2026-11-26-101500.igc"));
        assert!(!is_flight_file_name(".session-2026-11-26-101500.igc"));
        assert!(!is_flight_file_name("../x.igc"));
        assert!(!is_flight_file_name("a/b.igc"));
        assert!(!is_flight_file_name("notes.txt"));
    }

    #[test]
    fn lists_flights_newest_first_and_tolerates_other_files() {
        let dir = test_dir("list");
        write_flight(&dir, "2026-07-27-100000.igc", 27, 5);
        write_flight(&dir, "2026-07-28-100000.igc", 28, 10);
        std::fs::write(dir.join("broken.igc"), "B123\n").unwrap();
        std::fs::write(dir.join("notes.txt"), "not a flight").unwrap();
        std::fs::write(dir.join("2026-07-28-100000.tmp"), "half written").unwrap();

        let flights = list(&dir).unwrap();
        let names: Vec<&str> = flights.iter().map(|f| f.file_name.as_str()).collect();
        assert_eq!(
            names,
            [
                "broken.igc",
                "2026-07-28-100000.igc",
                "2026-07-27-100000.igc"
            ]
        );
        assert_eq!(flights[0].summary, None);
        assert!(flights.iter().all(|flight| flight.takeoff_detected));
        let newest = flights[1].summary.as_ref().unwrap();
        assert_eq!(newest.start_utc.as_deref(), Some("2026-07-28T10:00:00Z"));
        assert_eq!(newest.duration_s, 9);
        assert_eq!(newest.max_altitude_m, 1009);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Writes a hidden session file of `fixes` seconds starting at 10:00:00 on 28 July,
    /// moving `step_m` metres north per second.
    fn write_session(dir: &Path, fixes: u8, step_m: f64) -> PathBuf {
        let mut file =
            IgcFile::with_header(Date::new(2026, 7, 28).unwrap(), &FlightMeta::default());
        for second in 0..fixes {
            file.records.push(Record::Fix(IgcFix {
                time: TimeOfDay::new(10, 0, second).unwrap(),
                latitude_deg: 47.0 + f64::from(second) * step_m / 111_195.0,
                longitude_deg: 11.0,
                fix_3d: true,
                pressure_altitude_m: 1000,
                gps_altitude_m: 1000,
                extension: String::new(),
            }));
        }
        let path = dir.join(".session-2026-07-28-100000.igc");
        std::fs::write(&path, file.to_string()).unwrap();
        path
    }

    #[test]
    fn a_left_over_session_that_moved_becomes_a_marked_flight() {
        let dir = test_dir("recover-moved");
        let session = write_session(&dir, 50, 10.0);
        let notes = recover_sessions(&dir);
        assert_eq!(notes.len(), 1, "{notes:?}");
        assert!(!session.exists());
        let flights = list(&dir).unwrap();
        assert_eq!(flights.len(), 1);
        assert_eq!(flights[0].file_name, "2026-07-28-100000.igc");
        assert!(!flights[0].takeoff_detected);
        assert_eq!(flights[0].summary.as_ref().unwrap().fix_count, 50);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_left_over_session_without_movement_is_removed() {
        let dir = test_dir("recover-still");
        let session = write_session(&dir, 50, 1.0);
        recover_sessions(&dir);
        assert!(!session.exists());
        assert_eq!(list(&dir).unwrap(), Vec::new());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_left_over_session_with_a_saved_flight_is_removed() {
        let dir = test_dir("recover-flight");
        let session = write_session(&dir, 50, 10.0);
        // The flight of this session: 10:00:00 to 10:00:09.
        write_flight(&dir, "2026-07-28-100000.igc", 28, 10);
        recover_sessions(&dir);
        assert!(!session.exists());
        let flights = list(&dir).unwrap();
        assert_eq!(flights.len(), 1);
        assert!(flights[0].takeoff_detected);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_unreadable_session_file_is_left_alone() {
        let dir = test_dir("recover-broken");
        let path = dir.join(".session-2026-07-28-100000.igc");
        std::fs::write(&path, "B123\n").unwrap();
        let notes = recover_sessions(&dir);
        assert!(path.exists());
        assert!(notes[0].starts_with("kept unreadable"), "{notes:?}");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_missing_folder_is_an_empty_list() {
        let dir = std::env::temp_dir().join("vario-does-not-exist");
        assert_eq!(list(&dir).unwrap(), Vec::new());
    }

    #[test]
    fn loads_and_deletes_one_flight() {
        let dir = test_dir("load");
        write_flight(&dir, "2026-07-28-100000.igc", 28, 4);

        let points = track(&dir, "2026-07-28-100000.igc").unwrap();
        assert_eq!(points.len(), 4);
        assert!((points[3].latitude_deg - 47.003).abs() < 1e-5);
        assert!((points[3].altitude_m - 1003.0).abs() < 1e-9);

        delete(&dir, "2026-07-28-100000.igc").unwrap();
        assert_eq!(list(&dir).unwrap(), Vec::new());

        std::fs::remove_dir_all(&dir).unwrap();
    }

    struct FixedGround(Option<f64>);
    impl Terrain for FixedGround {
        fn elevation_m(&self, _lat: f64, _lon: f64) -> Option<f64> {
            self.0
        }
    }

    #[test]
    fn replay_gives_time_and_ground() {
        let dir = test_dir("replay-ground");
        write_flight(&dir, "2026-07-28-100000.igc", 28, 6);

        let flight = replay(&dir, "2026-07-28-100000.igc", &FixedGround(Some(900.0))).unwrap();
        let track = track(&dir, "2026-07-28-100000.igc").unwrap();
        assert!(flight.points.len() >= 2);
        for pair in flight.points.windows(2) {
            assert_eq!(pair[1].time_ms - pair[0].time_ms, 1000);
        }
        // Every fix of this file is kept, so the points match the track by index.
        assert!(flight.points.len() <= track.len());
        for (point, same) in flight.points.iter().zip(&track) {
            assert_eq!(point.ground_m, Some(900.0));
            assert_eq!(point.latitude_deg, same.latitude_deg);
            assert_eq!(point.altitude_m, same.altitude_m);
        }
        // 2026-07-28 10:00:00 UTC.
        assert_eq!(flight.points[0].time_ms, 1_785_232_800_000);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A file of another app (no Sky header): `rest_before` s standing, `flying` s moving
    /// north at about 9 m/s and climbing 1 m/s, then `rest_after` s standing, from 10:00:00
    /// on 28 July.
    fn write_foreign_flight(
        dir: &Path,
        name: &str,
        rest_before: u32,
        flying: u32,
        rest_after: u32,
    ) {
        let mut text = String::from("AXXXOTHER\r\nHFDTE280726\r\n");
        let mut north = 0_u32; // thousandths of a minute
        let mut altitude = 1000_u32;
        for second in 0..rest_before + flying + rest_after {
            let moving = second >= rest_before && second < rest_before + flying;
            if moving {
                north += 5;
                altitude += 1;
            }
            let (h, m, sec) = (10 + second / 3600, second / 60 % 60, second % 60);
            text.push_str(&format!(
                "B{h:02}{m:02}{sec:02}47{:05}N01100000EA{altitude:05}{altitude:05}\r\n",
                north
            ));
        }
        std::fs::write(dir.join(name), text).unwrap();
    }

    #[test]
    fn replay_of_a_detected_flight_is_trimmed_to_takeoff_and_landing() {
        let dir = test_dir("replay-trimmed");
        let name = "2026-07-28-100000.igc";
        write_foreign_flight(&dir, name, 30, 120, 90);

        let flight = replay(&dir, name, &FixedGround(None)).unwrap();
        assert!(flight.start_grounded, "the takeoff was detected");
        assert!(
            flight.end_grounded,
            "the recording went on after the landing"
        );
        let start = 1_785_232_800_000_i64;
        let first = flight.points[0].time_ms - start;
        let last = flight.points[flight.points.len() - 1].time_ms - start;
        // The standing before and after is cut off, the flight in between is kept whole.
        assert!((25_000..=35_000).contains(&first), "takeoff at {first} ms");
        assert!((145_000..=160_000).contains(&last), "landing at {last} ms");
        assert_eq!(flight.points.len() as i64, (last - first) / 1000 + 1);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replay_of_a_recording_that_ends_in_the_air_is_not_grounded_at_the_end() {
        let dir = test_dir("replay-ends-landed");
        let name = "2026-07-28-100000.igc";
        // Moving up to the last fix: no landing, the flight runs to the end of the file.
        write_foreign_flight(&dir, name, 30, 120, 0);

        let flight = replay(&dir, name, &FixedGround(None)).unwrap();
        assert!(flight.start_grounded);
        assert!(!flight.end_grounded);
        assert_eq!(
            flight.points[flight.points.len() - 1].time_ms,
            1_785_232_800_000 + 149_000
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replay_without_terrain_has_no_ground() {
        let dir = test_dir("replay-no-ground");
        write_flight(&dir, "2026-07-28-100000.igc", 28, 6);

        let flight = replay(&dir, "2026-07-28-100000.igc", &FixedGround(None)).unwrap();
        assert!(!flight.points.is_empty());
        assert!(flight.points.iter().all(|p| p.ground_m.is_none()));

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replay_of_a_session_without_takeoff_is_not_grounded_at_the_start() {
        let dir = test_dir("replay-no-takeoff");
        let session = write_session(&dir, 8, 2.0);
        let name = keep_session(
            &dir,
            &session,
            IgcFile::parse_bytes(&std::fs::read(&session).unwrap()).unwrap(),
        )
        .unwrap();

        let flight = replay(&dir, &name, &FixedGround(None)).unwrap();
        assert!(!flight.start_grounded);
        assert_eq!(flight.points.len(), 8);
        assert!(!flight.end_grounded);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replay_keeps_only_the_fixes_the_recording_keeps_and_their_altitude() {
        let dir = test_dir("replay-damaged");
        let mut text = String::new();
        text.push_str("HFDTE280726\r\n");
        text.push_str("B1000004700000N01100000EA0100001000\r\n");
        text.push_str("B100001garbage\r\n");
        // No 3D fix: the recording drops it, as it has 3D fixes elsewhere.
        text.push_str("B1000024700200N01100000EV0100001500\r\n");
        text.push_str("B1000034700300N01100000EA0100001003\r\n");
        std::fs::write(dir.join("2026-07-28-100000.igc"), text).unwrap();

        let flight = replay(&dir, "2026-07-28-100000.igc", &FixedGround(None)).unwrap();
        let altitudes: Vec<f64> = flight.points.iter().map(|p| p.altitude_m).collect();
        assert_eq!(altitudes, vec![1000.0, 1003.0]);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn replay_rejects_a_file_with_one_fix() {
        let dir = test_dir("replay-one-fix");
        write_flight(&dir, "2026-07-28-100000.igc", 28, 1);

        let error = replay(&dir, "2026-07-28-100000.igc", &FixedGround(None)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);

        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_names_that_point_outside_the_folder() {
        let dir = test_dir("names");
        for name in [
            "../secret.igc",
            "a/b.igc",
            "..\\x.igc",
            ".hidden.igc",
            "flight.txt",
            "",
        ] {
            assert!(track(&dir, name).is_err(), "{name:?} must be rejected");
            assert!(delete(&dir, name).is_err(), "{name:?} must be rejected");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
