//! What the strips and the texts of a finished review are told from. The year it was made
//! of is not kept, so this is, as little of it as they need: then they stay right whatever
//! photo comes onto a page. Where home is and what is near it is not in here.

use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::facts::chapter_facts;
use super::plain::plain_text;
use super::telling::{Telling, Things, is_long, last_day};
use super::{
    Amounts, Chapter, ChapterKind, Named, Outline, OutlineDay, Place, Review, ReviewInput,
    ReviewKind,
};

mod strips;

pub(super) use strips::tell;

/// Of the shape a [`ReviewTold`] is stored in; to be raised when it changes, but for a
/// field that has a default.
pub const TOLD_VERSION: u32 = 1;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct ReviewTold {
    pub version: u32,
    /// One for each chapter of the review.
    pub chapters: Vec<ChapterTold>,
}

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ChapterTold {
    /// Those with a tick, in the order of time.
    pub days: Vec<DayTold>,
    /// What the strips tell values of; none in a month and in a book for the family.
    pub recorded: Vec<RecordedTold>,
    /// For the model that writes the text. Empty if there is too little for one, as in a
    /// month.
    pub facts: String,
    /// The text nobody wrote; a month has none.
    pub plain: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct DayTold {
    pub date: Date,
    /// All of it, not only those the review knows: any may come into it.
    pub photos: Vec<PhotoTold>,
    /// As [`Named::days`].
    pub places: Vec<Place>,
    /// Something of it was away when this was gathered, so there may be more places. Not in
    /// the file, as only what is whole is stored.
    #[serde(skip)]
    pub is_in_part: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoTold {
    pub id: Uuid,
    /// As [`Named::strip`].
    pub strip: Option<String>,
    /// Whether anybody knows where it was taken.
    pub has_place: bool,
    /// It was away itself, so its file may say where, or a recording of its day was, and it
    /// may be from there. As with [`DayTold::is_in_part`].
    #[serde(skip)]
    pub is_away: bool,
}

/// A tour or a flight that counts.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordedTold {
    pub first: Date,
    /// Another one only if it took more than a day.
    pub last: Date,
    pub amounts: Amounts,
}

/// `outline`, `input` and `named` are those the review was made from.
pub fn told_of(
    review: &Review,
    outline: &Outline,
    input: &ReviewInput,
    named: &Named,
) -> ReviewTold {
    let source = Year {
        things: Things::of(input, review.order.kind),
        has_place: {
            let photos = input.photos.iter();
            photos
                .map(|photo| (photo.offer.id, photo.place.is_some()))
                .collect()
        },
        counts: review.order.kind != ReviewKind::Family,
        input,
        named,
    };
    let of_outline: Vec<_> = named.by_chapter(outline).collect();
    let chapters = (0..review.chapters.len()).map(|chapter| {
        let of_it = of_outline.get(review.number_of(chapter) - 1);
        of_it.map_or_else(ChapterTold::default, |(of, places)| {
            source.chapter(of, places)
        })
    });
    ReviewTold {
        version: TOLD_VERSION,
        chapters: chapters.collect(),
    }
}

struct Year<'a> {
    things: Things<'a>,
    has_place: HashMap<Uuid, bool>,
    /// Whether values are told.
    counts: bool,
    input: &'a ReviewInput,
    named: &'a Named,
}

impl Year<'_> {
    /// `places` are those of all its days, as [`Named`] has them.
    fn chapter(&self, chapter: &Chapter, places: &[(Date, Vec<Place>)]) -> ChapterTold {
        let all = chapter.days.iter().enumerate();
        let days = all.filter(|(_, day)| day.ticked).map(|(at, day)| DayTold {
            date: day.date,
            photos: day.photos.iter().map(|id| self.photo(*id)).collect(),
            places: places.get(at).map_or_else(Vec::new, |(_, of)| of.clone()),
            is_in_part: false,
        });
        let days = days.collect();
        if let ChapterKind::Month { .. } = chapter.kind {
            return ChapterTold {
                days,
                ..ChapterTold::default()
            };
        }
        let ticked = chapter.days.iter().filter(|day| day.ticked && self.counts);
        let telling = Telling::of(chapter, places, &self.things);
        ChapterTold {
            days,
            recorded: ticked.flat_map(|day| self.recorded(day)).collect(),
            facts: chapter_facts(&telling),
            plain: plain_text(&telling),
        }
    }

    fn photo(&self, id: Uuid) -> PhotoTold {
        PhotoTold {
            id,
            strip: self.named.strip.get(&id).cloned(),
            has_place: self.has_place.get(&id).copied().unwrap_or(false),
            is_away: false,
        }
    }

    /// What begins on a day and has values.
    fn recorded(&self, day: &OutlineDay) -> Vec<RecordedTold> {
        let of_one = |id: &Uuid| {
            let mut tours = self.input.tours.iter();
            let long = tours.find(|tour| tour.id == *id && is_long(tour));
            let ends = long.map(|tour| (tour.start.date(), last_day(tour)));
            let (first, last) = ends.unwrap_or((day.date, day.date));
            RecordedTold {
                first,
                last,
                amounts: Amounts::of_one(self.input, *id),
            }
        };
        let mut recorded: Vec<RecordedTold> = day.recordings().map(of_one).collect();
        recorded.retain(|one| one.amounts != Amounts::default());
        recorded
    }
}

/// How much there is of each, as of all below: days, places and values are private.
impl fmt::Debug for ReviewTold {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewTold")
            .field("version", &self.version)
            .field("chapters", &self.chapters)
            .finish()
    }
}

impl fmt::Debug for ChapterTold {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ChapterTold")
            .field("days", &self.days.len())
            .field("recorded", &self.recorded.len())
            .field("has_facts", &!self.facts.is_empty())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for DayTold {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("DayTold")
            .field("photos", &self.photos.len())
            .field("places", &self.places.len())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for PhotoTold {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("PhotoTold")
            .field("id", &self.id)
            .field("has_strip", &self.strip.is_some())
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for RecordedTold {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("RecordedTold").finish_non_exhaustive()
    }
}

#[cfg(test)]
pub(super) mod testing;
#[cfg(test)]
mod tests;
