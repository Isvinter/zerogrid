//! Sets the pages of a review, in the way of the calendar: all is reckoned here, the
//! template only draws it.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use serde::Serialize;
use typst::syntax::Source;
use typst::utils::hash128;

use super::leaf::{Leaf, blank, leaf};
use super::{Review, ReviewPage, blank_pages};
use crate::BookError;
use crate::calendar::frame;
use crate::calendar::lettering::{LATO, clean};
use crate::calendar::pictures::cut_out;
use crate::picture::encode;
use crate::render::{
    COARSE_DPI, PREVIEW_QUALITY, Purpose, Typeset, check_dpi, compile_with, forget_photos,
    named_source,
};

const TEMPLATE: &str = include_str!("../typst/rueckblick.typ");
const DATA_NAME: &str = "review.json";

/// Read once, not for every page.
static SOURCE: LazyLock<Option<Source>> =
    LazyLock::new(|| named_source("rueckblick.typ", TEMPLATE).ok());

/// What the template gets.
#[derive(Serialize)]
struct Data {
    title: String,
    bleed: f32,
    pages: Vec<Leaf>,
}

/// The review as a PDF. `dir` is its folder, with the copies in `photos`
/// (`<id>.jpg`). A print has [`blank_pages`] at its end. The same review always gives
/// the same bytes.
pub fn review_pdf(review: &Review, dir: &Path, purpose: Purpose) -> Result<Vec<u8>, BookError> {
    // The pages go with the closure, else their photos would stay.
    let made = whole(review, dir, purpose).and_then(|set| set.pdf());
    // Also after a failure.
    forget_photos();
    made
}

fn whole(review: &Review, dir: &Path, purpose: Purpose) -> Result<Typeset, BookError> {
    let (dpi, bleed) = purpose.dpi_and_bleed();
    let blanks = match purpose {
        Purpose::Screen => 0,
        Purpose::Print => blank_pages(review),
    };
    set(review, &review.printed(), blanks, dir, dpi, bleed)
}

/// A page as JPEG, as it is in the PDF for the screen. `dir` is as in [`review_pdf`].
pub fn review_page(
    review: &Review,
    dir: &Path,
    page: ReviewPage,
    dpi: f32,
) -> Result<Vec<u8>, BookError> {
    check_dpi(dpi)?;
    let set = set(review, &[page], 0, dir, dpi, 0.0)?;
    encode(&set.picture(0, dpi)?, PREVIEW_QUALITY)
}

/// Changes whenever the picture of the page would, if the copies and reliefs stay as they
/// are, as [`page_key`](crate::calendar::page_key) of a calendar.
pub fn review_page_key(review: &Review, page: ReviewPage) -> String {
    let content = leaf(review, page, 0.0)
        .map_err(|e| e.to_string())
        .and_then(|leaf| serde_json::to_string(&leaf).map_err(|e| e.to_string()));
    format!("{:032x}", hash128(&content))
}

/// Which texts of a page are too long for it and end in "…" there.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CutOff {
    /// Of the review on the cover; of a chapter at its beginning, of a month on the page
    /// that shows it.
    pub title: bool,
    /// The line below the title of the review.
    pub below: bool,
    /// That of a chapter.
    pub text: bool,
    /// Below the photos.
    pub place: bool,
}

/// Also of a page nobody prints yet; nothing of one there is not.
pub fn cut_off(review: &Review, page: ReviewPage) -> CutOff {
    match page {
        // Nobody writes on these, and a map takes a while.
        ReviewPage::Numbers | ReviewPage::Map | ReviewPage::Closing => CutOff::default(),
        page => leaf(review, page, 0.0).map_or_else(|_| CutOff::default(), |leaf| leaf.cut_off),
    }
}

fn set(
    review: &Review,
    pages: &[ReviewPage],
    blanks: usize,
    dir: &Path,
    dpi: f32,
    bleed: f32,
) -> Result<Typeset, BookError> {
    let mut leaves = Vec::new();
    for page in pages {
        leaves.push(leaf(review, *page, bleed)?);
    }
    let on_pages = pages.iter().zip(&mut leaves);
    let photos = on_pages.flat_map(|(page, leaf)| leaf.photos.iter_mut().map(move |p| (*page, p)));
    let mut files = cut_out(photos.collect(), dir, dpi, |page, why| {
        on(review, page, why)
    })?;
    for map in leaves.iter_mut().flat_map(|leaf| &mut leaf.maps) {
        map.take_relief(dir, &mut files);
    }
    leaves.extend((0..blanks).map(|_| blank(review.cover.colour)));
    let data = Data {
        title: clean(&review.cover.title),
        bleed,
        pages: leaves,
    };
    compose(&data, files)
}

fn compose(data: &Data, mut files: HashMap<String, Vec<u8>>) -> Result<Typeset, BookError> {
    let data = serde_json::to_vec(data).map_err(|e| BookError::Typeset(e.to_string()))?;
    files.insert(DATA_NAME.to_owned(), data);
    let source = SOURCE.clone();
    let source = source.ok_or_else(|| BookError::Typeset("there is no template".to_owned()))?;
    compile_with(&LATO, source, files)
}

/// Photos below 150 dpi on their pages, with their resolution, as
/// [`crate::calendar::coarse`] tells them.
pub fn coarse(review: &Review) -> Vec<(ReviewPage, u32)> {
    let on_page = |page| {
        let fields = review.fields_on(page).into_iter();
        fields.filter_map(move |(field, id)| {
            let photo = review.photos.get(&id?)?;
            let dpi = frame(&photo.shot(id?), field).dpi.round() as u32;
            (dpi < COARSE_DPI).then_some((page, dpi))
        })
    };
    review.printed().into_iter().flat_map(on_page).collect()
}

/// An error with the page it is on, as the user knows it.
pub(super) fn on(review: &Review, page: ReviewPage, why: &str) -> BookError {
    BookError::Picture(format!("{}: {why}", review.page_name(page)))
}

#[cfg(test)]
mod tests;
