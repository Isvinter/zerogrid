//! Places on the map: the web mercator net, and the net of 500 m a line is rounded to,
//! so that nobody finds a front door on it.

use std::f64::consts::TAU;

use core_track::geo::EARTH_RADIUS_M;

use crate::templates::Rect;

/// Around the equator, in metres. Coordinates here are metres there: east, and down to
/// the south.
pub(super) const WORLD: f64 = TAU * EARTH_RADIUS_M;
/// The net has no poles.
const LAST_LAT: f64 = 85.0;
/// Lines and dots stand on the crossings of a net of so many metres on the ground.
pub(super) const NET_M: f64 = 500.0;
/// How many degrees of latitude have the same columns.
const BAND: f64 = 2.0;
const M_PER_DEG: f64 = WORLD / 360.0;

pub(super) fn project([lat, lon]: [f64; 2]) -> [f64; 2] {
    let lat = lat.clamp(-LAST_LAT, LAST_LAT).to_radians();
    [
        lon.to_radians() * EARTH_RADIUS_M,
        -lat.tan().asinh() * EARTH_RADIUS_M,
    ]
}

/// How many metres on the ground a metre of the net is, so far down.
pub(super) fn ground(y: f64) -> f64 {
    (y / EARTH_RADIUS_M).cosh().recip()
}

/// The same place as many times around the world as it takes to be nearest to `x`.
pub(super) fn beside(x: f64, near: f64) -> f64 {
    x + WORLD * ((near - x) / WORLD).round()
}

/// The nearest crossing of the 500 m net, `None` for what is no place. It is the same for
/// all places around it, whatever map it is for.
pub(super) fn rounded([lat, lon]: [f64; 2]) -> Option<[f64; 2]> {
    if !(lat.is_finite() && lon.is_finite()) {
        return None;
    }
    let step = NET_M / M_PER_DEG;
    let lat = (lat.clamp(-LAST_LAT, LAST_LAT) / step).round() * step;
    // For all rows of a band the columns are the same, else a line straight to the north
    // would be crooked. They are 500 m apart at its narrow end.
    let narrow = ((lat.abs() / BAND).floor() + 1.0) * BAND;
    // An even number goes around the world, so that one is at 180 degrees.
    let around = (180.0 * narrow.to_radians().cos() / step).floor() * 2.0;
    let step = 360.0 / around;
    let column = (lon / step).round().rem_euclid(around);
    let lon = column * step;
    Some([lat, if lon >= 180.0 { lon - 360.0 } else { lon }])
}

/// A map: which place is where on it, in mm.
#[derive(Clone, Copy)]
pub(super) struct View {
    /// What is at [`at`](Self::at), in the net.
    pub(super) middle: [f64; 2],
    pub(super) at: [f64; 2],
    /// The scale is one to so many, on the latitude of the middle.
    pub(super) scale: f64,
}

impl View {
    /// Millimetres on the map for a metre of the net.
    pub(super) fn per_metre(&self) -> f64 {
        ground(self.middle[1]) * 1000.0 / self.scale
    }

    pub(super) fn place(&self, [x, y]: [f64; 2]) -> [f32; 2] {
        let mm = self.per_metre();
        let place = |axis: usize, v: f64| (self.at[axis] + (v - self.middle[axis]) * mm) as f32;
        [place(0, x), place(1, y)]
    }

    /// What of the net is at a place on the map.
    pub(super) fn seen_at(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        let mm = self.per_metre();
        [
            self.middle[0] + (x - self.at[0]) / mm,
            self.middle[1] + (y - self.at[1]) / mm,
        ]
    }
}

/// Whether a place is in a box or nearer than `free` mm to it.
pub(super) fn within([x, y]: [f32; 2], place: &Rect, free: f32) -> bool {
    x > place.x - free
        && x < place.x + place.w + free
        && y > place.y - free
        && y < place.y + place.h + free
}

/// Whether the straight line between two places comes so near to a box.
pub(super) fn crosses([from, to]: [[f32; 2]; 2], place: &Rect, free: f32) -> bool {
    let low = [place.x - free, place.y - free];
    let high = [place.x + place.w + free, place.y + place.h + free];
    // From which share of the way to which it is between both edges.
    let mut inside = (0.0_f32, 1.0_f32);
    for axis in 0..2 {
        let way = to[axis] - from[axis];
        let to_edges = [low[axis] - from[axis], high[axis] - from[axis]];
        if way == 0.0 {
            if to_edges[0] > 0.0 || to_edges[1] < 0.0 {
                return false;
            }
            continue;
        }
        let [a, b] = to_edges.map(|edge| edge / way);
        inside = (inside.0.max(a.min(b)), inside.1.min(a.max(b)));
    }
    inside.0 <= inside.1
}

#[cfg(test)]
mod tests;
