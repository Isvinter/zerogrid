//! A tile at the border of two regions.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;

use common::temp_dir;
use core_maps::{ArchiveInfo, Layer, RegionStore, TileType, write_archive};

const WORLD: [f64; 4] = [-180.0, -85.0, 180.0, 85.0];

/// Puts a region with this content of tile 1/0/0 below `dir`.
fn region(dir: &Path, id: &str, bbox: [f64; 4], content: &[u8]) {
    let dir = dir.join(id);
    std::fs::create_dir_all(&dir).unwrap();
    let info = ArchiveInfo {
        tile_type: TileType::Mvt,
        bounds: bbox,
    };
    let archive = dir.join("basemap.pmtiles");
    let size = write_archive(&archive, vec![(1, 0, 0, content.to_vec())], &info).unwrap();
    let manifest = serde_json::json!({
        "format": 1, "id": id, "name": id, "bbox": bbox, "version": "1", "attribution": [],
        "files": [{ "name": "basemap.pmtiles", "size": size, "sha256": "0".repeat(64) }], "size": size,
    });
    std::fs::write(dir.join("manifest.json"), manifest.to_string()).unwrap();
}

fn contents(store: &RegionStore) -> Vec<Vec<u8>> {
    store.tiles(Layer::Basemap, 1, 0, 0)
}

#[test]
fn every_enabled_region_gives_its_tile() {
    let dir = temp_dir("tiles-of-all");
    region(&dir, "a", WORLD, b"of a");
    region(&dir, "b", WORLD, b"of b");
    // It lies elsewhere.
    region(&dir, "c", [10.0, -40.0, 20.0, -30.0], b"of c");
    let store = RegionStore::open(&dir).unwrap();
    assert_eq!(contents(&store), [b"of a", b"of b"]);
    assert!(store.tiles(Layer::Outdoor, 1, 0, 0).is_empty());
    assert!(store.tiles(Layer::Basemap, 1, 2, 0).is_empty());
    assert!(store.tiles(Layer::Basemap, 40, 0, 0).is_empty());

    store.set_enabled("a", false).unwrap();
    assert_eq!(contents(&store), [b"of b"]);
}

#[test]
fn a_damaged_region_does_not_hide_the_others() {
    let dir = temp_dir("tiles-damaged");
    region(&dir, "a", WORLD, b"of a, and rather long");
    region(&dir, "b", WORLD, b"of b");
    let archive = dir.join("a/basemap.pmtiles");
    let bytes = std::fs::read(&archive).unwrap();
    std::fs::write(&archive, &bytes[..bytes.len() - 5]).unwrap();
    let store = RegionStore::open(&dir).unwrap();
    assert!(store.tile(Layer::Basemap, 1, 0, 0).is_err());
    assert_eq!(contents(&store), [b"of b"]);
}
