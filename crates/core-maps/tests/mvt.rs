//! Decoding of Mapbox Vector Tiles.
#![allow(clippy::unwrap_used)]

use core_maps::mvt::{Geometry, decode, decode_layer};
use serde_json::json;

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn field(out: &mut Vec<u8>, number: u64, data: &[u8]) {
    varint(out, number << 3 | 2);
    varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

fn uint(out: &mut Vec<u8>, number: u64, value: u64) {
    varint(out, number << 3);
    varint(out, value);
}

fn packed(values: &[u64]) -> Vec<u8> {
    let mut out = Vec::new();
    for v in values {
        varint(&mut out, *v);
    }
    out
}

fn feature(tags: &[u64], geom_type: u64, geometry: &[u64]) -> Vec<u8> {
    let mut f = Vec::new();
    field(&mut f, 2, &packed(tags));
    uint(&mut f, 3, geom_type);
    field(&mut f, 4, &packed(geometry));
    f
}

/// Layer `flying`: a takeoff point with winch, a power line with voltage and ratio.
fn sample_tile() -> Vec<u8> {
    let mut layer = Vec::new();
    uint(&mut layer, 15, 2);
    field(&mut layer, 1, b"flying");
    // feature 0: kind=takeoff, winch=true; feature 1: kind=power_line, voltage=110, ratio=0.5
    field(&mut layer, 2, &feature(&[0, 0, 1, 1], 1, &[9, 50, 50]));
    field(
        &mut layer,
        2,
        &feature(&[0, 2, 2, 3, 3, 4], 2, &[9, 0, 0, 10, 20, 20]),
    );
    for key in ["kind", "winch", "voltage", "ratio"] {
        field(&mut layer, 3, key.as_bytes());
    }
    let mut takeoff = Vec::new();
    field(&mut takeoff, 1, b"takeoff");
    let mut yes = Vec::new();
    uint(&mut yes, 7, 1);
    let mut power = Vec::new();
    field(&mut power, 1, b"power_line");
    let mut volts = Vec::new();
    uint(&mut volts, 6, 220); // zigzag(110)
    let mut ratio = Vec::new();
    varint(&mut ratio, 3 << 3 | 1);
    ratio.extend_from_slice(&0.5f64.to_le_bytes());
    for value in [takeoff, yes, power, volts, ratio] {
        field(&mut layer, 4, &value);
    }
    uint(&mut layer, 5, 4096);
    let mut tile = Vec::new();
    field(&mut tile, 3, &layer);
    tile
}

#[test]
fn decodes_layer_geometry_and_typed_properties() {
    let layers = decode(&sample_tile());
    assert_eq!(layers.len(), 1);
    assert_eq!(layers[0].name, "flying");
    let features = &layers[0].features;
    assert_eq!(features.len(), 2);
    assert_eq!(features[0].geometry, Geometry::Point);
    assert_eq!(features[0].props["kind"], json!("takeoff"));
    assert_eq!(features[0].props["winch"], json!(true));
    assert_eq!(features[1].geometry, Geometry::Line);
    assert_eq!(features[1].props["voltage"], json!(110));
    assert_eq!(features[1].props["ratio"], json!(0.5));
}

#[test]
fn empty_tile_has_no_layers() {
    assert!(decode(&[]).is_empty());
}

/// Of a move, a line or the end of a ring.
fn command(id: u64, count: u64) -> u64 {
    count << 3 | id
}

fn zigzag(value: i64) -> u64 {
    ((value << 1) ^ (value >> 63)) as u64
}

/// A layer `spots` with one point feature of this geometry and extent.
fn spots(geometry: &[u64], extent: Option<u64>) -> Vec<u8> {
    let mut layer = Vec::new();
    field(&mut layer, 1, b"spots");
    field(&mut layer, 2, &feature(&[], 1, geometry));
    if let Some(extent) = extent {
        uint(&mut layer, 5, extent);
    }
    let mut tile = Vec::new();
    field(&mut tile, 3, &layer);
    tile
}

fn points(geometry: &[u64]) -> Vec<[i32; 2]> {
    let layer = decode_layer(&spots(geometry, None), "spots").unwrap();
    layer.features[0].points.clone()
}

#[test]
fn points_are_positions_in_the_tile() {
    let layers = decode(&sample_tile());
    assert_eq!(layers[0].extent, 4096);
    assert_eq!(layers[0].features[0].points, [[25, 25]]);
    assert_eq!(layers[0].features[1].points, [[0, 0], [10, 10]]);
}

/// Each is told from the one before; the buffer around a tile has negative ones.
#[test]
fn points_follow_one_another() {
    let several = [
        command(1, 3),
        zigzag(5),
        zigzag(-7),
        zigzag(-10),
        zigzag(4107),
        zigzag(0),
        zigzag(0),
    ];
    assert_eq!(points(&several), [[5, -7], [-5, 4100], [-5, 4100]]);
    let ring = [
        command(1, 1),
        zigzag(1),
        zigzag(1),
        command(2, 2),
        zigzag(4),
        zigzag(0),
        zigzag(0),
        zigzag(4),
        command(7, 1),
        command(1, 1),
        zigzag(1),
        zigzag(1),
    ];
    assert_eq!(points(&ring), [[1, 1], [5, 1], [5, 5], [6, 6]]);
}

#[test]
fn the_extent_is_that_of_the_layer() {
    let extent = |given| decode(&spots(&[], given))[0].extent;
    assert_eq!(extent(Some(512)), 512);
    // As the specification says, and so that nobody divides by nothing.
    assert_eq!(extent(None), 4096);
    assert_eq!(extent(Some(0)), 4096);
    assert_eq!(extent(Some(u64::MAX)), 4096);
}

#[test]
fn one_layer_is_read_without_the_others() {
    let mut tile = sample_tile();
    tile.extend(spots(&[command(1, 1), zigzag(3), zigzag(4)], None));
    assert_eq!(decode(&tile).len(), 2);
    let layer = decode_layer(&tile, "spots").unwrap();
    assert_eq!(layer.features[0].points, [[3, 4]]);
    assert_eq!(decode_layer(&tile, "flying").unwrap(), decode(&tile)[0]);
    assert!(decode_layer(&tile, "roads").is_none());
    assert!(decode_layer(&[], "spots").is_none());
}

#[test]
fn a_damaged_geometry_gives_what_is_whole() {
    // More points announced than there are, half a point, an unknown command.
    assert_eq!(points(&[command(1, 1 << 40), 2, 2, 2]), [[1, 1]]);
    assert_eq!(
        points(&[command(1, 1), 2, 2, command(5, 1), 2, 2]),
        [[1, 1]]
    );
    // Beyond every tile.
    let far = [command(1, 2), 2, 2, u64::MAX, u64::MAX - 1];
    assert_eq!(points(&far), [[1, 1]]);
}

#[test]
fn a_damaged_tile_never_panics() {
    let tile = sample_tile();
    for end in 0..tile.len() {
        decode(&tile[..end]);
        decode_layer(&tile[..end], "flying");
    }
    for at in 0..tile.len() {
        for byte in 0..=u8::MAX {
            let mut damaged = tile.clone();
            damaged[at] = byte;
            decode(&damaged);
            decode_layer(&damaged, "flying");
        }
    }
}

/// Each feature has a copy of its properties, so a small tile could fill the memory.
#[test]
fn what_a_layer_takes_up_is_bounded() {
    let long = "x".repeat(1 << 20);
    let mut layer = Vec::new();
    field(&mut layer, 1, b"spots");
    for _ in 0..200 {
        let spot = feature(&[0, 0], 1, &[command(1, 1), zigzag(3), zigzag(4)]);
        field(&mut layer, 2, &spot);
    }
    field(&mut layer, 3, b"name");
    let mut value = Vec::new();
    field(&mut value, 1, long.as_bytes());
    field(&mut layer, 4, &value);
    let mut tile = Vec::new();
    field(&mut tile, 3, &layer);
    let features = decode(&tile).remove(0).features;
    assert!((20..=64).contains(&features.len()), "{}", features.len());
    assert!(features.iter().all(|f| f.props["name"] == json!(long)));
    assert!(features.iter().all(|f| f.points == [[3, 4]]));
}
