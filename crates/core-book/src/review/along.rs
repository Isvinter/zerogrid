//! Where the line of a recording is highest, and what it comes by.

use super::LinePoint;

/// As [`metres`](super::home::metres) has the earth.
const M_PER_DEG: f64 = 111_194.93;
/// Where two points are further apart, nobody knows the way between them.
const KNOWN_WAY_M: f64 = 1_000.0;
/// The highest point of a road is seldom quite where the map has the pass.
const CREST_WITHIN_M: f64 = 250.0;
/// So far a line has to fall from a crest; what it rises above it on the way is no more
/// than the noise of a barometer.
const FALL_M: f32 = 20.0;
const NOISE_M: f32 = 5.0;

/// The first of the highest points; `None` if no height is known.
pub(super) fn highest(line: &[LinePoint]) -> Option<&LinePoint> {
    let mut highest: Option<(&LinePoint, f32)> = None;
    for point in line {
        let Some(ele) = height(point) else {
            continue;
        };
        if highest.is_none_or(|(_, most)| ele > most) {
            highest = Some((point, ele));
        }
    }
    highest.map(|(point, _)| point)
}

fn height(point: &LinePoint) -> Option<f32> {
    point.ele.filter(|ele| ele.is_finite())
}

/// How many metres a line comes by a place.
pub(super) fn distance(line: &[LinePoint], place: [f64; 2]) -> f64 {
    let flat = plan(place);
    let points = line.iter().map(|point| flat(point.at));
    let nearest = points.clone().map(|[x, y]| x.hypot(y));
    let nearest = nearest.fold(f64::INFINITY, f64::min);
    let pairs = points.clone().zip(points.skip(1));
    pairs.map(|(a, b)| between(a, b)).fold(nearest, f64::min)
}

/// Which point of a line is nearest to a place, the first of equal ones.
pub(super) fn nearest(line: &[LinePoint], place: [f64; 2]) -> Option<usize> {
    let flat = plan(place);
    let away = line.iter().map(|point| {
        let [x, y] = flat(point.at);
        x.hypot(y)
    });
    let nearest = away.enumerate().min_by(|a, b| a.1.total_cmp(&b.1));
    nearest.map(|(at, _)| at)
}

/// East and north of a place in metres, as on a plan; that does for what is near.
fn plan(place: [f64; 2]) -> impl Fn([f64; 2]) -> [f64; 2] {
    let shrunk = place[0].to_radians().cos();
    move |at| {
        let east = (at[1] - place[1] + 540.0).rem_euclid(360.0) - 180.0;
        [east * shrunk * M_PER_DEG, (at[0] - place[0]) * M_PER_DEG]
    }
}

/// How far the way from `a` to `b` is from the origin.
fn between(a: [f64; 2], b: [f64; 2]) -> f64 {
    let way = [b[0] - a[0], b[1] - a[1]];
    let length = way[0].hypot(way[1]);
    if !(length > 0.0 && length <= KNOWN_WAY_M) {
        return f64::INFINITY;
    }
    let part = -(a[0] * way[0] + a[1] * way[1]) / (length * length);
    let part = part.clamp(0.0, 1.0);
    (a[0] + way[0] * part).hypot(a[1] + way[1] * part)
}

/// How high the line is where it comes by a place, if it is locally highest there: it
/// falls on both sides, or on one if it begins or ends there.
pub(super) fn crest(line: &[LinePoint], place: [f64; 2]) -> Option<f32> {
    let flat = plan(place);
    let known = line.iter().filter_map(|point| {
        let [x, y] = flat(point.at);
        Some((x.hypot(y), height(point)?))
    });
    let known: Vec<(f64, f32)> = known.collect();
    let nearest = (0..known.len()).min_by(|a, b| known[*a].0.total_cmp(&known[*b].0));
    // Further away the heights are those of somewhere else.
    let nearest = nearest.filter(|nearest| known[*nearest].0 <= KNOWN_WAY_M)?;
    let near = |at: &usize| known[*at].0 <= CREST_WITHIN_M;
    let before = (0..nearest).rev().take_while(near);
    let after = (nearest + 1..known.len()).take_while(near);
    let crest = before
        .chain(after)
        .fold(nearest, |crest, at| match known[at].1 > known[crest].1 {
            true => at,
            false => crest,
        });
    let height = known[crest].1;
    let sides = [
        falls(height, known[..crest].iter().rev()),
        falls(height, known[crest + 1..].iter()),
    ];
    let is_crest = !sides.contains(&Some(false)) && sides.contains(&Some(true));
    is_crest.then_some(height)
}

/// Whether a line falls from a height before it rises above it; `None` if it does
/// neither.
fn falls<'a>(from: f32, line: impl Iterator<Item = &'a (f64, f32)>) -> Option<bool> {
    let mut heights = line.map(|(_, height)| *height);
    heights.find_map(|height| {
        if height > from + NOISE_M {
            Some(false)
        } else {
            (height <= from - FALL_M).then_some(true)
        }
    })
}

#[cfg(test)]
mod tests;
