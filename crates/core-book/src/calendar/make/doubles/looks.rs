//! What two copies in the folder look like, compared cell by cell.

use std::collections::BTreeMap;
use std::path::Path;

use image::RgbImage;
use uuid::Uuid;

use super::Known;
use crate::BookError;
use crate::picture::read_whole_copy;
use crate::work::{Halt, Run};

/// The cells along the longer and the shorter side.
const CELLS: (usize, usize) = (32, 24);

/// The mean colour of each cell, row by row.
#[derive(Debug, PartialEq)]
struct Grid {
    columns: usize,
    cells: Vec<[f32; 3]>,
}

/// The copies that were looked at, each read only once.
pub(in crate::calendar::make) struct Looks<'a> {
    copies: &'a Path,
    run: &'a Run<'a>,
    /// `None`: the copy is not as it was made.
    grids: BTreeMap<Uuid, Option<Grid>>,
}

impl<'a> Looks<'a> {
    pub fn new(copies: &'a Path, run: &'a Run<'a>) -> Looks<'a> {
        Looks {
            copies,
            run,
            grids: BTreeMap::new(),
        }
    }

    pub fn copies(&self) -> &Path {
        self.copies
    }

    /// Those that have to be made again.
    pub fn damaged(&self) -> Vec<Uuid> {
        let damaged = self.grids.iter().filter(|(_, grid)| grid.is_none());
        damaged.map(|(id, _)| *id).collect()
    }

    /// The largest difference of any cell, of 255. `None`: they cannot be compared.
    pub fn apart(&mut self, a: &Known, b: &Known) -> Result<Option<f32>, Halt> {
        self.read(a)?;
        self.read(b)?;
        let grid = |photo: &Known| self.grids[&photo.offer.id].as_ref();
        Ok(grid(a).zip(grid(b)).and_then(|(a, b)| a.apart(b)))
    }

    fn read(&mut self, photo: &Known) -> Result<(), Halt> {
        let id = photo.offer.id;
        if self.grids.contains_key(&id) {
            return Ok(());
        }
        // Reading takes a moment, and there can be many.
        self.run.go_on()?;
        let size = (photo.measured.width, photo.measured.height);
        let grid = match read_whole_copy(&self.copies.join(format!("{id}.jpg")), size) {
            Ok(picture) => Some(Grid::of(&picture)),
            Err(BookError::Picture(_)) => None,
            Err(error) => return Err(error.into()),
        };
        self.grids.insert(id, grid);
        Ok(())
    }
}

impl Grid {
    /// By area, so that neither another scaler nor another compression matters.
    fn of(picture: &RgbImage) -> Grid {
        let (width, height) = picture.dimensions();
        let (columns, rows) = match height > width {
            true => (CELLS.1, CELLS.0),
            false => CELLS,
        };
        let across = shares(width, columns);
        let down = shares(height, rows);
        let mut cells = vec![[0.0; 3]; columns * rows];
        for (pixels, down) in picture.rows().zip(&down) {
            let mut line = vec![[0.0; 3]; columns];
            for (pixel, across) in pixels.zip(&across) {
                for &(column, share) in across {
                    add(&mut line[column], pixel.0.map(f32::from), share);
                }
            }
            for &(row, share) in down {
                for (cell, part) in cells[row * columns..].iter_mut().zip(&line) {
                    add(cell, *part, share);
                }
            }
        }
        Grid { columns, cells }
    }

    fn apart(&self, other: &Grid) -> Option<f32> {
        if self.columns != other.columns {
            return None;
        }
        let parts = self
            .cells
            .iter()
            .flatten()
            .zip(other.cells.iter().flatten());
        Some(parts.map(|(a, b)| (a - b).abs()).fold(0.0, f32::max))
    }
}

fn add(sum: &mut [f32; 3], colour: [f32; 3], share: f32) {
    for (sum, part) in sum.iter_mut().zip(colour) {
        *sum += part * share;
    }
}

/// For each of the pixels of a side the cells it lies in, each with the share of
/// the cell it fills.
fn shares(pixels: u32, cells: usize) -> Vec<Vec<(usize, f32)>> {
    let (pixels, cells) = (u64::from(pixels), cells as u64);
    // In parts of which a pixel has as many as there are cells, and a cell as
    // many as there are pixels: so nothing is rounded.
    let of_pixel = |pixel: u64| {
        let (from, to) = (pixel * cells, (pixel + 1) * cells);
        let touched = from / pixels..=(to - 1) / pixels;
        let share = |cell: u64| {
            let part = to.min((cell + 1) * pixels) - from.max(cell * pixels);
            (cell as usize, part as f32 / pixels as f32)
        };
        touched.map(share).collect()
    };
    (0..pixels).map(of_pixel).collect()
}

#[cfg(test)]
mod tests {
    use image::Rgb;

    use super::*;

    #[test]
    fn a_cell_is_the_mean_of_what_lies_in_it() {
        let ramp = |w, h| {
            RgbImage::from_fn(w, h, |x, y| {
                Rgb([(x * 256 / w) as u8, 7, (y % 2 * 200) as u8])
            })
        };
        let grid = Grid::of(&ramp(256, 192));
        assert_eq!((grid.columns, grid.cells.len()), (32, 32 * 24));
        // Eight pixels each.
        assert_eq!(grid.cells[0], [3.5, 7.0, 100.0]);
        assert_eq!(grid.cells[33], [11.5, 7.0, 100.0]);
        // Of any size, also with fewer pixels than cells, all of it counts.
        for (w, h) in [(333, 250), (20, 15), (1, 1), (15, 20)] {
            let grid = Grid::of(&RgbImage::from_pixel(w, h, Rgb([10, 100, 250])));
            let apart = |cell: &[f32; 3]| (cell[0] - 10.0).abs() + (cell[2] - 250.0).abs();
            assert!(
                grid.cells.iter().all(|cell| apart(cell) < 0.01),
                "{w} x {h}"
            );
        }
    }

    #[test]
    fn the_cell_that_differs_most_counts() {
        let plain = RgbImage::from_pixel(64, 48, Rgb([100; 3]));
        let mut other = plain.clone();
        for (x, y) in [(10, 10), (11, 10), (10, 11), (11, 11)] {
            other.put_pixel(x, y, Rgb([100, 60, 100]));
        }
        let (plain, other) = (Grid::of(&plain), Grid::of(&other));
        assert_eq!(plain.apart(&plain), Some(0.0));
        assert_eq!(plain.apart(&other), Some(40.0));
        // One lies, the other stands.
        let upright = Grid::of(&RgbImage::from_pixel(48, 64, Rgb([100; 3])));
        assert_eq!(plain.apart(&upright), None);
    }
}
