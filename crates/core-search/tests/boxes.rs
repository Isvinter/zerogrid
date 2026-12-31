//! Everything of a kind in a box.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use core_search::{Category, Entry, Kind, SearchIndex, SearchWriter};

fn entry(kind: Kind, category: Option<Category>, name: &str, lat: f64, lon: f64) -> Entry {
    Entry {
        kind,
        category,
        subtype: None,
        name: name.to_string(),
        alt_names: Vec::new(),
        town: None,
        town_names: Vec::new(),
        lat,
        lon,
    }
}

fn index(name: &str, entries: &[Entry]) -> SearchIndex {
    let dir = std::env::temp_dir().join(format!("core-search-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path: PathBuf = dir.join("search.sqlite");
    let mut writer = SearchWriter::create(&path, None).unwrap();
    for entry in entries {
        writer.add(entry).unwrap();
    }
    writer.finish().unwrap();
    SearchIndex::open(&path).unwrap()
}

/// West, south, east, north.
const BOX: [f64; 4] = [11.0, 47.0, 11.5, 47.2];

fn found(index: &SearchIndex, kind: Kind, category: Option<Category>) -> Vec<String> {
    let mut names: Vec<String> = index
        .in_box(kind, category, BOX)
        .unwrap()
        .into_iter()
        .map(|hit| hit.name)
        .collect();
    names.sort();
    names
}

#[test]
fn what_lies_in_the_box_is_found_and_nothing_else() {
    let place = |name, lat, lon| entry(Kind::Place, None, name, lat, lon);
    let index = index(
        "box",
        &[
            place("inside", 47.1, 11.2),
            place("at a corner", 47.0, 11.5),
            place("west", 47.1, 10.999),
            place("east", 47.1, 11.501),
            place("south", 46.999, 11.2),
            place("north", 47.201, 11.2),
            entry(Kind::Street, None, "street", 47.1, 11.2),
            entry(Kind::Poi, Some(Category::Lodging), "bed", 47.1, 11.2),
            entry(Kind::Poi, Some(Category::Food), "table", 47.1, 11.2),
        ],
    );
    assert_eq!(found(&index, Kind::Place, None), ["at a corner", "inside"]);
    assert_eq!(found(&index, Kind::Poi, Some(Category::Lodging)), ["bed"]);
    assert_eq!(found(&index, Kind::Poi, Some(Category::Fuel)), [""; 0]);
    let hits = index.in_box(Kind::Street, None, BOX).unwrap();
    assert_eq!((hits[0].lat, hits[0].lon), (47.1, 11.2));
    assert_eq!(hits[0].distance_m, None);
}

#[test]
fn a_box_without_numbers_holds_nothing() {
    let index = index("no-box", &[entry(Kind::Place, None, "a", 47.1, 11.2)]);
    let nowhere = [f64::NAN; 4];
    assert!(index.in_box(Kind::Place, None, nowhere).unwrap().is_empty());
}
