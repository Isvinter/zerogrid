//! The year on a map: where all was, with a window for what is far away. Home is neither
//! named nor marked, and nothing is finer than one to 500,000.

use std::collections::{BTreeSet, HashSet};
use std::fmt;
use std::path::Path;

use core_track::Activity;
use image::RgbImage;
use serde::{Deserialize, Serialize};
use time::Date;

use super::corners::arranged;
use super::labels::{Sheet, label, names};
use super::marks::{DOT, Mark, ink_of, marks};
use super::net::View;
use super::numbers::sport_name;
use super::parts::{Parts, parts};
use super::relief::{Asked, relief};
use super::sheets::legend_size;
use super::{Ground, Named, Outline, ReviewInput, ReviewKind, credit};
use crate::BookError;
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::picture::{encode, write_whole};
use crate::templates::Rect;

pub(super) const PAGE: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: WIDTH,
    h: HEIGHT,
};
/// Of a window, in mm.
const WINDOW: (f32, f32) = (74.0, 70.0);
pub(super) const WINDOW_ROOM: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: WINDOW.0,
    h: WINDOW.1,
};
/// What is drawn in it stays within: left, top, width and height. Above is its name.
pub(super) const IN_WINDOW: [f64; 4] = [8.0, 13.0, 58.0, 49.0];
/// The relief of the page goes on so far beyond its edges, for the print.
pub(super) const BLEED: f32 = 3.0;
/// How far names are from the edge, and how far lines go on beyond it.
const ON_PAGE: (f32, f32) = (12.0, 5.0);
pub(super) const ON_WINDOW: (f32, f32) = (3.0, 1.0);
const QUALITY: u8 = 88;
/// The page and its windows.
const MOST: usize = 3;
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
    /// Whom to name for the maps.
    #[serde(default)]
    pub credit: Option<String>,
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

/// Draws where a year was and writes the relief into `dir`, in place of an earlier one.
/// `None` if nobody knows of a place, or if there are only dots and no heights. The same
/// input gives the same page.
pub fn map_page(
    kind: ReviewKind,
    input: &ReviewInput,
    outline: &Outline,
    named: &Named,
    ground: &dyn Ground,
    dir: &Path,
) -> Result<Option<MapPage>, BookError> {
    let marks = marks(kind, input, outline);
    let mut names = names(kind, input, outline, named, &marks);
    let asked = Asked::new(ground);
    let Some(Parts { main, windows }) = parts(&marks, outline, &mut names, &asked) else {
        remove_from(dir, 0);
        return Ok(None);
    };
    let (area, on_main) = main;
    let on_main: Vec<&Mark> = on_main.iter().map(|at| &marks[*at]).collect();
    let credit = ground.credit();
    let of_credit = credit::lines(credit.as_deref().unwrap_or_default());
    let set = |told: &Told| {
        let boxes = windows.iter().map(|_| WINDOW).chain(told.size());
        let lift = credit::lift(&of_credit);
        arranged(&area, &on_main, &boxes.collect::<Vec<_>>(), lift)
    };
    // A line of a window may cross the page and add its sport to the legend, which then
    // takes more room; with that all may move a little.
    let mut told = Told::default();
    let (mut view, mut places) = set(&told);
    for _ in 0..4 {
        let on_windows = windows.iter().map(|sheet| (&sheet.view, &WINDOW_ROOM));
        let views: Vec<_> = [(&view, &PAGE)].into_iter().chain(on_windows).collect();
        let now = Told::of(kind, &marks, &views);
        if now == told {
            break;
        }
        told = now;
        (view, places) = set(&told);
    }
    let legend = places.split_off(windows.len()).pop();
    let boxes = legend.iter().chain(&places).copied();
    let boxes = boxes.chain(credit::room_of(&of_credit)).collect();
    let mut sheets = vec![Sheet::new(&marks, view, PAGE, ON_PAGE, boxes)];
    sheets.extend(windows);
    label(&names, &mut sheets);
    let mut views = Vec::new();
    for (number, sheet) in sheets.into_iter().enumerate() {
        let bleed = if number == 0 { BLEED } else { 0.0 };
        let relief = match relief(&asked, &sheet.view, wider(&sheet.room, bleed)) {
            Some(picture) => Some(store(&picture, dir, number)?),
            None => {
                remove(dir, number);
                None
            }
        };
        views.push(sheet.done(relief));
    }
    remove_from(dir, views.len());
    let main = views.remove(0);
    Ok(Some(MapPage {
        main,
        insets: places.into_iter().zip(views).collect(),
        legend: legend.map(|place| (place, told.sports)),
        elsewhere: told.elsewhere,
        credit,
    }))
}

/// The sport a line of this colour is of.
pub(super) fn sport_of(ink: [u8; 3]) -> Option<Activity> {
    SPORTS.into_iter().find(|sport| ink_of(*sport) == ink)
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

/// The same with so much more on all sides.
pub(super) fn wider(room: &Rect, by: f32) -> Rect {
    Rect {
        x: room.x - by,
        y: room.y - by,
        w: room.w + 2.0 * by,
        h: room.h + 2.0 * by,
    }
}

/// Of the page or a window in the folder.
fn file_of(number: usize) -> String {
    format!("map-{}.jpg", number + 1)
}

/// Whether a file of this name is the relief of a page or a window.
pub(super) fn is_relief(name: &str) -> bool {
    (0..MOST).any(|number| file_of(number) == name)
}

/// Its name in the folder.
fn store(picture: &RgbImage, dir: &Path, number: usize) -> Result<String, BookError> {
    let name = file_of(number);
    let stored = write_whole(&dir.join(&name), &encode(picture, QUALITY)?);
    stored.map_err(|error| BookError::Io(format!("a map cannot be written: {error}")))?;
    Ok(name)
}

/// Removes what an earlier run left. If that fails it only takes room, as no page names it.
fn remove(dir: &Path, number: usize) {
    let _ = std::fs::remove_file(dir.join(file_of(number)));
}

/// The same for this one and all after it.
fn remove_from(dir: &Path, number: usize) {
    (number..MOST).for_each(|number| remove(dir, number));
}

/// Without places and names, which are private.
impl fmt::Debug for MapPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MapPage")
            .field("main", &self.main)
            .field("insets", &self.insets)
            .field("has_legend", &self.legend.is_some())
            .field("elsewhere", &self.elsewhere)
            .field("has_credit", &self.credit.is_some())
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
