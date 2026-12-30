//! A calendar as data. Everything that is chosen is stored: the photos, the
//! cuts and the colours; only the crops are reckoned whenever a page is set.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use serde::{Deserialize, Serialize};
use time::Month;
use uuid::Uuid;

use super::{Cut, Holidays, OwnDay, Sheet, Shot, cover_field, fields, frame, sheet};
use crate::picture::Crop;
use crate::render::COARSE_DPI;
use crate::templates::Rect;
use crate::texts::month_name;
use crate::when::LocalTime;

/// Of the shape a [`Calendar`] is stored in; to be raised when it changes, but for
/// a field that has a default.
pub const CALENDAR_VERSION: u32 = 1;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Calendar {
    pub version: u32,
    pub id: Uuid,
    /// Year and month of the first sheet.
    pub first: (i32, u8),
    pub title: String,
    /// The line below the title.
    pub below: String,
    pub cover: CoverSheet,
    /// One for each month.
    pub sheets: Vec<MonthSheet>,
    /// Also those kept to choose from.
    pub photos: BTreeMap<Uuid, CalendarPhoto>,
    pub holidays: Holidays,
    pub own: Vec<OwnDay>,
    /// Ids of own days this calendar does not show.
    pub hidden: BTreeSet<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverSheet {
    pub photo: Option<Uuid>,
    pub colour: [u8; 3],
    /// Whether the user chose the colour, so that it stays when the photo changes.
    #[serde(default)]
    pub picked: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct MonthSheet {
    pub cut: Cut,
    /// Whether the user chose the cut, so that it stays when a photo changes, but not
    /// their number.
    #[serde(default)]
    pub cut_picked: bool,
    /// In the order of the fields of the cut; `None` is an empty field.
    pub photos: Vec<Option<Uuid>>,
    pub colour: [u8; 3],
    /// As that of the cover.
    #[serde(default)]
    pub picked: bool,
    /// For each photo its month, if it is another one than that of the sheet.
    pub from: Vec<Option<(i32, u8)>>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarPhoto {
    pub taken: Option<LocalTime>,
    /// Of the copy, in pixels.
    pub width: u32,
    pub height: u32,
    /// As [`Measured::middle`](crate::Measured::middle).
    pub middle: f32,
    /// x, y, w, h from 0 to 1.
    pub faces: Vec<[f32; 4]>,
    /// How important it is, from 0 to 1.
    pub weight: f32,
    /// Only that of the user.
    pub crop: Option<Crop>,
    /// The sheets it was shortlisted for, from 0.
    pub months: Vec<usize>,
    /// What [`tones`](super::tones) found.
    pub tones: Vec<[u8; 3]>,
}

/// A page of a calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Page {
    Cover,
    /// A sheet, from 0.
    Month(usize),
}

/// Without title and days, which are private.
impl fmt::Debug for Calendar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Calendar")
            .field("version", &self.version)
            .field("id", &self.id)
            .field("first", &self.first)
            .field("cover", &self.cover)
            .field("sheets", &self.sheets)
            .field("photos", &self.photos.len())
            .field("own", &self.own.len())
            .field("hidden", &self.hidden.len())
            .finish_non_exhaustive()
    }
}

/// Without when the photos were taken, which is private.
impl fmt::Debug for MonthSheet {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MonthSheet")
            .field("cut", &self.cut)
            .field("photos", &self.photos)
            .field("colour", &self.colour)
            .finish_non_exhaustive()
    }
}

/// Without when it was taken, which is private.
impl fmt::Debug for CalendarPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CalendarPhoto")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("faces", &self.faces.len())
            .field("weight", &self.weight)
            .field("months", &self.months)
            .finish_non_exhaustive()
    }
}

impl CalendarPhoto {
    /// What [`frame`] needs of it.
    pub fn shot(&self, id: Uuid) -> Shot {
        Shot {
            id,
            width: self.width,
            height: self.height,
            middle: self.middle,
            faces: self.faces.clone(),
            weight: self.weight,
        }
    }
}

impl Calendar {
    /// The cover, then the sheets.
    pub fn pages(&self) -> impl Iterator<Item = Page> + use<> {
        let months = (0..self.sheets.len()).map(Page::Month);
        [Page::Cover].into_iter().chain(months)
    }

    /// Year and month of a sheet.
    pub fn month(&self, sheet: usize) -> (i32, u8) {
        let (year, month) = self.first;
        let months = usize::from(month.saturating_sub(1)) + sheet;
        let years = i32::try_from(months / 12).unwrap_or(i32::MAX);
        (year.saturating_add(years), (months % 12) as u8 + 1)
    }

    /// The days of a sheet, with all that is entered there.
    pub fn days(&self, sheet: usize) -> Sheet {
        let (year, month) = self.month(sheet);
        self::sheet(year, month, &self.holidays, &self.own, &self.hidden)
    }

    /// As "August" and 2028.
    pub(super) fn month_and_year(&self, sheet: usize) -> (&'static str, i32) {
        let (year, month) = self.month(sheet);
        (Month::try_from(month).map_or("", month_name), year)
    }

    /// What the user calls a page: "Deckblatt" or "August 2027".
    pub fn page_name(&self, page: Page) -> String {
        match page {
            Page::Cover => "Deckblatt".to_owned(),
            Page::Month(sheet) => {
                let (month, year) = self.month_and_year(sheet);
                format!("{month} {year}")
            }
        }
    }

    /// What each field of a page has, in their order; none for a page there is not.
    pub(super) fn on_page(&self, page: Page) -> Vec<Option<Uuid>> {
        let fields = page_fields(self, page).into_iter();
        fields.map(|(_, photo)| photo).collect()
    }

    /// The page and the field a photo stands in.
    pub fn place_of(&self, photo: Uuid) -> Option<(Page, usize)> {
        self.pages().find_map(|page| {
            let field = self
                .on_page(page)
                .iter()
                .position(|on| *on == Some(photo))?;
            Some((page, field))
        })
    }

    /// The photos of a page, those of the largest fields first.
    pub(super) fn photos_on(&self, page: Page) -> impl Iterator<Item = (Uuid, &CalendarPhoto)> {
        let fields = page_fields(self, page).into_iter();
        fields.filter_map(|(_, id)| Some((id?, self.photos.get(&id?)?)))
    }
}

/// The year a calendar is for, as "2028" or, over the turn of the year,
/// "2027/28".
pub fn year_title((year, month): (i32, u8)) -> String {
    match month {
        1 => year.to_string(),
        _ => format!("{year}/{:02}", year.saturating_add(1).rem_euclid(100)),
    }
}

/// Where what lies on the page, in mm, for the page of Base: the fields, and
/// their photos. None for a page there is not.
pub fn page_fields(calendar: &Calendar, page: Page) -> Vec<(Rect, Option<Uuid>)> {
    match page {
        Page::Cover => {
            let photo = calendar.cover.photo;
            let shown = photo.and_then(|id| calendar.photos.get(&id));
            let portrait = shown.is_none_or(|photo| photo.height > photo.width);
            vec![(cover_field(portrait), photo)]
        }
        Page::Month(index) => {
            let Some(sheet) = calendar.sheets.get(index) else {
                return Vec::new();
            };
            let photos = sheet.photos.iter().copied().chain(std::iter::repeat(None));
            fields(sheet.cut).into_iter().zip(photos).collect()
        }
    }
}

/// Photos below 150 dpi in their fields, with their resolution.
pub fn coarse(calendar: &Calendar) -> Vec<(Page, u32)> {
    let on_page = |page| {
        let fields = page_fields(calendar, page).into_iter();
        fields.filter_map(move |(field, id)| {
            let photo = calendar.photos.get(&id?)?;
            let dpi = frame(&photo.shot(id?), field).dpi.round() as u32;
            (dpi < COARSE_DPI).then_some((page, dpi))
        })
    };
    calendar.pages().flat_map(on_page).collect()
}

#[cfg(test)]
pub(super) mod tests;
