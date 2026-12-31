//! Puts together the pages of a review.

use std::collections::BTreeMap;

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::super::naming::Sort;
use super::super::{
    Chapter, ChapterKind, CoverPage, MapPage, OutlineDay, PhotoPage, PlannedChapter, PlannedPage,
    PlannedPages, REVIEW_VERSION, Review, ReviewChapter, ReviewKind, Standing, chapter_values,
    closing, day_values, days_line, numbers, way_of,
};
use super::Source;
use crate::calendar::CalendarPhoto;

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
        let chapters = self.printed(&plan).into_iter().map(|at| {
            let text = texts.get(at).cloned().unwrap_or_default();
            self.chapter(&self.outline.chapters[at], &plan.chapters[at], text)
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

    fn chapter(&self, chapter: &Chapter, planned: &PlannedChapter, text: String) -> ReviewChapter {
        let days: Vec<&OutlineDay> = ticked(chapter).collect();
        let month = matches!(chapter.kind, ChapterKind::Month { .. });
        // Of a month only its photos are shown.
        let mut untold = if month { Vec::new() } else { days.clone() };
        let pages = planned.pages.iter().filter(|page| !page.photos.is_empty());
        ReviewChapter {
            title: chapter.title.clone(),
            when: days_line(days.iter().map(|day| day.date)),
            text,
            values: self.values(&days, chapter_values),
            colour: [0; 3],
            opener: planned.opener,
            way: self.way(chapter, &days),
            pages: pages
                .map(|page| self.page(page, &days, &mut untold))
                .collect(),
            month,
        }
    }

    /// Its values are those of all days from its first to its last one, also of those
    /// without a photo on it, for so its date is read. `untold` are the days whose values
    /// stand on no page before; those of this one are taken out.
    fn page(
        &self,
        page: &PlannedPage,
        days: &[&OutlineDay],
        untold: &mut Vec<&OutlineDay>,
    ) -> PhotoPage {
        let shown = |day: &&&OutlineDay| page.photos.iter().any(|id| day.photos.contains(id));
        let shown: Vec<Date> = days.iter().filter(shown).map(|day| day.date).collect();
        let ends = shown.iter().min().zip(shown.iter().max());
        let within = |day: &OutlineDay| {
            ends.is_some_and(|(first, last)| (*first..=*last).contains(&day.date))
        };
        let (told, rest): (Vec<&OutlineDay>, _) = untold.iter().partition(|day| within(day));
        *untold = rest;
        PhotoPage {
            cut: page.cut,
            photos: page.photos.iter().copied().map(Some).collect(),
            date: days_line(shown),
            place: self.place(&page.photos),
            values: self.values(&told, day_values),
        }
    }

    /// Where most of these photos were taken, of equal places the first.
    fn place(&self, photos: &[Uuid]) -> String {
        let names = photos.iter().filter_map(|id| self.named.strip.get(id));
        let names: Vec<&String> = names.collect();
        let times = |name: &String| names.iter().filter(|other| **other == name).count();
        let most = names.iter().rev().max_by_key(|name| times(name));
        most.map_or(String::new(), |name| (*name).clone())
    }

    /// What was recorded on these days; a book for the family counts nothing.
    fn values(
        &self,
        days: &[&OutlineDay],
        told: fn(&super::ReviewInput, &[Uuid], &[Uuid]) -> String,
    ) -> String {
        if self.order.kind == ReviewKind::Family {
            return String::new();
        }
        let of = |ids: fn(&OutlineDay) -> &[Uuid]| -> Vec<Uuid> {
            days.iter().flat_map(|day| ids(day)).copied().collect()
        };
        told(self.input, &of(|day| &day.tours), &of(|day| &day.flights))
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
