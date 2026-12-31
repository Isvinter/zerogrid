//! The year on a map: where all was, with a window for what is far away. Home is neither
//! named nor marked, and nothing is finer than one to 500,000.

use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::path::Path;

use core_track::Activity;
use image::RgbImage;
use serde::{Deserialize, Serialize};
use time::Date;

use super::areas::{Area, areas};
use super::corners::{FINEST, arranged};
use super::labels::{Sheet, label, names};
use super::marks::{DOT, Mark, ink_of, marks};
use super::net::View;
use super::numbers::sport_name;
use super::relief::relief;
use super::sheets::legend_size;
use super::{Chapter, Ground, Named, Outline, ReviewInput, ReviewKind};
use crate::BookError;
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::calendar::lettering::clean;
use crate::picture::encode;
use crate::templates::Rect;

pub(super) const PAGE: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: WIDTH,
    h: HEIGHT,
};
/// Of a window, in mm.
const WINDOW: (f32, f32) = (74.0, 70.0);
const WINDOW_ROOM: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: WINDOW.0,
    h: WINDOW.1,
};
/// What is drawn in it stays within: left, top, width and height. Above is its name.
const IN_WINDOW: [f64; 4] = [8.0, 13.0, 58.0, 49.0];
/// The relief of the page goes on so far beyond its edges, for the print.
pub(super) const BLEED: f32 = 3.0;
/// How far names are from the edge, and how far lines go on beyond it.
const ON_PAGE: (f32, f32) = (12.0, 5.0);
const ON_WINDOW: (f32, f32) = (3.0, 1.0);
const QUALITY: u8 = 88;
/// The order of the legend; a mountain bike is a bike there.
const SPORTS: [Activity; 6] = [
    Activity::Bike,
    Activity::Hike,
    Activity::SkiTour,
    Activity::Longboard,
    Activity::Flight,
    Activity::Other,
];
const NOT_RECORDED: &str = "Ohne Aufzeichnung";

/// A row of the legend: a name and its colour.
type Row = (String, [u8; 3]);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct MapPage {
    /// The whole page.
    pub main: MapView,
    /// At most two, for what is far away.
    pub insets: Vec<(Rect, MapView)>,
    /// What the lines and dots are, each with its colour.
    pub legend: Option<(Rect, Vec<Row>)>,
    /// How many days are on none of the maps.
    pub elsewhere: usize,
}

/// Lines, dots and the first baselines of labels in mm from the upper left corner of the
/// view. Lines may go on beyond it.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct MapView {
    /// Of a window what was there; empty if its labels tell it, and on the page.
    pub name: String,
    /// A JPEG in the folder of the review. That of the page is 3 mm larger on all sides.
    pub relief: Option<String>,
    pub lines: Vec<([u8; 3], Vec<[f32; 2]>)>,
    pub dots: Vec<[f32; 2]>,
    pub labels: Vec<([f32; 2], String)>,
}

/// Draws where a year was and writes the relief into `dir`. `None` if nobody knows of a
/// place. The same input gives the same page.
pub fn map_page(
    kind: ReviewKind,
    input: &ReviewInput,
    outline: &Outline,
    named: &Named,
    ground: &dyn Ground,
    dir: &Path,
) -> Result<Option<MapPage>, BookError> {
    let marks = marks(kind, input, outline);
    let areas = areas(&marks);
    let Some(((main, on_main), far)) = areas.split_first() else {
        return Ok(None);
    };
    let on_main: Vec<&Mark> = on_main.iter().map(|at| &marks[*at]).collect();
    let windows: Vec<View> = far.iter().map(|(area, _)| in_window(area)).collect();
    let set = |told: &Told| {
        let boxes = windows.iter().map(|_| WINDOW).chain(told.size());
        arranged(main, &on_main, &boxes.collect::<Vec<_>>())
    };
    // A line of a window may cross the page and add its sport to the legend, which then
    // takes more room; with that all may move a little.
    let mut told = Told::default();
    let (mut view, mut places) = set(&told);
    for _ in 0..4 {
        let on_windows = windows.iter().map(|view| (view, &WINDOW_ROOM));
        let views: Vec<_> = [(&view, &PAGE)].into_iter().chain(on_windows).collect();
        let now = Told::of(kind, &marks, &views);
        if now == told {
            break;
        }
        told = now;
        (view, places) = set(&told);
    }
    let legend = places.split_off(far.len()).pop();
    let names = names(kind, input, outline, named, &marks);
    let mut sheets = vec![Sheet::new(
        &marks,
        view,
        PAGE,
        ON_PAGE,
        legend.iter().chain(&places).copied().collect(),
    )];
    for (view, (_, some)) in windows.into_iter().zip(far) {
        let mut sheet = Sheet::new(&marks, view, WINDOW_ROOM, ON_WINDOW, Vec::new());
        let days = some.iter().flat_map(|at| &marks[*at].days);
        let name = main_title(outline, &days.copied().collect());
        // A label says it better, as it stands where it was.
        let name = name.filter(|name| !names.iter().any(|other| other.text == *name));
        sheet.call(&name.unwrap_or_default());
        sheets.push(sheet);
    }
    label(&names, &mut sheets);
    let mut views = Vec::new();
    for (number, sheet) in sheets.into_iter().enumerate() {
        let bleed = if number == 0 { BLEED } else { 0.0 };
        let relief = match relief(ground, &sheet.view, wider(&sheet.room, bleed)) {
            Some(picture) => Some(store(&picture, dir, number)?),
            None => None,
        };
        views.push(sheet.done(relief));
    }
    let main = views.remove(0);
    Ok(Some(MapPage {
        main,
        insets: places.into_iter().zip(views).collect(),
        legend: legend.map(|place| (place, told.sports)),
        elsewhere: told.elsewhere,
    }))
}

/// What the legend says.
#[derive(Default, PartialEq)]
struct Told {
    sports: Vec<Row>,
    elsewhere: usize,
}

impl Told {
    /// Of these views, each with its size.
    fn of(kind: ReviewKind, marks: &[Mark], views: &[(&View, &Rect)]) -> Told {
        let is_seen = |mark: &&Mark| views.iter().any(|(view, room)| mark.is_on(view, room));
        let (seen, others): (Vec<&Mark>, Vec<&Mark>) = marks.iter().partition(is_seen);
        let inks: HashSet<[u8; 3]> = seen.iter().map(|mark| mark.ink).collect();
        let days: BTreeSet<Date> = seen.iter().flat_map(|mark| &mark.days).copied().collect();
        let others = others.iter().flat_map(|mark| &mark.days);
        let others: BTreeSet<_> = others.filter(|day| !days.contains(day)).collect();
        let sports = SPORTS.map(|sport| (sport_name(sport), ink_of(sport)));
        let all = sports.into_iter().chain([(NOT_RECORDED, DOT)]);
        // In a book for the family there are only dots, which tell enough.
        let all = all.filter(|(_, ink)| kind != ReviewKind::Family && inks.contains(ink));
        Told {
            sports: all.map(|(name, ink)| (name.to_owned(), ink)).collect(),
            elsewhere: others.len(),
        }
    }

    /// `None` if it says nothing.
    fn size(&self) -> Option<(f32, f32)> {
        legend_size(&self.sports, self.elsewhere)
    }
}

fn in_window(area: &Area) -> View {
    let [x, y, w, h] = IN_WINDOW;
    View {
        middle: area.middle(),
        at: [x + w / 2.0, y + h / 2.0],
        scale: area.scale_for((w, h)).max(FINEST),
    }
}

/// The title of the chapter with the most of these days.
fn main_title(outline: &Outline, days: &BTreeSet<Date>) -> Option<String> {
    let count = |chapter: &Chapter| {
        let of_chapter = chapter.days.iter();
        of_chapter.filter(|day| days.contains(&day.date)).count()
    };
    let chapters = outline.chapters.iter().map(|c| (count(c), c));
    let chapters = chapters.filter(|(count, _)| *count > 0);
    // Of equal ones the first.
    let most = chapters.rev().max_by_key(|(count, _)| *count)?;
    Some(clean(&most.1.title))
}

/// The same with so much more on all sides.
pub(super) fn wider(room: &Rect, by: f32) -> Rect {
    Rect {
        x: room.x - by,
        y: room.y - by,
        w: room.w + 2.0 * by,
        h: room.h + 2.0 * by,
    }
}

/// Its name in the folder.
fn store(picture: &RgbImage, dir: &Path, number: usize) -> Result<String, BookError> {
    let name = format!("map-{}.jpg", number + 1);
    let jpeg = encode(picture, QUALITY)?;
    let stored = std::fs::write(dir.join(&name), jpeg);
    stored.map_err(|error| BookError::Io(error.to_string()))?;
    Ok(name)
}

/// Without places and names, which are private.
impl fmt::Debug for MapPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MapPage")
            .field("main", &self.main)
            .field("insets", &self.insets)
            .field("has_legend", &self.legend.is_some())
            .field("elsewhere", &self.elsewhere)
            .finish()
    }
}

/// How much there is of each.
impl fmt::Debug for MapView {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MapView")
            .field("has_relief", &self.relief.is_some())
            .field("lines", &self.lines.len())
            .field("dots", &self.dots.len())
            .field("labels", &self.labels.len())
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(super) mod tests;
