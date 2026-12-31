//! How the maps of a year are drawn on their page, in millimetres.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;

use super::labels::{LABEL, WINDOW_NAME, WINDOW_NAME_SIZE};
use super::leaf::CAPITAL;
use super::map::{BLEED, PAGE, wider};
use super::marks::DOT;
use super::relief::LEVEL;
use super::tables::{DARK, GREY, GROUND};
use super::writing::in_line;
use super::{MapPage, MapView};
use crate::calendar::colour::hex;
use crate::calendar::lettering::{Line, Part, clean, width};
use crate::picture::is_jpeg;
use crate::render::is_plain_name;
use crate::templates::Rect;

/// A map or the legend: a box that nothing in it leaves.
#[derive(Serialize)]
pub(super) struct Sheet {
    #[serde(flatten)]
    place: Rect,
    ground: String,
    /// Its file, over the whole box.
    relief: Option<String>,
    ways: Vec<Way>,
    dots: Vec<Dot>,
    names: Vec<Line>,
    /// Whom to name for the maps.
    credit: Option<Line>,
    /// Whether it stands on a map and has an edge.
    framed: bool,
}

/// A line through points; its corners are rounded.
#[derive(Serialize)]
struct Way {
    points: Vec<[f32; 2]>,
    ink: String,
}

#[derive(Serialize)]
struct Dot {
    x: f32,
    y: f32,
    size: f32,
    ink: String,
}

/// Of a day without a recording.
const DOT_SIZE: f32 = 3.0;
/// Of a recording that is all in one place on the map.
const SPOT_SIZE: f32 = 1.4;

/// The size of the credit, 5.5 pt, and how small it may get to be in one line.
const CREDIT: (f32, f32) = (1.94, 1.2);
/// Where it begins on the page. Windows end 8 mm above the edge.
const CREDIT_X: f32 = 8.0;
const CREDIT_Y: f32 = 206.0;

// The legend.
const PAD: f32 = 4.0;
const ROW: f32 = 5.6;
/// How long its lines are, and where the words begin.
const SAMPLE: f32 = 8.0;
const WORDS: f32 = 11.0;

/// The page, then the windows, then the legend on top.
pub(super) fn sheets(page: &MapPage) -> Vec<Sheet> {
    let mut sheets = vec![sheet(&page.main, wider(&PAGE, BLEED), BLEED)];
    for (place, view) in &page.insets {
        sheets.push(Sheet {
            framed: true,
            ..sheet(view, *place, 0.0)
        });
    }
    sheets[0].credit = page.credit.as_deref().and_then(credit);
    if let Some((place, rows)) = &page.legend {
        sheets.push(legend(*place, rows, page.elsewhere));
    }
    sheets
}

/// `before` is how much of the box is left of the view and above it.
fn sheet(view: &MapView, place: Rect, before: f32) -> Sheet {
    let at = |[x, y]: [f32; 2]| [x + before, y + before];
    let mut sheet = Sheet {
        place,
        ground: hex(LEVEL),
        relief: view.relief.clone(),
        ways: Vec::new(),
        dots: Vec::new(),
        names: Vec::new(),
        credit: None,
        framed: false,
    };
    for (ink, line) in &view.lines {
        let ink = hex(*ink);
        let points: Vec<[f32; 2]> = line.iter().map(|point| at(*point)).collect();
        match points[..] {
            [] => {}
            [first, ..] if points.iter().all(|point| *point == first) => {
                sheet.dots.push(dot(first, SPOT_SIZE, ink));
            }
            _ => sheet.ways.push(Way { points, ink }),
        }
    }
    let dots = view.dots.iter();
    let dots = dots.map(|place| dot(at(*place), DOT_SIZE, hex(DOT)));
    sheet.dots.extend(dots);
    for (place, text) in &view.labels {
        sheet.write(at(*place), text, LABEL, false);
    }
    sheet.write(at(WINDOW_NAME), &view.name, WINDOW_NAME_SIZE, true);
    sheet
}

/// Along the lower edge of the page, below windows and the legend.
fn credit(text: &str) -> Option<Line> {
    let (text, size) = in_line(&clean(text), false, CREDIT, PAGE.w - 2.0 * CREDIT_X);
    let part = (!text.is_empty()).then(|| Part::new(text, size, false, GREY))?;
    Some(Line {
        x: BLEED + CREDIT_X,
        y: BLEED + CREDIT_Y,
        anchor: 0.0,
        parts: vec![part],
    })
}

fn dot([x, y]: [f32; 2], size: f32, ink: String) -> Dot {
    Dot { x, y, size, ink }
}

impl Sheet {
    fn write(&mut self, [x, y]: [f32; 2], text: &str, size: f32, bold: bool) {
        let text = clean(text);
        if !text.is_empty() {
            self.names.push(Line {
                x,
                y,
                anchor: 0.0,
                parts: vec![Part::new(text, size, bold, DARK)],
            });
        }
    }

    /// Reads the relief from the folder of the review. Without it there are the lines, as
    /// in a book.
    pub(super) fn take_relief(&mut self, dir: &Path, files: &mut HashMap<String, Vec<u8>>) {
        let name = self.relief.take().filter(|name| is_plain_name(name));
        let Some(name) = name else { return };
        let read = std::fs::read(dir.join(&name));
        if let Some(jpeg) = read.ok().filter(|bytes| is_jpeg(bytes)) {
            files.insert(name.clone(), jpeg);
            self.relief = Some(name);
        }
    }
}

/// A row for each sport, then how many days are on no map.
fn legend(place: Rect, rows: &[(String, [u8; 3])], elsewhere: usize) -> Sheet {
    let mut sheet = Sheet {
        place,
        ground: hex(GROUND),
        relief: None,
        ways: Vec::new(),
        dots: Vec::new(),
        names: Vec::new(),
        credit: None,
        framed: true,
    };
    let baseline = |row: usize| PAD + CAPITAL * LABEL + row as f32 * ROW;
    for (at, (name, ink)) in rows.iter().enumerate() {
        let middle = baseline(at) - CAPITAL * LABEL / 2.0;
        match *ink == DOT {
            true => {
                let place = [PAD + SAMPLE / 2.0, middle];
                sheet.dots.push(dot(place, DOT_SIZE, hex(DOT)));
            }
            false => sheet.ways.push(Way {
                points: vec![[PAD, middle], [PAD + SAMPLE, middle]],
                ink: hex(*ink),
            }),
        }
        sheet.write([PAD + WORDS, baseline(at)], name, LABEL, false);
    }
    let text = others(rows.is_empty(), elsewhere);
    sheet.write([PAD, baseline(rows.len())], &text, LABEL, false);
    sheet
}

/// How large the legend is; `None` if there is nothing to say.
pub(super) fn legend_size(rows: &[(String, [u8; 3])], elsewhere: usize) -> Option<(f32, f32)> {
    let others = others(rows.is_empty(), elsewhere);
    let count = rows.len() + usize::from(!others.is_empty());
    let words = rows
        .iter()
        .map(|(name, _)| WORDS + LABEL * width(name, false));
    let widest = words.fold(LABEL * width(&others, false), f32::max);
    let tall = CAPITAL * LABEL + count.checked_sub(1)? as f32 * ROW;
    Some((widest + 2.0 * PAD, tall + 2.0 * PAD))
}

fn others(alone: bool, days: usize) -> String {
    let and = if alone { "" } else { "und " };
    match days {
        0 => String::new(),
        1 => format!("{and}1 Tag anderswo"),
        n => format!("{and}{n} Tage anderswo"),
    }
}

#[cfg(test)]
mod tests;
