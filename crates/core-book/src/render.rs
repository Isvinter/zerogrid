//! Sets the pages of a book with Typst. All that is reckoned and worded is
//! done here; the template only draws it. Typst sees nothing but what is given
//! to it in memory: no disk, no network, no fonts of the system.
//!
//! A calendar is set in the same way, with a template and fonts of its own.

mod axis;
mod fonts;
mod hyphens;
mod pages;
mod route;
mod table;
#[cfg(test)]
pub(crate) mod tests;
mod world;

use std::collections::HashMap;
use std::path::Path;

use image::RgbImage;
use image::imageops;
use rayon::prelude::*;
use typst::utils::hash128;
use typst_layout::{Page, PagedDocument};
use typst_pdf::PdfOptions;
use typst_render::RenderOptions;

use crate::BookError;
use crate::book::Book;
use crate::picture::{MAX_THREADS, Measured, cut, dpi_of, encode};
use crate::templates::{Part, Spot, cover_places, spots};
use fonts::clean;
pub(crate) use fonts::{Fonts, is_printable};
pub(crate) use hyphens::syllables;
use pages::{COVER, Cut, Data, Item, What, cover, name_of_day, spread};
use route::MAP;
pub(crate) use route::{is_plain_name, way};
pub use world::forget_photos;
use world::{DATA_NAME, TEMPLATE_SOURCE, compile, refused};
pub(crate) use world::{compile_with, named_source};

const BLEED: f32 = 3.0;
/// Below this, a printed photo looks coarse.
pub(crate) const COARSE_DPI: u32 = 150;
/// The most a page is rendered with; A4 has 7000 px across then.
const MOST_DPI: f32 = 600.0;
pub(crate) const PREVIEW_QUALITY: u8 = 85;

/// What a book is set for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Photos with 150 dpi, no bleed.
    Screen,
    /// Photos with up to 300 dpi and 3 mm bleed.
    Print,
}

impl Purpose {
    /// The most dpi of the photos, and the bleed in mm.
    pub(crate) fn dpi_and_bleed(self) -> (f32, f32) {
        match self {
            Purpose::Screen => (150.0, 0.0),
            Purpose::Print => (300.0, BLEED),
        }
    }
}

/// The finished pages of a book.
#[derive(Debug, Clone)]
pub struct Typeset {
    document: PagedDocument,
    warnings: Vec<String>,
}

/// Sets a book. `dir` is its folder, with the copies in `photos` (`<id>.jpg`)
/// and its maps. A copy that is missing is an error with the name of its day; a
/// map that is missing or no JPEG is replaced by the line of the way.
pub fn typeset(book: &Book, dir: &Path, purpose: Purpose) -> Result<Typeset, BookError> {
    let (dpi, bleed) = purpose.dpi_and_bleed();
    let mut cuts = Vec::new();
    let data = Data {
        title: clean(book.title.shown(), false),
        bleed,
        cover: Some(cover(book, &mut cuts)),
        spreads: printed(book)
            .map(|i| spread(book, i, &mut cuts))
            .collect::<Result<_, _>>()?,
        back: true,
    };
    set(data, &cuts, dir, dpi)
}

/// A part of the book as JPEG, as it is in the PDF for the screen: one page of
/// the cover, or both pages of a spread side by side, also of one that is left
/// out. `dir` is as in [`typeset`].
pub fn preview(book: &Book, dir: &Path, part: Part, dpi: f32) -> Result<Vec<u8>, BookError> {
    let set = set_part(book, dir, part, dpi)?;
    let pages: Vec<RgbImage> = (0..set.pages())
        .map(|page| set.picture(page, dpi))
        .collect::<Result<_, _>>()?;
    let width = pages.iter().map(RgbImage::width).sum();
    let height = pages.iter().map(RgbImage::height).max().unwrap_or(0);
    let mut whole = RgbImage::new(width, height);
    let mut x = 0;
    for page in &pages {
        imageops::replace(&mut whole, page, x, 0);
        x += i64::from(page.width());
    }
    encode(&whole, PREVIEW_QUALITY)
}

/// Changes whenever the picture of the part would, if the files in the folder
/// of the book stay as they are: another map needs another name. It says
/// nothing of the resolution, and may change with a version of the program.
pub fn part_key(book: &Book, part: Part) -> String {
    let content = content_of(book, part)
        .map_err(|e| e.to_string())
        .and_then(|content| serde_json::to_string(&content).map_err(|e| e.to_string()));
    format!("{:032x}", hash128(&content))
}

/// Width and height of the place of the map in millimetres.
pub fn map_place() -> (f32, f32) {
    (MAP.w, MAP.h)
}

fn set_part(book: &Book, dir: &Path, part: Part, dpi: f32) -> Result<Typeset, BookError> {
    check_dpi(dpi)?;
    let (data, cuts) = content_of(book, part)?;
    set(data, &cuts, dir, dpi)
}

/// All that makes the picture of a part, but for the files.
fn content_of(book: &Book, part: Part) -> Result<(Data, Vec<Cut>), BookError> {
    let mut cuts = Vec::new();
    let mut data = Data {
        // Not seen on a page, so not the title: each part would have a new key.
        title: String::new(),
        bleed: 0.0,
        cover: None,
        spreads: Vec::new(),
        back: false,
    };
    match part {
        Part::Cover => data.cover = Some(cover(book, &mut cuts)),
        Part::Spread(index) => data.spreads.push(spread(book, index, &mut cuts)?),
        Part::Back => data.back = true,
    }
    Ok((data, cuts))
}

fn set(mut data: Data, cuts: &[Cut], dir: &Path, dpi: f32) -> Result<Typeset, BookError> {
    let cut_out = |c: &Cut| match (cut(&dir.join(&c.from), c.w, c.h, c.crop, dpi), &c.day) {
        (Ok(jpeg), _) => Ok(Some((c.file.clone(), jpeg))),
        (Err(_), None) => Ok(None),
        (Err(BookError::Picture(why) | BookError::Io(why)), Some(day)) => {
            Err(BookError::Picture(format!("{day}: {why}")))
        }
        (Err(other), _) => Err(other),
    };
    let mut files: HashMap<_, _> = on_threads(cuts, cut_out)?.into_iter().flatten().collect();
    for items in &mut data.spreads {
        map_or_line(items, &files);
    }
    let data = serde_json::to_vec(&data).map_err(|e| BookError::Typeset(e.to_string()))?;
    files.insert(DATA_NAME.to_owned(), data);
    let template = TEMPLATE_SOURCE.clone();
    let template = template.ok_or_else(|| BookError::Typeset("there is no template".to_owned()))?;
    compile(template, files)
}

/// What `cut_out` makes of each of `cuts`, on a few threads as each may take
/// much memory.
pub(crate) fn on_threads<C: Sync, T: Send>(
    cuts: &[C],
    cut_out: impl Fn(&C) -> Result<T, BookError> + Send + Sync,
) -> Result<Vec<T>, BookError> {
    let threads = rayon::ThreadPoolBuilder::new()
        .num_threads(MAX_THREADS)
        .build()
        .map_err(|e| BookError::Typeset(e.to_string()))?;
    // All first: of several that fail, always the first one is named.
    let cut: Vec<_> = threads.install(|| cuts.par_iter().map(cut_out).collect());
    cut.into_iter().collect()
}

/// Leaves the map if its file is there, else the line.
fn map_or_line(items: &mut Vec<Item>, files: &HashMap<String, Vec<u8>>) {
    let there =
        |item: &Item| matches!(&item.what, What::Map { file, .. } if files.contains_key(file));
    if items.iter().any(there) {
        items.retain(|item| !matches!(item.what, What::Track { .. }));
    } else {
        items.retain(|item| !matches!(item.what, What::Map { .. }));
    }
}

/// The places of the spreads that are not left out.
fn printed(book: &Book) -> impl Iterator<Item = usize> {
    (0..book.spreads.len()).filter(|&i| !book.spreads[i].left_out())
}

impl Typeset {
    pub fn pages(&self) -> usize {
        self.document.pages().len()
    }

    /// What Typst found odd about the template; there should be nothing.
    pub fn warnings(&self) -> &[String] {
        &self.warnings
    }

    /// The same book always gives the same bytes: no time is written.
    pub fn pdf(&self) -> Result<Vec<u8>, BookError> {
        typst_pdf::pdf(&self.document, &PdfOptions::default()).map_err(|e| refused(&e))
    }

    /// A page as a picture, with its bleed if it has one.
    pub fn png(&self, page: usize, dpi: f32) -> Result<Vec<u8>, BookError> {
        let (page, options) = self.to_draw(page, dpi)?;
        typst_render::render(page, &options)
            .encode_png()
            .map_err(|e| BookError::Typeset(e.to_string()))
    }

    /// The same in memory. A page has a colour everywhere, so no pixel is
    /// transparent.
    pub(crate) fn picture(&self, page: usize, dpi: f32) -> Result<RgbImage, BookError> {
        let (page, options) = self.to_draw(page, dpi)?;
        let drawn = typst_render::render(page, &options);
        let rgb = drawn
            .data()
            .as_chunks::<4>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2]]);
        RgbImage::from_raw(drawn.width(), drawn.height(), rgb.collect())
            .ok_or_else(|| BookError::Typeset("a page has too few pixels".to_owned()))
    }

    fn to_draw(&self, page: usize, dpi: f32) -> Result<(&Page, RenderOptions), BookError> {
        check_dpi(dpi)?;
        let missing = || BookError::Typeset(format!("there is no page {page}"));
        let page = self.document.pages().get(page).ok_or_else(missing)?;
        let options = RenderOptions {
            pixel_per_pt: (f64::from(dpi) / 72.0).into(),
            render_bleed: true,
        };
        Ok((page, options))
    }
}

pub(crate) fn check_dpi(dpi: f32) -> Result<(), BookError> {
    if dpi > 0.0 && dpi <= MOST_DPI {
        Ok(())
    } else {
        let why = format!("a page cannot be drawn with {dpi} dpi");
        Err(BookError::Typeset(why))
    }
}

/// Photos printed below 150 dpi: name of the day and the resolution.
pub fn too_coarse(book: &Book) -> Vec<(String, u32)> {
    let (_, on_cover) = cover_places(book);
    let on_cover = on_cover.map(|(photo, place)| (COVER.to_owned(), photo, place));
    let on_spreads = printed(book)
        .flat_map(|i| spots(book, i).into_iter().map(move |spot| (i, spot)))
        .filter_map(|(i, (spot, place))| match spot {
            Spot::Photo(photo) => Some((name_of_day(book, i, photo), photo, place)),
            _ => None,
        });
    on_cover
        .into_iter()
        .chain(on_spreads)
        .filter_map(|(day, photo, place)| {
            let photo = book.photos.get(&photo)?;
            let measured = Measured {
                width: photo.width,
                height: photo.height,
                sharpness: 0.0,
                exposure: 0.0,
                print: 0,
                middle: 0.5,
            };
            let dpi = dpi_of(&measured, place.w, place.h).round() as u32;
            (dpi < COARSE_DPI).then_some((day, dpi))
        })
        .collect()
}
