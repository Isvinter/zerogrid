//! Photo books of tours and journeys, made in four stages: source, selection,
//! book data and typesetting.

pub mod exif;
pub mod folder;
pub mod source;
pub mod when;

pub use exif::{Taken, read_place, read_taken};
pub use folder::from_folder;
pub use source::{Day, Note, Photo, Source, Tour, days};
pub use when::LocalTime;

/// Why no book could be made.
#[derive(Debug, thiserror::Error)]
pub enum BookError {
    #[error("the folder cannot be read: {0}")]
    Folder(String),
    #[error("there are no tracks, photos or notes for a book")]
    NoContent,
    #[error("a picture cannot be prepared: {0}")]
    Picture(String),
    #[error("the pages cannot be set: {0}")]
    Typeset(String),
    #[error("{0}")]
    Io(String),
}
