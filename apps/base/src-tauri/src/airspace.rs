//! Airspaces for the flight map: openAIP files in the folder `airspace` of the data
//! directory.
//!
//! Reading, GeoJSON and lookup live in the shared crate `airspace-store`; this module
//! keeps the paths and the list read last, and offers the commands. The files are
//! written by the update from openAIP, which only runs when the user asks for it.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use airspace_store::openaip_update::{self, Country, CountryResult, UpdatePaths};
use airspace_store::{AirspaceInfo, containing, load_dir};
use flight_core::airspace::{Airspace, Category};
use serde::Serialize;
use serde_json::Value;
use tauri::State;

use crate::error::{CommandError, CommandResult};

const DIR_NAME: &str = "airspace";
const COUNTRIES_FILE_NAME: &str = "airspace-countries.txt";
const ETAGS_FILE_NAME: &str = "airspace-etags.txt";
/// When the files were last confirmed current, in unix milliseconds as text.
const LOADED_FILE_NAME: &str = "airspace-loaded.txt";

/// What the settings and the map need to know about the airspaces on disk.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirspaceOverview {
    /// GeoJSON feature collection, one polygon per airspace, all categories.
    pub geojson: Value,
    pub count: usize,
    pub countries: Vec<Country>,
    /// Unix milliseconds of the last successful update; `None` if there was none.
    pub loaded_at_ms: Option<i64>,
}

/// The outcome of an update, plus the airspaces read afterwards.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirspaceUpdate {
    pub results: Vec<CountryResult>,
    pub overview: AirspaceOverview,
}

/// The folder and the airspaces read last. Managed by Tauri; the `Mutex` lets the
/// command threads share the list, `Arc` hands it out without copying.
pub struct AirspaceStore {
    root: PathBuf,
    list: Mutex<Option<Arc<Vec<Airspace>>>>,
}

impl AirspaceStore {
    /// A store for the data directory `root`; nothing is read yet.
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_path_buf(),
            list: Mutex::new(None),
        }
    }

    fn paths(&self) -> UpdatePaths {
        UpdatePaths {
            dir: self.root.join(DIR_NAME),
            countries_file: self.root.join(COUNTRIES_FILE_NAME),
            etags_file: self.root.join(ETAGS_FILE_NAME),
        }
    }

    fn loaded_file(&self) -> PathBuf {
        self.root.join(LOADED_FILE_NAME)
    }

    fn loaded_at_ms(&self) -> Option<i64> {
        std::fs::read_to_string(self.loaded_file())
            .ok()?
            .trim()
            .parse()
            .ok()
    }

    /// Reads the files again, keeps the list and returns the overview.
    fn reload(&self) -> Result<AirspaceOverview, String> {
        let paths = self.paths();
        std::fs::create_dir_all(&paths.dir)
            .map_err(|error| format!("{}: {error}", paths.dir.display()))?;
        let store = load_dir(&paths.dir)?;
        let count = store.list.len();
        *self.list.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(store.list));
        Ok(AirspaceOverview {
            geojson: store.geojson,
            count,
            countries: openaip_update::countries(&paths),
            loaded_at_ms: self.loaded_at_ms(),
        })
    }

    /// The list read last; reads the files first if that has not happened yet.
    fn list(&self) -> Arc<Vec<Airspace>> {
        let current = self
            .list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(list) = current {
            return list;
        }
        if let Err(error) = self.reload() {
            eprintln!("no airspaces: {error}");
            return Arc::new(Vec::new());
        }
        self.list
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .unwrap_or_default()
    }

    /// The airspaces at a position, lowest first, without those of category `other`
    /// (information sectors, FIR and the like).
    pub fn at(&self, latitude: f64, longitude: f64) -> Vec<AirspaceInfo> {
        let mut found = containing(&self.list(), latitude, longitude);
        found.retain(|info| info.category != Category::Other.name());
        found
    }

    /// Remembers `now_ms` as the time of the last update if at least one country
    /// worked out (updated or still current).
    fn record_result(&self, results: &[CountryResult], now_ms: i64) -> Result<(), String> {
        if results.iter().any(|result| result.outcome != "failed") {
            let path = self.loaded_file();
            std::fs::write(&path, now_ms.to_string())
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        Ok(())
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_millis()).ok())
        .unwrap_or(0)
}

fn failure(message: &str) -> CommandError {
    CommandError::task(&message)
}

/// The airspaces on disk, as GeoJSON for the map, with the chosen countries.
#[tauri::command]
pub async fn airspace_overview(store: State<'_, AirspaceStore>) -> CommandResult<AirspaceOverview> {
    store.reload().map_err(|error| failure(&error))
}

/// Downloads the airspaces of these countries from openAIP where they changed and
/// removes the files of the other countries.
#[tauri::command]
pub async fn airspace_update(
    store: State<'_, AirspaceStore>,
    countries: Vec<String>,
) -> CommandResult<AirspaceUpdate> {
    let paths = store.paths();
    let results = tauri::async_runtime::spawn_blocking(move || {
        openaip_update::update(&paths, &countries, true)
    })
    .await
    .map_err(|error| CommandError::task(&error))?
    .map_err(|error| failure(&error))?;
    store
        .record_result(&results, now_ms())
        .map_err(|error| failure(&error))?;
    let overview = store.reload().map_err(|error| failure(&error))?;
    Ok(AirspaceUpdate { results, overview })
}

/// The airspaces at a position (from the files read last), lowest first.
#[tauri::command]
pub async fn airspaces_at(
    store: State<'_, AirspaceStore>,
    latitude: f64,
    longitude: f64,
) -> Result<Vec<AirspaceInfo>, String> {
    Ok(store.at(latitude, longitude))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_store(name: &str) -> (AirspaceStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("base-airspace-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        (AirspaceStore::new(&dir), dir)
    }

    fn result(outcome: &'static str) -> CountryResult {
        CountryResult {
            code: "de".to_owned(),
            name: "Deutschland".to_owned(),
            outcome,
            airspaces: None,
            error: None,
        }
    }

    #[test]
    fn overview_without_files_is_empty() {
        let (store, dir) = temp_store("empty");
        let overview = store.reload().unwrap();
        assert_eq!(overview.count, 0);
        assert_eq!(overview.loaded_at_ms, None);
        let selected: Vec<&str> = overview
            .countries
            .iter()
            .filter(|country| country.selected)
            .map(|country| country.code)
            .collect();
        assert_eq!(selected, ["de", "at"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn lookup_hides_other() {
        let (store, dir) = temp_store("other");
        std::fs::create_dir_all(dir.join(DIR_NAME)).unwrap();
        let outline =
            "DP 47:00:00 N 011:00:00 E\nDP 47:00:00 N 012:00:00 E\nDP 48:00:00 N 012:00:00 E\n";
        let text = format!(
            "AC D\nAY CTR\nAN Tower\nAL GND\nAH 3500ft\n{outline}\
             AC C\nAY FIS\nAN Information\nAL GND\nAH FL100\n{outline}"
        );
        std::fs::write(dir.join(DIR_NAME).join("test.txt"), text).unwrap();
        let found = store.at(47.2, 11.8);
        let names: Vec<&str> = found.iter().map(|info| info.name.as_str()).collect();
        assert_eq!(names, ["Tower"]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn loaded_time_only_after_success() {
        let (store, dir) = temp_store("loaded");
        store.record_result(&[result("failed")], 1000).unwrap();
        assert_eq!(store.loaded_at_ms(), None);
        store
            .record_result(&[result("failed"), result("unchanged")], 2000)
            .unwrap();
        assert_eq!(store.loaded_at_ms(), Some(2000));
        assert_eq!(store.reload().unwrap().loaded_at_ms, Some(2000));
        let _ = std::fs::remove_dir_all(dir);
    }
}
