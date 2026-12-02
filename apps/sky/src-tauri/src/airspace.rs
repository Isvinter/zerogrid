//! Airspaces for the map: OpenAir files in the folder `airspace` next to `maps`.
//!
//! Reading, GeoJSON and lookup live in the shared crate `airspace-store`; this module is
//! the Tauri glue: the folder, the list read last and the hidden categories. The folder
//! is created if it is missing, so that it shows up in the Files app on iOS and the files
//! can be copied into it.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use airspace_store::{AirspaceInfo, containing, is_airspace_file_name, load_dir};
use flight_core::airspace::{Airspace, Category};
use serde::Serialize;
use tauri::{AppHandle, Manager};

/// File in the config folder listing the categories the map does not show, one per line.
const HIDDEN_FILE_NAME: &str = "airspace-hidden.txt";
/// Hidden as long as nothing was chosen: information sectors, FIR, military low flying
/// areas and the like would only clutter the map.
const HIDDEN_BY_DEFAULT: [&str; 1] = ["other"];

/// All airspaces for the map, plus the categories it does not show.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Airspaces {
    #[serde(flatten)]
    pub store: airspace_store::Airspaces,
    /// Categories the map does not show.
    pub hidden: Vec<String>,
}

/// The airspaces read last, for looking up what lies at a position and for the
/// warnings. Managed by Tauri (`app.manage`); the `Mutex` lets the command threads share
/// it. `None` until the files were read once. `Arc` shares one list with the engine
/// without copying it.
#[derive(Default)]
pub struct Loaded(Mutex<Option<Arc<Vec<Airspace>>>>);

/// The folder holding the OpenAir files.
pub fn dir(app: &AppHandle) -> Option<PathBuf> {
    crate::data_dir(app).map(|dir| dir.join("airspace"))
}

/// Reads all OpenAir files of the app.
pub fn load(app: &AppHandle) -> Result<Airspaces, String> {
    let dir = dir(app).ok_or("no data folder")?;
    std::fs::create_dir_all(&dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let store = load_dir(&dir)?;
    let airspaces = Airspaces {
        store,
        hidden: load_hidden(app),
    };
    let loaded = app.state::<Loaded>();
    *loaded.0.lock().unwrap_or_else(PoisonError::into_inner) =
        Some(Arc::new(airspaces.store.list.clone()));
    Ok(airspaces)
}

/// Deletes one OpenAir file from the folder. Only plain names of files the folder can
/// hold are accepted, so a name like `../settings.txt` never reaches another file.
pub fn delete_file(app: &AppHandle, name: &str) -> Result<(), String> {
    if !is_airspace_file_name(name) {
        return Err(format!("not an airspace file: {name}"));
    }
    let dir = dir(app).ok_or("no data folder")?;
    std::fs::remove_file(dir.join(name)).map_err(|error| format!("{name}: {error}"))
}

/// The airspaces read last; reads the files first if that has not happened yet (the
/// vario can be started before the map was ever opened).
pub fn loaded(app: &AppHandle) -> Arc<Vec<Airspace>> {
    let current = app
        .state::<Loaded>()
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .clone();
    match current {
        Some(list) => list,
        None => match load(app) {
            Ok(_) => loaded(app),
            Err(error) => {
                eprintln!("no airspaces: {error}");
                Arc::new(Vec::new())
            }
        },
    }
}

/// The airspaces at a position, lowest first.
pub fn at(app: &AppHandle, lat_deg: f64, lon_deg: f64) -> Vec<AirspaceInfo> {
    containing(&loaded(app), lat_deg, lon_deg)
}

/// The categories the map does not show.
pub fn load_hidden(app: &AppHandle) -> Vec<String> {
    crate::settings::config_file(app, HIDDEN_FILE_NAME)
        .ok()
        .and_then(|path| std::fs::read_to_string(path).ok())
        .map(|text| parse_hidden(&text))
        .unwrap_or_else(|| HIDDEN_BY_DEFAULT.map(str::to_string).to_vec())
}

/// Saves the categories the map does not show and returns them as stored (unknown names
/// are dropped).
pub fn save_hidden(app: &AppHandle, hidden: &[String]) -> Result<Vec<String>, String> {
    let hidden = parse_hidden(&hidden.join("\n"));
    let path = crate::settings::config_file(app, HIDDEN_FILE_NAME)?;
    // An empty file means "show everything", which is different from no file at all.
    crate::settings::write_file(path, &hidden.join("\n"))?;
    Ok(hidden)
}

/// Known category names from `text`, one per line, in the order of [`Category::ALL`].
fn parse_hidden(text: &str) -> Vec<String> {
    let names: Vec<&str> = text.lines().map(str::trim).collect();
    Category::ALL
        .into_iter()
        .map(Category::name)
        .filter(|name| names.contains(name))
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidden_categories_keep_only_known_names() {
        assert_eq!(parse_hidden("other\n tmz \nnonsense\n"), ["tmz", "other"]);
        assert_eq!(parse_hidden(""), Vec::<String>::new());
    }
}
