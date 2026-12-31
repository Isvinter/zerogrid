//! The names on the maps of a year: of the days that tell the most, each where it can be
//! read and hides little.

use std::collections::{HashMap, HashSet};

use uuid::Uuid;

use super::home::{home, is_away, metres};
use super::marks::Mark;
use super::net::{View, beside, crosses, project, within};
use super::writing::in_line;
use super::{
    ChapterKind, LinePoint, MapView, Named, Outline, Place, PlaceKind, ReviewInput, ReviewKind,
    Standing,
};
use crate::calendar::lettering::{clean, width};
use crate::templates::Rect;

/// How large the names are, in mm.
pub(super) const LABEL: f32 = 3.6;
/// The height of a capital letter and what is below the line, times the size.
const CAPITAL: f32 = 0.72;
const BELOW: f32 = 0.22;
/// Around a name, for its light seam.
const SEAM: f32 = 0.7;
/// On all maps together.
const MOST: usize = 10;
/// A title the user wrote may be long.
const TITLE_W: f32 = 80.0;
/// Of a window: where its name begins and its baseline is, and its sizes.
pub(super) const WINDOW_NAME: [f32; 2] = [4.0, 7.0];
pub(super) const WINDOW_NAME_SIZE: f32 = 3.6;

/// How far a name is from its place: the nearest choice, and the next one.
const AWAY: [f32; 2] = [2.8, 5.0];
/// What it costs to hide a field of a line, a dot, and to be the next choice.
const COST_LINE: f32 = 1.0;
const COST_DOT: f32 = 12.0;
const COST_CHOICE: f32 = 0.6;

/// Something that can be written on a map.
pub(super) struct Name {
    pub(super) text: String,
    /// In the net.
    pub(super) at: [f64; 2],
}

/// The names of a year, the most telling first, each once. None is near home.
pub(super) fn names(
    kind: ReviewKind,
    input: &ReviewInput,
    outline: &Outline,
    named: &Named,
    marks: &[Mark],
) -> Vec<Name> {
    let found = match kind {
        ReviewKind::Family => journeys(outline, named, marks),
        ReviewKind::Outdoor | ReviewKind::Mixed => days(input, outline, named),
    };
    let mut told = HashSet::new();
    let found = found.into_iter();
    found
        .filter(|name| !name.text.is_empty() && told.insert(name.text.clone()))
        .collect()
}

/// The titles of the journeys, each in the middle of its dots.
fn journeys(outline: &Outline, named: &Named, marks: &[Mark]) -> Vec<Name> {
    let titles = outline.chapters.iter().enumerate();
    let titles = titles.filter(|(_, c)| c.kind == ChapterKind::Journey && c.ticked);
    let mut names: Vec<(usize, Name)> = Vec::new();
    for (number, chapter) in titles {
        let title = named.titles.get(number).unwrap_or(&chapter.title);
        let is_of = |mark: &&Mark| {
            let mut days = chapter.days.iter().map(|day| &day.date);
            days.any(|day| mark.days.contains(day))
        };
        let mut dots: Vec<[f64; 2]> = marks.iter().filter(is_of).map(|m| m.points[0]).collect();
        dots.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let Some(at) = dots.get(dots.len() / 2) else {
            continue;
        };
        let (text, _) = in_line(&clean(title), false, (LABEL, LABEL), TITLE_W);
        names.push((dots.len(), Name { text, at: *at }));
    }
    names.sort_by_key(|(days, _)| std::cmp::Reverse(*days));
    names.into_iter().map(|(_, name)| name).collect()
}

/// For each day of the chapters the place that tells the most of it; first the days with
/// the most photos or the longest tours.
fn days(input: &ReviewInput, outline: &Outline, named: &Named) -> Vec<Name> {
    let home = home(input);
    let tours = input.tours.iter();
    let tours = tours.filter(|tour| tour.standing == Standing::Counts);
    // Only to compare them; what is told of a tour comes from the statistics.
    let ways: HashMap<Uuid, f64> = tours.map(|tour| (tour.id, way(&tour.line))).collect();
    let mut found: Vec<(f64, f64, &Place)> = Vec::new();
    let mut places = named.days.iter();
    for (number, chapter) in outline.chapters.iter().enumerate() {
        let title = named.titles.get(number);
        for (day, (date, places)) in chapter.days.iter().zip(&mut places) {
            if *date != day.date {
                continue;
            }
            let away: Vec<&Place> = places.iter().filter(|p| is_away(home, p.at)).collect();
            let Some(place) = most_telling(&away, title) else {
                continue;
            };
            if chapter.ticked && day.ticked {
                let way = day.tours.iter().filter_map(|id| ways.get(id)).sum();
                found.push((day.photos.len() as f64, way, place));
            }
        }
    }
    let most = |of: fn(&(f64, f64, &Place)) -> f64| found.iter().map(of).fold(1.0, f64::max);
    let (photos, way) = (most(|day| day.0), most(|day| day.1));
    found.sort_by(|a, b| {
        let share = |day: &(f64, f64, &Place)| (day.0 / photos).max(day.1 / way);
        share(b).total_cmp(&share(a))
    });
    let names = found.into_iter().map(|(_, _, place)| Name {
        text: clean(&place.name),
        at: project(place.at),
    });
    names.collect()
}

fn way(line: &[LinePoint]) -> f64 {
    let ways = line.windows(2).map(|ends| metres(ends[0].at, ends[1].at));
    ways.filter(|way| way.is_finite()).sum()
}

/// What the chapter is called after, else the highest peak, a pass, a hut or a town.
fn most_telling<'a>(places: &[&'a Place], title: Option<&String>) -> Option<&'a Place> {
    let of_title = places.iter().find(|place| Some(&place.name) == title);
    let rank = |place: &&&Place| match place.kind {
        PlaceKind::Peak => 0,
        PlaceKind::Pass => 1,
        PlaceKind::Hut => 2,
        PlaceKind::Town => 3,
    };
    let height = |place: &&&Place| std::cmp::Reverse(place.ele);
    let of_kind = || {
        places
            .iter()
            .min_by_key(|place| (rank(place), height(place)))
    };
    of_title.or_else(of_kind).copied()
}

/// A map while names are put on it.
pub(super) struct Sheet {
    pub(super) view: View,
    pub(super) room: Rect,
    /// Names keep so far from the edge.
    margin: f32,
    name: String,
    lines: Vec<([u8; 3], Vec<[f32; 2]>)>,
    dots: Vec<[f32; 2]>,
    /// Fields of a millimetre that a line runs through.
    drawn: HashSet<[i32; 2]>,
    /// By windows, the legend and names.
    taken: Vec<Rect>,
    labels: Vec<([f32; 2], String)>,
}

impl Sheet {
    /// What is drawn there; `boxes` stand on it. Lines go on for `free` mm beyond it.
    pub(super) fn new(
        marks: &[Mark],
        view: View,
        room: Rect,
        (margin, free): (f32, f32),
        boxes: Vec<Rect>,
    ) -> Sheet {
        let mut sheet = Sheet {
            view,
            room,
            margin,
            name: String::new(),
            lines: Vec::new(),
            dots: Vec::new(),
            drawn: HashSet::new(),
            taken: boxes,
            labels: Vec::new(),
        };
        for mark in marks {
            for piece in mark.drawn(&view, &room, free) {
                if !mark.is_dot {
                    sheet.draw(&piece);
                    sheet.lines.push((mark.ink, piece));
                } else if !sheet.dots.contains(&piece[0]) {
                    sheet.dots.push(piece[0]);
                }
            }
        }
        sheet
    }

    fn draw(&mut self, line: &[[f32; 2]]) {
        for ends in line.windows(2) {
            // Beyond the edge there may be much of it.
            if !crosses([ends[0], ends[1]], &self.room, 0.0) {
                continue;
            }
            let way = [0, 1].map(|axis| ends[1][axis] - ends[0][axis]);
            let steps = way[0].hypot(way[1]).ceil().max(1.0);
            for step in 0..=steps as usize {
                let at = [0, 1].map(|axis| ends[0][axis] + way[axis] * step as f32 / steps);
                self.drawn.insert(at.map(|v| v.floor() as i32));
            }
        }
    }

    /// Gives a window its name, which stands in its upper left corner.
    pub(super) fn call(&mut self, name: &str) {
        let [x, y] = WINDOW_NAME;
        let most = self.room.w - 2.0 * x;
        let sizes = (WINDOW_NAME_SIZE, WINDOW_NAME_SIZE);
        self.name = in_line(name, true, sizes, most).0;
        if !self.name.is_empty() {
            let w = width(&self.name, true) * WINDOW_NAME_SIZE;
            self.taken.push(around([x, y], w));
        }
    }

    /// Writes a name where it hides the least; `false` if there is no room for it.
    pub(super) fn write(&mut self, name: &Name) -> bool {
        let x = beside(name.at[0], self.view.middle[0]);
        let at = self.view.place([x, name.at[1]]);
        let is_hidden = self.taken.iter().any(|taken| within(at, taken, 0.0));
        if is_hidden || !within(at, &self.room, 0.0) {
            return false;
        }
        let w = width(&name.text, false) * LABEL;
        let mut best: Option<(f32, [f32; 2], Rect)> = None;
        for (number, start) in choices(at, w).into_iter().enumerate() {
            let place = around(start, w);
            if !self.is_free(&place) {
                continue;
            }
            let cost = self.hidden(&place) + COST_CHOICE * number as f32;
            if best.as_ref().is_none_or(|(least, ..)| cost < *least) {
                best = Some((cost, start, place));
            }
        }
        let Some((_, start, place)) = best else {
            return false;
        };
        self.taken.push(place);
        self.labels.push((start, name.text.clone()));
        true
    }

    fn is_free(&self, place: &Rect) -> bool {
        let (room, margin) = (&self.room, self.margin);
        place.x >= room.x + margin
            && place.y >= room.y + margin
            && place.x + place.w <= room.x + room.w - margin
            && place.y + place.h <= room.y + room.h - margin
            && !self.taken.iter().any(|other| overlap(place, other))
    }

    fn hidden(&self, place: &Rect) -> f32 {
        let fields = |from: f32, size: f32| from.floor() as i32..=(from + size).floor() as i32;
        let columns = fields(place.x, place.w);
        let all = columns.flat_map(|x| fields(place.y, place.h).map(move |y| [x, y]));
        let lines = all.filter(|field| self.drawn.contains(field)).count();
        let dots = self.dots.iter().filter(|dot| within(**dot, place, 1.0));
        COST_LINE * lines as f32 + COST_DOT * dots.count() as f32
    }

    pub(super) fn is_called(&self, name: &str) -> bool {
        self.name == name
    }

    /// Whether anything says what is there.
    pub(super) fn is_named(&self) -> bool {
        !self.name.is_empty() || !self.labels.is_empty()
    }

    pub(super) fn done(self, relief: Option<String>) -> MapView {
        MapView {
            name: self.name,
            relief,
            lines: self.lines,
            dots: self.dots,
            labels: self.labels,
        }
    }
}

/// Puts the best names on the maps: first one on each that has none, then whatever is the
/// most telling. None is on two of them.
pub(super) fn label(names: &[Name], sheets: &mut [Sheet]) {
    let mut left: Vec<&Name> = names.iter().collect();
    let there: usize = sheets.iter().map(|sheet| sheet.labels.len()).sum();
    let mut free = MOST.saturating_sub(there);
    for sheet in sheets.iter_mut().filter(|sheet| sheet.labels.is_empty()) {
        if let Some(at) = left.iter().position(|name| sheet.write(name)) {
            left.remove(at);
            free -= 1;
        }
    }
    for name in left {
        if free == 0 {
            break;
        }
        if sheets.iter_mut().any(|sheet| sheet.write(name)) {
            free -= 1;
        }
    }
}

/// Where a text of this width may begin, the best first: beside its place, above and below
/// it, and across.
fn choices([x, y]: [f32; 2], w: f32) -> Vec<[f32; 2]> {
    let tall = CAPITAL * LABEL;
    let around = |away: f32| {
        let (right, left) = (x + away, x - away - w);
        let (above, middle, below) = (y - away, y + tall / 2.0, y + away + tall);
        let across = 0.7 * away;
        [
            [right, middle],
            [left, middle],
            [x - w / 2.0, above],
            [x - w / 2.0, below],
            [x + across, y - across],
            [x + across, y + across + tall],
            [x - across - w, y - across],
            [x - across - w, y + across + tall],
        ]
    };
    AWAY.into_iter().flat_map(around).collect()
}

/// The room of a line of text that begins there.
pub(super) fn around([x, y]: [f32; 2], w: f32) -> Rect {
    Rect {
        x: x - SEAM,
        y: y - CAPITAL * LABEL - SEAM,
        w: w + 2.0 * SEAM,
        h: (CAPITAL + BELOW) * LABEL + 2.0 * SEAM,
    }
}

pub(super) fn overlap(a: &Rect, b: &Rect) -> bool {
    a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
}

#[cfg(test)]
mod tests;
