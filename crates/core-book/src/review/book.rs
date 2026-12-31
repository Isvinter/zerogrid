//! A review as data: all that is chosen and written is stored, only crops, sizes and
//! places are reckoned whenever a page is set.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{MapPage, ReviewKind, ReviewOrder};
use crate::calendar::fields::{HEIGHT, fields_in};
use crate::calendar::{CalendarPhoto, Cut, cover_field};
use crate::templates::Rect;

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
    /// shortlisted for.
    pub photos: BTreeMap<Uuid, CalendarPhoto>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CoverPage {
    pub photo: Option<Uuid>,
    pub title: String,
    pub below: String,
    pub colour: [u8; 3],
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
    /// page.
    pub month: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoPage {
    pub cut: Cut,
    /// In the order of the fields of the cut; `None` is an empty field.
    pub photos: Vec<Option<Uuid>>,
    pub date: String,
    pub place: String,
    pub values: String,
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

impl ReviewChapter {
    /// Which of its pages have a photo; the others are left out.
    pub(super) fn with_photos(&self) -> impl Iterator<Item = usize> {
        let pages = self.pages.iter().enumerate();
        let pages = pages.filter(|(_, page)| page.photos.iter().any(Option::is_some));
        pages.map(|(at, _)| at)
    }
}

impl Review {
    /// All in their order, without those that would be empty. A book for the family
    /// counts nothing.
    pub fn pages(&self) -> Vec<ReviewPage> {
        let counts = self.order.kind != ReviewKind::Family;
        let mut pages = vec![ReviewPage::Cover];
        if counts && !self.numbers.is_empty() {
            pages.push(ReviewPage::Numbers);
        }
        if self.map.is_some() {
            pages.push(ReviewPage::Map);
        }
        for (at, chapter) in self.chapters.iter().enumerate() {
            if !chapter.month {
                pages.push(ReviewPage::Opener(at));
            }
            let photos = chapter.with_photos();
            pages.extend(photos.map(|page| ReviewPage::Photos(at, page)));
        }
        if counts && !self.closing.is_empty() {
            pages.push(ReviewPage::Closing);
        }
        pages
    }

    /// What the user calls a chapter, which counts from 0 here.
    pub fn number_of(&self, chapter: usize) -> usize {
        let known = self.chapters.get(chapter).map(|chapter| chapter.number);
        known.filter(|number| *number > 0).unwrap_or(chapter + 1)
    }

    /// What the user calls a page, without anything private.
    pub fn page_name(&self, page: ReviewPage) -> String {
        match page {
            ReviewPage::Cover => "Deckblatt".to_owned(),
            ReviewPage::Numbers => "Das Jahr in Zahlen".to_owned(),
            ReviewPage::Map => "Das Jahr auf der Karte".to_owned(),
            ReviewPage::Opener(chapter) => {
                format!("Kapitel {}, Anfang", self.number_of(chapter))
            }
            ReviewPage::Photos(chapter, page) => {
                // As one counts them in the book.
                let of = self.chapters.get(chapter);
                let before = of.map_or(page, |of| of.with_photos().filter(|at| *at < page).count());
                format!(
                    "Kapitel {}, Fotoseite {}",
                    self.number_of(chapter),
                    before + 1
                )
            }
            ReviewPage::Closing => "Schlussseite".to_owned(),
        }
    }

    /// Where photos lie on a page, in mm; none for a page there is not.
    pub(super) fn fields_on(&self, page: ReviewPage) -> Vec<(Rect, Option<Uuid>)> {
        let portrait = |photo: Uuid| {
            let known = self.photos.get(&photo);
            known.is_some_and(|photo| photo.height > photo.width)
        };
        let beside = |photo: Option<Uuid>, w: fn(bool) -> f32| {
            let field = |photo| Rect {
                x: 0.0,
                y: 0.0,
                w: w(portrait(photo)),
                h: HEIGHT,
            };
            Vec::from_iter(photo.map(|photo| (field(photo), Some(photo))))
        };
        match page {
            ReviewPage::Cover => beside(self.cover.photo, |portrait| cover_field(portrait).w),
            ReviewPage::Numbers => beside(self.numbers.photo, |_| NUMBERS_WIDTH),
            ReviewPage::Opener(chapter) => {
                let photo = self.chapters.get(chapter).and_then(|c| c.opener);
                beside(photo, |portrait| match portrait {
                    true => OPENER_PORTRAIT,
                    false => OPENER_WIDTH,
                })
            }
            ReviewPage::Photos(chapter, page) => {
                let chapter = self.chapters.get(chapter);
                let Some(page) = chapter.and_then(|c| c.pages.get(page)) else {
                    return Vec::new();
                };
                let photos = page.photos.iter().copied().chain(std::iter::repeat(None));
                let fields = fields_in(page.cut, PHOTOS_HEIGHT, PHOTOS_GAP);
                fields.into_iter().zip(photos).collect()
            }
            ReviewPage::Map | ReviewPage::Closing => Vec::new(),
        }
    }
}

/// How many empty pages a print has at its end, as print shops want a multiple of
/// four.
pub fn blank_pages(review: &Review) -> usize {
    let pages = review.pages().len();
    pages.next_multiple_of(4) - pages
}

/// Without title, days and texts, which are private.
impl fmt::Debug for Review {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Review")
            .field("version", &self.version)
            .field("id", &self.id)
            .field("order", &self.order)
            .field("cover", &self.cover)
            .field("numbers", &self.numbers)
            .field("map", &self.map)
            .field("chapters", &self.chapters)
            .field("closing", &self.closing)
            .field("photos", &self.photos.len())
            .finish()
    }
}

/// Without title and the line below, which are private.
impl fmt::Debug for CoverPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CoverPage")
            .field("photo", &self.photo)
            .field("colour", &self.colour)
            .finish_non_exhaustive()
    }
}

/// How much there is of each; the numbers are private.
impl fmt::Debug for NumbersPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("NumbersPage")
            .field("photo", &self.photo)
            .field("figures", &self.figures.len())
            .field("rows", &self.rows.len())
            .field("has_unrecorded", &!self.unrecorded.is_empty())
            .finish()
    }
}

impl fmt::Debug for SportLine {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("SportLine").finish_non_exhaustive()
    }
}

/// How much there is of each; the numbers are private.
impl fmt::Debug for ClosingPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ClosingPage")
            .field("between", &self.between)
            .field("most", &self.most.len())
            .field("others", &self.others.len())
            .finish()
    }
}

impl fmt::Debug for BetweenBars {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("BetweenBars")
            .field("months", &self.months.len())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for MonthBar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MonthBar").finish_non_exhaustive()
    }
}

impl fmt::Debug for MostLine {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("MostLine")
            .field("has_far", &self.far.is_some())
            .field("has_up", &self.up.is_some())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for Best {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Best").finish_non_exhaustive()
    }
}

/// Without texts and way, which are private.
impl fmt::Debug for ReviewChapter {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewChapter")
            .field("text_chars", &self.text.chars().count())
            .field("colour", &self.colour)
            .field("opener", &self.opener)
            .field("way", &self.way.len())
            .field("pages", &self.pages)
            .field("month", &self.month)
            .finish_non_exhaustive()
    }
}

/// Without date, place and values, which are private.
impl fmt::Debug for PhotoPage {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("PhotoPage")
            .field("cut", &self.cut)
            .field("photos", &self.photos)
            .finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(super) mod tests;
