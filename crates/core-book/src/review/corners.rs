//! Where windows and the legend stand on a map: in the corners where the least is drawn,
//! which the map makes room for if it can.

use std::collections::HashSet;

use super::areas::{Area, COARSEST, ROOM};
use super::marks::Mark;
use super::net::{View, beside, within};
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::templates::Rect;

/// No map is finer, so that nobody finds a house on it. That is the scale of its middle; one
/// that covers much from north to south is a little finer towards the pole.
pub(super) const FINEST: f64 = 500_000.0;
/// Between a window and the edge of the page.
const EDGE: f32 = 8.0;
/// And between it and what is drawn beside it.
const FREE: f32 = 2.0;
/// The side of the fields that count as drawn on, in mm.
const FIELD: f64 = 2.0;
/// So much coarser the map may be than it could, to make room.
const COARSER: [f64; 5] = [1.0, 1.06, 1.12, 1.18, 1.25];
/// What it costs to hide anything at all, to be twice as coarse and to be out of the
/// middle, in hundredths of what is drawn being hidden.
const COST_HIDDEN: f64 = 1.5;
const COST_COARSER: f64 = 8.0;
const COST_ASIDE: f64 = 0.1;
/// The best corner of equal ones is the first: right or left, and lower or upper.
const CORNERS: [(bool, bool); 4] = [(true, true), (true, false), (false, true), (false, false)];

/// The map of an area on the page, and where `boxes` of these sizes stand on it, the lower
/// ones so much higher than usual.
pub(super) fn arranged(
    area: &Area,
    marks: &[&Mark],
    boxes: &[(f32, f32)],
    lift: f32,
) -> (View, Vec<Rect>) {
    let fit = area.scale_for(ROOM).max(FINEST);
    let view = |scale: f64, aside: (f64, f64)| {
        let mm = View::per_metre(&View {
            middle: area.middle(),
            at: [0.0; 2],
            scale,
        });
        let free = |room: f64, size: f64| ((room - size * mm) / 2.0).max(0.0);
        let (w, h) = area.size();
        View {
            middle: area.middle(),
            at: [
                f64::from(WIDTH) / 2.0 + aside.0 * free(ROOM.0, w),
                f64::from(HEIGHT) / 2.0 + aside.1 * free(ROOM.1, h),
            ],
            scale,
        }
    };
    let drawn = drawn_on(&view(fit, (0.0, 0.0)), marks, area);
    let mut best: Option<(f64, View, Vec<Rect>)> = None;
    for coarser in COARSER {
        let scale = fit * coarser;
        if coarser > 1.0 && scale > COARSEST {
            break;
        }
        for x in [0.0, -1.0, 1.0] {
            for y in [0.0, -1.0, 1.0] {
                let view = view(scale, (x, y));
                let (hidden, places) = in_corners(&drawn, &view, boxes, lift);
                let hidden = match hidden {
                    0 => 0.0,
                    some => COST_HIDDEN + 100.0 * some as f64 / drawn.len() as f64,
                };
                let cost = hidden
                    + COST_COARSER * (coarser - 1.0)
                    + COST_ASIDE * (f64::abs(x) + f64::abs(y));
                if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                    best = Some((cost, view, places));
                }
            }
        }
    }
    let best = best.map(|(_, view, places)| (view, places));
    best.unwrap_or_else(|| (view(fit, (0.0, 0.0)), Vec::new()))
}

/// Places of the net, one for each field of a map that something is drawn on.
fn drawn_on(view: &View, marks: &[&Mark], area: &Area) -> Vec<[f64; 2]> {
    let mut fields: HashSet<[i32; 2]> = HashSet::new();
    let mut places = Vec::new();
    for mark in marks {
        let [x, _] = Area::of(mark).middle();
        let by = beside(x, area.middle()[0]) - x;
        let at = |[x, y]: [f64; 2]| view.place([x + by, y]).map(f64::from);
        let mut add = |at: [f64; 2]| {
            if fields.insert(at.map(|v| (v / FIELD).floor() as i32)) {
                places.push(view.seen_at(at));
            }
        };
        if mark.is_dot {
            // It takes a little more than its middle.
            let [x, y] = at(mark.points[0]);
            for (right, down) in [(0.0, 0.0), (1.5, 0.0), (-1.5, 0.0), (0.0, 1.5), (0.0, -1.5)] {
                add([x + right, y + down]);
            }
        }
        for ends in mark.points.windows(2) {
            let (from, to) = (at(ends[0]), at(ends[1]));
            let steps = ((to[0] - from[0]).hypot(to[1] - from[1]) / FIELD).ceil();
            for step in 0..=steps as usize {
                let share = step as f64 / steps.max(1.0);
                add([0, 1].map(|axis| from[axis] + share * (to[axis] - from[axis])));
            }
        }
    }
    places
}

/// Each box in a corner of its own, so that the least of what is drawn is hidden, and how
/// much that is.
fn in_corners(
    drawn: &[[f64; 2]],
    view: &View,
    boxes: &[(f32, f32)],
    lift: f32,
) -> (usize, Vec<Rect>) {
    let drawn: Vec<[f32; 2]> = drawn.iter().map(|at| view.place(*at)).collect();
    let choices: Vec<Vec<(usize, Rect)>> = boxes
        .iter()
        .map(|size| {
            let corners = CORNERS.iter().map(|corner| in_corner(*corner, *size, lift));
            let hidden = |place: &Rect| drawn.iter().filter(|at| within(**at, place, FREE)).count();
            corners.map(|place| (hidden(&place), place)).collect()
        })
        .collect();
    let mut best = (usize::MAX, Vec::new());
    try_all(&choices, &mut Vec::new(), &mut best);
    let places = choices.iter().zip(&best.1);
    let places = places.map(|(choices, corner): (_, &usize)| choices[*corner].1);
    (best.0, places.collect())
}

/// Every way to give each of the boxes a corner that none before it has.
fn try_all(choices: &[Vec<(usize, Rect)>], taken: &mut Vec<usize>, best: &mut (usize, Vec<usize>)) {
    if taken.len() == choices.len() {
        let hidden = taken.iter().zip(choices).map(|(corner, of)| of[*corner].0);
        let hidden = hidden.sum();
        if hidden < best.0 {
            *best = (hidden, taken.clone());
        }
        return;
    }
    for corner in 0..CORNERS.len() {
        if !taken.contains(&corner) {
            taken.push(corner);
            try_all(choices, taken, best);
            taken.pop();
        }
    }
}

fn in_corner((right, lower): (bool, bool), (w, h): (f32, f32), lift: f32) -> Rect {
    Rect {
        x: if right { WIDTH - EDGE - w } else { EDGE },
        y: if lower {
            HEIGHT - EDGE - lift - h
        } else {
            EDGE
        },
        w,
        h,
    }
}

#[cfg(test)]
mod tests;
