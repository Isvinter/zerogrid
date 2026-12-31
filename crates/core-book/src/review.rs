//! The review of a year: what it is made of comes from the caller, as pure data.
//! Places are always latitude and longitude here.

mod along;
mod chapter_text;
mod covered;
mod extent;
mod facts;
mod figures;
mod groups;
mod home;
mod input;
mod journeys;
mod named;
mod naming;
mod nouns;
mod orders;
mod outdoor;
mod outline;
mod pieces;
mod places;
mod plain;
mod presence;
mod proof;
mod shortlist;
mod spread;
mod story;
mod telling;
#[cfg(test)]
mod testing;
mod texts;
mod titles;
mod words;

pub use chapter_text::{ChapterText, ChapterTexts};
pub use covered::unrecorded_days;
pub use input::{
    LinePoint, PhotoFrom, ReviewFlight, ReviewInput, ReviewPhoto, ReviewTour, Standing, thinned,
};
pub use named::{Named, name_places};
pub use outline::{
    Chapter, ChapterKind, DayKind, Extent, OUTLINE_VERSION, Outline, OutlineDay, ReviewKind,
    ReviewOrder, outline,
};
pub use places::{Ground, Heights, NoGround, Place, PlaceKind};
pub use shortlist::shortlist_review;
pub use spread::{PlannedChapter, PlannedPage, PlannedPages, spread};
pub use story::{ReviewWriters, TextRun};
pub use texts::write_review;
