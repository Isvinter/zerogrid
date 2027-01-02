//! Photo books of tours and journeys, made in four stages: source, selection,
//! book data and typesetting.

pub mod book;
pub mod calendar;
mod checks;
pub mod describe;
pub mod edit;
pub mod exif;
pub mod facts;
pub mod folder;
mod folders;
mod kept_out;
pub mod layout;
pub mod model;
pub mod picture;
pub mod render;
pub mod review;
pub mod select;
pub mod source;
mod steps;
pub mod store;
pub mod templates;
pub mod texts;
#[cfg(feature = "tours")]
pub mod tours;
pub mod when;
pub mod words;
pub mod work;
pub mod write;

pub use book::{
    Book, BookDay, BookPhoto, Choice, Half, Laid, Route, Slot, Spread, Style, make, notes_left_out,
};
pub use checks::QUOTE_CHARS;
pub use describe::{
    DESCRIBE_VERSION, Describer, Description, Search, Shows, UnknownShows, is_no_photo,
    tidy_description,
};
pub use edit::{Edit, EditError, add_photo, apply, texts_on};
pub use exif::{Taken, read_place, read_taken};
pub use facts::{Facts, facts};
pub use folder::{from_folder, offset_of, other_formats};
pub use kept_out::unchecked;
pub use layout::{layouts, relayout};
pub use model::{JUDGE_VERSION, Judge, Kind, ModelError, Proof, Prover, Writer};
pub use picture::{Crop, Measured, copy_for_book, cut, dpi_of, for_model, thumb};
pub use render::{
    Purpose, Typeset, forget_photos, map_place, part_key, preview, too_coarse, typeset,
};
pub use select::{Amount, Judgement, Picked, Ranked, Rated, cover, pick, ranks, standing};
pub use source::{Day, Note, Photo, Problem, Source, Tour, days};
pub use store::{Entry, Order, PHOTOS, Progress, State, Store, StoreError, Unread, Why};
pub use templates::{Part, Rect, Spot, Template, spots, spots_of_part};
#[cfg(feature = "tours")]
pub use tours::from_tours;
pub use when::LocalTime;
pub use work::{Done, Halt, Helpers, OnGone, Produced, Run, Stage, kept_out, picked, produce};
pub use write::{DayTexts, Texts, WISH_CHARS, Which, Writers, rewrite};

/// Why no book could be made.
#[derive(Debug, thiserror::Error)]
pub enum BookError {
    #[error("the folder cannot be read: {0}")]
    Folder(String),
    /// With what could not be read, if that is why.
    #[error("there are no tracks, photos or notes for a book{}", reasons(.0))]
    NoContent(Vec<Problem>),
    /// With its name.
    #[error("a flight cannot be in a book: {0}")]
    Flight(String),
    #[error("a tour cannot be read: {0}")]
    Tour(String),
    #[error("a picture cannot be prepared: {0}")]
    Picture(String),
    #[error("the pages cannot be set: {0}")]
    Typeset(String),
    #[error("{0}")]
    Io(String),
}

fn reasons(problems: &[Problem]) -> String {
    if problems.is_empty() {
        String::new()
    } else {
        let problems: Vec<String> = problems.iter().map(Problem::german).collect();
        format!(": {}", problems.join("; "))
    }
}
