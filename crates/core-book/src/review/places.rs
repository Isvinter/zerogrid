//! What a map knows of the ground. The caller opens the maps.

use std::fmt;

use serde::{Deserialize, Serialize};

pub trait Ground {
    /// Peaks, passes, huts and settlements within `within_m`, the nearest first.
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place>;
    /// Heights in metres of a tile of the web mercator grid, row by row; `None` where
    /// there is no model. Each call copies them: who needs them again keeps them.
    fn heights(&self, z: u8, x: u32, y: u32) -> Option<Heights>;
    /// Whom to name for the maps, as a line of plain text; `None` if nobody asks for it.
    fn credit(&self) -> Option<String> {
        None
    }
}

/// Something with a name on the map.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub name: String,
    pub kind: PlaceKind,
    pub at: [f64; 2],
    /// Metres above sea level, if the map says so.
    pub ele: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlaceKind {
    Peak,
    Pass,
    Hut,
    Town,
}

#[derive(Clone, PartialEq)]
pub struct Heights {
    /// Width and height in pixels.
    pub side: u32,
    /// `side` times `side`, from the north-west corner.
    pub metres: Vec<f32>,
}

/// Where no map is installed: knows nothing.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoGround;

impl Ground for NoGround {
    fn places(&self, _: [f64; 2], _: f64) -> Vec<Place> {
        Vec::new()
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

/// Without name and place, which tell where somebody was.
impl fmt::Debug for Place {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Place")
            .field("kind", &self.kind)
            .field("has_ele", &self.ele.is_some())
            .finish_non_exhaustive()
    }
}

/// Without the heights, which are many.
impl fmt::Debug for Heights {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Heights")
            .field("side", &self.side)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
mod tests;
