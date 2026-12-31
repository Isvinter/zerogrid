//! The map, asked no more often than it has to be.

use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

use super::TOWN_M;
use crate::review::home::{is_away, metres};
use crate::review::{Ground, Heights, LinePoint, Place, PlaceKind};

/// The side of the fields the map is asked for, in degrees, and how far it is from the
/// middle of one to all that is near one of its places.
const FIELD: f64 = 0.02;
const AROUND_FIELD_M: f64 = TOWN_M + 1_600.0;
/// Its tiles have a height every 30 m or so.
const HEIGHTS_ZOOM: u8 = 11;

pub(super) struct Map<'a> {
    ground: &'a dyn Ground,
    home: Option<[f64; 2]>,
    /// All that is near one of the places of a field, also what is near home.
    fields: HashMap<(i32, i32), Vec<Place>>,
    heights: HashMap<(u32, u32), Option<Heights>>,
}

impl<'a> Map<'a> {
    pub fn new(ground: &'a dyn Ground, home: Option<[f64; 2]>) -> Self {
        Map {
            ground,
            home,
            fields: HashMap::new(),
            heights: HashMap::new(),
        }
    }

    /// Everything named goes through here.
    pub fn may_tell(&self, place: &Place) -> bool {
        self.is_away(place.at)
    }

    pub fn is_away(&self, at: [f64; 2]) -> bool {
        is_away(self.home, at)
    }

    /// What is on the map around a place; nothing if that is not on earth.
    fn around(&mut self, at: [f64; 2]) -> &[Place] {
        let Some(field) = field(at) else {
            return &[];
        };
        self.fields.entry(field).or_insert_with(|| {
            let middle = |field: i32| (f64::from(field) + 0.5) * FIELD;
            let middle = [middle(field.0).min(90.0), middle(field.1).min(180.0)];
            self.ground.places(middle, AROUND_FIELD_M)
        })
    }

    /// What is within `metres`, no more than [`TOWN_M`], and how far away, the nearest
    /// first. Not yet whether it may be told.
    pub fn near(&mut self, at: [f64; 2], kind: PlaceKind, within_m: f64) -> Vec<(f64, Place)> {
        let places = self.around(at).iter().filter(|place| place.kind == kind);
        let places = places.map(|place| (metres(at, place.at), place));
        let mut places: Vec<_> = places.filter(|(away, _)| *away <= within_m).collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        let places = places.into_iter();
        places.map(|(away, place)| (away, place.clone())).collect()
    }

    /// Passes and huts in the fields of a line that may be told.
    pub fn along(&mut self, line: &[LinePoint]) -> Vec<Place> {
        let mut found = Vec::new();
        let mut fields = HashSet::new();
        // Fields that are side by side have most of it both.
        let mut seen = HashSet::new();
        for point in line {
            if !field(point.at).is_some_and(|field| fields.insert(field)) {
                continue;
            }
            for place in self.around(point.at) {
                let wanted = matches!(place.kind, PlaceKind::Pass | PlaceKind::Hut);
                if wanted && seen.insert((place.kind as u8, place.at.map(f64::to_bits))) {
                    found.push(place.clone());
                }
            }
        }
        found.retain(|place| self.may_tell(place));
        found
    }

    /// How high the ground is; `None` where the map does not know it.
    pub fn height(&mut self, at: [f64; 2]) -> Option<f32> {
        field(at)?;
        let side = f64::from(1u32 << HEIGHTS_ZOOM);
        let lat = at[0].clamp(-85.0, 85.0).to_radians();
        let x = (at[1] + 180.0) / 360.0 * side;
        let y = (1.0 - lat.tan().asinh() / PI) / 2.0 * side;
        let tile = [x, y].map(|value| value.clamp(0.0, side - 1.0) as u32);
        let read = || self.ground.heights(HEIGHTS_ZOOM, tile[0], tile[1]);
        let known = self.heights.entry((tile[0], tile[1])).or_insert_with(read);
        let heights = known.as_ref()?;
        let pixel = |value: f64, tile: u32| {
            let into = (value - f64::from(tile)) * f64::from(heights.side);
            (into as usize).min((heights.side as usize).saturating_sub(1))
        };
        let row = pixel(y, tile[1]) * heights.side as usize;
        let height = heights.metres.get(row + pixel(x, tile[0])).copied();
        height.filter(|height| height.is_finite())
    }
}

fn field([lat, lon]: [f64; 2]) -> Option<(i32, i32)> {
    let number = |degrees: f64| (degrees / FIELD).floor() as i32;
    let on_earth = lat.abs() <= 90.0 && lon.abs() <= 180.0;
    on_earth.then(|| (number(lat), number(lon)))
}
