//! The ground of a map: hills in a light grey green, as if the sun stood in the upper
//! left.

use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

use image::{Rgb, RgbImage};

use super::net::{View, WORLD};
use super::{Ground, Heights};
use crate::picture::MM_PER_INCH;
use crate::templates::Rect;

const DPI: f32 = 150.0;
/// Level ground, and where nobody knows the heights.
pub(super) const LEVEL: [u8; 3] = [0xe6, 0xeb, 0xe2];
/// The side in the shade and the one in the sun, both at their steepest.
const SHADE: [f32; 3] = [160.0, 175.0, 162.0];
const SUN: [f32; 3] = [255.0; 3];
/// Slopes are taken from so many pixels on either side, so that single rocks do not make
/// it restless.
const BESIDE: usize = 2;
/// Where the heights end, the relief fades over so many pixels: 6 mm.
const FADE: f32 = 36.0;
/// How much of the light comes from above, and as much from the left as from the top.
const FROM_ABOVE: f32 = std::f32::consts::FRAC_1_SQRT_2;
const FROM_LEFT: f32 = 0.5;
/// No map needs finer tiles.
const FINEST_ZOOM: f64 = 14.0;
/// The larger of the tiles there are, in pixels a side; others have half of them.
const LARGE_TILE: u32 = 512;
/// No ground is lower: a tile has this where it knows nothing.
const LOWEST_M: f32 = -500.0;

/// How many tiles are kept, each of a megabyte at most.
const KEPT: usize = 48;

/// Heights that were asked for to see whether there are any are kept for the drawing.
pub(super) struct Asked<'a> {
    from: &'a dyn Ground,
    tiles: RefCell<HashMap<(u8, u32, u32), Option<Heights>>>,
}

impl Asked<'_> {
    pub(super) fn new(from: &dyn Ground) -> Asked<'_> {
        Asked {
            from,
            tiles: RefCell::default(),
        }
    }

    fn heights(&self, zoom: u8, x: u32, y: u32) -> Option<Heights> {
        let mut tiles = self.tiles.borrow_mut();
        if let Some(known) = tiles.get(&(zoom, x, y)) {
            return known.clone();
        }
        let found = self.from.heights(zoom, x, y);
        // That there is nothing takes no room.
        if found.is_none() || tiles.values().flatten().count() < KEPT {
            tiles.insert((zoom, x, y), found.clone());
        }
        found
    }
}

/// How much of the net a pixel of the picture is.
fn pixel(view: &View) -> f64 {
    f64::from(MM_PER_INCH / DPI) / view.per_metre()
}

/// The coarsest tiles of this size that are as fine as the picture.
fn zoom_for(pixel: f64, side: u32) -> u8 {
    let zoom = (WORLD / (f64::from(side) * pixel)).log2().ceil();
    zoom.clamp(0.0, FINEST_ZOOM) as u8
}

fn is_sound(tile: &Heights) -> bool {
    tile.side > 0 && tile.metres.len() == tile.side as usize * tile.side as usize
}

fn is_known(height: f32) -> bool {
    height.is_finite() && height > LOWEST_M
}

/// Whether the height is known at a third of these places of the net at least, by the tiles
/// a map of this scale takes.
pub(super) fn has_heights(from: &Asked, view: &View, places: &[[f64; 2]]) -> bool {
    let at = |side: u32| are_known(from, zoom_for(pixel(view), side), side, places);
    match at(LARGE_TILE) {
        Err(side) => at(side).unwrap_or(false),
        Ok(are_known) => are_known,
    }
}

/// An error with the size of the tiles if they are smaller than `least_side`.
fn are_known(from: &Asked, zoom: u8, least_side: u32, places: &[[f64; 2]]) -> Result<bool, u32> {
    let is_enough = |known: usize| known > 0 && 3 * known >= places.len();
    let all = 1_u32 << zoom;
    let mut of_tiles: BTreeMap<[u32; 2], Vec<[f64; 2]>> = BTreeMap::new();
    for place in places {
        // Around the world it begins again; to the north and south it ends.
        let [x, y] = place.map(|net| (net / WORLD + 0.5) * f64::from(all));
        let x = x.rem_euclid(f64::from(all));
        let tile = [x, y].map(|at| (at.max(0.0) as u32).min(all - 1));
        let within = [x - f64::from(tile[0]), y - f64::from(tile[1])];
        of_tiles.entry(tile).or_default().push(within);
    }
    let mut known = 0;
    for ([x, y], places) in of_tiles {
        let Some(heights) = from.heights(zoom, x, y).filter(is_sound) else {
            continue;
        };
        if heights.side < least_side {
            return Err(heights.side);
        }
        let side = heights.side as usize;
        let height = |within: &[f64; 2]| {
            let [column, row] = within.map(|at| ((at * side as f64) as usize).min(side - 1));
            heights.metres[row * side + column]
        };
        known += places.iter().filter(|at| is_known(height(at))).count();
        if is_enough(known) {
            break;
        }
    }
    Ok(is_enough(known))
}

/// The relief below a part of a view with 150 dpi; `None` where no height is known.
pub(super) fn relief(from: &Asked, view: &View, part: Rect) -> Option<RgbImage> {
    let raster = Raster::of(from, view, part)?;
    let (w, h) = raster.size;
    let heights = raster.means();
    let inland = inland(&heights, w);
    let metres = view.scale as f32 * MM_PER_INCH / DPI / 1000.0;
    // Between the neighbours of a pixel; none where one is unknown.
    let slope = |[from, to]: [usize; 2], pixels: usize| {
        let up = (heights[to] - heights[from]) / (pixels as f32 * metres);
        if up.is_finite() { up } else { 0.0 }
    };
    let picture = RgbImage::from_fn(w as u32, h as u32, |x, y| {
        let (x, y) = (x as usize, y as usize);
        let beside =
            |at: usize, all: usize| (at.saturating_sub(BESIDE), (at + BESIDE).min(all - 1));
        let ((left, right), (upper, lower)) = (beside(x, w), beside(y, h));
        let there = (inland[y * w + x] / FADE).min(1.0);
        Rgb(lit(
            there * slope([y * w + left, y * w + right], right - left),
            there * slope([upper * w + x, lower * w + x], lower - upper),
        ))
    });
    Some(picture)
}

/// How many pixels each is away from the nearest one of unknown height, about.
fn inland(heights: &[f32], w: usize) -> Vec<f32> {
    let known = heights.iter();
    let mut away: Vec<f32> = known.map(|v| if v.is_nan() { 0.0 } else { FADE }).collect();
    // Row by row there and back: each asks those before it.
    for back in [false, true] {
        for step in 0..away.len() {
            let at = |step: usize| if back { away.len() - 1 - step } else { step };
            let column = step % w;
            let mut least = away[at(step)];
            let before = [
                (column > 0).then_some((1, 1.0)),
                (step >= w).then_some((w, 1.0)),
                (step >= w && column > 0).then_some((w + 1, 1.4)),
                (step >= w && column + 1 < w).then_some((w - 1, 1.4)),
            ];
            for (steps, far) in before.into_iter().flatten() {
                least = least.min(away[at(step - steps)] + far);
            }
            let here = at(step);
            away[here] = least;
        }
    }
    away
}

/// The colour of ground that goes up by so much to the right and downwards on the map.
fn lit(right: f32, down: f32) -> [u8; 3] {
    let steep = (1.0 + right * right + down * down).sqrt();
    let light = (FROM_LEFT * (right + down) + FROM_ABOVE) / steep;
    let (end, share) = match light - FROM_ABOVE {
        more if more > 0.0 => (SUN, more / (1.0 - FROM_ABOVE)),
        less => (SHADE, -less / FROM_ABOVE),
    };
    let share = share.min(1.0);
    [0, 1, 2].map(|part| {
        let level = f32::from(LEVEL[part]);
        (level + share * (end[part] - level)).round() as u8
    })
}

/// Heights spread over the pixels they are nearest to. Only one tile is held at a time.
struct Raster {
    /// For each pixel, row by row, weighted heights and the weights.
    sums: Vec<[f32; 2]>,
    size: (usize, usize),
    /// Its corner in the net, and how much of the net a pixel is.
    corner: [f64; 2],
    metres: f64,
}

/// What there is at a zoom.
enum Found {
    Nothing,
    /// The first tile has only so many pixels a side; no other was asked for.
    Small(u32),
    Heights,
}

impl Raster {
    /// `None` if there are no heights at all.
    fn of(from: &Asked, view: &View, part: Rect) -> Option<Raster> {
        let per_mm = f64::from(DPI / MM_PER_INCH);
        let pixels = |side: f32| (f64::from(side) * per_mm).ceil().max(1.0) as usize;
        let (w, h) = (pixels(part.w), pixels(part.h));
        let mut raster = Raster {
            sums: vec![[0.0; 2]; w * h],
            size: (w, h),
            corner: view.seen_at([part.x, part.y].map(f64::from)),
            metres: pixel(view),
        };
        // Taken for large ones first.
        let zoom = |side: u32| zoom_for(pixel(view), side);
        let found = match raster.read(from, zoom(LARGE_TILE), LARGE_TILE) {
            Found::Small(side) => raster.read(from, zoom(side), side),
            found => found,
        };
        matches!(found, Found::Heights).then_some(raster)
    }

    /// Asks for each tile once.
    fn read(&mut self, from: &Asked, zoom: u8, least_side: u32) -> Found {
        let all = 1_i64 << zoom;
        let tile = WORLD / all as f64;
        let numbers = |axis: usize, pixels: usize| {
            let number = |net: f64| ((net + WORLD / 2.0) / tile).floor() as i64;
            let begin = self.corner[axis];
            number(begin)..=number(begin + pixels as f64 * self.metres)
        };
        let (columns, rows) = (numbers(0, self.size.0), numbers(1, self.size.1));
        let mut found = Found::Nothing;
        for row in rows.filter(|row| (0..all).contains(row)) {
            for column in columns.clone() {
                // Around the world it begins again.
                let x = column.rem_euclid(all) as u32;
                let heights = from.heights(zoom, x, row as u32);
                let Some(heights) = heights.filter(is_sound) else {
                    continue;
                };
                let side = heights.side;
                if matches!(found, Found::Nothing) && side < least_side {
                    return Found::Small(side);
                }
                found = Found::Heights;
                self.add(&heights, [column, row].map(|n| n as f64 * tile), tile);
            }
        }
        found
    }

    /// Adds a tile that begins there, seen from the corner of the world, and is so large.
    fn add(&mut self, tile: &Heights, begin: [f64; 2], large: f64) {
        let side = tile.side as usize;
        // From one height to the next, in pixels.
        let step = large / self.metres / side as f64;
        let wide = step.max(1.0);
        // The first pixel a column or row reaches, and how much of it is for each.
        let reach = |axis: usize, pixels: usize| -> Vec<(usize, Vec<f32>)> {
            let begin = (begin[axis] - WORLD / 2.0 - self.corner[axis]) / self.metres;
            let one = |number: usize| {
                let middle = begin + (number as f64 + 0.5) * step - 0.5;
                let first = (middle - wide).ceil().max(0.0);
                let last = (middle + wide).floor().min(pixels as f64 - 1.0);
                let on = |pixel: usize| (1.0 - (pixel as f64 - middle).abs() / wide) as f32;
                let some = first <= last;
                let on = some.then(|| (first as usize..=last as usize).map(on).collect());
                (first as usize, on.unwrap_or_default())
            };
            (0..side).map(one).collect()
        };
        let (columns, rows) = (reach(0, self.size.0), reach(1, self.size.1));
        for ((y, on_rows), heights) in rows.iter().zip(tile.metres.chunks_exact(side)) {
            if on_rows.is_empty() {
                continue;
            }
            for ((x, on_columns), height) in columns.iter().zip(heights) {
                if on_columns.is_empty() || !is_known(*height) {
                    continue;
                }
                for (row, on_row) in on_rows.iter().enumerate() {
                    let start = (y + row) * self.size.0 + x;
                    let sums = self.sums[start..].iter_mut();
                    for (sum, on_column) in sums.zip(on_columns) {
                        let weight = on_row * on_column;
                        sum[0] += weight * height;
                        sum[1] += weight;
                    }
                }
            }
        }
    }

    /// `NaN` where nothing is known.
    fn means(self) -> Vec<f32> {
        let mean = |[sum, weight]: [f32; 2]| if weight > 0.0 { sum / weight } else { f32::NAN };
        self.sums.into_iter().map(mean).collect()
    }
}

#[cfg(test)]
pub(super) mod tests;
