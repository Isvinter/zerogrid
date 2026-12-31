//! A Mapbox Vector Tile (specification 2.1) reader: layer names, geometry
//! types, points and properties.

use serde_json::{Map, Number, Value};

/// The most a decoded layer takes up, about: each feature has copies of its properties,
/// and a small tile that is damaged could have them many times.
const MOST_BYTES: usize = 64 << 20;
/// What a property takes up beside its text.
const PROP_BYTES: usize = 64;

/// The extent of a layer that names none.
const DEFAULT_EXTENT: u32 = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Geometry {
    Point,
    Line,
    Polygon,
    Unknown,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Feature {
    pub geometry: Geometry,
    pub props: Map<String, Value>,
    /// All its points as drawn, from the north-west corner of the tile to the east and
    /// the south, where [`Layer::extent`] is the side of the tile. Those of the buffer
    /// around the tile lie outside of it. Where a line or ring ends is not told.
    pub points: Vec<[i32; 2]>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layer {
    pub name: String,
    /// Never 0.
    pub extent: u32,
    pub features: Vec<Feature>,
}

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn done(&self) -> bool {
        self.pos >= self.data.len()
    }

    fn varint(&mut self) -> u64 {
        let mut value = 0u64;
        let mut shift = 0;
        while let Some(&byte) = self.data.get(self.pos) {
            self.pos += 1;
            if shift < 64 {
                value |= u64::from(byte & 0x7f) << shift;
            }
            shift += 7;
            if byte & 0x80 == 0 {
                break;
            }
        }
        value
    }

    fn take(&mut self, len: usize) -> &'a [u8] {
        let start = self.pos.min(self.data.len());
        let end = start.saturating_add(len).min(self.data.len());
        self.pos = end;
        &self.data[start..end]
    }

    fn bytes(&mut self) -> &'a [u8] {
        let len = self.varint() as usize;
        self.take(len)
    }

    fn key(&mut self) -> (u64, u64) {
        let key = self.varint();
        (key >> 3, key & 7)
    }

    fn skip(&mut self, wire: u64) {
        match wire {
            0 => {
                self.varint();
            }
            1 => {
                self.take(8);
            }
            2 => {
                self.bytes();
            }
            5 => {
                self.take(4);
            }
            // Unknown wire type: the rest cannot be parsed.
            _ => self.pos = self.data.len(),
        }
    }
}

fn zigzag(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}

fn float(value: f64) -> Value {
    Number::from_f64(value).map_or(Value::Null, Value::Number)
}

fn value(data: &[u8]) -> Value {
    let mut r = Reader::new(data);
    let mut out = Value::Null;
    while !r.done() {
        out = match r.key() {
            (1, 2) => Value::String(String::from_utf8_lossy(r.bytes()).into_owned()),
            (2, 5) => {
                let raw = r.take(4);
                float(
                    raw.try_into()
                        .map_or(f64::NAN, |b| f64::from(f32::from_le_bytes(b))),
                )
            }
            (3, 1) => {
                let raw = r.take(8);
                float(raw.try_into().map_or(f64::NAN, f64::from_le_bytes))
            }
            (4, 0) => Value::from(r.varint() as i64),
            (5, 0) => Value::from(r.varint()),
            (6, 0) => Value::from(zigzag(r.varint())),
            (7, 0) => Value::Bool(r.varint() != 0),
            (_, wire) => {
                r.skip(wire);
                continue;
            }
        };
    }
    out
}

fn packed(data: &[u8]) -> Vec<u64> {
    let mut r = Reader::new(data);
    let mut out = Vec::new();
    while !r.done() {
        out.push(r.varint());
    }
    out
}

/// The points of a geometry, up to where it is damaged.
fn points(commands: &[u64]) -> Vec<[i32; 2]> {
    let mut points = Vec::new();
    let mut at = [0i64; 2];
    let mut rest = commands;
    while let Some((command, after)) = rest.split_first() {
        rest = after;
        match command & 7 {
            // Moves and lines, each told from the point before.
            1 | 2 => {
                for _ in 0..command >> 3 {
                    let Some((step, after)) = rest.split_first_chunk::<2>() else {
                        return points;
                    };
                    rest = after;
                    at = [0, 1].map(|axis| at[axis].saturating_add(zigzag(step[axis])));
                    let [Ok(x), Ok(y)] = at.map(i32::try_from) else {
                        return points;
                    };
                    points.push([x, y]);
                }
            }
            // The end of a ring.
            7 => {}
            _ => return points,
        }
    }
    points
}

/// The name of an encoded layer, without decoding the rest.
fn layer_name(data: &[u8]) -> String {
    let mut r = Reader::new(data);
    let mut name = String::new();
    while !r.done() {
        match r.key() {
            (1, 2) => name = String::from_utf8_lossy(r.bytes()).into_owned(),
            (_, wire) => r.skip(wire),
        }
    }
    name
}

fn layer(data: &[u8]) -> Layer {
    let mut r = Reader::new(data);
    let mut extent = DEFAULT_EXTENT;
    let (mut name, mut keys, mut values, mut raw) =
        (String::new(), Vec::new(), Vec::new(), Vec::new());
    while !r.done() {
        match r.key() {
            (1, 2) => name = String::from_utf8_lossy(r.bytes()).into_owned(),
            (2, 2) => raw.push(r.bytes()),
            (3, 2) => keys.push(String::from_utf8_lossy(r.bytes()).into_owned()),
            (4, 2) => values.push(value(r.bytes())),
            (5, 0) => {
                let given = u32::try_from(r.varint()).ok();
                extent = given.filter(|e| *e > 0).unwrap_or(DEFAULT_EXTENT);
            }
            (_, wire) => r.skip(wire),
        }
    }
    let sizes: Vec<usize> = values
        .iter()
        .map(|value: &Value| value.as_str().map_or(0, str::len) + PROP_BYTES)
        .collect();
    let mut left = MOST_BYTES;
    let features = raw
        .into_iter()
        .map_while(|data| {
            let mut f = Reader::new(data);
            let (mut tags, mut geometry) = (Vec::new(), Geometry::Unknown);
            let mut points = Vec::new();
            while !f.done() {
                match f.key() {
                    (2, 2) => tags = packed(f.bytes()),
                    (4, 2) => points = self::points(&packed(f.bytes())),
                    (3, 0) => {
                        geometry = match f.varint() {
                            1 => Geometry::Point,
                            2 => Geometry::Line,
                            3 => Geometry::Polygon,
                            _ => Geometry::Unknown,
                        }
                    }
                    (_, wire) => f.skip(wire),
                }
            }
            let tags = tags.as_chunks::<2>().0;
            let copies = tags
                .iter()
                .filter_map(|[k, v]| Some(keys.get(*k as usize)?.len() + sizes.get(*v as usize)?));
            let size = copies.sum::<usize>() + size_of::<Feature>() + size_of_val(&points[..]);
            left = left.checked_sub(size)?;
            let props = tags
                .iter()
                .filter_map(|[k, v]| {
                    let key = keys.get(*k as usize)?;
                    let value = values.get(*v as usize)?;
                    Some((key.clone(), value.clone()))
                })
                .collect();
            Some(Feature {
                geometry,
                props,
                points,
            })
        })
        .collect();
    Layer {
        name,
        extent,
        features,
    }
}

/// The layers of an uncompressed tile, still encoded.
fn encoded(tile: &[u8]) -> Vec<&[u8]> {
    let mut r = Reader::new(tile);
    let mut layers = Vec::new();
    while !r.done() {
        match r.key() {
            (3, 2) => layers.push(r.bytes()),
            (_, wire) => r.skip(wire),
        }
    }
    layers
}

/// All layers of an uncompressed tile; damaged parts are skipped, and so is what is more
/// than any map has.
pub fn decode(tile: &[u8]) -> Vec<Layer> {
    encoded(tile).into_iter().map(layer).collect()
}

/// The layer called `name`, without decoding the others.
pub fn decode_layer(tile: &[u8], name: &str) -> Option<Layer> {
    let layers = encoded(tile).into_iter();
    layers
        .filter(|data| layer_name(data) == name)
        .map(layer)
        .next()
}
