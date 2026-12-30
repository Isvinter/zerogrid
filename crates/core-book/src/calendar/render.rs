//! Sets the pages of a calendar, in the way of the book: all is reckoned here,
//! the template only draws it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use serde::Serialize;
use typst::syntax::Source;
use typst::utils::hash128;

use super::bleed::{Shown, shown};
use super::colour::{Inks, hex, inks};
use super::fields::WIDTH;
use super::lettering::{Fitted, LATO, Line, Part, clean, fitted};
use super::strip::strip;
use super::{Calendar, Page, page_fields};
use crate::BookError;
use crate::picture::{cut_part, encode};
use crate::render::{
    PREVIEW_QUALITY, Purpose, Typeset, check_dpi, compile_with, forget_photos, named_source,
    on_threads,
};
use crate::store::PHOTOS;
use crate::templates::Rect;

const TEMPLATE: &str = include_str!("../typst/kalender.typ");
const DATA_NAME: &str = "calendar.json";

/// Read once, not for every page.
static SOURCE: LazyLock<Option<Source>> =
    LazyLock::new(|| named_source("kalender.typ", TEMPLATE).ok());

/// Of the title on the cover: from the size of a year to that of a line that is
/// much too long.
const TITLE_SIZES: [f32; 14] = [
    26.0, 24.0, 22.0, 20.0, 18.0, 16.0, 14.0, 12.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0,
];
const BELOW_SIZES: [f32; 6] = [7.0, 6.0, 5.5, 5.0, 4.5, 4.0];
/// The most room for each of them, in mm.
const TITLE_HEIGHT: f32 = 84.0;
const BELOW_HEIGHT: f32 = 24.0;
/// From line to line, times the size.
const TITLE_PITCH: f32 = 1.1;
const BELOW_PITCH: f32 = 1.35;
/// Between the title and the line below it.
const BELOW_TITLE: f32 = 7.0;
/// The middle of both: a little above that of the page.
const MIDDLE: f32 = 94.0;
/// Free beside them.
const MARGIN: f32 = 10.0;
/// The height of a capital letter, times the size.
const CAPITAL: f32 = 0.72;
/// What letters have below the baseline, times the size.
const DESCENT: f32 = 0.25;

/// What the template gets.
#[derive(Serialize)]
struct Data {
    title: String,
    bleed: f32,
    pages: Vec<Leaf>,
}

/// A page, in millimetres from its upper left corner.
#[derive(Serialize)]
struct Leaf {
    /// Of all that is no photo.
    colour: String,
    photos: Vec<Picture>,
    lines: Vec<Line>,
    /// The middles of the dots below days.
    dots: Vec<[f32; 2]>,
    warm: String,
}

/// A photo on a page, cut to its place.
#[derive(Serialize)]
struct Picture {
    /// Its name for the template.
    file: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// What it is cut from, in the folder of the calendar.
    from: String,
    /// How large that is, in pixels.
    size: (u32, u32),
    /// Which pixels of it.
    part: [i64; 4],
}

/// The calendar as a PDF: the cover and a page for each month. `dir` is its
/// folder, with the copies in `photos` (`<id>.jpg`). The same calendar always
/// gives the same bytes.
pub fn calendar_pdf(
    calendar: &Calendar,
    dir: &Path,
    purpose: Purpose,
) -> Result<Vec<u8>, BookError> {
    let pages: Vec<Page> = calendar.pages().collect();
    let (dpi, bleed) = purpose.dpi_and_bleed();
    // The pages go with the closure, else their photos would stay.
    let made = set(calendar, &pages, dir, dpi, bleed).and_then(|set| set.pdf());
    // Also after a failure.
    forget_photos();
    made
}

/// A page as JPEG, as it is in the PDF for the screen. `dir` is as in
/// [`calendar_pdf`].
pub fn calendar_page(
    calendar: &Calendar,
    dir: &Path,
    page: Page,
    dpi: f32,
) -> Result<Vec<u8>, BookError> {
    check_dpi(dpi)?;
    let set = set(calendar, &[page], dir, dpi, 0.0)?;
    encode(&set.picture(0, dpi)?, PREVIEW_QUALITY)
}

/// Changes whenever the picture of the page would, if the copies stay as they
/// are. It says nothing of the resolution, and may change with a version of the
/// program.
pub fn page_key(calendar: &Calendar, page: Page) -> String {
    let content = leaf(calendar, page, 0.0)
        .map_err(|e| e.to_string())
        .and_then(|leaf| serde_json::to_string(&leaf).map_err(|e| e.to_string()));
    format!("{:032x}", hash128(&content))
}

fn set(
    calendar: &Calendar,
    pages: &[Page],
    dir: &Path,
    dpi: f32,
    bleed: f32,
) -> Result<Typeset, BookError> {
    let mut leaves = Vec::new();
    for page in pages {
        leaves.push(leaf(calendar, *page, bleed)?);
    }
    let on_pages = pages.iter().zip(&mut leaves);
    let photos = on_pages.flat_map(|(page, leaf)| leaf.photos.iter_mut().map(move |p| (page, p)));
    let mut cuts = Vec::new();
    for (at, (page, photo)) in photos.enumerate() {
        photo.file = format!("{at}.jpg");
        cuts.push((*page, &*photo));
    }
    let files = on_threads(&cuts, |(page, photo)| {
        let (copy, place) = (dir.join(&photo.from), (photo.w, photo.h));
        let jpeg = cut_part(&copy, photo.size, photo.part, place, dpi);
        let jpeg = jpeg.map_err(|error| match error {
            BookError::Picture(why) | BookError::Io(why) => on(calendar, *page, &why),
            other => other,
        })?;
        Ok((photo.file.clone(), jpeg))
    })?;
    let data = Data {
        title: clean(&calendar.title),
        bleed,
        pages: leaves,
    };
    compose(&data, files.into_iter().collect())
}

fn compose(data: &Data, mut files: HashMap<String, Vec<u8>>) -> Result<Typeset, BookError> {
    let data = serde_json::to_vec(data).map_err(|e| BookError::Typeset(e.to_string()))?;
    files.insert(DATA_NAME.to_owned(), data);
    let source = SOURCE.clone();
    let source = source.ok_or_else(|| BookError::Typeset("there is no template".to_owned()))?;
    compile_with(&LATO, source, files)
}

/// An error with the page it is on, as the user knows it.
fn on(calendar: &Calendar, page: Page, why: &str) -> BookError {
    BookError::Picture(format!("{}: {why}", calendar.page_name(page)))
}

/// All that makes the picture of a page, but for the copies.
fn leaf(calendar: &Calendar, page: Page, bleed: f32) -> Result<Leaf, BookError> {
    let fields = page_fields(calendar, page);
    let (colour, lines, dots) = match page {
        Page::Cover => (calendar.cover.colour, titles(calendar), Vec::new()),
        Page::Month(index) => {
            let missing = || BookError::Typeset(format!("there is no sheet {index}"));
            let sheet = calendar.sheets.get(index).ok_or_else(missing)?;
            let strip = strip(calendar, index);
            (sheet.colour, strip.lines, strip.dots)
        }
    };
    let mut photos = Vec::new();
    for (field, id) in fields {
        // An empty one has the colour of the page.
        let Some(id) = id else { continue };
        let photo = calendar.photos.get(&id);
        let photo = photo.filter(|photo| photo.width > 0 && photo.height > 0);
        let photo = photo.ok_or_else(|| on(calendar, page, "there is nothing known of a photo"))?;
        let Shown { place, part } = shown(&photo.shot(id), photo.crop, field, bleed);
        let Rect { x, y, w, h } = place;
        photos.push(Picture {
            file: String::new(),
            x,
            y,
            w,
            h,
            from: format!("{PHOTOS}/{id}.jpg"),
            size: (photo.width, photo.height),
            part,
        });
    }
    Ok(Leaf {
        colour: hex(colour),
        photos,
        lines,
        dots,
        warm: hex(inks(colour).warm),
    })
}

/// Whether the title and the line below it are too long for the cover, so that
/// they end in "…" there.
pub fn cut_off(calendar: &Calendar) -> (bool, bool) {
    let [title, below] = fitted_titles(calendar, end_of_photo(calendar));
    (title.cut_off, below.cut_off)
}

/// Where the photo on the cover ends, in mm from the left.
fn end_of_photo(calendar: &Calendar) -> f32 {
    let fields = page_fields(calendar, Page::Cover);
    fields.first().map_or(0.0, |(field, _)| field.x + field.w)
}

/// Title and the line below it in the room right of the photo, as they are
/// drawn.
fn fitted_titles(calendar: &Calendar, photo: f32) -> [Fitted; 2] {
    let w = WIDTH - photo - 2.0 * MARGIN;
    let (title, below) = (clean(&calendar.title), clean(&calendar.below));
    [
        fitted(&title, true, &TITLE_SIZES, (w, TITLE_HEIGHT), TITLE_PITCH),
        fitted(&below, false, &BELOW_SIZES, (w, BELOW_HEIGHT), BELOW_PITCH),
    ]
}

/// Title and the line below it with the top of each, so that both together are in the
/// middle of the page.
fn placed_titles(calendar: &Calendar, photo: f32) -> [(Fitted, f32); 2] {
    let [title, below] = fitted_titles(calendar, photo);
    let of_title = height(&title, TITLE_PITCH);
    let of_below = height(&below, BELOW_PITCH);
    let gap = if of_title > 0.0 && of_below > 0.0 {
        BELOW_TITLE
    } else {
        0.0
    };
    let top = MIDDLE - (of_title + gap + of_below) / 2.0;
    [(title, top), (below, top + of_title + gap)]
}

/// From the top of the first line to the last baseline.
fn height(text: &Fitted, pitch: f32) -> f32 {
    match text.lines.len() {
        0 => 0.0,
        lines => text.size * (CAPITAL + (lines - 1) as f32 * pitch),
    }
}

/// Where the title and the line below it stand on the cover, as wide as the room for
/// them; `None` for one without a letter there.
pub fn title_places(calendar: &Calendar) -> [Option<Rect>; 2] {
    let photo = end_of_photo(calendar);
    let [title, below] = placed_titles(calendar, photo);
    [(title, TITLE_PITCH), (below, BELOW_PITCH)].map(|((text, top), pitch)| {
        (!text.lines.is_empty()).then(|| Rect {
            x: photo + MARGIN,
            y: top,
            w: WIDTH - photo - 2.0 * MARGIN,
            h: height(&text, pitch) + DESCENT * text.size,
        })
    })
}

/// Title and the line below it, in the middle of the room right of the photo.
fn titles(calendar: &Calendar) -> Vec<Line> {
    let Inks { white, soft, .. } = inks(calendar.cover.colour);
    let photo = end_of_photo(calendar);
    let [(title, of_title), (below, of_below)] = placed_titles(calendar, photo);

    let mut lines = Vec::new();
    let mut add = |text: &Fitted, pitch: f32, top: f32, bold: bool, ink: [u8; 3]| {
        for (at, line) in text.lines.iter().enumerate() {
            lines.push(Line {
                x: (photo + WIDTH) / 2.0,
                y: top + text.size * (CAPITAL + at as f32 * pitch),
                anchor: 0.5,
                parts: vec![Part::new(line, text.size, bold, ink)],
            });
        }
    };
    add(&title, TITLE_PITCH, of_title, true, white);
    add(&below, BELOW_PITCH, of_below, false, soft);
    lines
}

#[cfg(test)]
mod tests;
