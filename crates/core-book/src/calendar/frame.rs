//! Which part of a photo a field shows, and which photo goes into which field.

use uuid::Uuid;

use super::{Cut, fields};
use crate::picture::{Crop, MM_PER_INCH, pixels_per_mm, window};
use crate::templates::Rect;

// The air a face needs to look whole, as a share of its height and width.
// Detectors begin a face at the forehead, so there must be room for the hair.
const ABOVE: f32 = 0.45;
const BELOW: f32 = 0.20;
const BESIDE: f32 = 0.25;
/// How far down in the field the middle of the faces is: a little above its
/// centre.
const LEVEL: f32 = 0.45;
/// The upper edge of the page, in mm, that the binding or its holes take.
const BINDING: f32 = 10.0;
/// By how many pixels air may be missing. A part begins at a whole pixel, so
/// half of one is lost at times; the rest is for rounding.
const SLACK: f32 = 0.51;

// What an arrangement costs.
/// For each face that is not whole. A rule rather than a weight: more than all
/// that is below it together can cost on a sheet.
const HARMED: f32 = 20.0;
/// For a lighter photo in the largest field, times how much lighter it is than
/// the heaviest. Against `LOST`: a landscape photo and a portrait are placed by
/// their shapes up to a difference of about 0.1, by their weights beyond.
const LIGHTER: f32 = 5.0;
/// For a selfie in a narrow field, where the face would fill all of it. More
/// than another photo usually loses by leaving the wide field to it.
const SQUEEZED: f32 = 2.0;
/// For the square of the share of a photo that is cut away, by the share of
/// the sheet it covers. The square prefers two photos that lose a little to one
/// that loses much; higher, the shapes of the photos count more than their
/// resolution and the binding.
const LOST: f32 = 4.0;
/// For a photo just below `FINE`, and up to twice that the coarser it is. As
/// much as losing a third of a photo that has the sheet to itself.
const COARSE: f32 = 0.5;
/// For a photo with a face where the binding is. Only decides between photos
/// that fit about equally well.
const BOUND: f32 = 0.1;

/// Below so many dpi a print looks coarse.
const FINE: f32 = 150.0;
/// A face as high as this share of the shorter side of its photo makes it a
/// selfie.
const CLOSE: f32 = 0.35;
/// A field with less width than this share of its height is narrow: a third of
/// a sheet and the 40 of 60 : 40, but not half a sheet.
const NARROW: f32 = 0.75;
/// Below this two arrangements cost the same, and the photos stay in order.
const EQUAL: f32 = 1e-4;
/// The most fields of a sheet.
const MOST: usize = 4;

/// What a photo needs to be framed.
#[derive(Debug, Clone, PartialEq)]
pub struct Shot {
    pub id: Uuid,
    /// Of its copy, in pixels.
    pub width: u32,
    pub height: u32,
    /// [`Measured::middle`](crate::Measured::middle), for a photo without faces.
    pub middle: f32,
    /// x, y, w, h from 0 to 1; what is no box is passed over.
    pub faces: Vec<[f32; 4]>,
    /// How important it is, from 0 to 1.
    pub weight: f32,
}

/// How a photo comes out in a field.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Framed {
    pub crop: Crop,
    /// How much of the photo is cut away, from 0 to 1.
    pub lost: f32,
    /// How many faces are not whole.
    pub harmed: usize,
    pub dpi: f32,
}

/// The part of `shot` to show in `field`: with all faces whole if that can be,
/// else with the largest ones.
pub fn frame(shot: &Shot, field: Rect) -> Framed {
    fit(shot, &faces_of(shot), field).0
}

/// Which of `shots` each field of `cut` gets, and what that costs: the least
/// there is. The costs of cuts for as many photos can be compared.
///
/// Without enough photos the last fields stay empty; photos without a field are
/// left out.
pub fn arrange(shots: &[Shot], cut: Cut) -> (Vec<usize>, f32) {
    let fields = fields(cut);
    let count = shots.len().min(fields.len());
    let area = |field: &Rect| field.w * field.h;
    let sheet: f32 = fields.iter().map(area).sum();
    let one_is_largest = fields.iter().any(|field| area(field) < area(&fields[0]));
    let weight = |shot: &Shot| match shot.weight.is_nan() {
        true => 0.0,
        false => shot.weight.clamp(0.0, 1.0),
    };
    let shots = &shots[..count];
    let heaviest = shots.iter().map(weight).fold(0.0, f32::max);

    // By field, then by photo.
    let mut costs = [[0.0; MOST]; MOST];
    for (at, shot) in shots.iter().enumerate() {
        let faces = faces_of(shot);
        for (costs, field) in costs.iter_mut().zip(&fields[..count]) {
            costs[at] = cost(shot, &faces, *field, area(field) / sheet);
        }
        if one_is_largest {
            costs[0][at] += LIGHTER * (heaviest - weight(shot));
        }
    }
    let mut best = ([0, 1, 2, 3], f32::INFINITY);
    try_orders(&costs, count, 0, &mut [0, 1, 2, 3], &mut best);
    let (order, cost) = best;
    (order[..count].to_vec(), cost)
}

/// Tries all orders that begin as `order` does up to `from`; the given one
/// first.
fn try_orders(
    costs: &[[f32; MOST]; MOST],
    count: usize,
    from: usize,
    order: &mut [usize; MOST],
    best: &mut ([usize; MOST], f32),
) {
    if from == count {
        let cost = (0..count).map(|field| costs[field][order[field]]).sum();
        if cost + EQUAL < best.1 {
            *best = (*order, cost);
        }
        return;
    }
    for next in from..count {
        order.swap(from, next);
        try_orders(costs, count, from + 1, order, best);
        order.swap(from, next);
    }
}

/// Of a photo in a field that is `share` of the sheet.
fn cost(shot: &Shot, faces: &[Face], field: Rect, share: f32) -> f32 {
    let (framed, bound) = fit(shot, faces, field);
    let mut cost = framed.harmed as f32 * HARMED + framed.lost.powi(2) * share * LOST;
    if framed.dpi < FINE {
        cost += COARSE * (2.0 - framed.dpi / FINE);
    }
    if bound {
        cost += BOUND;
    }
    let shorter = shot.width.min(shot.height) as f32;
    let close = |face: &Face| face.box_y.1 - face.box_y.0 >= CLOSE * shorter;
    if field.w < NARROW * field.h && faces.iter().any(close) {
        cost += SQUEEZED;
    }
    cost
}

/// From where to where something goes, in pixels.
type Span = (f32, f32);

/// What there is of a face on the photo, without its air and with it.
struct Face {
    box_x: Span,
    box_y: Span,
    airy_x: Span,
    airy_y: Span,
}

/// The largest first.
fn faces_of(shot: &Shot) -> Vec<Face> {
    let boxes = shot.faces.iter().filter(|face| {
        let [_, _, w, h] = face;
        face.iter().all(|v| v.is_finite()) && *w > 0.0 && *h > 0.0
    });
    let mut faces: Vec<Face> = boxes
        .map(|&[x, y, w, h]| {
            let on_photo = |from: f32, to: f32, side: u32| {
                let at = |share: f32| share.clamp(0.0, 1.0) * side as f32;
                (at(from), at(to))
            };
            Face {
                box_x: on_photo(x, x + w, shot.width),
                box_y: on_photo(y, y + h, shot.height),
                airy_x: on_photo(x - BESIDE * w, x + (1.0 + BESIDE) * w, shot.width),
                airy_y: on_photo(y - ABOVE * h, y + (1.0 + BELOW) * h, shot.height),
            }
        })
        .collect();
    let area = |face: &Face| (face.box_x.1 - face.box_x.0) * (face.box_y.1 - face.box_y.0);
    // Those beside the photo.
    faces.retain(|face| area(face) > 0.0);
    faces.sort_by(|a, b| area(b).total_cmp(&area(a)));
    faces
}

/// The part to show, and whether a face on it is where the binding is.
fn fit(shot: &Shot, faces: &[Face], field: Rect) -> (Framed, bool) {
    let (width, height) = (shot.width, shot.height);
    if width == 0 || height == 0 {
        let nothing = Framed {
            crop: Crop::default(),
            lost: 1.0,
            harmed: 0,
            dpi: 0.0,
        };
        return (nothing, false);
    }
    // Asks `cut` itself what it will show, so that the two agree.
    let shown = |crop| window(width, height, field.w, field.h, crop).map(|v| v as f32);
    let [_, _, part_w, part_h] = shown(Crop::default());
    let scale = pixels_per_mm(width, height, field.w, field.h);
    let (width, height) = (width as f32, height as f32);
    let binding = (BINDING - field.y).max(0.0) * scale;

    let across = faces.iter().map(|face| (face.airy_x, face.box_x));
    let x = start(part_w, width, across, |kept| match kept {
        Some(Kept { from, to, .. }) => (from + to - part_w) / 2.0,
        None => (width - part_w) / 2.0,
    });
    let down = faces.iter().map(|face| (face.airy_y, face.box_y));
    let y = start(part_h, height, down, |kept| match kept {
        Some(Kept { from, to, first }) => ((from + to) / 2.0 - LEVEL * part_h).min(first - binding),
        None if shot.middle.is_nan() => (height - part_h) / 2.0,
        None => shot.middle * height - part_h / 2.0,
    });
    let crop = Crop {
        x: (x + part_w / 2.0) / width,
        y: (y + part_h / 2.0) / height,
    };

    let [x, y, ..] = shown(crop);
    let is_whole = |airy: Span, part: f32, start: f32| {
        let (first, last) = starts(airy, part);
        (first..=last).contains(&start)
    };
    let whole = |face: &&Face| is_whole(face.airy_x, part_w, x) && is_whole(face.airy_y, part_h, y);
    let bound = |face: &Face| {
        let seen = face.box_y.1 > y && face.box_x.1 > x && face.box_x.0 < x + part_w;
        seen && face.box_y.0 < y + binding
    };
    let framed = Framed {
        crop,
        lost: 1.0 - (part_w / width) * (part_h / height),
        harmed: faces.len() - faces.iter().filter(whole).count(),
        dpi: scale * MM_PER_INCH,
    };
    (framed, binding > 0.0 && faces.iter().any(bound))
}

/// The first and the last pixel a part can begin at to show all of `span`. If
/// that is larger than the part, the first is behind the last, and in between
/// the part shows nothing but `span`.
fn starts((from, to): Span, part: f32) -> Span {
    ((to - part - SLACK).ceil(), (from + SLACK).floor())
}

/// What the faces that count take up along one side of the photo.
#[derive(Clone, Copy)]
struct Kept {
    /// With their air, also where there is no room for it: the larger part of
    /// what there is then goes to the hair.
    from: f32,
    to: f32,
    /// Where the first of them begins, without its air.
    first: f32,
}

/// Where a part begins along one side of a photo: as near to `wish` as `faces`
/// allow, each with its air and without, the most important first. One that
/// cannot be whole beside those before it gives up its air, then itself.
fn start(
    part: f32,
    whole: f32,
    faces: impl Iterator<Item = (Span, Span)>,
    wish: impl FnOnce(Option<Kept>) -> f32,
) -> f32 {
    let (mut first, mut last) = (0.0, whole - part);
    let mut kept: Option<Kept> = None;
    for (airy, bare) in faces {
        let with_air = starts(airy, part);
        let (a, b) = starts(bare, part);
        for (from, to) in [with_air, (a.min(b), a.max(b))] {
            let both = (from.max(first), to.min(last));
            if from > to || both.0 > both.1 {
                continue;
            }
            (first, last) = both;
            kept = Some(kept.map_or(
                Kept {
                    from: airy.0,
                    to: airy.1,
                    first: bare.0,
                },
                |kept| Kept {
                    from: kept.from.min(airy.0),
                    to: kept.to.max(airy.1),
                    first: kept.first.min(bare.0),
                },
            ));
            break;
        }
    }
    wish(kept).round().clamp(first, last)
}

#[cfg(test)]
mod tests;
