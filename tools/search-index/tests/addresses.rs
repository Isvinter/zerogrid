//! House numbers: which street or place an address belongs to.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use core_maps::SearchInfo;
use core_search::{Hit, Kind, SearchIndex, split_house_number};
use search_index::build;
use serde_json::{Value, json};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("search-addr-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn node(id: u32, tags: Value, lat: f64, lon: f64) -> Value {
    json!({
        "type": "Feature",
        "id": format!("n{id}"),
        "properties": tags,
        "geometry": { "type": "Point", "coordinates": [lon, lat] },
    })
}

fn place(id: u32, rank: &str, name: &str, lat: f64, lon: f64) -> Value {
    node(id, json!({ "place": rank, "name": name }), lat, lon)
}

fn way(id: u32, name: &str, points: &[(f64, f64)]) -> Value {
    let coordinates: Vec<[f64; 2]> = points.iter().map(|&(lat, lon)| [lon, lat]).collect();
    json!({
        "type": "Feature",
        "id": format!("w{id}"),
        "properties": { "highway": "residential", "name": name },
        "geometry": { "type": "LineString", "coordinates": coordinates },
    })
}

/// A house number on a node.
fn address(id: u32, street: &str, number: &str, lat: f64, lon: f64) -> Value {
    node(
        id,
        json!({ "addr:street": street, "addr:housenumber": number }),
        lat,
        lon,
    )
}

fn place_address(id: u32, place: &str, number: &str, lat: f64, lon: f64) -> Value {
    node(
        id,
        json!({ "addr:place": place, "addr:housenumber": number }),
        lat,
        lon,
    )
}

fn built(name: &str, features: &[Value]) -> (SearchIndex, SearchInfo) {
    let dir = temp(name);
    let input = dir.join("input.geojsonseq");
    let text: String = features.iter().map(|f| format!("\u{1e}{f}\n")).collect();
    std::fs::write(&input, text).unwrap();
    let output = dir.join("search.sqlite");
    let info = build(&input, &output, None).unwrap();
    (SearchIndex::open(&output).unwrap(), info)
}

fn addresses(index: &SearchIndex, text: &str, near: (f64, f64)) -> Vec<Hit> {
    let query = split_house_number(text).unwrap();
    index.addresses(&query, near, 10).unwrap()
}

#[test]
fn address_goes_to_nearest_street_of_that_name() {
    // About 3 km apart, each with its own Hauptstraße.
    let (index, info) = built(
        "nearest",
        &[
            place(1, "village", "Alpha", 48.0, 11.0),
            place(2, "village", "Beta", 48.0, 11.04),
            way(10, "Hauptstraße", &[(48.0, 11.0), (48.0, 11.002)]),
            way(11, "Hauptstraße", &[(48.0, 11.04), (48.0, 11.042)]),
            address(20, "Hauptstraße", "5", 48.0001, 11.001),
            address(21, "Hauptstraße", "5", 48.0001, 11.041),
        ],
    );
    assert_eq!((info.addresses, info.addresses_dropped), (2, 0));
    let hits = addresses(&index, "Hauptstraße 5", (48.0, 11.02));
    assert_eq!(hits.len(), 2);
    let mut towns: Vec<_> = hits.iter().map(|h| h.town.clone().unwrap()).collect();
    towns.sort();
    assert_eq!(towns, ["Alpha", "Beta"]);
    for hit in &hits {
        assert_eq!(hit.kind, Kind::Address);
        assert_eq!(hit.name, "Hauptstraße 5");
        let expected = if hit.town.as_deref() == Some("Alpha") {
            11.001
        } else {
            11.041
        };
        assert!((hit.lon - expected).abs() < 1e-9);
    }
}

#[test]
fn address_too_far_from_street_is_dropped() {
    // 0.0072 degrees of latitude are about 800 m.
    let (_, info) = built(
        "far",
        &[
            way(10, "Hauptstraße", &[(48.0, 11.0), (48.0, 11.002)]),
            address(20, "Hauptstraße", "5", 48.0072, 11.001),
        ],
    );
    assert_eq!((info.addresses, info.addresses_dropped), (0, 1));
}

#[test]
fn addr_place_goes_to_place_entry() {
    let (index, info) = built(
        "addr-place",
        &[
            place(1, "village", "Jachenau", 48.0, 11.0),
            place_address(20, "Jachenau", "12", 48.009, 11.0),
        ],
    );
    assert_eq!((info.addresses, info.addresses_dropped), (1, 0));
    let hits = addresses(&index, "Jachenau 12", (48.0, 11.0));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "Jachenau 12");
    let owner = index
        .search("Jachenau", None, 5)
        .unwrap()
        .into_iter()
        .find(|h| h.kind == Kind::Place)
        .unwrap();
    assert_eq!(hits[0].id, owner.id);
}

#[test]
fn addr_place_without_place_becomes_street_entry() {
    let group = |first: u32, lat: f64| {
        vec![
            place_address(first, "Point", "1", lat, 11.0),
            place_address(first + 1, "Point", "2", lat, 11.001),
            place_address(first + 2, "Point", "3", lat, 11.002),
        ]
    };
    let mut features = group(20, 48.0);
    let (index, info) = built("pseudo", &features);
    assert_eq!(
        (info.streets, info.addresses, info.addresses_dropped),
        (1, 3, 0)
    );
    let found: Vec<_> = index
        .search("Point", None, 10)
        .unwrap()
        .into_iter()
        .filter(|h| h.kind == Kind::Street)
        .collect();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].name, "Point");
    // Marked, so that the search treats it like a place.
    assert_eq!(found[0].subtype.as_deref(), Some("addr_place"));
    let hits = addresses(&index, "Point 2", (48.0, 11.0));
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "Point 2");
    assert!(hits[0].town_named);

    // A second group 5 km away is its own entry.
    features.extend(group(30, 48.045));
    let (index, info) = built("pseudo-two", &features);
    assert_eq!((info.streets, info.addresses), (2, 6));
    let streets = index
        .search("Point", None, 10)
        .unwrap()
        .into_iter()
        .filter(|h| h.kind == Kind::Street)
        .count();
    assert_eq!(streets, 2);
}

#[test]
fn node_and_building_same_address_once() {
    let building = json!({
        "type": "Feature",
        "id": "a100",
        "properties": { "building": "yes", "addr:street": "Marktstraße", "addr:housenumber": "12" },
        "geometry": { "type": "Polygon", "coordinates": [[
            [11.0005, 48.0002], [11.0007, 48.0002], [11.0007, 48.0003],
            [11.0005, 48.0003], [11.0005, 48.0002]
        ]] },
    });
    let (index, info) = built(
        "dup",
        &[
            way(10, "Marktstraße", &[(48.0, 11.0), (48.0, 11.002)]),
            address(20, "Marktstraße", "12", 48.0002, 11.0006),
            building,
        ],
    );
    assert_eq!((info.addresses, info.addresses_dropped), (1, 0));
    assert_eq!(addresses(&index, "Marktstraße 12", (48.0, 11.0)).len(), 1);
}

#[test]
fn poi_with_address_stays_poi_and_is_address() {
    let restaurant = node(
        20,
        json!({
            "amenity": "restaurant", "name": "Gasthof Post",
            "addr:street": "Marktstraße", "addr:housenumber": "3",
        }),
        48.0002,
        11.001,
    );
    let (index, info) = built(
        "poi",
        &[
            way(10, "Marktstraße", &[(48.0, 11.0), (48.0, 11.002)]),
            restaurant,
        ],
    );
    assert_eq!((info.pois, info.addresses), (1, 1));
    let pois = index.search("Gasthof", None, 5).unwrap();
    assert!(pois.iter().any(|h| h.kind == Kind::Poi));
    assert_eq!(addresses(&index, "Marktstraße 3", (48.0, 11.0)).len(), 1);
}

#[test]
fn area_tagged_as_place_with_address_is_not_a_place() {
    let area = json!({
        "type": "Feature",
        "id": "a200",
        "properties": { "place": "village", "name": "Flaeche", "addr:housenumber": "1" },
        "geometry": { "type": "Polygon", "coordinates": [[
            [11.0, 48.0], [11.001, 48.0], [11.001, 48.001], [11.0, 48.001], [11.0, 48.0]
        ]] },
    });
    let (_, info) = built(
        "area-place",
        &[place(1, "village", "Echtdorf", 48.1, 11.1), area],
    );
    assert_eq!(info.places, 1);
}

#[test]
fn dropped_node_and_building_count_once() {
    let building = json!({
        "type": "Feature",
        "id": "a100",
        "properties": { "building": "yes", "addr:street": "Fehlweg", "addr:housenumber": "12" },
        "geometry": { "type": "Polygon", "coordinates": [[
            [11.0005, 48.0002], [11.0007, 48.0002], [11.0007, 48.0003],
            [11.0005, 48.0003], [11.0005, 48.0002]
        ]] },
    });
    let (_, info) = built(
        "dup-dropped",
        &[
            address(20, "Fehlweg", "12", 48.0002, 11.0006),
            building,
            address(21, "Fehlweg", "14", 48.0002, 11.0008),
            // The same address in another place is another house.
            address(22, "Fehlweg", "12", 48.1, 11.0),
        ],
    );
    assert_eq!((info.addresses, info.addresses_dropped), (0, 3));
}

#[test]
fn same_input_gives_same_entries() {
    // Eight addr:place names without a place, each in two groups 5 km apart.
    let mut features = Vec::new();
    let mut id = 100;
    for (n, name) in [
        "Au", "Bichl", "Point", "Reut", "Schwaig", "Tal", "Wies", "Zell",
    ]
    .iter()
    .enumerate()
    {
        for lat in [48.0, 48.045] {
            features.push(place_address(id, name, "1", lat, 11.0 + 0.01 * n as f64));
            id += 1;
        }
    }
    let entries = |run: usize| -> Vec<(i64, String, f64, f64)> {
        let dir = temp(&format!("same-{run}"));
        let input = dir.join("input.geojsonseq");
        let text: String = features.iter().map(|f| format!("\u{1e}{f}\n")).collect();
        std::fs::write(&input, text).unwrap();
        let output = dir.join("search.sqlite");
        build(&input, &output, None).unwrap();
        let conn = rusqlite::Connection::open(&output).unwrap();
        let mut stmt = conn
            .prepare("SELECT id, name, lat, lon FROM entry ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
    };
    let first = entries(0);
    assert_eq!(first.len(), 16);
    for run in 1..4 {
        assert_eq!(entries(run), first, "run {run}");
    }
}
