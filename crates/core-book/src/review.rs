//! The review of a year: what it is made of comes from the caller, as pure data.
//! Places are always latitude and longitude here.

mod again;
mod along;
mod areas;
mod book;
mod change;
mod chapter_text;
mod colours;
mod company;
mod corners;
mod covered;
mod credit;
mod edit;
mod extent;
mod facts;
mod fingerprint;
mod german;
mod groups;
mod home;
mod input;
mod journeys;
mod labels;
mod leaf;
mod make;
mod map;
mod marks;
mod named;
mod naming;
mod net;
mod nouns;
mod numbers;
mod opener;
mod orders;
mod outdoor;
mod outline;
mod parts;
mod pieces;
mod places;
mod plain;
mod presence;
mod proof;
mod relief;
mod render;
mod renewed;
mod sheets;
mod shortlist;
mod sights;
mod spread;
mod store;
mod story;
mod tables;
mod taken;
mod telling;
#[cfg(test)]
mod testing;
mod texts;
mod title;
mod titles;
mod told;
mod town;
mod unfit;
mod way;
mod words;
mod writing;

pub use again::{Attempt, Rewriting, rewrite_chapter, rewrite_chapter_in_steps};
pub use book::{
    Best, BetweenBars, ClosingPage, CoverPage, MadeAs, MonthBar, MostLine, NumbersPage, PhotoPage,
    REVIEW_VERSION, Review, ReviewChapter, ReviewPage, SportLine, blank_pages,
};
pub use change::{PageActions, ReviewEdit, ReviewEditError, apply_review, page_actions};
pub use chapter_text::{ChapterText, ChapterTexts, Reading};
pub use colours::choose_review_colours;
pub use covered::unrecorded_days;
pub use edit::{At, OutlineEdit, OutlineEditError, apply_outline};
pub use fingerprint::fingerprint;
pub use german::days_line;
pub use input::{
    Away, AwayPhoto, AwayRecording, Been, LinePoint, Out, PhotoFrom, ReviewFlight, ReviewInput,
    ReviewPhoto, ReviewTour, Standing, thinned,
};
pub use make::{
    ReviewDone, ReviewHelpers, ReviewRun, ToldAnew, produce_review, recordings_away, told_anew,
};
pub use map::{MapPage, MapView, map_page};
pub use named::{KnownNames, Named, entitled, name_places, name_places_again, names_near_home};
pub use nouns::day_name;
pub use numbers::{Amounts, chapter_values, closing, day_values, numbers, until};
pub use outline::{
    Chapter, ChapterKind, DayKind, Extent, LeftOut, OUTLINE_VERSION, Outline, OutlineDay,
    ReviewKind, ReviewOrder, outline,
};
pub use places::{Ground, Heights, NoGround, Place, PlaceKind};
pub use render::{CutOff, coarse, cut_off, review_page, review_page_key, review_pdf};
pub use renewed::renewed;
pub use shortlist::{expected_pages, shortlist_review};
pub use spread::{PlannedChapter, PlannedPage, PlannedPages, spread};
pub use store::{
    ReviewAgain, ReviewAsked, ReviewEntry, ReviewStage, ReviewState, Reviews, StoredOutline,
};
pub use story::{ReviewWriters, TextRun};
pub use taken::{taken, without_away};
pub use texts::{ChapterSource, write_review};
pub use told::{ChapterTold, DayTold, PhotoTold, RecordedTold, ReviewTold, TOLD_VERSION, told_of};
pub use unfit::{Labelled, none_for_review};
pub use way::way_of;
