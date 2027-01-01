//! What a review is made of, gathered by the caller.

use std::collections::HashSet;
use std::fmt;

use core_stats::{FlightInput, TourInput};
use core_track::Activity;
use time::Date;
use uuid::Uuid;

use crate::calendar::Offer;
use crate::when::LocalTime;

/// The most points of a line: enough for a map on a page.
const LINE_POINTS: usize = 2000;

/// A tour that begins in the period, as a whole.
#[derive(Clone, PartialEq)]
pub struct ReviewTour {
    pub id: Uuid,
    pub activity: Activity,
    pub start: LocalTime,
    pub end: LocalTime,
    /// As [`thinned`] makes it; empty while its points are not on this computer.
    pub line: Vec<LinePoint>,
    /// As the statistics count it, without energy.
    pub values: TourInput,
    /// What the user wrote or said on it, in the order of time.
    pub notes: Vec<String>,
    pub standing: Standing,
}

/// A point of a recording. The times are those of a clock on the spot.
#[derive(Clone, Copy, PartialEq)]
pub struct LinePoint {
    pub at: [f64; 2],
    /// Metres above sea level, as recorded.
    pub ele: Option<f32>,
    pub time: Option<LocalTime>,
}

/// How far a tour counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Counts,
    /// In the book, but in no sum and no record.
    PartlyCar,
    /// A drive, or a sport that does not fit: on no page.
    LeftOut,
}

/// A flight that counts and begins in the period.
#[derive(Clone, PartialEq)]
pub struct ReviewFlight {
    /// Midnight, as `end`, if only the day is known.
    pub start: LocalTime,
    pub end: LocalTime,
    /// As of a tour; empty for a flight entered by hand.
    pub line: Vec<LinePoint>,
    pub values: FlightInput,
}

#[derive(Clone, PartialEq)]
pub struct ReviewPhoto {
    pub offer: Offer,
    pub place: Option<[f64; 2]>,
    /// What a model said of it; empty if none has.
    pub words: Vec<String>,
    pub sentence: String,
    pub from: PhotoFrom,
    /// It is in a folder the user marked so.
    pub always_outdoor: bool,
}

/// A photo that is there, but not now: its folder is not connected, or its file is not on
/// this computer. Only a list that has it already keeps it; else it counts nowhere.
#[derive(Clone, Copy, PartialEq)]
pub struct AwayPhoto {
    pub id: Uuid,
    /// As far as anybody knows without the file.
    pub taken: LocalTime,
    pub from: PhotoFrom,
}

/// Which recording of the same [`ReviewInput`] it was taken on, never one that is
/// [`Standing::LeftOut`]. `None`: on none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhotoFrom {
    Tour(Uuid),
    Flight(Uuid),
    /// On one the user left out, which only [`taken`](super::taken) says. It tells of no
    /// day without a recording.
    LeftOut,
    None,
}

impl PhotoFrom {
    pub(super) fn recording(self) -> Option<Uuid> {
        match self {
            PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => Some(id),
            PhotoFrom::LeftOut | PhotoFrom::None => None,
        }
    }
}

#[derive(Clone, Default, PartialEq)]
pub struct ReviewInput {
    /// These three in the order of time.
    pub tours: Vec<ReviewTour>,
    pub flights: Vec<ReviewFlight>,
    /// Each content once.
    pub photos: Vec<ReviewPhoto>,
    /// Those of the period that are away for a while, none of them in `photos`. What else
    /// is away are the tours that are [`Standing::LeftOut`] until somebody looked at them.
    pub away: Vec<AwayPhoto>,
    /// Where somebody was from a year before to a year after, but for what is above: only
    /// by this one knows where home is.
    pub around: Vec<Been>,
    /// How many of the photos no model has described.
    pub unlabelled: usize,
    /// What is missing, in German, for the user.
    pub problems: Vec<String>,
}

impl ReviewInput {
    /// What is only away for a while: photos without their files, and tours that stand out.
    pub(super) fn ids_away(&self) -> HashSet<Uuid> {
        let tours = self.tours.iter();
        let tours = tours.filter(|tour| tour.standing == Standing::LeftOut);
        let photos = self.away.iter().map(|photo| photo.id);
        tours.map(|tour| tour.id).chain(photos).collect()
    }
}

/// A place where a tour began or a photo was taken.
#[derive(Clone, Copy, PartialEq)]
pub struct Been {
    pub day: Date,
    pub at: [f64; 2],
    /// Whether a tour began there.
    pub begin: bool,
    /// Whether the day is one of the period.
    pub within: bool,
}

/// At most 2000 points of a line, evenly spread, with its highest and both ends.
pub fn thinned(line: Vec<LinePoint>) -> Vec<LinePoint> {
    if line.len() <= LINE_POINTS {
        return line;
    }
    let height = |at: &usize| line[*at].ele.filter(|ele| ele.is_finite());
    let highest = (0..line.len())
        .filter(|at| height(at).is_some())
        .max_by(|a, b| height(a).partial_cmp(&height(b)).unwrap_or(a.cmp(b)));
    // One is left for the highest.
    let (last, steps) = (line.len() - 1, LINE_POINTS - 2);
    let mut kept: Vec<usize> = (0..=steps).map(|step| step * last / steps).collect();
    kept.extend(highest);
    kept.sort_unstable();
    kept.dedup();
    kept.into_iter().map(|at| line[at]).collect()
}

/// Without place, height and time, which are private.
impl fmt::Debug for LinePoint {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("LinePoint")
            .field("has_ele", &self.ele.is_some())
            .field("has_time", &self.time.is_some())
            .finish_non_exhaustive()
    }
}

/// Without day and place, which are private.
impl fmt::Debug for Been {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Been")
            .field("begin", &self.begin)
            .field("within", &self.within)
            .finish_non_exhaustive()
    }
}

/// Without line, times, name and notes, which are private.
impl fmt::Debug for ReviewTour {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewTour")
            .field("id", &self.id)
            .field("activity", &self.activity)
            .field("line", &self.line.len())
            .field("sections", &self.values.sections.len())
            .field("notes", &self.notes.len())
            .field("standing", &self.standing)
            .finish_non_exhaustive()
    }
}

/// Without line, times and site, which are private.
impl fmt::Debug for ReviewFlight {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewFlight")
            .field("id", &self.values.id)
            .field("line", &self.line.len())
            .finish_non_exhaustive()
    }
}

/// Without place and what it shows, which are private.
impl fmt::Debug for ReviewPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewPhoto")
            .field("offer", &self.offer)
            .field("has_place", &self.place.is_some())
            .field("words", &self.words.len())
            .field("sentence_chars", &self.sentence.chars().count())
            .field("from", &self.from)
            .field("always_outdoor", &self.always_outdoor)
            .finish()
    }
}

/// Without id and time, which are private.
impl fmt::Debug for AwayPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("AwayPhoto")
            .field("from", &self.from)
            .finish_non_exhaustive()
    }
}

/// How much there is of each.
impl fmt::Debug for ReviewInput {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewInput")
            .field("tours", &self.tours.len())
            .field("flights", &self.flights.len())
            .field("photos", &self.photos.len())
            .field("away", &self.away.len())
            .field("around", &self.around.len())
            .field("unlabelled", &self.unlabelled)
            .field("problems", &self.problems.len())
            .finish()
    }
}

#[cfg(test)]
mod tests;
