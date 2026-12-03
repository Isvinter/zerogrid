//! Postcodes: one search entry for each group of addresses with one postcode.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::path::PathBuf;

use core_maps::SearchInfo;
use core_search::{Hit, Kind, SearchIndex};
use search_index::build;
use serde_json::{Value, json};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("search-plz-{}-{name}", std::process::id()));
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

/// A house with a postcode and, optionally, a city.
fn house(id: u32, plz: &str, city: Option<&str>, lat: f64, lon: f64) -> Value {
    let mut tags = json!({
        "addr:street": "Hauptstraße", "addr:housenumber": id.to_string(),
        "addr:postcode": plz,
    });
    if let Some(city) = city {
        tags["addr:city"] = json!(city);
    }
    node(id, tags, lat, lon)
}

fn built(name: &str, features: &[Value]) -> (SearchIndex, SearchInfo, PathBuf) {
    let dir = temp(name);
    let input = dir.join("input.geojsonseq");
    let text: String = features.iter().map(|f| format!("\u{1e}{f}\n")).collect();
    std::fs::write(&input, text).unwrap();
    let output = dir.join("search.sqlite");
    let info = build(&input, &output, None).unwrap();
    (SearchIndex::open(&output).unwrap(), info, output)
}

fn postcodes(index: &SearchIndex, text: &str) -> Vec<Hit> {
    index
        .search(text, None, 20)
        .unwrap()
        .into_iter()
        .filter(|h| h.kind == Kind::Place && h.subtype.as_deref() == Some("postcode"))
        .collect()
}

fn street() -> Value {
    way(100, "Hauptstraße", &[(47.76, 11.55), (47.76, 11.56)])
}

#[test]
fn postcode_entry_from_addresses() {
    let (index, info, _) = built(
        "basic",
        &[
            street(),
            house(1, "83646", Some("Bad Tölz"), 47.76, 11.555),
            house(2, "83646", Some("Bad Tölz"), 47.7601, 11.556),
            house(3, "83646", Some("Bad Tölz"), 47.7602, 11.557),
        ],
    );
    assert_eq!(info.postcodes, 1);
    let hits = postcodes(&index, "83646");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].name, "83646");
    assert_eq!(hits[0].town.as_deref(), Some("Bad Tölz"));
}

#[test]
fn same_postcode_far_apart_gives_two() {
    let (index, info, _) = built(
        "far",
        &[
            house(1, "39100", Some("Bozen"), 46.50, 11.35),
            house(2, "39100", Some("Bozen"), 46.5001, 11.3501),
            house(3, "39100", Some("Nordstadt"), 49.20, 11.35),
        ],
    );
    assert_eq!(info.postcodes, 2);
    assert_eq!(postcodes(&index, "39100").len(), 2);
}

#[test]
fn city_majority_wins() {
    let (index, _, _) = built(
        "majority",
        &[
            house(1, "83646", Some("Wackersberg"), 47.76, 11.55),
            house(2, "83646", Some("Bad Tölz"), 47.7601, 11.5501),
            house(3, "83646", Some("Bad Tölz"), 47.7602, 11.5502),
        ],
    );
    let hits = postcodes(&index, "83646");
    assert_eq!(hits[0].town.as_deref(), Some("Bad Tölz"));
}

#[test]
fn without_city_town_is_located() {
    let (index, _, _) = built(
        "located",
        &[
            place(1, "town", "Bad Tölz", 47.76, 11.555),
            house(1001, "83646", None, 47.76, 11.555),
        ],
    );
    let hits = postcodes(&index, "83646");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].town.as_deref(), Some("Bad Tölz"));
}

#[test]
fn dropped_addresses_still_count() {
    // No street of that name exists, so the address itself is dropped.
    let (index, info, _) = built(
        "dropped",
        &[house(1, "83646", Some("Bad Tölz"), 47.76, 11.555)],
    );
    assert_eq!((info.addresses, info.addresses_dropped), (0, 1));
    assert_eq!(info.postcodes, 1);
    assert_eq!(postcodes(&index, "83646").len(), 1);
}

#[test]
fn postcodes_deterministic() {
    let features = [
        street(),
        house(1, "83646", Some("Bad Tölz"), 47.76, 11.555),
        house(2, "83647", Some("Lenggries"), 47.68, 11.57),
        house(3, "83646", Some("Bad Tölz"), 47.7601, 11.556),
        house(4, "39100", Some("Bozen"), 46.5, 11.35),
        house(5, "39100", Some("Nordstadt"), 49.2, 11.35),
    ];
    let rows = |name| {
        let (_, _, output) = built(name, &features);
        let conn = rusqlite::Connection::open(output).unwrap();
        let mut stmt = conn
            .prepare("SELECT kind, subtype, name, town, lat, lon FROM entry ORDER BY id")
            .unwrap();
        stmt.query_map([], |r| {
            Ok(format!(
                "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
                r.get::<_, i64>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                r.get::<_, Option<String>>(3)?,
                r.get::<_, f64>(4)?,
                r.get::<_, f64>(5)?
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap()
    };
    assert_eq!(rows("det-a"), rows("det-b"));
}

#[test]
fn dense_postcode_is_fast_and_one_entry() {
    // 20 000 houses on a 140 x 140 grid, about 50 m apart.
    let mut features = vec![street()];
    for n in 0..20_000u32 {
        let (row, col) = (n / 140, n % 140);
        features.push(house(
            n + 1,
            "83646",
            Some("Bad Tölz"),
            47.70 + f64::from(row) * 0.00045,
            11.50 + f64::from(col) * 0.00066,
        ));
    }
    let started = std::time::Instant::now();
    let (index, info, _) = built("dense", &features);
    assert_eq!(info.postcodes, 1);
    assert_eq!(postcodes(&index, "83646").len(), 1);
    assert!(started.elapsed().as_secs_f64() < 2.0);
}

/// The postcode entries a single house with the raw value `raw` produces.
fn codes_of(name: &str, raw: &str) -> Vec<String> {
    let (_, info, output) = built(name, &[street(), house(1, raw, None, 47.76, 11.555)]);
    let conn = rusqlite::Connection::open(output).unwrap();
    let mut stmt = conn
        .prepare("SELECT name FROM entry WHERE subtype = 'postcode' ORDER BY name")
        .unwrap();
    let codes: Vec<String> = stmt
        .query_map([], |r| r.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert_eq!(info.postcodes as usize, codes.len());
    codes
}

fn strings(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

#[test]
fn junk_postcode_with_note_keeps_leading_digits() {
    assert_eq!(
        codes_of(
            "junk-note",
            "33059 Fiumicello Villa Vicentina, aggiornatati i civici 1-9"
        ),
        strings(&["33059"])
    );
}

#[test]
fn junk_postcode_too_few_digits_dropped() {
    assert!(codes_of("junk-12l", "12L").is_empty());
}

#[test]
fn junk_postcode_range_dropped() {
    assert!(codes_of("junk-range", "34121-34151").is_empty());
}

#[test]
fn junk_postcode_list_with_range_keeps_plain_part() {
    assert_eq!(codes_of("junk-list", "7408,7422-24"), strings(&["7408"]));
}

#[test]
fn postcode_with_town_name_keeps_digits() {
    assert_eq!(codes_of("junk-town", "38074 Dro"), strings(&["38074"]));
}

#[test]
fn country_prefix_is_stripped() {
    assert_eq!(codes_of("prefix-d", "D-83646"), strings(&["83646"]));
    assert_eq!(codes_of("prefix-ch", "CH-8001"), strings(&["8001"]));
}

#[test]
fn semicolon_list_gives_each_postcode() {
    assert_eq!(
        codes_of("semi", "83646;83647"),
        strings(&["83646", "83647"])
    );
}

#[test]
fn non_ascii_values_do_not_panic() {
    for raw in ["1ä", "aä", "xxä", "12ä4"] {
        let _ = codes_of("non-ascii", raw);
    }
    assert!(codes_of("non-ascii-short", "1ä").is_empty());
}
