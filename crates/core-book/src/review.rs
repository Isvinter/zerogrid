//! The review of a year: what it is made of comes from the caller, as pure data.
//! Places are always latitude and longitude here.

mod groups;
mod home;
mod input;
mod journeys;
mod naming;
mod outdoor;
mod outline;
mod pieces;
mod places;
mod presence;
#[cfg(test)]
mod testing;
mod words;

pub use input::{
    LinePoint, PhotoFrom, ReviewFlight, ReviewInput, ReviewPhoto, ReviewTour, Standing, thinned,
};
pub use outline::{
    Chapter, ChapterKind, DayKind, Extent, OUTLINE_VERSION, Outline, OutlineDay, ReviewKind,
    ReviewOrder, outline,
};
pub use places::{Ground, Heights, NoGround, Place, PlaceKind};
