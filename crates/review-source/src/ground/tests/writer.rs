//! Writes tiles as the regions have them.

use super::EXTENT;
use Is::{Float, Text, Whole};

fn varint(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push((value & 0x7f) as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

fn bytes(out: &mut Vec<u8>, number: u64, data: &[u8]) {
    varint(out, number << 3 | 2);
    varint(out, data.len() as u64);
    out.extend_from_slice(data);
}

fn uint(out: &mut Vec<u8>, number: u64, value: u64) {
    varint(out, number << 3);
    varint(out, value);
}

fn zigzag(value: i32) -> u64 {
    ((i64::from(value) << 1) ^ (i64::from(value) >> 63)) as u64
}

/// A value as the tiles have it.
pub enum Is<'a> {
    Text(&'a str),
    Whole(i64),
    Float(f64),
}

/// A point of the layer with its properties.
pub type Spot<'a> = ([i32; 2], &'a [(&'a str, Is<'a>)]);

/// Several of them.
pub type Spots<'a> = (&'a [[i32; 2]], &'a [(&'a str, Is<'a>)]);

/// A vector tile with one layer.
pub fn tile_of(layer_name: &str, spots: &[Spot]) -> Vec<u8> {
    let spots: Vec<_> = spots
        .iter()
        .map(|(at, props)| (std::slice::from_ref(at), *props))
        .collect();
    tile_of_many(layer_name, &spots)
}

/// The same with features of several points.
pub fn tile_of_many(layer_name: &str, spots: &[Spots]) -> Vec<u8> {
    let (mut keys, mut values, mut features) = (Vec::new(), Vec::new(), Vec::new());
    for (points, props) in spots {
        let mut tags = Vec::new();
        for (key, value) in *props {
            varint(&mut tags, keys.len() as u64);
            varint(&mut tags, values.len() as u64);
            keys.push(*key);
            let mut encoded = Vec::new();
            match value {
                Text(text) => bytes(&mut encoded, 1, text.as_bytes()),
                Whole(number) => uint(&mut encoded, 4, *number as u64),
                Float(number) => {
                    varint(&mut encoded, 3 << 3 | 1);
                    encoded.extend_from_slice(&number.to_le_bytes());
                }
            }
            values.push(encoded);
        }
        let mut geometry = Vec::new();
        varint(&mut geometry, (points.len() as u64) << 3 | 1);
        let mut before = [0, 0];
        for at in *points {
            varint(&mut geometry, zigzag(at[0] - before[0]));
            varint(&mut geometry, zigzag(at[1] - before[1]));
            before = *at;
        }
        let mut feature = Vec::new();
        bytes(&mut feature, 2, &tags);
        uint(&mut feature, 3, 1);
        bytes(&mut feature, 4, &geometry);
        features.push(feature);
    }
    let mut layer = Vec::new();
    bytes(&mut layer, 1, layer_name.as_bytes());
    for feature in &features {
        bytes(&mut layer, 2, feature);
    }
    for key in keys {
        bytes(&mut layer, 3, key.as_bytes());
    }
    for value in &values {
        bytes(&mut layer, 4, value);
    }
    uint(&mut layer, 5, EXTENT as u64);
    let mut tile = Vec::new();
    bytes(&mut tile, 3, &layer);
    tile
}

pub fn peaks_tile(spots: &[Spot]) -> Vec<u8> {
    tile_of("mountain_peak", spots)
}

/// A square of pixels as elevation tiles have them.
pub fn heights_png(side: u32, metres: impl Fn(u32, u32) -> f64) -> Vec<u8> {
    let mut pixels = Vec::new();
    for row in 0..side {
        for column in 0..side {
            let value = metres(row, column) + 32768.0;
            let parts = [value / 256.0, value % 256.0, value.fract() * 256.0];
            pixels.extend(parts.map(|part| part as u8));
        }
    }
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, side, side);
    encoder.set_color(png::ColorType::Rgb);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&pixels).unwrap();
    writer.finish().unwrap();
    out
}
