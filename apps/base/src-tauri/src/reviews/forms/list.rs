//! The list of a review. Every number and every word in it comes from `core_book`; the
//! page only shows them.

use std::collections::{BTreeSet, HashSet};

use core_book::review::{
    Chapter, ChapterKind, DayKind, Named, Outline, OutlineDay, ReviewInput, ReviewKind,
    ReviewOrder, Standing, StoredOutline, chapter_values, closing, day_name, day_values, days_line,
    entitled, expected_pages, unrecorded_days, until, without_away,
};
use core_track::Activity;
use serde::Serialize;
use time::Date;
use uuid::Uuid;

use super::photos::{key_of, photos_in_between};
use crate::reviews::gathered::Gathered;

/// Without `Debug`, as all in it: it is private.
#[derive(Serialize)]
pub struct ListForm {
    /// In the order of time.
    pub(in crate::reviews) chapters: Vec<ChapterForm>,
    /// `None` if there is nothing in between, and always for the family.
    pub(in crate::reviews) between: Option<BetweenForm>,
    /// Other days that are in no chapter.
    pub(in crate::reviews) loose: Vec<DayForm>,
    /// The place in here is what `take_back` needs.
    pub(in crate::reviews) left_out: Vec<LeftOutForm>,
    /// What the user should know, in German.
    pub(in crate::reviews) hints: Vec<String>,
    /// About how many the book will have.
    pub(in crate::reviews) pages: usize,
    /// Tours whose pace does not fit their sport: they are missing, or in no sum.
    pub(in crate::reviews) suspects: usize,
    /// Whether tours or photos changed since the list was made.
    pub(in crate::reviews) outdated: bool,
}

#[derive(Serialize)]
pub(in crate::reviews) struct ChapterForm {
    pub(in crate::reviews) id: Uuid,
    pub(in crate::reviews) kind: ChapterKind,
    /// As it will be printed with all its days.
    pub(in crate::reviews) title: String,
    pub(in crate::reviews) own_title: bool,
    pub(in crate::reviews) keywords: String,
    pub(in crate::reviews) ticked: bool,
    /// "3. – 8. August"
    pub(in crate::reviews) when: String,
    /// "4 Touren · 42 km"; empty without any.
    pub(in crate::reviews) values: String,
    /// Those of its days that can be in the book.
    pub(in crate::reviews) photos: usize,
    pub(in crate::reviews) days: Vec<DayForm>,
}

#[derive(Serialize)]
pub(in crate::reviews) struct DayForm {
    pub(in crate::reviews) date: Date,
    /// "3. August"
    pub(in crate::reviews) when: String,
    pub(in crate::reviews) what: DayKind,
    /// "Radtour"
    pub(in crate::reviews) name: String,
    /// Then nobody can call it something else.
    pub(in crate::reviews) recorded: bool,
    /// A day outdoors that no recording covers. Neither this nor `recorded`: at home, on
    /// the way, or beside a recording of that day.
    pub(in crate::reviews) unrecorded: bool,
    /// Those that begin on it, to change their sport.
    pub(in crate::reviews) tours: Vec<Uuid>,
    pub(in crate::reviews) values: String,
    /// The last day, as "5. August", of a tour over several days that begins on it.
    pub(in crate::reviews) until: Option<String>,
    /// Whether a tour goes on that began on a day before.
    pub(in crate::reviews) goes_on: bool,
    pub(in crate::reviews) photos: usize,
    /// Another one whenever these are other photos, so that the page knows when to ask for
    /// them again; empty without any.
    pub(in crate::reviews) photos_key: String,
    /// Those of them that are not to be in the book.
    pub(in crate::reviews) photos_without: Vec<Uuid>,
    pub(in crate::reviews) ticked: bool,
}

impl DayForm {
    fn photos_for_book(&self) -> usize {
        self.photos - self.photos_without.len()
    }
}

#[derive(Serialize)]
pub(in crate::reviews) struct BetweenForm {
    pub(in crate::reviews) ticked: bool,
    /// "30 Touren · 512 km"; empty if none counts.
    pub(in crate::reviews) values: String,
    pub(in crate::reviews) recordings: Vec<RecordingForm>,
}

/// A tour or a flight without pages of its own.
#[derive(Serialize)]
pub(in crate::reviews) struct RecordingForm {
    pub(in crate::reviews) id: Uuid,
    #[serde(flatten)]
    pub(in crate::reviews) day: DayForm,
}

#[derive(Serialize)]
pub(in crate::reviews) struct LeftOutForm {
    /// Where it goes back to, if that is still there.
    pub(in crate::reviews) chapter: Option<Uuid>,
    #[serde(flatten)]
    pub(in crate::reviews) day: DayForm,
}

pub(in crate::reviews) fn list(
    stored: StoredOutline,
    gathered: &Gathered,
    order: &ReviewOrder,
) -> ListForm {
    let input = &gathered.input;
    let names = gathered.named(&stored.outline);
    let outdated = stored.made_from != gathered.made_from;
    let outline = entitled(stored.outline, &names);
    let here = without_away(&outline, input);
    let list = List {
        input,
        all: &input.with_recordings_away(),
        outline: &outline,
        photos: input.photos.iter().map(|photo| photo.offer.id).collect(),
        away: input.away.photos.iter().map(|photo| photo.id).collect(),
        unrecorded: unrecorded(&here, input),
        counts: order.kind != ReviewKind::Family,
    };
    let suspects = input.tours.iter();
    let suspects = suspects.filter(|tour| tour.standing != Standing::Counts);
    ListForm {
        chapters: outline.chapters.iter().map(|c| list.chapter(c)).collect(),
        between: list.between(),
        loose: outline.loose.iter().map(|day| list.day(day)).collect(),
        left_out: outline
            .left_out
            .iter()
            .map(|left| LeftOutForm {
                chapter: left.chapter,
                day: list.day(&left.day),
            })
            .collect(),
        hints: [&outline.hints[..], &gathered.problems()].concat(),
        pages: expected_pages(input, &here, order),
        suspects: suspects.count(),
        outdated,
    }
}

/// Also of the days that are left out.
fn unrecorded(outline: &Outline, input: &ReviewInput) -> BTreeSet<Date> {
    let left_out = outline.left_out.iter().map(|left| &left.day);
    let all = Outline {
        loose: outline.loose.iter().chain(left_out).cloned().collect(),
        ..outline.clone()
    };
    unrecorded_days(&all, input)
}

struct List<'a> {
    input: &'a ReviewInput,
    /// Also the recordings that have no values now, which no number may count.
    all: &'a ReviewInput,
    outline: &'a Outline,
    /// All there are: some of the list may be gone since.
    photos: HashSet<Uuid>,
    /// Those that are only not there now.
    away: HashSet<Uuid>,
    unrecorded: BTreeSet<Date>,
    /// A book for the family counts nothing.
    counts: bool,
}

impl List<'_> {
    fn chapter(&self, chapter: &Chapter) -> ChapterForm {
        let days = chapter.days.iter();
        let tours: Vec<Uuid> = days.clone().flat_map(|day| &day.tours).copied().collect();
        let flights: Vec<Uuid> = days.clone().flat_map(|day| &day.flights).copied().collect();
        let days: Vec<DayForm> = days.map(|day| self.day(day)).collect();
        ChapterForm {
            id: chapter.id,
            kind: chapter.kind,
            title: chapter.title.clone(),
            own_title: chapter.own_title,
            keywords: chapter.keywords.clone(),
            ticked: chapter.ticked,
            when: days_line(days.iter().map(|day| day.date)),
            values: match self.counts {
                true => chapter_values(self.input, &tours, &flights),
                false => String::new(),
            },
            photos: days.iter().map(DayForm::photos_for_book).sum(),
            days,
        }
    }

    fn day(&self, day: &OutlineDay) -> DayForm {
        let is_told = !day.tours.is_empty() || !day.flights.is_empty();
        let is_recorded = matches!(day.what, DayKind::Tour(_) | DayKind::Flight);
        let is_outdoors = !matches!(day.what, DayKind::Away | DayKind::Home);
        let is_guessed = !is_told && !is_recorded && is_outdoors;
        let unrecorded = is_guessed && self.unrecorded.contains(&day.date);
        let of = |all: &HashSet<Uuid>| -> Vec<Uuid> {
            let photos = day.photos.iter().filter(|id| all.contains(id));
            photos.copied().collect()
        };
        let (here, away) = (of(&self.photos), of(&self.away).len());
        let is_without = |id: &Uuid| self.outline.without.contains(id);
        let photos = here.len();
        let values = if away > 0 && photos == 0 && !is_told && !is_recorded {
            // Else it would look like a day on which nothing was.
            let photos = if away == 1 { "Foto" } else { "Fotos" };
            format!("{away} {photos} zurzeit nicht da")
        } else if unrecorded {
            "ohne Aufzeichnung".to_owned()
        } else if self.counts {
            self.values(day)
        } else {
            String::new()
        };
        DayForm {
            date: day.date,
            when: days_line([day.date]),
            what: day.what,
            name: day_name(day.what).to_owned(),
            recorded: is_recorded || is_told,
            unrecorded,
            values,
            until: until(self.all, &day.tours).map(|last| days_line([last])),
            goes_on: is_recorded && !is_told,
            photos,
            photos_key: key_of(&here),
            photos_without: here.into_iter().filter(is_without).collect(),
            ticked: day.ticked,
            tours: day.tours.clone(),
        }
    }

    /// Of its recordings. One that stands out or cannot be counted now has none, but is there.
    fn values(&self, day: &OutlineDay) -> String {
        let values = day_values(self.input, &day.tours, &day.flights);
        if !values.is_empty() {
            return values;
        }
        let has = |id: &Uuid| day.tours.contains(id) || day.flights.contains(id);
        let mut tours = self.input.tours.iter();
        let mut away = self.input.away.recordings.iter();
        if tours.any(|tour| tour.standing == Standing::LeftOut && has(&tour.id)) {
            "fällt auf".to_owned()
        } else if away.any(|recording| has(&recording.id)) {
            "zurzeit ohne Werte".to_owned()
        } else {
            values
        }
    }

    fn between(&self) -> Option<BetweenForm> {
        let Outline {
            between,
            between_ticked,
            ..
        } = self.outline;
        if between.is_empty() || !self.counts {
            return None;
        }
        // Also without a tick, and its records are not needed.
        let alone = Outline {
            between_ticked: true,
            chapters: Vec::new(),
            ..self.outline.clone()
        };
        let sum = closing(self.input, &alone, &Named::default()).between;
        let photos = photos_in_between(self.outline, self.all);
        let recordings = between.iter().filter_map(|id| {
            let photos = photos.get(id).cloned().unwrap_or_default();
            let day = self.day(&self.day_of(*id, photos)?);
            Some(RecordingForm { id: *id, day })
        });
        Some(BetweenForm {
            ticked: *between_ticked,
            values: sum.map_or(String::new(), |sum| sum.total),
            recordings: recordings.collect(),
        })
    }

    /// The day a recording begins; `None` if it is gone.
    fn day_of(&self, id: Uuid, photos: Vec<Uuid>) -> Option<OutlineDay> {
        let day = |date, what| OutlineDay {
            date,
            what,
            tours: Vec::new(),
            flights: Vec::new(),
            photos,
            ticked: true,
        };
        if let Some(tour) = self.all.tours.iter().find(|tour| tour.id == id) {
            let what = match tour.activity {
                Activity::Flight => DayKind::Flight,
                activity => DayKind::Tour(activity),
            };
            return Some(OutlineDay {
                tours: vec![id],
                ..day(tour.start.date(), what)
            });
        }
        let mut flights = self.all.flights.iter();
        let flight = flights.find(|flight| flight.values.id == id)?;
        Some(OutlineDay {
            flights: vec![id],
            ..day(flight.start.date(), DayKind::Flight)
        })
    }
}
