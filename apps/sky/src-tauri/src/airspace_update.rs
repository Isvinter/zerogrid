//! Updating the airspaces from openAIP's public export, one file per country.
//!
//! The work is done by `airspace_store::openaip_update`; this module only says where
//! Sky keeps its files. Runs only when the user asks for it.

use airspace_store::openaip_update::{self, UpdatePaths};
pub use airspace_store::openaip_update::{Country, CountryResult};
use tauri::AppHandle;

use crate::settings::config_file;

const COUNTRIES_FILE_NAME: &str = "airspace-countries.txt";
const ETAGS_FILE_NAME: &str = "airspace-etags.txt";

fn paths(app: &AppHandle) -> Result<UpdatePaths, String> {
    Ok(UpdatePaths {
        dir: crate::airspace::dir(app).ok_or("no data folder")?,
        countries_file: config_file(app, COUNTRIES_FILE_NAME)?,
        etags_file: config_file(app, ETAGS_FILE_NAME)?,
    })
}

pub fn countries(app: &AppHandle) -> Vec<Country> {
    paths(app)
        .map(|paths| openaip_update::countries(&paths))
        .unwrap_or_default()
}

/// Remembers the chosen countries and updates their files. Blocks while downloading.
/// Sky never removes files of countries that are not chosen.
pub fn update(app: &AppHandle, codes: &[String]) -> Result<Vec<CountryResult>, String> {
    openaip_update::update(&paths(app)?, codes, false)
}
