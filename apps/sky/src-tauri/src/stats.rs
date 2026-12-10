//! The flight statistics of Sky: the facts of every recorded flight file on the
//! device, fed to `core-stats`.
//!
//! The statistics are of the device, not of an account: every readable IGC file in the
//! flights folder counts, if it has a detected takeoff. Two recordings that overlap in
//! time are one flight, so the longer counts. The facts of a file are kept while its
//! name, size and modification time stay the same, so the page does not read every file
//! on every visit.

use std::collections::{HashMap, HashSet};
use std::io;
use std::path::Path;
use std::sync::Mutex;
use std::time::SystemTime;

use core_stats::{Before, FlightBar, FlightInput, FlightRecordKind, FlightSums, Milestone, Query};
use flight_core::flight_data::flight_data;
use flight_core::flight_recording::FlightRecording;
use flight_core::flight_times::{TimesNote, detect};
use flight_core::terrain::NoTerrain;
use serde::Serialize;
use tauri::{AppHandle, State};
use uuid::Uuid;
use vario_engine::flights::is_flight_file_name;

use crate::flights_dir;

/// What the statistics need of one recording.
#[derive(Debug, Clone, PartialEq)]
pub struct Facts {
    pub start_ms: i64,
    pub end_ms: i64,
    pub duration_s: u32,
    pub max_altitude_m: Option<i32>,
    pub path_m: f64,
    pub max_climb_mps: Option<f64>,
    pub min_climb_mps: Option<f64>,
}

/// `None`: not readable as a flight, marked as a session without takeoff, or fewer than
/// two points between takeoff and landing.
///
/// The times come from the detection without terrain (as Base does it on import), so
/// the values do not depend on the installed maps.
pub fn facts_of(bytes: &[u8]) -> Option<Facts> {
    let recording = FlightRecording::read(bytes).ok()?;
    let times = detect(&recording, &NoTerrain);
    if times.note == TimesNote::MarkedNoTakeoff {
        return None;
    }
    let data = flight_data(&recording, times.start_ms, times.end_ms)?;
    Some(Facts {
        start_ms: times.start_ms,
        end_ms: times.end_ms,
        duration_s: ((times.end_ms - times.start_ms) / 1000).try_into().ok()?,
        max_altitude_m: data.max_altitude_m,
        path_m: data.distance_m,
        max_climb_mps: data.max_climb_mps,
        min_climb_mps: data.min_climb_mps,
    })
}

/// Drops every recording that overlaps a longer one; the result is sorted by start.
///
/// The longest recording is chosen first, then the longest that overlaps none of the
/// chosen ones, and so on. Ties go to the earlier start, then the smaller name, so the
/// order of the folder does not matter.
pub fn counted(mut files: Vec<(String, Facts)>) -> Vec<(String, Facts)> {
    files.sort_by(|(a_name, a), (b_name, b)| {
        b.duration_s
            .cmp(&a.duration_s)
            .then(a.start_ms.cmp(&b.start_ms))
            .then(a_name.cmp(b_name))
    });
    let mut chosen: Vec<(String, Facts)> = Vec::new();
    for (name, facts) in files {
        let overlaps = chosen
            .iter()
            .any(|(_, other)| facts.start_ms < other.end_ms && other.start_ms < facts.end_ms);
        if !overlaps {
            chosen.push((name, facts));
        }
    }
    chosen.sort_by(|(a_name, a), (b_name, b)| a.start_ms.cmp(&b.start_ms).then(a_name.cmp(b_name)));
    chosen
}

/// Size, modification time and facts of one file.
type Kept = (u64, SystemTime, Option<Facts>);

/// Facts per file, kept while name, size and modification time stay the same. A file
/// that does not count is kept as `None`.
#[derive(Default)]
pub struct Cache {
    files: Mutex<HashMap<String, Kept>>,
    /// How many files were read, for the tests.
    #[cfg(test)]
    reads: std::sync::atomic::AtomicUsize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkyRecord {
    pub kind: FlightRecordKind,
    pub value: f64,
    pub file_name: String,
    pub start_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SkyStatistics {
    pub sums: FlightSums,
    pub previous: Option<FlightSums>,
    pub bars: Vec<FlightBar>,
    pub records: Vec<SkyRecord>,
    pub milestones: Vec<Milestone>,
    /// Takeoff of the first counted flight, for the bars of "Gesamt".
    pub first_flight_ms: Option<i64>,
}

/// The facts of every flight file in `dir`, read only where the file changed. Files
/// that are gone are forgotten; a file that cannot be read is left out and not kept.
fn all_facts(dir: &Path, cache: &Cache) -> io::Result<Vec<(String, Facts)>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    // One run at a time: the lock is held until all files are dealt with.
    let mut files = cache
        .files
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut present = HashSet::new();
    let mut found = Vec::new();
    for entry in entries {
        let name = entry?.file_name().to_string_lossy().into_owned();
        if !is_flight_file_name(&name) {
            continue;
        }
        let path = dir.join(&name);
        let Ok((size, modified)) =
            std::fs::metadata(&path).and_then(|meta| Ok((meta.len(), meta.modified()?)))
        else {
            continue;
        };
        present.insert(name.clone());
        let kept = files
            .get(&name)
            .filter(|(kept_size, kept_modified, _)| {
                *kept_size == size && *kept_modified == modified
            })
            .map(|(_, _, facts)| facts.clone());
        let facts = match kept {
            Some(facts) => facts,
            None => {
                let Ok(bytes) = std::fs::read(&path) else {
                    files.remove(&name);
                    present.remove(&name);
                    continue;
                };
                #[cfg(test)]
                cache
                    .reads
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let facts = facts_of(&bytes);
                files.insert(name.clone(), (size, modified, facts.clone()));
                facts
            }
        };
        if let Some(facts) = facts {
            found.push((name, facts));
        }
    }
    files.retain(|name, _| present.contains(name));
    Ok(found)
}

/// A missing folder is an empty statistics.
pub fn statistics(dir: &Path, cache: &Cache, query: &Query) -> io::Result<SkyStatistics> {
    let flights = counted(all_facts(dir, cache)?);
    let inputs: Vec<FlightInput> = flights
        .iter()
        .enumerate()
        .map(|(index, (name, facts))| FlightInput {
            id: Uuid::from_u128(index as u128 + 1),
            label: name.clone(),
            at_ms: Some(facts.start_ms),
            day: None,
            duration_s: Some(facts.duration_s),
            max_altitude_m: facts.max_altitude_m,
            path_m: Some(facts.path_m),
            max_climb_mps: facts.max_climb_mps,
            min_climb_mps: facts.min_climb_mps,
            site: None,
        })
        .collect();
    let before = Before {
        flights: 0,
        minutes: None,
    };
    let result = core_stats::flight_statistics(&inputs, before, query);
    let records = result
        .records
        .into_iter()
        .filter_map(|record| {
            let index = inputs.iter().position(|input| input.id == record.flight)?;
            Some(SkyRecord {
                kind: record.kind,
                value: record.value,
                file_name: record.label,
                start_ms: flights[index].1.start_ms,
            })
        })
        .collect();
    Ok(SkyStatistics {
        sums: result.sums,
        previous: result.previous,
        bars: result.bars,
        records,
        milestones: result.milestones,
        first_flight_ms: flights.first().map(|(_, facts)| facts.start_ms),
    })
}

/// The statistics of all flight files on the device for `query`.
#[tauri::command]
pub async fn flight_statistics(
    app: AppHandle,
    cache: State<'_, Cache>,
    query: Query,
) -> Result<SkyStatistics, String> {
    let dir = flights_dir(&app).ok_or("no flights folder")?;
    statistics(&dir, &cache, &query).map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_stats::{Ladder, Span};
    use flight_core::igc::{FlightMeta, IgcFile, IgcFix, NO_TAKEOFF_MARK, Record};
    use flight_core::time::{Date, TimeOfDay, UtcDateTime};
    use std::path::PathBuf;

    fn facts(start_s: i64, duration_s: u32) -> Facts {
        Facts {
            start_ms: start_s * 1000,
            end_ms: (start_s + i64::from(duration_s)) * 1000,
            duration_s,
            max_altitude_m: None,
            path_m: 0.0,
            max_climb_mps: None,
            min_climb_mps: None,
        }
    }

    fn start_of(year: i32, month: u8, day: u8, hour: u8) -> UtcDateTime {
        UtcDateTime::new(
            Date::new(year, month, day).unwrap(),
            TimeOfDay::new(hour, 0, 0).unwrap(),
        )
    }

    /// A file of Sky with one fix per second that moves and climbs.
    fn igc(start: UtcDateTime, seconds: u32) -> Vec<u8> {
        let mut file = IgcFile::with_header(start.date, &FlightMeta::default());
        for second in 0..seconds {
            let time = start.plus_seconds(u64::from(second)).time;
            file.records.push(Record::Fix(IgcFix {
                time,
                latitude_deg: 47.0 + f64::from(second) * 0.0001,
                longitude_deg: 11.0,
                fix_3d: true,
                pressure_altitude_m: 1000 + (second / 2) as i32,
                gps_altitude_m: 1000 + (second / 2) as i32,
                extension: String::new(),
            }));
        }
        file.to_string().into_bytes()
    }

    /// The file as `keep_session` saves a session without takeoff.
    fn marked(bytes: Vec<u8>) -> Vec<u8> {
        let mut file = IgcFile::parse_bytes(&bytes).unwrap();
        let first_fix = file
            .records
            .iter()
            .position(|record| matches!(record, Record::Fix(_)))
            .unwrap();
        file.records
            .insert(first_fix, Record::Other(NO_TAKEOFF_MARK.to_owned()));
        file.to_string().into_bytes()
    }

    struct TestDir(PathBuf);

    impl TestDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("sky-stats-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            TestDir(dir)
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.0.join(name), bytes).unwrap();
        }
    }

    impl Drop for TestDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn everything() -> Query {
        let span = Span {
            from_ms: i64::MIN,
            to_ms: i64::MAX,
            from_day: String::new(),
            to_day: "9999-12-31".to_owned(),
        };
        Query {
            period: None,
            previous: None,
            bars: vec![span],
            metric: core_stats::Metric::Time,
        }
    }

    fn names(files: &[(String, Facts)]) -> Vec<&str> {
        files.iter().map(|(name, _)| name.as_str()).collect()
    }

    fn named(items: &[(&str, i64, u32)]) -> Vec<(String, Facts)> {
        items
            .iter()
            .map(|&(name, start_s, duration_s)| (name.to_owned(), facts(start_s, duration_s)))
            .collect()
    }

    #[test]
    fn facts_of_a_sky_flight() {
        let start = start_of(2026, 7, 1, 10);
        let found = facts_of(&igc(start, 600)).expect("a flight");
        let first_ms = start.date.days_since_unix_epoch() * 86_400_000
            + i64::from(start.time.seconds_since_midnight()) * 1000;
        assert_eq!(found.start_ms, first_ms);
        assert!(found.duration_s > 0 && found.duration_s <= 600);
        assert!(found.path_m > 0.0);
        assert!(found.max_altitude_m.is_some());
    }

    #[test]
    fn a_session_without_takeoff_does_not_count() {
        assert_eq!(facts_of(&marked(igc(start_of(2026, 7, 1, 10), 600))), None);
    }

    #[test]
    fn garbage_is_no_flight() {
        assert_eq!(facts_of(b"not an igc file"), None);
        assert_eq!(facts_of(b""), None);
    }

    #[test]
    fn the_longer_of_two_overlapping_counts() {
        let kept = counted(named(&[("a", 0, 600), ("b", 300, 1200)]));
        assert_eq!(names(&kept), ["b"]);
    }

    #[test]
    fn touching_recordings_both_count() {
        let kept = counted(named(&[("b", 600, 300), ("a", 0, 600)]));
        assert_eq!(names(&kept), ["a", "b"]);
    }

    #[test]
    fn a_chain_keeps_the_longest_and_what_it_leaves_free() {
        let kept = counted(named(&[("a", 0, 500), ("b", 400, 1000), ("c", 1300, 400)]));
        assert_eq!(names(&kept), ["b"]);
        let kept = counted(named(&[("a", 0, 500), ("b", 400, 400), ("c", 700, 700)]));
        assert_eq!(names(&kept), ["a", "c"]);
    }

    #[test]
    fn the_order_of_the_folder_does_not_matter() {
        let kept = counted(named(&[("c", 1300, 400), ("b", 400, 1000), ("a", 0, 500)]));
        assert_eq!(names(&kept), ["b"]);
        let kept = counted(named(&[("c", 700, 700), ("b", 400, 400), ("a", 0, 500)]));
        assert_eq!(names(&kept), ["a", "c"]);
    }

    #[test]
    fn equal_recordings_count_once() {
        let kept = counted(named(&[("b.igc", 0, 600), ("a.igc", 0, 600)]));
        assert_eq!(names(&kept), ["a.igc"]);
    }

    #[test]
    fn statistics_of_a_folder() {
        let dir = TestDir::new("folder");
        let early = igc(start_of(2026, 7, 1, 10), 600);
        let late = igc(start_of(2026, 7, 2, 10), 900);
        dir.write("early.igc", &early);
        dir.write("late.igc", &late);
        dir.write("marked.igc", &marked(igc(start_of(2026, 7, 3, 10), 600)));
        dir.write("kaputt.igc", b"garbage");
        dir.write(".session-hidden.igc", &igc(start_of(2026, 7, 4, 10), 600));
        let early_facts = facts_of(&early).unwrap();
        let late_facts = facts_of(&late).unwrap();

        let result = statistics(&dir.0, &Cache::default(), &everything()).unwrap();

        assert_eq!(result.sums.flights, 2);
        assert_eq!(
            result.sums.seconds,
            u64::from(early_facts.duration_s + late_facts.duration_s)
        );
        assert!(!result.sums.at_least);
        assert_eq!(result.sums.sites, 0);
        assert_eq!(result.bars[0].flights, 2);
        let longest = result
            .records
            .iter()
            .find(|record| record.kind == FlightRecordKind::Longest)
            .expect("a record for the longest flight");
        assert_eq!(longest.file_name, "late.igc");
        assert_eq!(longest.start_ms, late_facts.start_ms);
        assert_eq!(result.first_flight_ms, Some(early_facts.start_ms));
        let ladders: Vec<Ladder> = result.milestones.iter().map(|m| m.ladder).collect();
        assert!(ladders.contains(&Ladder::Flights));
        assert!(ladders.contains(&Ladder::FlightHours));
    }

    #[test]
    fn a_missing_folder_is_empty() {
        let dir = std::env::temp_dir().join("sky-stats-missing-folder");
        let result = statistics(&dir, &Cache::default(), &everything()).unwrap();
        assert_eq!(result.sums.flights, 0);
        assert!(result.records.is_empty());
        assert_eq!(result.first_flight_ms, None);
    }

    #[test]
    fn a_changed_file_is_read_again() {
        let dir = TestDir::new("changed");
        let cache = Cache::default();
        dir.write("a.igc", &igc(start_of(2026, 7, 1, 10), 600));
        let before = statistics(&dir.0, &cache, &everything()).unwrap();
        dir.write("a.igc", &igc(start_of(2026, 7, 1, 10), 1200));
        let after = statistics(&dir.0, &cache, &everything()).unwrap();
        assert!(after.sums.seconds > before.sums.seconds);
    }

    #[test]
    fn a_deleted_file_is_forgotten() {
        let dir = TestDir::new("deleted");
        let cache = Cache::default();
        dir.write("a.igc", &igc(start_of(2026, 7, 1, 10), 600));
        dir.write("b.igc", &igc(start_of(2026, 7, 2, 10), 600));
        assert_eq!(
            statistics(&dir.0, &cache, &everything())
                .unwrap()
                .sums
                .flights,
            2
        );
        std::fs::remove_file(dir.0.join("b.igc")).unwrap();
        let after = statistics(&dir.0, &cache, &everything()).unwrap();
        assert_eq!(after.sums.flights, 1);
        assert_eq!(cache.files.lock().unwrap().len(), 1);
    }

    #[test]
    fn unchanged_files_are_not_read_again() {
        use std::sync::atomic::Ordering::Relaxed;
        let dir = TestDir::new("unchanged");
        let cache = Cache::default();
        dir.write("a.igc", &igc(start_of(2026, 7, 1, 10), 600));
        dir.write("kaputt.igc", b"garbage");
        statistics(&dir.0, &cache, &everything()).unwrap();
        assert_eq!(cache.reads.load(Relaxed), 2);
        statistics(&dir.0, &cache, &everything()).unwrap();
        assert_eq!(cache.reads.load(Relaxed), 2);
    }
}
