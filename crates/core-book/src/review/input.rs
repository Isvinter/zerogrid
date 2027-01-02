//! What a review is made of, gathered by the caller.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::path::PathBuf;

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

/// A tour or a flight that counts and begins in the period, but not now: its values are not
/// made yet, as after an update of Base, or it cannot be read. A list the user changed is
/// with it as with all others; else it counts nowhere.
#[derive(Clone, PartialEq)]
pub struct AwayRecording {
    pub id: Uuid,
    pub activity: Activity,
    /// As far as anybody knows meanwhile, as of a [`ReviewTour`]; `line` is empty if it
    /// cannot be read.
    pub start: LocalTime,
    pub end: LocalTime,
    pub line: Vec<LinePoint>,
    pub notes: Vec<String>,
    /// What was taken on it, of the photos that are there and of those that are away. They
    /// are on [`PhotoFrom::None`] until it is there again.
    pub photos: Vec<Uuid>,
}

impl AwayRecording {
    /// Whether it has values in a moment: those of a tour are made as soon as its points are
    /// here. One that cannot be read never gets any, nor does a flight without them.
    pub(super) fn is_being_valued(&self) -> bool {
        self.activity != Activity::Flight && !self.line.is_empty()
    }
}

impl From<AwayPhoto> for ReviewPhoto {
    fn from(away: AwayPhoto) -> Self {
        ReviewPhoto {
            offer: Offer {
                id: away.id,
                file: PathBuf::new(),
                taken: away.taken,
                persons: Vec::new(),
                faces: Vec::new(),
                people: 0,
                shows: None,
            },
            place: None,
            words: Vec::new(),
            sentence: String::new(),
            from: away.from,
            always_outdoor: false,
        }
    }
}

impl From<AwayRecording> for ReviewTour {
    fn from(away: AwayRecording) -> Self {
        ReviewTour {
            id: away.id,
            activity: away.activity,
            start: away.start,
            end: away.end,
            line: away.line,
            values: TourInput {
                id: away.id,
                name: None,
                sections: Vec::new(),
                energy_kcal: Vec::new(),
            },
            notes: away.notes,
            standing: Standing::Counts,
        }
    }
}

impl From<AwayRecording> for ReviewFlight {
    fn from(away: AwayRecording) -> Self {
        ReviewFlight {
            start: away.start,
            end: away.end,
            line: away.line,
            values: FlightInput {
                id: away.id,
                label: String::new(),
                at_ms: None,
                day: None,
                duration_s: None,
                max_altitude_m: None,
                path_m: None,
                max_climb_mps: None,
                min_climb_mps: None,
                site: None,
            },
        }
    }
}

/// What of the period is away for a while.
#[derive(Clone, Default, PartialEq)]
pub struct Away {
    pub photos: Vec<AwayPhoto>,
    pub recordings: Vec<AwayRecording>,
}

/// The photos the user took out of the days of a list. What shows the same as one of them that
/// is unsuitable is not to take its place, and they still tell what day it was. Only
/// [`taken`](super::taken) fills it.
#[derive(Clone, Default, PartialEq)]
pub struct Out(pub(super) BTreeMap<(Option<Uuid>, Date), Vec<ReviewPhoto>>);

impl Out {
    /// Those of a day of this chapter, or of one in no chapter.
    pub(super) fn of_day(
        &self,
        chapter: Option<Uuid>,
        date: Date,
    ) -> impl Iterator<Item = &ReviewPhoto> {
        self.0.get(&(chapter, date)).into_iter().flatten()
    }

    pub(super) fn photos(&self) -> impl Iterator<Item = &ReviewPhoto> {
        self.0.values().flatten()
    }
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
    /// None of it is above, but for the tours that are [`Standing::LeftOut`].
    pub away: Away,
    /// Where somebody was from a year before to a year after, but for what is above: only
    /// by this one knows where home is.
    pub around: Vec<Been>,
    /// None of them is above, and nobody prints them.
    pub out: Out,
    /// How many of the photos no model has described.
    pub unlabelled: usize,
    /// What is missing, in German, for the user.
    pub problems: Vec<String>,
}

impl ReviewInput {
    /// What is only away for a while: photos without their files, recordings without values,
    /// and tours that stand out.
    pub(super) fn ids_away(&self) -> HashSet<Uuid> {
        let tours = self.tours.iter();
        let tours = tours.filter(|tour| tour.standing == Standing::LeftOut);
        let recordings = self.away.recordings.iter().map(|recording| recording.id);
        let photos = self.away.photos.iter().map(|photo| photo.id);
        let recordings = tours.map(|tour| tour.id).chain(recordings);
        recordings.chain(photos).collect()
    }

    /// With the photos that are away as if they were there, but without their files, and
    /// nobody knows what is on them or where that was. Only for what tells of their days.
    pub(super) fn with_photos_away(&self) -> Cow<'_, ReviewInput> {
        if self.away.photos.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut input = self.clone();
        let away = std::mem::take(&mut input.away.photos).into_iter();
        input.photos.extend(away.map(ReviewPhoto::from));
        let photos = &mut input.photos;
        photos.sort_by_key(|photo| (photo.offer.taken, photo.offer.id));
        Cow::Owned(input)
    }

    /// With the recordings that are away as if they were there, each with its photos, but
    /// without values. A list is changed and renewed by this; what counts or prints
    /// something needs the input itself.
    pub fn with_recordings_away(&self) -> Cow<'_, ReviewInput> {
        if self.away.recordings.is_empty() {
            return Cow::Borrowed(self);
        }
        let mut input = self.clone();
        input.forget_begins_of_away();
        let mut from: HashMap<Uuid, PhotoFrom> = HashMap::new();
        for recording in std::mem::take(&mut input.away.recordings) {
            let of_it = match recording.activity {
                Activity::Flight => PhotoFrom::Flight(recording.id),
                _ => PhotoFrom::Tour(recording.id),
            };
            from.extend(recording.photos.iter().map(|photo| (*photo, of_it)));
            match of_it {
                PhotoFrom::Flight(_) => input.flights.push(recording.into()),
                _ => input.tours.push(recording.into()),
            }
        }
        input.tours.sort_by_key(|tour| (tour.start, tour.id));
        let flights = &mut input.flights;
        flights.sort_by_key(|flight| (flight.start, flight.values.id));
        for photo in &mut input.photos {
            photo.from = from.get(&photo.offer.id).copied().unwrap_or(photo.from);
        }
        for photo in &mut input.away.photos {
            photo.from = from.get(&photo.id).copied().unwrap_or(photo.from);
        }
        Cow::Owned(input)
    }

    /// Where a tour that is away begins is in `around`, as it is in no tour of the input. As
    /// one of those it tells that itself, and is not to count twice for where home is.
    fn forget_begins_of_away(&mut self) {
        let begins = self.around.iter().enumerate();
        let mut begins: Vec<(usize, &Been)> = begins.filter(|(_, been)| been.begin).collect();
        let mut twice = HashSet::new();
        let tours = self.away.recordings.iter();
        // Of home a flight tells nothing, so it is not there.
        for tour in tours.filter(|recording| recording.activity != Activity::Flight) {
            let Some(at) = tour.line.first().map(|point| point.at) else {
                continue;
            };
            // By the clock of the computer it can have been the day before or after.
            let days = |been: &Been| (been.day - tour.start.date()).whole_days().abs();
            let same = begins.iter().enumerate();
            let same = same.filter(|(_, (_, been))| been.at == at);
            if let Some((found, _)) = same.min_by_key(|(_, (_, been))| days(been)) {
                twice.insert(begins.swap_remove(found).0);
            }
        }
        let mut numbers = 0..;
        self.around
            .retain(|_| numbers.next().is_none_or(|number| !twice.contains(&number)));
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

/// Without id and times, which are private.
impl fmt::Debug for AwayRecording {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("AwayRecording")
            .field("activity", &self.activity)
            .field("photos", &self.photos.len())
            .finish_non_exhaustive()
    }
}

/// How much there is of each.
impl fmt::Debug for Away {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Away")
            .field("photos", &self.photos.len())
            .field("recordings", &self.recordings.len())
            .finish()
    }
}

/// How much there is of each.
impl fmt::Debug for ReviewInput {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewInput")
            .field("tours", &self.tours.len())
            .field("flights", &self.flights.len())
            .field("photos", &self.photos.len())
            .field("away", &self.away)
            .field("around", &self.around.len())
            .field("out", &self.out.photos().count())
            .field("unlabelled", &self.unlabelled)
            .field("problems", &self.problems.len())
            .finish()
    }
}

#[cfg(test)]
mod tests;
