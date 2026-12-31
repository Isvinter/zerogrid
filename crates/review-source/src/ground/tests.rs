#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod huts;
mod keeping;
mod languages;
mod regions;
mod writer;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use core_book::review::{Ground, Place, PlaceKind};
use core_maps::{ArchiveInfo, RegionStore, TileType, write_archive};
use core_search::{Category, Entry, Kind, SearchWriter};
use tempfile::TempDir;

use super::*;
use writer::Is::{Float, Text, Whole};
use writer::{Is, Spot, heights_png, peaks_tile, tile_of};

const EXTENT: i32 = 4096;
/// The tile of zoom 14 most is made up in, and its place in degrees.
const TILE: (u32, u32) = (8692, 5748);

/// Of the point this far into [`TILE`].
fn spot([x, y]: [i32; 2]) -> [f64; 2] {
    let part = |value: i32| f64::from(value) / f64::from(EXTENT);
    position(14, f64::from(TILE.0) + part(x), f64::from(TILE.1) + part(y))
}

/// So many metres to the north.
fn north([lat, lon]: [f64; 2], metres: f64) -> [f64; 2] {
    [lat + metres / 111_195.0, lon]
}

fn entry(kind: Kind, subtype: &str, name: &str, at: [f64; 2]) -> Entry {
    Entry {
        kind,
        category: (kind == Kind::Poi).then_some(Category::Lodging),
        subtype: Some(subtype.to_string()),
        name: name.to_string(),
        alt_names: Vec::new(),
        town: None,
        town_names: Vec::new(),
        lat: at[0],
        lon: at[1],
    }
}

fn hut(name: &str, at: [f64; 2]) -> Entry {
    entry(Kind::Poi, "tourism=alpine_hut", name, at)
}

fn village(name: &str, at: [f64; 2]) -> Entry {
    entry(Kind::Place, "village", name, at)
}

type Tiles = Vec<(u8, u32, u32, Vec<u8>)>;

/// What a region is made up of.
#[derive(Default)]
struct Region {
    basemap: Tiles,
    outdoor: Tiles,
    dem: Tiles,
    entries: Vec<Entry>,
}

impl Region {
    fn peaks(spots: &[Spot]) -> Region {
        Region {
            basemap: vec![(14, TILE.0, TILE.1, peaks_tile(spots))],
            ..Region::default()
        }
    }
}

/// A data folder with these regions, `a`, `b` and so on.
fn data_with(regions: Vec<Region>) -> TempDir {
    let data = tempfile::tempdir().unwrap();
    for (id, region) in ["a", "b", "c"].into_iter().zip(regions) {
        let dir = data.path().join("regions").join(id);
        fs::create_dir_all(&dir).unwrap();
        for (name, tile_type, tiles) in [
            ("basemap.pmtiles", TileType::Mvt, region.basemap),
            ("outdoor.pmtiles", TileType::Mvt, region.outdoor),
            ("dem.pmtiles", TileType::Png, region.dem),
        ] {
            let bounds = [-180.0, -85.0, 180.0, 85.0];
            let info = ArchiveInfo { tile_type, bounds };
            write_archive(&dir.join(name), tiles, &info).unwrap();
        }
        let mut writer = SearchWriter::create(&dir.join("search.sqlite"), None).unwrap();
        for entry in &region.entries {
            writer.add(entry).unwrap();
        }
        writer.finish().unwrap();
        let files = [
            "basemap.pmtiles",
            "outdoor.pmtiles",
            "dem.pmtiles",
            "search.sqlite",
        ];
        let files = files.map(|name| {
            let size = fs::metadata(dir.join(name)).unwrap().len();
            let sum = "0".repeat(64);
            format!(r#"{{"name":"{name}","size":{size},"sha256":"{sum}"}}"#)
        });
        let manifest = format!(
            r#"{{"format":1,"id":"{id}","name":"{id}","bbox":[-180,-85,180,85],"version":"1",
                "attribution":[],"files":[{}],"size":1}}"#,
            files.join(",")
        );
        fs::write(dir.join("manifest.json"), manifest).unwrap();
    }
    data
}

fn names(places: &[Place]) -> Vec<&str> {
    places.iter().map(|place| place.name.as_str()).collect()
}

/// What is there around the middle of [`TILE`].
fn around(maps: &Maps, within_m: f64) -> Vec<Place> {
    maps.places(spot([2048, 2048]), within_m)
}

#[test]
fn peaks_and_passes_have_name_kind_place_and_height() {
    let data = data_with(vec![Region::peaks(&[
        (
            [2048, 2048],
            &[
                ("class", Text("peak")),
                ("name", Text("Example Peak")),
                ("name_de", Text(" Beispielspitze ")),
                ("ele", Whole(2104)),
            ],
        ),
        (
            [2048, 2148],
            &[
                ("class", Text("saddle")),
                ("name", Text("Musterjoch")),
                ("name_de", Text("")),
                ("ele", Float(1803.6)),
            ],
        ),
        (
            [2048, 2248],
            &[("class", Text("peak")), ("name", Text("Ohne Höhe"))],
        ),
        (
            [2048, 2348],
            &[
                ("class", Text("peak")),
                ("name", Text("Höhe als Wort")),
                ("ele", Text("hoch")),
            ],
        ),
        (
            [2048, 2448],
            &[
                ("class", Text("peak")),
                ("name", Text("Unsinnige Höhe")),
                ("ele", Float(1e300)),
            ],
        ),
        // Without a name, and of another kind.
        ([2048, 2048], &[("class", Text("peak")), ("ele", Whole(9))]),
        (
            [2048, 2048],
            &[("class", Text("cliff")), ("name", Text("Wand"))],
        ),
        ([2048, 2048], &[("name", Text("Irgendwas"))]),
    ])]);
    let maps = Maps::open(data.path()).unwrap();
    let found = around(&maps, 500.0);
    assert_eq!(
        names(&found),
        [
            "Beispielspitze",
            "Musterjoch",
            "Ohne Höhe",
            "Höhe als Wort",
            "Unsinnige Höhe"
        ]
    );
    assert_eq!(found[0].kind, PlaceKind::Peak);
    assert_eq!(found[1].kind, PlaceKind::Pass);
    let heights: Vec<_> = found.iter().map(|place| place.ele).collect();
    assert_eq!(heights, [Some(2104), Some(1804), None, None, None]);
    let [lat, lon] = found[1].at;
    let there = spot([2048, 2148]);
    assert!((lat - there[0]).abs() < 1e-9 && (lon - there[1]).abs() < 1e-9);
}

/// Two of the same name in one feature, as tiles may have them.
#[test]
fn every_point_of_a_feature_counts() {
    let props: &[(&str, Is)] = &[("class", Text("peak")), ("name", Text("Zwillinge"))];
    let twins = writer::tile_of_many("mountain_peak", &[(&[[2048, 2048], [2048, 2348]], props)]);
    let data = data_with(vec![Region {
        basemap: vec![(14, TILE.0, TILE.1, twins)],
        ..Region::default()
    }]);
    let maps = Maps::open(data.path()).unwrap();
    assert_eq!(names(&around(&maps, 500.0)), ["Zwillinge", "Zwillinge"]);
}

#[test]
fn a_volcano_is_a_peak() {
    let props: &[(&str, Is)] = &[("class", Text("volcano")), ("name", Text("Feuerberg"))];
    let data = data_with(vec![Region::peaks(&[([2048, 2048], props)])]);
    let found = around(&Maps::open(data.path()).unwrap(), 500.0);
    assert_eq!(names(&found), ["Feuerberg"]);
    assert_eq!(found[0].kind, PlaceKind::Peak);
}

#[test]
fn a_peak_of_another_layer_is_none() {
    let props: &[(&str, Is)] = &[("class", Text("peak")), ("name", Text("Falsch"))];
    let tile = tile_of("poi", &[([2048, 2048], props)]);
    let data = data_with(vec![Region {
        basemap: vec![(14, TILE.0, TILE.1, tile)],
        ..Region::default()
    }]);
    assert!(around(&Maps::open(data.path()).unwrap(), 500.0).is_empty());
}

/// The nearest first, whatever their kind, and none beyond the radius.
#[test]
fn everything_near_is_found_in_order() {
    let here = spot([2048, 2048]);
    let mut region = Region::peaks(&[(
        [2048, 2048],
        &[("class", Text("peak")), ("name", Text("Gipfel"))],
    )]);
    region.entries = vec![
        village("Dorf", north(here, 4_990.0)),
        village("Zu weit", north(here, 5_010.0)),
        hut("Hütte", north(here, 90.0)),
        entry(Kind::Poi, "tourism=hotel", "Hotel", here),
        entry(Kind::Place, "postcode", "12345", here),
        entry(Kind::Place, "part", "Viertel", here),
        entry(Kind::Street, "road", "Weg", here),
        hut("", here),
    ];
    let data = data_with(vec![region]);
    let maps = Maps::open(data.path()).unwrap();
    let found = around(&maps, 5_000.0);
    assert_eq!(names(&found), ["Gipfel", "Hütte", "Dorf"]);
    let kinds: Vec<_> = found.iter().map(|place| place.kind).collect();
    assert_eq!(kinds, [PlaceKind::Peak, PlaceKind::Hut, PlaceKind::Town]);
    assert_eq!(names(&around(&maps, 91.0)), ["Gipfel", "Hütte"]);
    assert_eq!(names(&around(&maps, 89.0)), ["Gipfel"]);
}

/// Of a place the maps give no size, as those of older ones.
#[test]
fn a_place_of_unknown_size_is_a_settlement() {
    let mut old = village("Dorf", spot([2048, 2048]));
    old.subtype = None;
    let data = data_with(vec![Region {
        entries: vec![old],
        ..Region::default()
    }]);
    let maps = Maps::open(data.path()).unwrap();
    assert_eq!(names(&around(&maps, 100.0)), ["Dorf"]);
}

#[test]
fn a_place_beyond_the_180th_meridian_is_near() {
    let last = (1 << 14) - 1;
    let props = |name| [("class", Text("peak")), ("name", Text(name))];
    let (east, west) = (props("Im Osten"), props("Im Westen"));
    let data = data_with(vec![Region {
        basemap: vec![
            (14, last, 5748, peaks_tile(&[([4000, 0], &east)])),
            (14, 0, 5748, peaks_tile(&[([100, 0], &west)])),
        ],
        entries: vec![village("Dorf", [47.2, -179.999])],
        ..Region::default()
    }]);
    let maps = Maps::open(data.path()).unwrap();
    let [lat, _] = position(14, 0.0, 5748.0);
    let found = maps.places([lat, 179.9999], 500.0);
    assert_eq!(names(&found), ["Im Osten", "Im Westen"]);
    assert_eq!(names(&maps.places([47.2, 179.999], 500.0)), ["Dorf"]);
}

#[test]
fn a_place_that_is_none_has_nothing_near() {
    let here = spot([2048, 2048]);
    let data = data_with(vec![Region {
        entries: vec![village("Dorf", here)],
        ..Region::default()
    }]);
    let maps = Maps::open(data.path()).unwrap();
    for at in [
        [f64::NAN, 11.0],
        [47.0, f64::INFINITY],
        [47.0, 1e300],
        [91.0, 11.0],
    ] {
        assert!(maps.places(at, 5_000.0).is_empty());
    }
    for within in [f64::NAN, -1.0] {
        assert!(maps.places(here, within).is_empty());
    }
    // As far as it goes, and in finite time.
    assert_eq!(names(&maps.places(here, f64::INFINITY)), ["Dorf"]);
    assert!(maps.places([90.0, 11.0], 5_000.0).is_empty());
}
