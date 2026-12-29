//! Finds faces with YuNet.

use std::sync::{Mutex, PoisonError};

use image::RgbImage;
use tract_onnx::prelude::*;

use crate::ModelError;

/// `face_detection_yunet_2023mar.onnx` of `opencv_zoo`, MIT.
pub(crate) const YUNET: &[u8] = include_bytes!("../models/face_detection_yunet_2023mar.onnx");

/// The longer side of the picture that is searched.
const SEARCHED: u32 = 1600;
/// From this score on it is a face.
const SURE: f32 = 0.6;
/// Two finds that share more than this part of their area are the same face.
const SAME: f32 = 0.3;

/// The network looks at cells of these sizes, in pixels.
const STEPS: [usize; 3] = [8, 16, 32];
/// The sides of the picture it gets are multiples of this.
const GRID: usize = 32;

/// For so many sizes the network stays prepared. Nearly all photos of a camera
/// have one shape, lying or standing.
const KEPT: usize = 6;

/// A face in pixels of the photo; it may reach over its edges.
#[derive(Clone, Copy)]
pub(crate) struct Found {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub score: f32,
    /// The eyes, the tip of the nose, the corners of the mouth; of a pair the
    /// one on the left of the picture first.
    pub points: [[f32; 2]; 5],
}

/// What the network says to the cells of one size, row by row.
struct Cells<'a> {
    step: usize,
    columns: usize,
    class: &'a [f32],
    object: &'a [f32],
    /// Four numbers for each cell.
    boxes: &'a [f32],
    /// Ten numbers for each cell.
    points: &'a [f32],
}

type Plan = Arc<TypedRunnableModel>;

pub(crate) struct Finder {
    network: InferenceModel,
    /// Prepared for a width and height, the last used at the end.
    plans: Mutex<Vec<((usize, usize), Plan)>>,
}

impl Finder {
    pub(crate) fn new() -> TractResult<Finder> {
        let onnx = tract_onnx::onnx()
            .with_ignore_value_info(true)
            .with_ignore_output_shapes(true);
        let network = onnx.model_for_read(&mut &YUNET[..])?;
        Ok(Finder {
            network,
            plans: Mutex::new(Vec::new()),
        })
    }

    /// The faces on a photo, the surest first.
    pub(crate) fn find(&self, photo: &RgbImage) -> Result<Vec<Found>, ModelError> {
        if photo.width().min(photo.height()) == 0 {
            return Ok(Vec::new());
        }
        let (input, scale) = searched(photo);
        let mut found = self.search(input).map_err(|_| ModelError::Failed)?;
        for value in found.iter_mut().flat_map(|f| {
            [&mut f.x, &mut f.y, &mut f.w, &mut f.h]
                .into_iter()
                .chain(f.points.as_flattened_mut())
        }) {
            *value = (f64::from(*value) / scale) as f32;
        }
        Ok(found)
    }

    /// The faces in pixels of the searched picture.
    fn search(&self, input: Tensor) -> TractResult<Vec<Found>> {
        let &[_, _, height, width] = input.shape() else {
            return Err(TractError::msg("not a picture"));
        };
        let output = self.plan((width, height))?.run(tvec!(input.into()))?;
        let output: Vec<&[f32]> = output
            .iter()
            .map(|v| v.try_as_plain_ram()?.as_slice())
            .collect::<TractResult<_>>()?;
        let mut found = Vec::new();
        for (at, step) in STEPS.into_iter().enumerate() {
            let (columns, rows) = (width / step, height / step);
            let part = |kind: usize, numbers: usize| {
                let part = output.get(kind * STEPS.len() + at).copied();
                part.filter(|part| part.len() == columns * rows * numbers)
                    .ok_or_else(|| TractError::msg("not the output of YuNet"))
            };
            let (class, object) = (part(0, 1)?, part(1, 1)?);
            let (boxes, points) = (part(2, 4)?, part(3, 10)?);
            read_cells(
                &Cells {
                    step,
                    columns,
                    class,
                    object,
                    boxes,
                    points,
                },
                &mut found,
            );
        }
        Ok(keep_best(found))
    }

    /// The network for pictures of this size.
    fn plan(&self, size: (usize, usize)) -> TractResult<Plan> {
        if let Some(plan) = self.kept(size) {
            return Ok(plan);
        }
        // Without the lock: threads that need the same new size at the same
        // time prepare it twice, but nobody waits for others.
        let mut network = self.network.clone();
        network.set_input_fact(0, f32::fact([1, 3, size.1, size.0]).into())?;
        let plan = network.into_optimized()?.into_runnable()?;
        let mut plans = self.plans.lock().unwrap_or_else(PoisonError::into_inner);
        plans.retain(|(kept, _)| *kept != size);
        if plans.len() >= KEPT {
            plans.remove(0);
        }
        plans.push((size, plan.clone()));
        Ok(plan)
    }

    fn kept(&self, size: (usize, usize)) -> Option<Plan> {
        let mut plans = self.plans.lock().unwrap_or_else(PoisonError::into_inner);
        let at = plans.iter().position(|(kept, _)| *kept == size)?;
        plans[at..].rotate_left(1);
        plans.last().map(|(_, plan)| plan.clone())
    }
}

/// What the network gets of a photo, and how much smaller that is.
fn searched(photo: &RgbImage) -> (Tensor, f64) {
    let longer = photo.width().max(photo.height());
    if longer <= SEARCHED {
        return (input_of(photo), 1.0);
    }
    let scale = f64::from(SEARCHED) / f64::from(longer);
    (input_of(&shrink(photo, scale)), scale)
}

/// The finds in the cells, in pixels of the searched picture.
fn read_cells(cells: &Cells, found: &mut Vec<Found>) {
    let step = cells.step as f32;
    let numbers = cells
        .boxes
        .as_chunks::<4>()
        .0
        .iter()
        .zip(cells.points.as_chunks::<10>().0);
    let scores = cells.class.iter().zip(cells.object);
    for (at, ((class, object), (area, points))) in scores.zip(numbers).enumerate() {
        let score = (class.clamp(0.0, 1.0) * object.clamp(0.0, 1.0)).sqrt();
        if score < SURE || score.is_nan() {
            continue;
        }
        let (column, row) = ((at % cells.columns) as f32, (at / cells.columns) as f32);
        let (w, h) = (area[2].exp() * step, area[3].exp() * step);
        let x = (column + area[0]) * step - w / 2.0;
        let y = (row + area[1]) * step - h / 2.0;
        if ![x, y, w, h].iter().all(|v| v.is_finite()) {
            continue;
        }
        let points = std::array::from_fn(|n| {
            [
                (column + points[2 * n]) * step,
                (row + points[2 * n + 1]) * step,
            ]
        });
        found.push(Found {
            x,
            y,
            w,
            h,
            score,
            points,
        });
    }
}

/// Leaves out finds that are the same face as a surer one; the surest first.
fn keep_best(mut found: Vec<Found>) -> Vec<Found> {
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Found> = Vec::new();
    for next in found {
        if kept.iter().all(|surer| overlap(surer, &next) <= SAME) {
            kept.push(next);
        }
    }
    kept
}

/// Which part of the area that both cover together they share.
fn overlap(a: &Found, b: &Found) -> f32 {
    let w = (a.x + a.w).min(b.x + b.w) - a.x.max(b.x);
    let h = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    if w <= 0.0 || h <= 0.0 {
        return 0.0;
    }
    let shared = w * h;
    shared / (a.w * a.h + b.w * b.h - shared)
}

/// The photo made smaller; every pixel is the mean of those it stands for.
/// Both sides are `scale` times as long, rounded to a whole pixel by cutting off
/// or adding a part of one, not by stretching: the network answers for doubtful
/// faces change with less.
fn shrink(photo: &RgbImage, scale: f64) -> RgbImage {
    let small = |side: u32| ((f64::from(side) * scale).round() as u32).max(1);
    let (width, height) = (small(photo.width()), small(photo.height()));
    let columns = shares(photo.width(), width, scale);
    let rows = shares(photo.height(), height, scale);
    let stride = photo.width() as usize * 3;
    let mut small = RgbImage::new(width, height);
    let mut sums = vec![0.0_f32; width as usize * 3];
    for (row, out) in rows.iter().zip(small.chunks_exact_mut(width as usize * 3)) {
        sums.fill(0.0);
        for (line, high) in photo.as_raw()[row.first * stride..]
            .chunks_exact(stride)
            .zip(&row.parts)
        {
            for (column, sum) in columns.iter().zip(sums.as_chunks_mut::<3>().0) {
                for (pixel, wide) in line[column.first * 3..]
                    .as_chunks::<3>()
                    .0
                    .iter()
                    .zip(&column.parts)
                {
                    for (sum, value) in sum.iter_mut().zip(pixel) {
                        *sum += high * wide * f32::from(*value);
                    }
                }
            }
        }
        for (out, sum) in out.iter_mut().zip(&sums) {
            *out = sum.round() as u8;
        }
    }
    small
}

/// The pixels in a row of the photo that become one, and how much each counts.
struct Share {
    first: usize,
    /// Together 1.
    parts: Vec<f32>,
}

fn shares(from: u32, to: u32, scale: f64) -> Vec<Share> {
    let share = |at: u32| {
        let start = f64::from(at) / scale;
        let end = (f64::from(at + 1) / scale).min(f64::from(from));
        let pixels = start.floor() as u32..(end.ceil() as u32).min(from);
        let part = |pixel: u32| end.min(f64::from(pixel + 1)) - start.max(f64::from(pixel));
        Share {
            first: pixels.start as usize,
            parts: pixels
                .map(|pixel| (part(pixel) / (end - start)) as f32)
                .collect(),
        }
    };
    (0..to).map(share).collect()
}

/// Blue, green, red one after the other, 0 to 255, black where the sides were
/// filled up on the right and at the bottom.
fn input_of(picture: &RgbImage) -> Tensor {
    let side = |side: u32| (side as usize).next_multiple_of(GRID);
    let (width, height) = (side(picture.width()), side(picture.height()));
    let mut input = tract_ndarray::Array4::<f32>::zeros((1, 3, height, width));
    for (x, y, pixel) in picture.enumerate_pixels() {
        for (colour, value) in pixel.0.into_iter().rev().enumerate() {
            input[[0, colour, y as usize, x as usize]] = f32::from(value);
        }
    }
    input.into()
}

#[cfg(test)]
mod tests;
