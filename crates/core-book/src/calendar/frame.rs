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
/// The upper edge of the page, in mm, that the binding or its holes take. On pages
/// that are bound elsewhere it keeps faces away from where the sheet is cut.
const BINDING: f32 = 10.0;
/// By how many pixels air may be missing. A part begins at a whole pixel, so
/// half of one is lost at times; the rest is for rounding.
pub(super) const SLACK: f32 = 0.51;

/// A face lower than this share of the largest one is a stranger in the
/// background, who takes no air from the others and may be cut.
const SMALL: f32 = 0.4;

// What an arrangement costs. The first two are rules rather than weights; the
// lines below the constants keep them so.
/// For each face that is cut or missing, but for those of strangers: more than
/// all else on a sheet.
pub(crate) const HARMED: f32 = 80.0;
/// For a selfie in a narrow field, where the face would fill all of it. More
/// than another photo can lose by leaving the wide field to it, however much
/// heavier it is.
pub(super) const SQUEEZED: f32 = 17.0;
/// For a lighter photo in the largest field, times how much lighter it is than
/// the heaviest. Against `LOST`: a landscape photo and a portrait are placed by
/// their shapes up to a difference of about 0.1, by their weights beyond.
const LIGHTER: f32 = 5.0;
/// If strangers are cut, however many: in a crowd some always are. More than all
/// the air a face can miss.
pub(super) const STRANGERS: f32 = 1.5;
/// For the face of a photo that is the most short of air, times what is
/// missing, in heights or widths of the face. All the air above it is worth
/// about as much as losing half of a photo that has the sheet to itself.
const TIGHT: f32 = 2.0;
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

/// The most a photo costs beside what it loses and the rules. It moves along
/// one side only, so that is where air can be missing.
const REST: f32 = TIGHT * (ABOVE + BELOW) + STRANGERS + 2.0 * COARSE + BOUND;
// At most two photos change places for a selfie; three have narrow fields.
const _: () = assert!(SQUEEZED > LIGHTER + LOST + 2.0 * REST);
const _: () = assert!(HARMED > 3.0 * SQUEEZED + LIGHTER + LOST + 4.0 * REST);
const _: () = assert!(SQUEEZED > 5.0 * STRANGERS && STRANGERS > TIGHT * (ABOVE + BELOW));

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
    /// How many faces are cut or missing, without those of strangers.
    pub harmed: usize,
    /// How many tiny faces in the background are cut or missing.
    pub strangers: usize,
    /// How many are whole, but short of air.
    pub tight: usize,
    pub dpi: f32,
}

/// The part of `shot` to show in `field`: with as many faces as fit, the
/// largest first, and then with air around them.
pub fn frame(shot: &Shot, field: Rect) -> Framed {
    fit(shot, &faces_of(shot), field).framed
}

/// Which of `shots` each field of `cut` gets, and what that costs: the least
/// there is. The costs of cuts for as many photos can be compared.
///
/// Without enough photos the last fields stay empty; photos without a field are
/// left out.
pub fn arrange(shots: &[Shot], cut: Cut) -> (Vec<usize>, f32) {
    arrange_in(shots, &fields(cut))
}

/// The same for the `fields` of any page, the largest first: at most 4 of them.
pub(crate) fn arrange_in(shots: &[Shot], fields: &[Rect]) -> (Vec<usize>, f32) {
    let fields = &fields[..fields.len().min(MOST)];
    let count = shots.len().min(fields.len());
    let costs = costs(&shots[..count], fields);
    let mut best = ([0, 1, 2, 3], f32::INFINITY);
    try_orders(&costs, count, 0, &mut [0, 1, 2, 3], &mut best);
    let (order, cost) = best;
    (order[..count].to_vec(), cost)
}

/// [`arrange_in`], but photos in fields of the same size stand in the order they come in
/// as long as that costs no more.
pub(crate) fn arrange_in_order(shots: &[Shot], fields: &[Rect]) -> Vec<usize> {
    let (mut order, _) = arrange_in(shots, fields);
    let costs = costs(&shots[..order.len()], fields);
    let same = |a: f32, b: f32| (a - b).abs() < 0.01;
    // Each exchange puts two in order, so it ends.
    loop {
        let pairs = (0..order.len()).flat_map(|b| (0..b).map(move |a| (a, b)));
        let mut pairs = pairs.filter(|&(a, b)| {
            let (one, other) = (&fields[a], &fields[b]);
            order[a] > order[b] && same(one.w, other.w) && same(one.h, other.h)
        });
        let next = pairs.find(|&(a, b)| {
            let now = costs[a][order[a]] + costs[b][order[b]];
            costs[a][order[b]] + costs[b][order[a]] < now + EQUAL
        });
        let Some((a, b)) = next else {
            return order;
        };
        order.swap(a, b);
    }
}

/// What each of `shots` costs in each field: by field, then by photo.
fn costs(shots: &[Shot], fields: &[Rect]) -> [[f32; MOST]; MOST] {
    let area = |field: &Rect| field.w * field.h;
    let sheet: f32 = fields.iter().map(area).sum();
    let one_is_largest = fields.iter().any(|field| area(field) < area(&fields[0]));
    let weight = |shot: &Shot| match shot.weight.is_nan() {
        true => 0.0,
        false => shot.weight.clamp(0.0, 1.0),
    };
    let heaviest = shots.iter().map(weight).fold(0.0, f32::max);

    let mut costs = [[0.0; MOST]; MOST];
    for (at, shot) in shots.iter().enumerate() {
        let faces = faces_of(shot);
        for (costs, field) in costs.iter_mut().zip(&fields[..shots.len()]) {
            costs[at] = cost(shot, &faces, *field, area(field) / sheet);
        }
        if one_is_largest {
            costs[0][at] += LIGHTER * (heaviest - weight(shot));
        }
    }
    costs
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
    let Fit {
        framed,
        missing,
        bound,
    } = fit(shot, faces, field);
    let mut cost = framed.harmed as f32 * HARMED + framed.lost.powi(2) * share * LOST;
    cost += missing * TIGHT;
    if framed.strangers > 0 {
        cost += STRANGERS;
    }
    if framed.dpi < FINE {
        cost += COARSE * (2.0 - framed.dpi / FINE);
    }
    if bound {
        cost += BOUND;
    }
    let shorter = shot.width.min(shot.height) as f32;
    let close = |face: &Face| face.height() >= CLOSE * shorter;
    if field.w < NARROW * field.h && faces.iter().any(close) {
        cost += SQUEEZED;
    }
    cost
}

/// From where to where something goes, in pixels.
pub(super) type Span = (f32, f32);

/// What there is of a face on the photo, without its air and with it.
pub(super) struct Face {
    pub(super) box_x: Span,
    pub(super) box_y: Span,
    airy_x: Span,
    airy_y: Span,
}

impl Face {
    fn height(&self) -> f32 {
        self.box_y.1 - self.box_y.0
    }
}

/// The largest first.
pub(super) fn faces_of(shot: &Shot) -> Vec<Face> {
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
    let area = |face: &Face| (face.box_x.1 - face.box_x.0) * face.height();
    // Those beside the photo.
    faces.retain(|face| area(face) > 0.0);
    faces.sort_by(|a, b| area(b).total_cmp(&area(a)));
    faces
}

/// How a photo comes out, with what only its cost needs.
struct Fit {
    framed: Framed,
    /// How much air is missing at the face that is the most short of it, in
    /// heights or widths of the face.
    missing: f32,
    /// Whether a face is where the binding is.
    bound: bool,
}

fn fit(shot: &Shot, faces: &[Face], field: Rect) -> Fit {
    let (width, height) = (shot.width, shot.height);
    if width == 0 || height == 0 {
        return Fit {
            framed: Framed {
                crop: Crop::default(),
                lost: 1.0,
                harmed: 0,
                strangers: 0,
                tight: 0,
                dpi: 0.0,
            },
            missing: 0.0,
            bound: false,
        };
    }
    // Asks `cut` itself what it will show, so that the two agree.
    let shown = |crop| window(width, height, field.w, field.h, crop).map(|v| v as f32);
    let [_, _, part_w, part_h] = shown(Crop::default());
    let scale = pixels_per_mm(width, height, field.w, field.h);
    let (width, height) = (width as f32, height as f32);
    let binding = (BINDING - field.y).max(0.0) * scale;

    let small = |face: &Face| face.height() < SMALL * faces[0].height();
    let across = faces.iter().map(|face| Along {
        bare: face.box_x,
        airy: face.airy_x,
        small: small(face),
    });
    let down = faces.iter().map(|face| Along {
        bare: face.box_y,
        airy: face.airy_y,
        small: small(face),
    });
    let middle = if shot.middle.is_nan() {
        0.5
    } else {
        shot.middle
    };
    let x = start(part_w, width, width / 2.0, 0.5, 0.0, across);
    let y = start(part_h, height, middle * height, LEVEL, binding, down);
    let crop = Crop {
        x: (x + part_w / 2.0) / width,
        y: (y + part_h / 2.0) / height,
    };

    let [x, y, ..] = shown(crop);
    let shows = |across: Span, down: Span| {
        let within = |span, part, start| {
            let (first, last) = starts(span, part);
            (first..=last).contains(&start)
        };
        within(across, part_w, x) && within(down, part_h, y)
    };
    let (mut harmed, mut strangers, mut tight, mut missing) = (0, 0, 0, 0.0_f32);
    for face in faces {
        if !shows(face.box_x, face.box_y) {
            let kind = if small(face) {
                &mut strangers
            } else {
                &mut harmed
            };
            *kind += 1;
        } else if !shows(face.airy_x, face.airy_y) {
            tight += 1;
            let beyond = |(from, to): Span, start: f32, part: f32| {
                (start - from).max(0.0) + (to - start - part).max(0.0)
            };
            let beside = beyond(face.airy_x, x, part_w) / (face.box_x.1 - face.box_x.0);
            let above = beyond(face.airy_y, y, part_h) / face.height();
            missing = missing.max(beside + above);
        }
    }
    let bound = |face: &Face| {
        let seen = face.box_y.1 > y && face.box_x.1 > x && face.box_x.0 < x + part_w;
        seen && face.box_y.0 < y + binding
    };
    let framed = Framed {
        crop,
        lost: 1.0 - (part_w / width) * (part_h / height),
        harmed,
        strangers,
        tight,
        dpi: scale * MM_PER_INCH,
    };
    Fit {
        framed,
        missing,
        bound: binding > 0.0 && faces.iter().any(bound),
    }
}

/// The first and the last pixel a part can begin at to show all of `span`. If
/// that is larger than the part, the first is behind the last, and in between
/// the part shows nothing but `span`.
pub(super) fn starts((from, to): Span, part: f32) -> Span {
    ((to - part - SLACK).ceil(), (from + SLACK).floor())
}

/// What `starts` says, or for a span that is too large where the part shows
/// nothing but it.
fn best_starts(span: Span, part: f32) -> Span {
    let (first, last) = starts(span, part);
    (first.min(last), first.max(last))
}

/// What two ranges have in common.
pub(super) fn common(a: Span, b: Span) -> Option<Span> {
    let both = (a.0.max(b.0), a.1.min(b.1));
    (both.0 <= both.1).then_some(both)
}

/// A face along one side of the photo.
#[derive(Clone, Copy)]
struct Along {
    bare: Span,
    airy: Span,
    /// Whether it is a stranger in the background.
    small: bool,
}

/// Where a part begins along one side of a photo.
///
/// `faces`, the largest first, narrow down where it can: first each with its
/// bare box, then each with its air. One that has no place beside those before
/// it is left out; so a larger one can push out a smaller one, but not for its
/// air. Once there is no room for all the air of a face, the faces share what
/// there is. Small ones come after all that, one by one, and take nothing from
/// a larger one, so for the air of others they may be cut.
///
/// Within what is left, the middle of the faces goes to `level`, the highest of
/// them below `binding`; without faces, the middle of the part to `middle`.
fn start(
    part: f32,
    whole: f32,
    middle: f32,
    level: f32,
    binding: f32,
    faces: impl Iterator<Item = Along> + Clone,
) -> f32 {
    let mut range = (0.0, whole - part);
    // From where to where the faces go with their air, and where the first
    // begins without it.
    let mut kept: Option<(Span, f32)> = None;
    let with = |kept: Option<(Span, f32)>, Along { bare, airy, .. }: Along| {
        let ((from, to), first) = kept.unwrap_or((airy, bare.0));
        Some(((from.min(airy.0), to.max(airy.1)), first.min(bare.0)))
    };
    let wish = |kept: Option<(Span, f32)>| match kept {
        None => middle - part / 2.0,
        // No room to choose: as much is missing on both sides.
        Some(((from, to), _)) if to - from > part => (from + to - part) / 2.0,
        Some(((from, to), first)) => ((from + to) / 2.0 - level * part).min(first - binding),
    };
    let near = |wish: f32, range: Span| wish.round().clamp(range.0, range.1);

    for face in faces.clone().filter(|face| !face.small) {
        if let Some(both) = common(range, best_starts(face.bare, part)) {
            range = both;
            kept = with(kept, face);
        }
    }
    for face in faces.clone().filter(|face| !face.small) {
        if common(range, best_starts(face.bare, part)).is_none() {
            continue;
        }
        let Some(both) = common(range, starts(face.airy, part)) else {
            let shared = near(wish(kept), range);
            range = (shared, shared);
            break;
        };
        range = both;
    }
    for face in faces.filter(|face| face.small) {
        let Some(both) = common(range, best_starts(face.bare, part)) else {
            continue;
        };
        kept = with(kept, face);
        range = common(both, starts(face.airy, part)).unwrap_or_else(|| {
            let nearest = near((face.airy.0 + face.airy.1 - part) / 2.0, both);
            (nearest, nearest)
        });
    }
    near(wish(kept), range)
}

#[cfg(test)]
mod tests;
