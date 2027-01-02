//! What a review has in it, as the user sees and changes it before the book is made.

use std::collections::{BTreeMap, BTreeSet, HashSet};

use core_track::Activity;
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::company::Company;
use super::covered::loose;
use super::groups::groups;
use super::home::{home, is_unsure};
use super::journeys::journeys;
use super::naming::titles;
use super::pieces::{Draft, Piece, has_good, in_time, main_piece, of_family, pieces};
use super::presence::Presence;
use super::{ReviewInput, ReviewPhoto, Standing};

mod between;
mod debug;

pub(super) use between::days_of;

/// Of the shape an [`Outline`] is stored in; to be raised when it changes, but for
/// a field that has a default.
pub const OUTLINE_VERSION: u32 = 1;

/// More are too many for a book; months do not count.
const MOST_CHAPTERS: usize = 10;
/// So many good photos make a month a chapter.
const PHOTOS_OF_MONTH: usize = 4;
/// The hint of an outline without a chapter.
pub(super) const NO_CHAPTER: &str = "In diesem Zeitraum gibt es nicht genug für ein Kapitel";
/// Of the ids of chapters.
const CHAPTER_NAMESPACE: Uuid = Uuid::from_u128(0x5b1f_6c0e_93d4_4b7a_8e21_d07c_44a9_3f16);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewKind {
    Outdoor,
    Family,
    Mixed,
}

/// About 20, 40 or 60 pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Extent {
    Short,
    Normal,
    Long,
}

/// What the user asked for.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReviewOrder {
    /// The first and the last day.
    pub from: Date,
    pub to: Date,
    pub kind: ReviewKind,
    pub extent: Extent,
    /// Whose photos go first; empty: all count the same.
    pub persons: Vec<Uuid>,
    pub title: String,
    /// The line below the title.
    pub below: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Outline {
    pub version: u32,
    /// In the order of their first days.
    pub chapters: Vec<Chapter>,
    /// Recordings without pages of their own, in the order of time. None in a book
    /// for the family, which does not tell of them.
    pub between: Vec<Uuid>,
    /// Days outdoors nobody recorded that are in no chapter, in the order of time, with
    /// all their photos. They have no pages, so none is ticked.
    pub loose: Vec<OutlineDay>,
    /// What the user should know, in German.
    pub hints: Vec<String>,
    /// Whether the bars of what is in `between` are in the book. It counts all the same.
    #[serde(default = "yes")]
    pub between_ticked: bool,
    #[serde(default)]
    pub left_out: Vec<LeftOut>,
    /// The chapters of which every day is left out, as they were but without days: one
    /// that is taken back finds its chapter again.
    #[serde(default)]
    pub emptied: Vec<Chapter>,
    /// Photos that are not to be in the book, wherever their day is.
    #[serde(default)]
    pub without: BTreeSet<Uuid>,
    /// Whether the user changed something.
    #[serde(default)]
    pub changed: bool,
}

fn yes() -> bool {
    true
}

/// Nowhere in the book, and it does not count.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LeftOut {
    pub day: OutlineDay,
    /// Where it goes back to, if that is still there. `None`: it was in none.
    pub chapter: Option<Uuid>,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Chapter {
    /// The same whenever it is made of the same days and recordings.
    pub id: Uuid,
    pub kind: ChapterKind,
    pub title: String,
    /// What the user adds for the text.
    pub keywords: String,
    pub ticked: bool,
    /// Whether the title is the user's own: no name from a map takes its place.
    #[serde(default)]
    pub own_title: bool,
    /// Each date once, in the order of time.
    pub days: Vec<OutlineDay>,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChapterKind {
    Journey,
    Group,
    Month { year: i32, month: u8 },
}

/// The part of a day that is in a chapter.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct OutlineDay {
    pub date: Date,
    pub what: DayKind,
    pub tours: Vec<Uuid>,
    pub flights: Vec<Uuid>,
    /// In the order of time, also those that are no use on a page.
    pub photos: Vec<Uuid>,
    pub ticked: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DayKind {
    /// Recorded, as is a flight; all others are guessed from photos.
    Tour(Activity),
    Flight,
    Ski,
    Mountains,
    Climbing,
    Bike,
    Outdoors,
    Away,
    Home,
}

impl DayKind {
    /// What a day is called that has several of them: the lowest.
    pub(super) fn rank(self) -> u8 {
        match self {
            DayKind::Ski | DayKind::Tour(Activity::SkiTour) => 0,
            DayKind::Climbing => 1,
            DayKind::Flight | DayKind::Tour(Activity::Flight) => 2,
            // What was recorded is sure.
            DayKind::Tour(
                Activity::Bike | Activity::Mtb | Activity::Longboard | Activity::Hike,
            ) => 3,
            DayKind::Bike => 4,
            DayKind::Mountains => 5,
            DayKind::Outdoors | DayKind::Tour(Activity::Other) => 6,
            DayKind::Away => 7,
            DayKind::Home => 8,
        }
    }

    pub(super) fn is_recorded(self) -> bool {
        matches!(self, DayKind::Tour(_) | DayKind::Flight)
    }

    pub(super) fn is_outdoors(self) -> bool {
        !matches!(self, DayKind::Away | DayKind::Home)
    }

    /// Whether only photos tell that it was a day outdoors.
    pub(super) fn is_guessed(self) -> bool {
        !self.is_recorded() && self.is_outdoors()
    }
}

impl OutlineDay {
    /// Its recordings, and its photos.
    pub(super) fn ids(&self) -> impl Iterator<Item = &Uuid> {
        self.recordings().chain(&self.photos)
    }

    /// Those that begin on it.
    pub(super) fn recordings(&self) -> impl Iterator<Item = &Uuid> {
        self.tours.iter().chain(&self.flights)
    }

    /// Whether there is more to it than its date.
    pub(super) fn is_anything(&self) -> bool {
        self.ids().next().is_some()
    }
}

impl Outline {
    /// Each with the chapter it is in, then those in none. What is left out is not there.
    pub(super) fn days_with_chapters(&self) -> impl Iterator<Item = (Option<Uuid>, &OutlineDay)> {
        let chapters = self.chapters.iter().flat_map(|chapter| {
            let days = chapter.days.iter();
            days.map(|day| (Some(chapter.id), day))
        });
        chapters.chain(self.loose.iter().map(|day| (None, day)))
    }
}

/// The chapters of a review. The same input gives the same outline, in whatever
/// order it comes.
pub fn outline(input: &ReviewInput, order: &ReviewOrder) -> Outline {
    let home = home(input);
    let pieces = pieces(input, order.from..=order.to, home);
    let mut loose = loose(&pieces, input, home);
    let presence = Presence::of(input, home);
    let mut company = Company::of(&pieces, order, home);
    let (mut drafts, mut rest) = journeys(pieces, &presence, home, order.kind, &mut company);
    if order.kind != ReviewKind::Family {
        let tours = input.tours.iter();
        let noted = tours.filter(|tour| tour.notes.iter().any(|note| !note.trim().is_empty()));
        let noted = noted.map(|tour| tour.id).collect();
        let room = MOST_CHAPTERS.saturating_sub(drafts.len());
        let (groups, others) = groups(rest, room, &noted);
        drafts.extend(groups);
        rest = others;
    }
    if order.kind != ReviewKind::Outdoor {
        drafts.extend(months(&rest, home));
    }
    // Journeys stay before groups and months of the same day.
    drafts.sort_by_key(|draft| draft.days.keys().next().copied());
    let titles = titles(&drafts);
    let mut told = HashSet::new();
    let chapters = drafts.iter().zip(titles);
    let chapters: Vec<Chapter> = chapters
        .map(|(draft, title)| chapter(draft, title, &mut told))
        .collect();
    let photos = drafts.iter().flat_map(Draft::photos);
    let photos: HashSet<Uuid> = photos.map(|photo| photo.offer.id).collect();
    loose.retain(|day| !day.photos.iter().any(|photo| photos.contains(photo)));
    if order.kind == ReviewKind::Family {
        rest.clear();
    }
    rest.sort_by_key(|piece| (piece.start, piece.recording));
    Outline {
        version: OUTLINE_VERSION,
        between: recordings(&rest, &mut told),
        loose,
        hints: hints(input, company.hints(), chapters.is_empty()),
        chapters,
        between_ticked: true,
        left_out: Vec::new(),
        emptied: Vec::new(),
        without: BTreeSet::new(),
        changed: false,
    }
}

/// The photos of the family that are in no other chapter, by month.
fn months<'a>(rest: &[Piece<'a>], home: Option<[f64; 2]>) -> Vec<Draft<'a>> {
    let mut months: BTreeMap<(i32, u8), Vec<Piece>> = BTreeMap::new();
    for piece in rest {
        let mut piece = piece.clone();
        piece.photos.retain(|photo| of_family(photo));
        if piece.photos.is_empty() {
            continue;
        }
        // The recording itself is not in the month.
        if piece.what.is_recorded() {
            piece.what = match piece.begins_away(home) || piece.ends_away(home) {
                true => DayKind::Away,
                false => DayKind::Home,
            };
        }
        piece.recording = None;
        let month = (piece.date.year(), u8::from(piece.date.month()));
        months.entry(month).or_default().push(piece);
    }
    let months = months
        .into_iter()
        .map(|((year, month), pieces)| Draft::new(ChapterKind::Month { year, month }, pieces));
    months
        .filter(|month| has_good(month.photos(), PHOTOS_OF_MONTH))
        .collect()
}

/// Those of these pieces that nobody has told of yet. One over several days is told of
/// once, on the first of its days that is in the book.
fn recordings<'p>(
    pieces: impl IntoIterator<Item = &'p Piece<'p>>,
    told: &mut HashSet<Uuid>,
) -> Vec<Uuid> {
    let ids = pieces.into_iter().filter_map(|piece| piece.recording);
    ids.filter(|id| told.insert(*id)).collect()
}

fn chapter(draft: &Draft, title: String, told: &mut HashSet<Uuid>) -> Chapter {
    let days: Vec<OutlineDay> = draft
        .days
        .iter()
        .map(|(date, pieces)| day(*date, pieces, told))
        .collect();
    Chapter {
        id: id_of(draft.kind, &days),
        kind: draft.kind,
        title,
        keywords: String::new(),
        ticked: true,
        own_title: false,
        days,
    }
}

pub(super) fn day(date: Date, pieces: &[Piece], told: &mut HashSet<Uuid>) -> OutlineDay {
    let mut photos: Vec<&ReviewPhoto> = pieces.iter().flat_map(|p| &p.photos).copied().collect();
    photos.sort_by_key(|photo| in_time(photo));
    let mut recorded = |flights: bool| {
        let pieces = pieces.iter();
        recordings(
            pieces.filter(|p| (p.what == DayKind::Flight) == flights),
            told,
        )
    };
    OutlineDay {
        date,
        what: main_piece(pieces).map_or(DayKind::Home, |piece| piece.what),
        tours: recorded(false),
        flights: recorded(true),
        photos: photos.iter().map(|photo| photo.offer.id).collect(),
        ticked: true,
    }
}

/// Of a month only which one it is. Of others the days with their recordings, and the
/// kind of a day where there are none. Not of photos: one more does not make it another
/// chapter.
pub(super) fn id_of(kind: ChapterKind, days: &[OutlineDay]) -> Uuid {
    let mut key: Vec<u8> = Vec::new();
    match kind {
        ChapterKind::Journey => key.push(0),
        ChapterKind::Group => key.push(1),
        ChapterKind::Month { year, month } => {
            key.push(2);
            key.extend(year.to_le_bytes());
            key.push(month);
            return Uuid::new_v5(&CHAPTER_NAMESPACE, &key);
        }
    }
    for day in days {
        key.extend(day.date.to_julian_day().to_le_bytes());
        if day.tours.is_empty() && day.flights.is_empty() {
            key.push(day.what.rank());
        }
        for id in day.tours.iter().chain(&day.flights) {
            key.extend(id.as_bytes());
        }
    }
    Uuid::new_v5(&CHAPTER_NAMESPACE, &key)
}

/// What the user should know, without anything private.
fn hints(input: &ReviewInput, missing: Vec<String>, nothing: bool) -> Vec<String> {
    let left_out = input
        .tours
        .iter()
        .filter(|tour| tour.standing == Standing::LeftOut);
    let left_out = match left_out.count() {
        0 => None,
        1 => Some("1 Tour fällt auf und fehlt im Rückblick, bis sie geklärt ist".to_owned()),
        n => Some(format!(
            "{n} Touren fallen auf und fehlen im Rückblick, bis sie geklärt sind"
        )),
    };
    let unlabelled = match input.unlabelled {
        0 => None,
        1 => Some("1 Foto ist noch nicht eingeordnet".to_owned()),
        n => Some(format!("{n} Fotos sind noch nicht eingeordnet")),
    };
    let unlabelled = unlabelled
        .map(|told| format!("{told}. Tage draußen ohne Aufzeichnung fehlen deshalb vielleicht"));
    let nothing = nothing.then(|| NO_CHAPTER.to_owned());
    // Without a name: whoever reads it may stand beside the user.
    let unsure = is_unsure(input).then(|| {
        "Das Zuhause ließ sich nicht sicher erkennen; Orte in seiner Nähe können im Buch stehen."
            .to_owned()
    });
    let first = [left_out, unlabelled, unsure].into_iter().flatten();
    first.chain(missing).chain(nothing).collect()
}

#[cfg(test)]
mod tests;
