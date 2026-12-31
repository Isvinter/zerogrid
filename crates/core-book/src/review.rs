//! The review of a year: what it is made of comes from the caller, as pure data.
//! Places are always latitude and longitude here.

mod along;
mod covered;
mod extent;
mod groups;
mod home;
mod input;
mod journeys;
mod named;
mod naming;
mod outdoor;
mod outline;
mod pieces;
mod places;
mod presence;
mod proof;
mod shortlist;
mod spread;
// Until `write_review` calls it.
#[cfg_attr(not(test), expect(dead_code))]
mod story;
#[cfg(test)]
mod testing;
mod titles;
mod words;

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
pub use story::{ChapterTexts, ReviewWriters, TextRun};
