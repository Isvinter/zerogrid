//! Puts together the pages of a review.

use std::collections::BTreeMap;

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::super::naming::Sort;
use super::super::telling::{is_long, last_day};
use super::super::{
    Chapter, ChapterKind, CoverPage, MapPage, OutlineDay, PhotoPage, PlannedChapter, PlannedPage,
    PlannedPages, REVIEW_VERSION, Review, ReviewChapter, ReviewKind, Standing, chapter_values,
    closing, day_values, days_line, numbers, way_of,
};
use super::Source;
use super::placed::{Days, Places};
use crate::calendar::CalendarPhoto;

/// A tour or a flight with its first and its last day.
#[derive(Clone, Copy)]
struct Recorded {
    first: Date,
    last: Date,
    what: What,
}

#[derive(Clone, Copy)]
enum What {
    Tour(Uuid),
    Flight(Uuid),
}

impl Source<'_> {
    /// Which chapters of the outline are in the review: those with a day, and months
    /// with a page, as they have nothing else.
    pub fn printed(&self, plan: &PlannedPages) -> Vec<usize> {
        let chapters = self.outline.chapters.iter().zip(&plan.chapters);
        let printed = chapters.enumerate().filter(|(_, (chapter, planned))| {
            let is_month = matches!(chapter.kind, ChapterKind::Month { .. });
            let has_page = planned.pages.iter().any(|page| !page.photos.is_empty());
            chapter.ticked && ticked(chapter).next().is_some() && (has_page || !is_month)
        });
        printed.map(|(at, _)| at).collect()
    }

    /// `texts` are those of all chapters of the outline. The colours are chosen last, by
    /// what lies on the pages.
    pub fn filled(
        &self,
        plan: PlannedPages,
        photos: BTreeMap<Uuid, CalendarPhoto>,
        map: Option<MapPage>,
        texts: Vec<String>,
    ) -> Review {
        let mut numbers = numbers(self.input, self.outline);
        numbers.photo = plan.numbers;
        let places = Places::of(self.input, self.named);
        let days = self.days();
        let chapters = self.printed(&plan).into_iter().map(|at| {
            let text = texts.get(at).cloned().unwrap_or_default();
            let chapter = &self.outline.chapters[at];
            let made = self.chapter(chapter, &plan.chapters[at], &days[at], &places);
            ReviewChapter {
                number: at + 1,
                text,
                ..made
            }
        });
        Review {
            version: REVIEW_VERSION,
            id: Uuid::nil(),
            order: self.order.clone(),
            cover: CoverPage {
                photo: plan.cover,
                title: self.order.title.clone(),
                below: self.order.below.clone(),
                colour: [0; 3],
            },
            numbers,
            map,
            chapters: chapters.collect(),
            closing: closing(self.input, self.outline, self.named),
            photos,
        }
    }

    /// For each chapter its ticked days.
    fn days(&self) -> Vec<Days<'_>> {
        // Named has those of all chapters one after the other.
        let mut named = &self.named.days[..];
        let chapters = self.outline.chapters.iter().map(|chapter| {
            let (these, rest) = named.split_at(chapter.days.len().min(named.len()));
            named = rest;
            let places = these.iter().map(|(_, places)| &places[..]);
            let days = chapter
                .days
                .iter()
                .zip(places.chain(std::iter::repeat(&[][..])));
            days.filter(|(day, _)| day.ticked).collect()
        });
        chapters.collect()
    }

    /// Without its number and its text.
    fn chapter(
        &self,
        chapter: &Chapter,
        planned: &PlannedChapter,
        with_places: &Days,
        places: &Places,
    ) -> ReviewChapter {
        let days: Vec<&OutlineDay> = with_places.iter().map(|(day, _)| *day).collect();
        let month = matches!(chapter.kind, ChapterKind::Month { .. });
        let recorded = self.recorded(&days);
        // Of a month only its photos are shown.
        let mut untold = if month { Vec::new() } else { recorded.clone() };
        let pages = planned.pages.iter().filter(|page| !page.photos.is_empty());
        ReviewChapter {
            title: chapter.title.clone(),
            when: days_line(days.iter().map(|day| day.date)),
            values: self.values(&recorded, chapter_values),
            colour: [0; 3],
            opener: planned.opener,
            way: self.way(chapter, &days),
            pages: pages
                .map(|page| PhotoPage {
                    place: places.below(&page.photos, with_places),
                    ..self.page(page, &days, &mut untold)
                })
                .collect(),
            month,
            ..ReviewChapter::default()
        }
    }

    /// Without its place. Its values are those of all days from its first to its last one,
    /// also of those without a photo on it, for so its date is read. Of a tour of several
    /// days nobody knows what was done on each, so it counts only where all of them are.
    /// `untold` is what stands on no page before; what stands on this one is taken out.
    fn page(
        &self,
        page: &PlannedPage,
        days: &[&OutlineDay],
        untold: &mut Vec<Recorded>,
    ) -> PhotoPage {
        let shown = |day: &&&OutlineDay| page.photos.iter().any(|id| day.photos.contains(id));
        let shown: Vec<Date> = days.iter().filter(shown).map(|day| day.date).collect();
        let ends = shown.iter().min().zip(shown.iter().max());
        let within = |recorded: &Recorded| {
            ends.is_some_and(|(first, last)| *first <= recorded.first && recorded.last <= *last)
        };
        let (told, rest): (Vec<Recorded>, _) = untold.iter().partition(|one| within(one));
        *untold = rest;
        PhotoPage {
            cut: page.cut,
            photos: page.photos.iter().copied().map(Some).collect(),
            date: days_line(shown),
            place: String::new(),
            values: self.values(&told, day_values),
        }
    }

    /// The tours and flights of these days.
    fn recorded(&self, days: &[&OutlineDay]) -> Vec<Recorded> {
        let of_day = |day: &&OutlineDay| {
            let date = day.date;
            let tours = day.tours.iter().map(move |id| {
                let tour = self.input.tours.iter().find(|tour| tour.id == *id);
                let long = tour.filter(|tour| is_long(tour));
                let ends = long.map(|tour| (tour.start.date(), last_day(tour)));
                let (first, last) = ends.unwrap_or((date, date));
                Recorded {
                    first,
                    last,
                    what: What::Tour(*id),
                }
            });
            let flights = day.flights.iter().map(move |id| Recorded {
                first: date,
                last: date,
                what: What::Flight(*id),
            });
            tours.chain(flights).collect::<Vec<_>>()
        };
        days.iter().flat_map(of_day).collect()
    }

    /// What it all comes to; a book for the family counts nothing.
    fn values(
        &self,
        recorded: &[Recorded],
        told: fn(&super::ReviewInput, &[Uuid], &[Uuid]) -> String,
    ) -> String {
        if self.order.kind == ReviewKind::Family {
            return String::new();
        }
        let (mut tours, mut flights) = (Vec::new(), Vec::new());
        for one in recorded {
            match one.what {
                What::Tour(id) => tours.push(id),
                What::Flight(id) => flights.push(id),
            }
        }
        told(self.input, &tours, &flights)
    }

    /// The lines of a journey most days of which were by bike, in the order of time.
    fn way(&self, chapter: &Chapter, days: &[&OutlineDay]) -> Vec<Vec<[f32; 2]>> {
        let by_bike = |day: &&&OutlineDay| Sort::of(day.what) == Some(Sort::Bike);
        let by_bike = days.iter().filter(by_bike).count();
        if chapter.kind != ChapterKind::Journey || 2 * by_bike <= days.len() {
            return Vec::new();
        }
        let of_days: Vec<&Uuid> = days.iter().flat_map(|day| &day.tours).collect();
        let tours = self.input.tours.iter().filter(|tour| {
            let is_bike = matches!(tour.activity, Activity::Bike | Activity::Mtb);
            is_bike && tour.standing != Standing::LeftOut && of_days.contains(&&tour.id)
        });
        let mut tours: Vec<_> = tours.collect();
        tours.sort_by_key(|tour| tour.start);
        let lines = tours
            .iter()
            .map(|tour| tour.line.iter().map(|point| point.at).collect());
        way_of(&lines.collect::<Vec<_>>())
    }
}

fn ticked(chapter: &Chapter) -> impl Iterator<Item = &OutlineDay> {
    chapter.days.iter().filter(|day| day.ticked)
}
