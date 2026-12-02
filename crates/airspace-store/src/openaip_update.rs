//! Updating the airspaces from openAIP's public export, one file per country.
//!
//! Runs only when the user asks for it. Each file is fetched with the version tag (ETag)
//! of the copy on the device; if nothing changed, the server answers "304 Not Modified"
//! and nothing is downloaded. A new file is checked by reading it before it replaces the
//! old one, so a broken download never removes working airspaces.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use flight_core::openaip;
use serde::Serialize;

const EXPORT_BASE: &str = "https://storage.openaip.net/openaip-system-exports";
/// Largest file accepted; France, the largest neighbour, has about 4 MB.
const MAX_BYTES: u64 = 64 * 1024 * 1024;

/// Countries on offer: code (as in the export's file names) and name.
pub const COUNTRIES: [(&str, &str); 6] = [
    ("de", "Deutschland"),
    ("at", "Österreich"),
    ("ch", "Schweiz"),
    ("it", "Italien"),
    ("fr", "Frankreich"),
    ("si", "Slowenien"),
];
const DEFAULT_COUNTRIES: [&str; 2] = ["de", "at"];

/// Where an app keeps the files of the update.
#[derive(Debug, Clone)]
pub struct UpdatePaths {
    /// The airspace folder the `<code>_asp.geojson` files go to.
    pub dir: PathBuf,
    /// The chosen countries, one code per line.
    pub countries_file: PathBuf,
    /// The version tags (ETags) of the files, one `code etag` per line.
    pub etags_file: PathBuf,
}

/// A country for the settings page.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Country {
    pub code: &'static str,
    pub name: &'static str,
    pub selected: bool,
}

/// What happened to one country.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CountryResult {
    pub code: String,
    pub name: String,
    /// `updated`, `unchanged` or `failed`.
    pub outcome: &'static str,
    /// Airspaces in a newly downloaded file.
    pub airspaces: Option<usize>,
    pub error: Option<String>,
}

/// The answer to a request for one country's file.
pub enum Fetch {
    /// The copy on the device is current.
    Unchanged,
    New {
        bytes: Vec<u8>,
        etag: Option<String>,
    },
}

/// Name of the file a country's airspaces are kept in.
pub fn file_name(code: &str) -> String {
    format!("{code}_asp.geojson")
}

pub fn countries(paths: &UpdatePaths) -> Vec<Country> {
    let selected = load_selected(paths);
    COUNTRIES
        .iter()
        .map(|&(code, name)| Country {
            code,
            name,
            selected: selected.iter().any(|c| c == code),
        })
        .collect()
}

fn load_selected(paths: &UpdatePaths) -> Vec<String> {
    std::fs::read_to_string(&paths.countries_file)
        .ok()
        .map(|text| known_codes(text.lines()))
        .unwrap_or_else(|| DEFAULT_COUNTRIES.map(str::to_owned).to_vec())
}

/// Known country codes from `codes`, in the order of [`COUNTRIES`].
fn known_codes<'a>(codes: impl Iterator<Item = &'a str> + Clone) -> Vec<String> {
    COUNTRIES
        .iter()
        .filter(|(code, _)| codes.clone().any(|c| c.trim() == *code))
        .map(|(code, _)| (*code).to_owned())
        .collect()
}

/// Remembers the chosen countries and updates their files from openAIP. Blocks while
/// downloading. With `remove_unselected`, the files of the other countries go away.
pub fn update(
    paths: &UpdatePaths,
    codes: &[String],
    remove_unselected: bool,
) -> Result<Vec<CountryResult>, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(120)))
        .http_status_as_error(false)
        .build()
        .into();
    update_with(paths, codes, remove_unselected, |code, etag| {
        fetch(&agent, code, etag)
    })
}

/// [`update`] with the download replaced by `fetch(code, known_etag)`, for tests.
pub fn update_with(
    paths: &UpdatePaths,
    codes: &[String],
    remove_unselected: bool,
    mut fetch: impl FnMut(&str, Option<&str>) -> Result<Fetch, String>,
) -> Result<Vec<CountryResult>, String> {
    let codes = known_codes(codes.iter().map(String::as_str));
    write_file(&paths.countries_file, &codes.join("\n"))?;
    let dir = &paths.dir;
    std::fs::create_dir_all(dir).map_err(|error| format!("{}: {error}", dir.display()))?;

    let mut etags = parse_etags(&std::fs::read_to_string(&paths.etags_file).unwrap_or_default());

    let mut results = Vec::new();
    for code in &codes {
        let name = COUNTRIES
            .iter()
            .find(|(c, _)| c == code)
            .map_or(code.as_str(), |(_, name)| name);
        let path = dir.join(file_name(code));
        // Without the file the old tag is worthless: download in any case.
        let known = if path.exists() { etags.get(code) } else { None };
        let result = match fetch(code, known.map(String::as_str)) {
            Ok(Fetch::Unchanged) => CountryResult::new(code, name, "unchanged"),
            Ok(Fetch::New { bytes, etag }) => match store(&path, &bytes) {
                Ok(count) => {
                    match etag {
                        Some(etag) => etags.insert(code.clone(), etag),
                        None => etags.remove(code),
                    };
                    CountryResult {
                        airspaces: Some(count),
                        ..CountryResult::new(code, name, "updated")
                    }
                }
                Err(error) => CountryResult::failed(code, name, error),
            },
            Err(error) => CountryResult::failed(code, name, error),
        };
        results.push(result);
    }
    if remove_unselected {
        for (code, _) in COUNTRIES
            .iter()
            .filter(|(c, _)| !codes.iter().any(|s| s == c))
        {
            let path = dir.join(file_name(code));
            match std::fs::remove_file(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                Err(error) => return Err(format!("{}: {error}", path.display())),
            }
            etags.remove(*code);
        }
    }
    write_file(&paths.etags_file, &etags_text(&etags))?;
    Ok(results)
}

/// Writes a file through a temporary one, so an interrupted write never leaves half a
/// file behind.
fn write_file(path: &Path, text: &str) -> Result<(), String> {
    let describe = |error: std::io::Error| format!("could not save {}: {error}", path.display());
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(describe)?;
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, text).map_err(describe)?;
    std::fs::rename(&temporary, path).map_err(describe)
}

impl CountryResult {
    fn new(code: &str, name: &str, outcome: &'static str) -> Self {
        CountryResult {
            code: code.to_owned(),
            name: name.to_owned(),
            outcome,
            airspaces: None,
            error: None,
        }
    }

    fn failed(code: &str, name: &str, error: String) -> Self {
        CountryResult {
            error: Some(error),
            ..CountryResult::new(code, name, "failed")
        }
    }
}

fn fetch(agent: &ureq::Agent, code: &str, etag: Option<&str>) -> Result<Fetch, String> {
    let url = format!("{EXPORT_BASE}/{}", file_name(code));
    let mut request = agent.get(&url);
    if let Some(etag) = etag {
        request = request.header("If-None-Match", etag);
    }
    let mut response = request.call().map_err(|error| error.to_string())?;
    match response.status().as_u16() {
        304 => Ok(Fetch::Unchanged),
        200 => {
            let etag = response
                .headers()
                .get("etag")
                .and_then(|value| value.to_str().ok())
                .map(str::to_owned);
            let bytes = response
                .body_mut()
                .with_config()
                .limit(MAX_BYTES)
                .read_to_vec()
                .map_err(|error| error.to_string())?;
            Ok(Fetch::New { bytes, etag })
        }
        status => Err(format!("server answered {status}")),
    }
}

/// Checks a downloaded file and puts it in place; returns the number of airspaces.
fn store(path: &Path, bytes: &[u8]) -> Result<usize, String> {
    let file = openaip::parse(bytes);
    if file.airspaces.is_empty() {
        let reason = file
            .issues
            .first()
            .map_or("no airspaces".to_owned(), |issue| issue.message.clone());
        return Err(format!("download unusable: {reason}"));
    }
    let temporary = path.with_extension("tmp");
    std::fs::write(&temporary, bytes).map_err(|error| error.to_string())?;
    std::fs::rename(&temporary, path).map_err(|error| error.to_string())?;
    Ok(file.airspaces.len())
}

/// The tags file: one `code etag` per line.
fn parse_etags(text: &str) -> BTreeMap<String, String> {
    text.lines()
        .filter_map(|line| line.trim().split_once(' '))
        .map(|(code, etag)| (code.to_owned(), etag.trim().to_owned()))
        .filter(|(_, etag)| !etag.is_empty())
        .collect()
}

fn etags_text(etags: &BTreeMap<String, String>) -> String {
    etags
        .iter()
        .map(|(code, etag)| format!("{code} {etag}\n"))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etags_survive_a_round_trip() {
        let mut etags = BTreeMap::new();
        etags.insert("de".to_owned(), "\"97d3f502\"".to_owned());
        etags.insert("at".to_owned(), "\"abc\"".to_owned());
        assert_eq!(parse_etags(&etags_text(&etags)), etags);
        assert!(parse_etags("de\n\nat   \n").is_empty());
    }

    #[test]
    fn only_known_countries_are_kept_in_order() {
        let codes = known_codes(["it", "xx", " de ", "../etc"].into_iter());
        assert_eq!(codes, ["de", "it"]);
    }

    /// A minimal valid openAIP export with one airspace.
    fn export(name: &str) -> Vec<u8> {
        format!(
            r#"{{"type":"FeatureCollection","features":[{{"type":"Feature","properties":{{"name":"{name}","icaoClass":4,"type":4,"upperLimit":{{"value":3500,"unit":1,"referenceDatum":1}},"lowerLimit":{{"value":0,"unit":1,"referenceDatum":0}}}},"geometry":{{"type":"Polygon","coordinates":[[[11.0,47.0],[12.0,47.0],[12.0,48.0],[11.0,47.0]]]}}}}]}}"#
        )
        .into_bytes()
    }

    fn paths(name: &str) -> UpdatePaths {
        let root =
            std::env::temp_dir().join(format!("airspace-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        UpdatePaths {
            dir: root.join("airspace"),
            countries_file: root.join("countries.txt"),
            etags_file: root.join("etags.txt"),
        }
    }

    fn codes(list: &[&str]) -> Vec<String> {
        list.iter().map(|code| (*code).to_owned()).collect()
    }

    fn good(_: &str, _: Option<&str>) -> Result<Fetch, String> {
        Ok(Fetch::New {
            bytes: export("Example"),
            etag: Some("\"a\"".to_owned()),
        })
    }

    #[test]
    fn new_file_is_stored_with_its_etag() {
        let paths = paths("new");
        let results = update_with(&paths, &codes(&["de"]), false, good).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].outcome, "updated");
        assert_eq!(results[0].airspaces, Some(1));
        assert!(paths.dir.join("de_asp.geojson").exists());
        let etags = std::fs::read_to_string(&paths.etags_file).unwrap();
        assert_eq!(etags, "de \"a\"\n");
    }

    #[test]
    fn unchanged_sends_the_known_etag() {
        let paths = paths("unchanged");
        update_with(&paths, &codes(&["de"]), false, good).unwrap();
        let mut seen = None;
        let results = update_with(&paths, &codes(&["de"]), false, |_, etag| {
            seen = etag.map(str::to_owned);
            Ok(Fetch::Unchanged)
        })
        .unwrap();
        assert_eq!(seen.as_deref(), Some("\"a\""));
        assert_eq!(results[0].outcome, "unchanged");
    }

    #[test]
    fn failed_download_keeps_the_old_file() {
        let paths = paths("failed");
        update_with(&paths, &codes(&["de", "at"]), false, good).unwrap();
        let file = paths.dir.join("de_asp.geojson");
        let before = std::fs::read(&file).unwrap();
        let etags_before = std::fs::read_to_string(&paths.etags_file).unwrap();
        let results = update_with(&paths, &codes(&["de", "at"]), false, |code, _| {
            if code == "de" {
                Ok(Fetch::New {
                    bytes: b"{}".to_vec(),
                    etag: Some("\"b\"".to_owned()),
                })
            } else {
                Err("offline".to_owned())
            }
        })
        .unwrap();
        assert_eq!(results.len(), 2);
        assert!(results.iter().all(|r| r.outcome == "failed"));
        assert!(results.iter().all(|r| r.error.is_some()));
        assert_eq!(results[1].error.as_deref(), Some("offline"));
        assert_eq!(std::fs::read(&file).unwrap(), before);
        assert_eq!(
            std::fs::read_to_string(&paths.etags_file).unwrap(),
            etags_before
        );
    }

    #[test]
    fn unselected_countries_are_removed_only_on_request() {
        let paths = paths("remove");
        update_with(&paths, &codes(&["de", "at"]), false, good).unwrap();
        let at = paths.dir.join("at_asp.geojson");
        assert!(at.exists());

        let results =
            update_with(&paths, &codes(&["de"]), false, |_, _| Ok(Fetch::Unchanged)).unwrap();
        assert_eq!(results.len(), 1);
        assert!(at.exists());

        let results =
            update_with(&paths, &codes(&["de"]), true, |_, _| Ok(Fetch::Unchanged)).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].code, "de");
        assert!(!at.exists());
        assert!(paths.dir.join("de_asp.geojson").exists());
        let etags = std::fs::read_to_string(&paths.etags_file).unwrap();
        assert!(!etags.contains("at "));
        assert!(etags.contains("de "));
    }

    #[test]
    fn country_list_has_the_six_countries() {
        let paths = paths("list");
        let list = countries(&paths);
        let all: Vec<&str> = list.iter().map(|c| c.code).collect();
        assert_eq!(all, ["de", "at", "ch", "it", "fr", "si"]);
        let selected: Vec<&str> = list.iter().filter(|c| c.selected).map(|c| c.code).collect();
        assert_eq!(selected, ["de", "at"]);
    }
}
