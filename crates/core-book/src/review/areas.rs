//! The parts of the world a year was in, each as large as a sheet at most.

use std::collections::HashSet;

use time::Date;

use super::marks::Mark;
use super::net::{WORLD, beside, ground};

/// The room for what is drawn on the page, in mm: 12 mm are free around it.
pub(super) const ROOM: (f64, f64) = (273.0, 186.0);
/// What belongs to one part fits into the room at one to so many.
pub(super) const COARSEST: f64 = 1_500_000.0;

/// A part of the world: west, north, east and south of what is in it, in the net.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Area(pub(super) [f64; 4]);

impl Area {
    pub(super) fn of(mark: &Mark) -> Area {
        let ends = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
        Area(mark.points.iter().fold(ends, |[w, n, e, s], [x, y]| {
            [w.min(*x), n.min(*y), e.max(*x), s.max(*y)]
        }))
    }

    pub(super) fn middle(&self) -> [f64; 2] {
        let [w, n, e, s] = self.0;
        [(w + e) / 2.0, (n + s) / 2.0]
    }

    /// Width and height in the net.
    pub(super) fn size(&self) -> (f64, f64) {
        let [w, n, e, s] = self.0;
        (e - w, s - n)
    }

    /// Both, the other one on this side of the world.
    fn with(&self, other: &Area) -> Area {
        let ([w, n, e, s], other) = (self.0, other.beside(self));
        let [ow, on, oe, os] = other.0;
        Area([w.min(ow), n.min(on), e.max(oe), s.max(os)])
    }

    fn has(&self, other: &Area) -> bool {
        self.with(other) == self.with(self)
    }

    fn beside(&self, other: &Area) -> Area {
        let [x, _] = self.middle();
        let by = beside(x, other.middle()[0]) - x;
        let [w, n, e, s] = self.0;
        Area([w + by, n, e + by, s])
    }

    /// The scale, one to so many, at which it fits into a room in mm.
    pub(super) fn scale_for(&self, (w, h): (f64, f64)) -> f64 {
        let (wide, tall) = self.size();
        let mm = ground(self.middle()[1]) * 1000.0;
        (wide * mm / w).max(tall * mm / h)
    }
}

/// The first is where the most days are, the others follow by their days. No mark is in two
/// of them. Empty without a mark.
pub(super) fn areas(marks: &[Mark]) -> Vec<(Area, Vec<usize>)> {
    let bounds: Vec<Area> = marks.iter().map(Area::of).collect();
    let mut left: Vec<usize> = (0..marks.len()).collect();
    left.sort_by(|a, b| bounds[*a].0[1].total_cmp(&bounds[*b].0[1]));
    let mut found = Vec::new();
    while !left.is_empty() {
        let mut together = fullest(marks, &bounds, &left);
        let mut all = together.iter().map(|at| bounds[*at]);
        let Some(first) = all.next() else { break };
        let area = all.fold(first, |area, next| area.with(&next));
        // A line that is too large for a sheet was alone so far.
        let (inside, others) = left.iter().partition(|at| area.has(&bounds[**at]));
        (together, left) = (inside, others);
        together.sort_unstable();
        found.push((area, together));
    }
    found
}

/// Those of `left`, which are sorted from the north, that fit on a sheet and have the most
/// days, and of equal ones the most marks.
fn fullest(marks: &[Mark], bounds: &[Area], left: &[usize]) -> Vec<usize> {
    let days = |some: &[usize]| {
        let days = some.iter().flat_map(|at| &marks[*at].days);
        days.collect::<HashSet<&Date>>().len()
    };
    let mut best: ((usize, usize), Vec<usize>) = ((0, 0), Vec::new());
    let mut offer = |some: Vec<usize>| {
        let count = (days(&some), some.len());
        if count > best.0 {
            best = (count, some);
        }
        best.0
    };
    for (number, first) in left.iter().enumerate() {
        // What does not fit on a sheet stays alone.
        let most = offer(vec![*first]);
        let north = bounds[*first].0[1];
        let (wide, tall) = sheet(north);
        let fits = |at: &&usize| {
            let south = bounds[**at].0[3];
            bounds[**at].size().0 <= wide && south <= north + tall
        };
        let row: Vec<usize> = left[number..].iter().filter(fits).copied().collect();
        if (days(&row), row.len()) <= most {
            continue;
        }
        for start in &row {
            let west = bounds[*start].0[0];
            let inside = |at: &&usize| {
                let from = (bounds[**at].0[0] - west).rem_euclid(WORLD);
                from + bounds[**at].size().0 <= wide
            };
            offer(held(bounds, row.iter().filter(inside).copied().collect()));
        }
    }
    best.1
}

/// Without the most eastern ones, if they do not fit after all: in the south a few in the
/// upper part of a sheet have less room than the whole of it.
fn held(bounds: &[Area], mut some: Vec<usize>) -> Vec<usize> {
    while some.len() > 1 {
        let mut all = some.iter().map(|at| bounds[*at]);
        let Some(first) = all.next() else { break };
        let area = all.fold(first, |area, next| area.with(&next));
        if area.scale_for(ROOM) <= COARSEST {
            break;
        }
        let [x, _] = area.middle();
        let end = |at: usize| {
            let [w, _, e, _] = bounds[at].0;
            beside((w + e) / 2.0, x) + (e - w) / 2.0
        };
        let last = (0..some.len()).max_by(|a, b| end(some[*a]).total_cmp(&end(some[*b])));
        some.remove(last.unwrap_or(0));
    }
    some
}

/// How much of the net a sheet covers that begins so far north.
fn sheet(north: f64) -> (f64, f64) {
    let (w, h) = (ROOM.0 * COARSEST / 1000.0, ROOM.1 * COARSEST / 1000.0);
    // The scale is that of the middle, which depends on how much is on it.
    let tall = (0..4).fold(h, |tall, _| h / ground(north + tall / 2.0));
    (w / ground(north + tall / 2.0), tall)
}

#[cfg(test)]
mod tests;
