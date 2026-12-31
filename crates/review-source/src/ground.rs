//! Peaks, passes, huts, settlements and heights from the installed maps. They are only
//! read, and what cannot be read is as if it were not installed.

use std::collections::HashMap;
use std::f64::consts::PI;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use core_book::review::{Ground, Heights, Place, PlaceKind};
use core_maps::mvt::{Geometry, decode_layer};
use core_maps::{Layer, RegionStore};
use core_search::{Category, Kind, POSTCODE_SUBTYPE, SearchIndex, normalize};
use core_track::geo::haversine_m;
use serde_json::{Map, Value};

use crate::SourceError;

/// The zoom whose tiles have every peak and hut.
const SPOT_ZOOM: u8 = 14;
/// Entries of a search index are read by the tiles of this zoom, some 25 km wide.
const ENTRY_ZOOM: u8 = 10;
/// Nothing is looked for further away.
const FARTHEST_M: f64 = 20_000.0;
/// Rounded down, so that what is near is never left out.
const M_PER_DEG: f64 = 110_000.0;
/// Things of one name this near are one: neighbouring regions are of different days.
const SAME_NAME_M: f64 = 100.0;
/// Of a hut one has the house and another the entrance, and not quite the same name.
const SAME_HUT_M: f64 = 200.0;
/// And so near whatever their names.
const SAME_SPOT_M: f64 = 10.0;
/// Of what the tiles have and of entries, some 20 MB each.
const PLACES_KEPT: usize = 200_000;
/// 64 MB.
const HEIGHTS_KEPT: usize = 16 << 20;

/// How words in the names of huts end, as [`normalize`] writes them.
const HUT_WORDS: [&str; 6] = [
    "hutte",
    "huette",
    "schutzhaus",
    "rifugio",
    "refuge",
    "refugio",
];
/// A restaurant with such a name is a hut where the ground is so high.
const HUTS_FROM_M: f32 = 1_000.0;

/// Zoom, column and row.
type Tile = (u8, u32, u32);

/// The maps that are installed and switched on, as they are when it is opened. What was
/// read stays in memory while it lives.
pub struct Maps {
    store: RegionStore,
    /// With what each region covers: west, south, east, north.
    indexes: Vec<([f64; 4], Mutex<SearchIndex>)>,
    /// Peaks, passes and huts of the tiles.
    spots: Kept<Vec<Place>>,
    /// Huts and settlements of the indexes.
    entries: Kept<Vec<Place>>,
    heights: Kept<Option<Heights>>,
}

impl Maps {
    /// The maps of a data folder. A region without a search index has no settlements.
    pub fn open(data_dir: &Path) -> Result<Maps, SourceError> {
        let store = RegionStore::open(&data_dir.join("regions"))
            .map_err(|error| SourceError::Maps(error.code()))?;
        let regions = store.installed();
        let indexes = store.search_sources().into_iter().filter_map(|source| {
            let region = regions.iter().find(|r| r.manifest.id == source.region)?;
            let index = SearchIndex::open(&source.path?).ok()?;
            Some((region.manifest.bbox, Mutex::new(index)))
        });
        Ok(Maps {
            indexes: indexes.collect(),
            store,
            spots: Kept::new(PLACES_KEPT),
            entries: Kept::new(PLACES_KEPT),
            heights: Kept::new(HEIGHTS_KEPT),
        })
    }

    /// Peaks, passes and huts of a tile, also those on its edge. The search index takes a
    /// hut that is also a restaurant for just that.
    fn spots_of(&self, tile: Tile) -> Vec<Place> {
        let mut found = self.points_of(Layer::Basemap, "mountain_peak", tile, peak);
        found.extend(self.points_of(Layer::Outdoor, "poi", tile, hut));
        found
    }

    /// What `read` makes of the properties and places of the points of a layer.
    fn points_of(
        &self,
        archive: Layer,
        name: &str,
        (z, x, y): Tile,
        read: fn(&Map<String, Value>, [f64; 2]) -> Option<Place>,
    ) -> Vec<Place> {
        let mut found = Vec::new();
        for tile in self.store.tiles(archive, z, x, y) {
            let Some(layer) = decode_layer(&tile, name) else {
                continue;
            };
            let part = |value: i32| f64::from(value) / f64::from(layer.extent);
            for feature in &layer.features {
                let (Geometry::Point, Some(point)) = (feature.geometry, feature.points.first())
                else {
                    continue;
                };
                let [right, down] = point.map(part);
                // The buffer around a tile is the matter of its neighbour.
                if !(0.0..=1.0).contains(&right) || !(0.0..=1.0).contains(&down) {
                    continue;
                }
                let at = position(z, f64::from(x) + right, f64::from(y) + down);
                found.extend(read(&feature.props, at));
            }
        }
        found
    }

    /// Huts and settlements of a tile.
    fn entries_of(&self, (z, x, y): Tile) -> Vec<Place> {
        let [north, west] = position(z, f64::from(x), f64::from(y));
        let [south, east] = position(z, f64::from(x) + 1.0, f64::from(y) + 1.0);
        let mut found = Vec::new();
        for (covers, index) in &self.indexes {
            if covers[0] > east || covers[2] < west || covers[1] > north || covers[3] < south {
                continue;
            }
            let index = index.lock().unwrap_or_else(PoisonError::into_inner);
            for (kind, category) in [
                (Kind::Poi, Some(Category::Lodging)),
                (Kind::Poi, Some(Category::Food)),
                (Kind::Place, None),
            ] {
                let hits = index.in_box(kind, category, [west, south, east, north]);
                for hit in hits.unwrap_or_default() {
                    let at = [hit.lat, hit.lon];
                    let kind = match hit.subtype.as_deref() {
                        Some("amenity=restaurant") => self.is_hut(&hit.name, at),
                        subtype => entry_kind(hit.kind, subtype),
                    };
                    let (Some(kind), Some(name)) = (kind, tidy(&hit.name)) else {
                        continue;
                    };
                    found.push(Place {
                        name,
                        kind,
                        at,
                        ele: None,
                    });
                }
            }
        }
        found
    }

    /// Whether a restaurant is a hut: the index says of a hut with a kitchen only that it
    /// is a restaurant. In the valley many are just called so.
    fn is_hut(&self, name: &str, [lat, lon]: [f64; 2]) -> Option<PlaceKind> {
        let name = normalize(name);
        let mut words = name.split(' ');
        if !words.any(|word| HUT_WORDS.iter().any(|end| word.ends_with(end))) {
            return None;
        }
        let ground = self.store.elevation(lat, lon).ok()??;
        (ground >= HUTS_FROM_M).then_some(PlaceKind::Hut)
    }
}

impl Ground for Maps {
    /// Never further than 20 km.
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        let on_earth = at[0].abs() <= 90.0 && at[1].abs() <= 180.0;
        if !on_earth || !(0.0..).contains(&within_m) {
            return Vec::new();
        }
        let within_m = within_m.min(FARTHEST_M);
        let weight = |places: &Vec<Place>| places.len() + 1;
        let spots = tiles_around(SPOT_ZOOM, at, within_m).into_iter();
        let spots = spots.map(|tile| self.spots.get(tile, weight, || self.spots_of(tile)));
        let entries = tiles_around(ENTRY_ZOOM, at, within_m).into_iter();
        let entries = entries.map(|tile| self.entries.get(tile, weight, || self.entries_of(tile)));
        let mut near: Vec<(f64, Place)> = Vec::new();
        for places in spots.chain(entries) {
            for place in places.iter() {
                let away = metres(at, place.at);
                if away <= within_m {
                    near.push((away, place.clone()));
                }
            }
        }
        near.sort_by(|a, b| a.0.total_cmp(&b.0));
        each_once(near)
    }

    fn heights(&self, z: u8, x: u32, y: u32) -> Option<Heights> {
        let weight = |heights: &Option<Heights>| 1 + heights.as_ref().map_or(0, |h| h.metres.len());
        let read = || {
            let tile = self.store.dem_tile(z, x, y)?;
            Some(Heights {
                side: u32::try_from(tile.size).ok()?,
                metres: tile.heights,
            })
        };
        self.heights.get((z, x, y), weight, read).as_ref().clone()
    }
}

/// What a feature of the layer of peaks is, if it is a peak or a pass with a name.
fn peak(props: &Map<String, Value>, at: [f64; 2]) -> Option<Place> {
    let kind = match props.get("class")?.as_str()? {
        "peak" | "volcano" => PlaceKind::Peak,
        "saddle" => PlaceKind::Pass,
        _ => return None,
    };
    let mut names = ["name_de", "name"].into_iter();
    let name = names.find_map(|key| tidy(props.get(key)?.as_str()?))?;
    Some(Place {
        name,
        kind,
        at,
        ele: height(props),
    })
}

/// What a feature of the points for outdoors is, if it is a hut with a name.
fn hut(props: &Map<String, Value>, at: [f64; 2]) -> Option<Place> {
    let ("alpine_hut" | "wilderness_hut") = props.get("kind")?.as_str()? else {
        return None;
    };
    Some(Place {
        name: tidy(props.get("name")?.as_str()?)?,
        kind: PlaceKind::Hut,
        at,
        ele: height(props),
    })
}

fn height(props: &Map<String, Value>) -> Option<i32> {
    let ele = props.get("ele")?.as_f64()?;
    // Of the earth, from the Dead Sea to Mount Everest.
    let known = (-450.0..8_900.0).contains(&ele);
    known.then(|| ele.round() as i32)
}

/// What an entry of the search index is, if it is a hut or a settlement.
fn entry_kind(kind: Kind, subtype: Option<&str>) -> Option<PlaceKind> {
    match (kind, subtype) {
        (Kind::Poi, Some("tourism=alpine_hut")) => Some(PlaceKind::Hut),
        // The index does not tell a hamlet from a quarter, and the quarter of a town is
        // not what a day is called after.
        (Kind::Place, Some(POSTCODE_SUBTYPE | "part")) => None,
        (Kind::Place, _) => Some(PlaceKind::Town),
        _ => None,
    }
}

fn tidy(name: &str) -> Option<String> {
    let name = name.trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// `near`, the nearest first, without what is there twice. The place is that of the
/// nearer one, the name that of the one with a height.
fn each_once(near: Vec<(f64, Place)>) -> Vec<Place> {
    let mut kept: Vec<(f64, Place)> = Vec::new();
    for (away, place) in near {
        // What is the same is about as far away.
        let before = kept.iter_mut().rev();
        let mut before = before.take_while(|(other, _)| away - other <= SAME_HUT_M);
        match before.find(|(_, other)| same(other, &place)) {
            Some((_, other)) => {
                if other.ele.is_none() && place.ele.is_some() {
                    other.name = place.name;
                    other.ele = place.ele;
                }
            }
            None => kept.push((away, place)),
        }
    }
    kept.into_iter().map(|(_, place)| place).collect()
}

fn same(a: &Place, b: &Place) -> bool {
    if a.kind != b.kind {
        return false;
    }
    let apart = metres(a.at, b.at);
    let of_one_name = match a.kind {
        PlaceKind::Hut => apart <= SAME_HUT_M && alike(&a.name, &b.name),
        _ => apart <= SAME_NAME_M && a.name == b.name,
    };
    apart <= SAME_SPOT_M || of_one_name
}

/// Whether two names are the same but for how they are written, or one has more to it,
/// as the name in another language.
fn alike(a: &str, b: &str) -> bool {
    let letters = |name: &str| {
        let name = name.to_lowercase().replace('ä', "ae");
        let name = name.replace('ö', "oe").replace('ü', "ue");
        normalize(&name).replace(' ', "")
    };
    let (one, other) = (letters(a), letters(b));
    let within = |short: &str, long: &str| !short.is_empty() && long.contains(short);
    a == b || within(&one, &other) || within(&other, &one)
}

fn metres(a: [f64; 2], b: [f64; 2]) -> f64 {
    haversine_m(a[0], a[1], b[0], b[1])
}

/// Latitude and longitude of a point of the web mercator grid, in tiles of a zoom.
fn position(zoom: u8, x: f64, y: f64) -> [f64; 2] {
    let side = f64::from(1u32 << zoom);
    let lat = (PI * (1.0 - 2.0 * y / side)).sinh().atan().to_degrees();
    [lat, x / side * 360.0 - 180.0]
}

/// All tiles of a zoom that something within `within_m` can be on, also beyond the
/// 180th meridian.
fn tiles_around(zoom: u8, [lat, lon]: [f64; 2], within_m: f64) -> Vec<Tile> {
    let side = 1i64 << zoom;
    let scale = side as f64;
    let up = within_m / M_PER_DEG;
    let row = |lat: f64| {
        let lat = lat.clamp(-85.06, 85.06).to_radians();
        let y = (1.0 - lat.tan().asinh() / PI) / 2.0 * scale;
        (y.floor() as i64).clamp(0, side - 1)
    };
    // The degrees of longitude are shortest at the end that is nearer to a pole.
    let narrowest = (lat.abs() + up).min(90.0).to_radians().cos();
    let across = (up / narrowest.max(1e-9)).min(180.0);
    let column = |lon: f64| ((lon + 180.0) / 360.0 * scale).floor() as i64;
    let first = column(lon - across);
    let last = column(lon + across).min(first + side - 1);
    let mut tiles = Vec::new();
    for y in row(lat + up)..=row(lat - up) {
        for x in first..=last {
            tiles.push((zoom, x.rem_euclid(side) as u32, y as u32));
        }
    }
    tiles
}

/// What was read of tiles, up to a weight; then it starts anew.
struct Kept<T> {
    most: usize,
    /// And how much they weigh.
    held: Mutex<(HashMap<Tile, Arc<T>>, usize)>,
}

impl<T> Kept<T> {
    fn new(most: usize) -> Self {
        Kept {
            most,
            held: Mutex::new((HashMap::new(), 0)),
        }
    }

    fn get(&self, tile: Tile, weight: impl Fn(&T) -> usize, read: impl FnOnce() -> T) -> Arc<T> {
        let held = || self.held.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(known) = held().0.get(&tile) {
            return Arc::clone(known);
        }
        // Others may ask meanwhile; at worst a tile is read twice.
        let new = Arc::new(read());
        let weight = weight(&new);
        if weight > self.most {
            return new;
        }
        let mut held = held();
        let (tiles, all) = &mut *held;
        if *all + weight > self.most {
            tiles.clear();
            *all = 0;
        }
        if tiles.insert(tile, Arc::clone(&new)).is_none() {
            *all += weight;
        }
        new
    }
}

#[cfg(test)]
mod tests;
