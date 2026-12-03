//! Airspace files: reading OpenAir and openAIP files, GeoJSON for the map, lookup by
//! position. Shared by ZeroGrid Sky and Base; the Tauri glue stays in the apps.
//!
//! The files are read with `flight_core::airspace` and `flight_core::openaip` and handed to
//! the map as one GeoJSON feature collection.

pub mod openaip_update;

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

use flight_core::airspace::{self, Airspace, Limit, Unit};
use serde::Serialize;
use serde_json::{Value, json};

/// File name endings read as airspaces.
/// `geojson`: the openAIP export, see [`openaip_update`].
const EXTENSIONS: [&str; 3] = ["txt", "openair", "geojson"];
/// At most this many issues per file are passed on; a broken file can have thousands.
const MAX_ISSUES: usize = 20;

/// What was read from one file.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FileSummary {
    pub name: String,
    pub airspaces: usize,
    /// Number of issues; `issues` holds at most the first few.
    pub issue_count: usize,
    pub issues: Vec<String>,
    /// Set if the file could not be read at all.
    pub error: Option<String>,
}

/// All airspaces for the map.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Airspaces {
    pub files: Vec<FileSummary>,
    /// GeoJSON feature collection, one polygon per airspace.
    pub geojson: Value,
    /// The airspaces themselves; kept in Rust, not sent to the page.
    #[serde(skip)]
    pub list: Vec<Airspace>,
}

/// One airspace at a position, as shown when the map is tapped.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirspaceInfo {
    pub name: String,
    pub category: &'static str,
    pub class: String,
    pub kind: Option<String>,
    pub lower: String,
    pub upper: String,
    pub frequency: Option<String>,
    pub station: Option<String>,
}

/// Whether `name` is a plain name of a file the airspace folder can hold: never a path
/// like `../settings.txt`, never a hidden file.
pub fn is_airspace_file_name(name: &str) -> bool {
    let extension = Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .map(str::to_lowercase);
    extension.is_some_and(|ext| EXTENSIONS.contains(&ext.as_str()))
        && !name.starts_with('.')
        && !name.contains(['/', '\\'])
        && !name.contains("..")
}

/// The airspaces of `list` containing the position, sorted by lower, then upper limit.
/// Heights above ground are compared as if the ground were at sea level, which is
/// good enough for the order of a list.
pub fn containing(list: &[Airspace], lat_deg: f64, lon_deg: f64) -> Vec<AirspaceInfo> {
    let mut found: Vec<&Airspace> = list
        .iter()
        .filter(|airspace| airspace.contains(lat_deg, lon_deg))
        .collect();
    let height = |limit: &Limit| limit.metres().unwrap_or(f64::INFINITY);
    found.sort_by(|a, b| {
        height(&a.lower)
            .partial_cmp(&height(&b.lower))
            .unwrap_or(Ordering::Equal)
            .then(
                height(&a.upper)
                    .partial_cmp(&height(&b.upper))
                    .unwrap_or(Ordering::Equal),
            )
    });
    found
        .into_iter()
        .map(|airspace| AirspaceInfo {
            name: airspace.name.clone(),
            category: airspace.category().name(),
            class: airspace.class.clone(),
            kind: airspace.kind.clone(),
            lower: limit_label(&airspace.lower),
            upper: limit_label(&airspace.upper),
            frequency: airspace.frequency.clone(),
            station: airspace.station.clone(),
        })
        .collect()
}

/// Reads all OpenAir files in `dir`, in the order of their names.
pub fn load_dir(dir: &Path) -> Result<Airspaces, String> {
    let entries = std::fs::read_dir(dir).map_err(|error| format!("{}: {error}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .filter(|path| {
            path.is_file()
                && path
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| EXTENSIONS.contains(&ext.to_lowercase().as_str()))
        })
        .collect();
    paths.sort();

    let mut files = Vec::new();
    let mut features = Vec::new();
    let mut list = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        match std::fs::read(&path) {
            Ok(bytes) => {
                let file = if name.to_lowercase().ends_with(".geojson") {
                    flight_core::openaip::parse(&bytes)
                } else {
                    airspace::parse(&bytes)
                };
                // The index in `list` identifies an airspace in warnings.
                let first = list.len();
                features.extend(
                    file.airspaces
                        .iter()
                        .enumerate()
                        .map(|(i, airspace)| feature(first + i, airspace)),
                );
                let count = file.airspaces.len();
                files.push(FileSummary {
                    name,
                    airspaces: count,
                    issue_count: file.issues.len(),
                    issues: file
                        .issues
                        .iter()
                        .take(MAX_ISSUES)
                        .map(|issue| format!("line {}: {}", issue.line, issue.message))
                        .collect(),
                    error: None,
                });
                list.extend(file.airspaces);
            }
            Err(error) => files.push(FileSummary {
                name,
                airspaces: 0,
                issue_count: 0,
                issues: Vec::new(),
                error: Some(error.to_string()),
            }),
        }
    }
    Ok(Airspaces {
        files,
        geojson: json!({ "type": "FeatureCollection", "features": features }),
        list,
    })
}

/// One airspace as a GeoJSON feature.
fn feature(index: usize, airspace: &Airspace) -> Value {
    let lower = limit_label(&airspace.lower);
    let upper = limit_label(&airspace.upper);
    json!({
        "type": "Feature",
        "properties": {
            "index": index,
            "name": airspace.name,
            "category": airspace.category().name(),
            "class": airspace.class,
            "kind": airspace.kind,
            "frequency": airspace.frequency,
            "lower": lower,
            "upper": upper,
            // For the label along the border: name, then upper over lower limit.
            "label": format!("{} {upper} / {lower}", airspace.name),
        },
        "geometry": { "type": "Polygon", "coordinates": [ring(&airspace.outline)] },
    })
}

/// The outline as a closed GeoJSON ring of `[longitude, latitude]`, counterclockwise as
/// GeoJSON asks for (RFC 7946). The map relies on this to draw the band on the inside.
fn ring(outline: &[(f64, f64)]) -> Vec<[f64; 2]> {
    // Five decimals are about 1 m: plenty for the map and a third less to transfer.
    let round = |value: f64| (value * 1e5).round() / 1e5;
    let mut ring: Vec<[f64; 2]> = outline
        .iter()
        .map(|&(lat, lon)| [round(lon), round(lat)])
        .collect();
    if signed_area(&ring) < 0.0 {
        ring.reverse();
    }
    if let Some(&first) = ring.first() {
        ring.push(first);
    }
    ring
}

/// Twice the area enclosed by the points, positive if they run counterclockwise (with
/// x = longitude to the east and y = latitude to the north).
fn signed_area(points: &[[f64; 2]]) -> f64 {
    let pairs = points.iter().zip(points.iter().cycle().skip(1));
    pairs.map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum()
}

/// A limit as the source wrote it, plus metres in parentheses: `FL95 (2900 m)`,
/// `4500 ft (1370 m)`, `1500 ft AGL (460 m)`. Ground, unlimited and metre values stay
/// as they are.
pub fn limit_label(limit: &Limit) -> String {
    let label = limit.label();
    match (limit, limit.metres()) {
        (Limit::FlightLevel(_), Some(metres)) => format!("{label} ({} m)", round_to_ten(metres)),
        (
            Limit::Height {
                unit: Unit::Feet, ..
            },
            Some(metres),
        ) if metres > 0.0 => {
            format!("{label} ({} m)", round_to_ten(metres))
        }
        _ => label,
    }
}

fn round_to_ten(metres: f64) -> i64 {
    ((metres / 10.0).round() * 10.0) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    const CTR: &str = "AC D\nAY CTR\nAN Example CTR\nAL GND\nAH 3500ft MSL\n\
        DP 47:40:00 N 011:20:00 E\nDP 47:30:00 N 011:30:00 E\nDP 47:40:00 N 011:30:00 E\n";

    #[test]
    fn lists_the_airspaces_at_a_position_lowest_first() {
        let text = "AC C\nAY TMA\nAN High\nAL FL65\nAH FL100\n\
            DP 47:00:00 N 011:00:00 E\nDP 47:00:00 N 012:00:00 E\nDP 48:00:00 N 012:00:00 E\n\
            AC D\nAY CTR\nAN Low\nAL GND\nAH 3500ft\n\
            DP 47:00:00 N 011:00:00 E\nDP 47:00:00 N 012:00:00 E\nDP 48:00:00 N 012:00:00 E\n\
            AC R\nAN Elsewhere\nAL GND\nAH FL100\n\
            DP 46:00:00 N 011:00:00 E\nDP 46:00:00 N 011:10:00 E\nDP 46:10:00 N 011:10:00 E\n";
        let list = airspace::parse(text.as_bytes()).airspaces;
        let found = containing(&list, 47.2, 11.8);
        let names: Vec<&str> = found.iter().map(|a| a.name.as_str()).collect();
        assert_eq!(names, ["Low", "High"]);
        assert_eq!(found[0].category, "ctr");
        assert_eq!(found[1].lower, "FL65 (1980 m)");
        assert!(containing(&list, 45.0, 11.0).is_empty());
    }

    #[test]
    fn only_plain_airspace_file_names_can_be_deleted() {
        assert!(is_airspace_file_name("de_asp_v2.txt"));
        assert!(is_airspace_file_name("Alps.OPENAIR"));
        assert!(!is_airspace_file_name("../settings.txt"));
        assert!(!is_airspace_file_name("sub/de.txt"));
        assert!(!is_airspace_file_name(".hidden.txt"));
        assert!(!is_airspace_file_name("flight.igc"));
        assert!(!is_airspace_file_name("txt"));
    }

    #[test]
    fn labels_show_the_source_unit_and_metres() {
        let label = |text| limit_label(&Limit::parse(text).unwrap());
        assert_eq!(label("GND"), "GND");
        assert_eq!(label("UNL"), "UNL");
        assert_eq!(label("FL95"), "FL95 (2900 m)");
        assert_eq!(label("4500ft MSL"), "4500 ft (1370 m)");
        assert_eq!(label("1500ft AGL"), "1500 ft AGL (460 m)");
        assert_eq!(label("1000m"), "1000 m");
    }

    #[test]
    fn rings_are_closed_and_counterclockwise() {
        // Clockwise as given: north, then east.
        let outline = [(47.0, 11.0), (48.0, 11.0), (48.0, 12.0)];
        let ring = ring(&outline);
        assert_eq!(ring.len(), 4);
        assert_eq!(ring.first(), ring.last());
        assert!(signed_area(&ring[..3]) > 0.0);
        let mut reversed = outline;
        reversed.reverse();
        assert!(signed_area(&super::ring(&reversed)[..3]) > 0.0);
    }

    #[test]
    fn reads_the_folder_and_reports_each_file() {
        let dir = std::env::temp_dir().join(format!("vario-airspace-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("b.txt"), format!("{CTR}AC D\nAN Broken\n")).unwrap();
        std::fs::write(dir.join("a.TXT"), CTR).unwrap();
        std::fs::write(dir.join("notes.md"), "not an airspace file").unwrap();

        let airspaces = load_dir(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        let names: Vec<&str> = airspaces.files.iter().map(|f| f.name.as_str()).collect();
        assert_eq!(names, ["a.TXT", "b.txt"]);
        assert_eq!(airspaces.files[1].airspaces, 1);
        assert_eq!(airspaces.files[1].issue_count, 1);
        let features = airspaces.geojson["features"].as_array().unwrap();
        assert_eq!(features.len(), 2);
        let properties = &features[0]["properties"];
        assert_eq!(properties["category"], "ctr");
        assert_eq!(properties["upper"], "3500 ft (1070 m)");
        assert_eq!(properties["label"], "Example CTR 3500 ft (1070 m) / GND");
        let ring = features[0]["geometry"]["coordinates"][0]
            .as_array()
            .unwrap();
        assert_eq!(ring.len(), 4);
        assert_eq!(ring[0], json!([11.33333, 47.66667]));
    }
}
