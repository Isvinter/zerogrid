//! The photos of pages, cut out of their copies.

use std::collections::HashMap;
use std::path::Path;

use serde::Serialize;
use uuid::Uuid;

use super::CalendarPhoto;
use super::bleed::{Shown, shown};
use crate::BookError;
use crate::picture::cut_part;
use crate::render::on_threads;
use crate::store::PHOTOS;
use crate::templates::Rect;

/// Why there is no [`Picture`] of a photo.
pub(crate) const UNKNOWN: &str = "there is nothing known of a photo";

/// A photo on a page, cut to its place.
#[derive(Serialize)]
pub(crate) struct Picture {
    /// Its name for the template.
    file: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    /// What it is cut from, in the folder of the calendar or review.
    from: String,
    /// How large that is, in pixels.
    size: (u32, u32),
    /// Which pixels of it.
    part: [i64; 4],
}

impl Picture {
    /// `None` for a photo without a size.
    pub(crate) fn of(id: Uuid, photo: &CalendarPhoto, field: Rect, bleed: f32) -> Option<Picture> {
        if photo.width == 0 || photo.height == 0 {
            return None;
        }
        let Shown { place, part } = shown(&photo.shot(id), photo.crop, field, bleed);
        let Rect { x, y, w, h } = place;
        Some(Picture {
            file: String::new(),
            x,
            y,
            w,
            h,
            from: format!("{PHOTOS}/{id}.jpg"),
            size: (photo.width, photo.height),
            part,
        })
    }
}

/// Names the photos, each with the page it is on, and gives the files of these names.
/// `on` makes the error for a page.
pub(crate) fn cut_out<P: Copy + Sync>(
    photos: Vec<(P, &mut Picture)>,
    dir: &Path,
    dpi: f32,
    on: impl Fn(P, &str) -> BookError + Send + Sync,
) -> Result<HashMap<String, Vec<u8>>, BookError> {
    let mut cuts = Vec::new();
    for (at, (page, photo)) in photos.into_iter().enumerate() {
        photo.file = format!("{at}.jpg");
        cuts.push((page, &*photo));
    }
    let files = on_threads(&cuts, |(page, photo)| {
        let (copy, place) = (dir.join(&photo.from), (photo.w, photo.h));
        let jpeg = cut_part(&copy, photo.size, photo.part, place, dpi);
        let jpeg = jpeg.map_err(|error| match error {
            BookError::Picture(why) | BookError::Io(why) => on(*page, &why),
            other => other,
        })?;
        Ok((photo.file.clone(), jpeg))
    })?;
    Ok(files.into_iter().collect())
}
