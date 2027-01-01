//! A review as data: all that is chosen and written is stored, only crops, sizes and
//! places are reckoned whenever a page is set.

mod debug;
mod pages;

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub use self::pages::blank_pages;
pub(super) use self::pages::photo_fields;

use super::{MapPage, ReviewKind, ReviewOrder};
use crate::calendar::fields::HEIGHT;
use crate::calendar::{CalendarPhoto, Cut};

/// Of the shape a [`Review`] is stored in; to be raised when it changes, but for a
/// field that has a default.
pub const REVIEW_VERSION: u32 = 1;

/// Of the photos on a page of them, in mm; the strip is below.
pub(super) const PHOTOS_HEIGHT: f32 = 186.0;
const PHOTOS_GAP: f32 = 1.6;
/// How wide the photo at the beginning of a chapter is.
const OPENER_WIDTH: f32 = 197.0;
const OPENER_PORTRAIT: f32 = 150.0;
/// And that beside the numbers.
const NUMBERS_WIDTH: f32 = 118.0;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Review {
    pub version: u32,
    pub id: Uuid,
    pub order: ReviewOrder,
    pub cover: CoverPage,
    pub numbers: NumbersPage,
    /// `None` if nobody knows where anything was.
    #[serde(default)]
    pub map: Option<MapPage>,
    /// In the order of time.
    pub chapters: Vec<ReviewChapter>,
    pub closing: ClosingPage,
    /// Also those kept to choose from. Their `months` are the chapters they were
    /// shortlisted for, by their place in `chapters`.
    pub photos: BTreeMap<Uuid, CalendarPhoto>,
    /// Which of the page of numbers, the map and the last page the user does not want.
    #[serde(default)]
    pub hidden: BTreeSet<ReviewPage>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverPage {
    pub photo: Option<Uuid>,
    pub title: String,
    pub below: String,
    pub colour: [u8; 3],
    /// Whether the user chose the colour.
    #[serde(default)]
    pub picked: bool,
}

/// The year in numbers; empty without a tour and a flight that count.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NumbersPage {
    pub photo: Option<Uuid>,
    /// At most four, as "42" and "Touren aufgezeichnet".
    pub figures: Vec<(String, String)>,
    pub rows: Vec<SportLine>,
    /// Of the days outdoors without a recording; empty without one.
    pub unrecorded: String,
}

/// A sport in the table. What there is none of is empty.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SportLine {
    pub name: String,
    pub count: String,
    /// The way, or the time of flights.
    pub far: String,
    pub up: String,
}

/// What is left to tell at the end.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ClosingPage {
    /// Of the recordings without pages of their own.
    pub between: Option<BetweenBars>,
    /// The most on one tour, for each sport.
    pub most: Vec<MostLine>,
    /// Records of no sport or of flights, as "Höchster Punkt".
    pub others: Vec<(String, Best)>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct BetweenBars {
    /// All together, as "30 Touren · 512 km".
    pub total: String,
    /// Without a gap from the first month to the last; none without a way.
    pub months: Vec<MonthBar>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct MonthBar {
    pub name: String,
    /// Empty for a month without a way.
    pub value: String,
    /// Of the longest bar, from 0 to 1.
    pub share: f32,
}

/// The longest tour of a sport and the one with the most ascent.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct MostLine {
    pub name: String,
    pub far: Option<Best>,
    pub up: Option<Best>,
}

/// A record and its day, as "84,3 km" and "3. August".
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Best {
    pub value: String,
    pub date: String,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ReviewChapter {
    /// Its number in the outline, from 1 on, by which the user knows it: not every
    /// chapter of that is in the book. 0 in a review that was stored without.
    #[serde(default)]
    pub number: usize,
    pub title: String,
    pub when: String,
    pub text: String,
    pub values: String,
    pub colour: [u8; 3],
    pub opener: Option<Uuid>,
    /// The lines of a journey by bike as [`way_of`](super::way_of) makes them, else
    /// none.
    pub way: Vec<Vec<[f32; 2]>>,
    pub pages: Vec<PhotoPage>,
    /// Of a month: without a page to open it, its title is in the strip of its first
    /// page with a photo.
    pub month: bool,
    /// What the user wrote instead of `title`, which stays as it was made.
    #[serde(default)]
    pub own_title: Option<String>,
    /// And instead of `text`; an empty one is none.
    #[serde(default)]
    pub own_text: Option<String>,
    /// Whether the user chose the colour.
    #[serde(default)]
    pub picked: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoPage {
    pub cut: Cut,
    /// In the order of the fields of the cut; `None` is an empty field.
    pub photos: Vec<Option<Uuid>>,
    pub date: String,
    pub place: String,
    pub values: String,
    /// Whether the user chose the cut.
    #[serde(default)]
    pub cut_picked: bool,
    /// What the user wrote instead of `place`; an empty one is none.
    #[serde(default)]
    pub own_place: Option<String>,
    #[serde(default)]
    pub made_as: MadeAs,
}

/// Which page of its chapter a page was when the review was made, as pages come and go.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MadeAs {
    /// In a review that was stored without and that nobody changed since: the one at its
    /// own place.
    #[default]
    Unknown,
    /// Counted from 0.
    Page(usize),
    /// None; the user added it. Counted from 0 in its chapter, each one more than the
    /// highest that is there.
    Added(usize),
}

/// A page of a review. Chapters and their pages count from 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewPage {
    Cover,
    Numbers,
    Map,
    Opener(usize),
    Photos(usize, usize),
    Closing,
}

impl NumbersPage {
    pub fn is_empty(&self) -> bool {
        self.figures.is_empty() && self.rows.is_empty()
    }
}

impl ClosingPage {
    pub fn is_empty(&self) -> bool {
        // A sum alone is not worth a page.
        let between = self.between.as_ref();
        let bars = between.is_some_and(|between| !between.months.is_empty());
        !bars && self.most.is_empty() && self.others.is_empty()
    }
}

#[cfg(test)]
pub(super) mod tests;
