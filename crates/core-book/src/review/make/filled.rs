//! Puts together the pages of a review.

use std::collections::{BTreeMap, BTreeSet};

use core_track::Activity;
use uuid::Uuid;

use super::super::naming::Sort;
use super::super::told::tell;
use super::super::{
    Chapter, ChapterKind, CoverPage, MadeAs, MapPage, OutlineDay, PhotoPage, PlannedChapter,
    PlannedPages, REVIEW_VERSION, Review, ReviewChapter, ReviewKind, ReviewTold, Standing,
    chapter_values, closing, days_line, numbers, told_of, way_of,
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
    /// what lies on the pages. Also returns what the strips are told from.
    pub fn filled(
        &self,
        plan: PlannedPages,
        photos: BTreeMap<Uuid, CalendarPhoto>,
        map: Option<MapPage>,
        texts: Vec<String>,
    ) -> (Review, ReviewTold) {
        let mut numbers = numbers(self.input, self.outline);
        numbers.photo = plan.numbers;
        let chapters = self.printed(&plan).into_iter().map(|at| ReviewChapter {
            number: at + 1,
            text: texts.get(at).cloned().unwrap_or_default(),
            ..self.chapter(&self.outline.chapters[at], &plan.chapters[at])
        });
        let mut review = Review {
            version: REVIEW_VERSION,
            id: Uuid::nil(),
            order: self.order.clone(),
            cover: CoverPage {
                photo: plan.cover,
                title: self.order.title.clone(),
                below: self.order.below.clone(),
                colour: [0; 3],
                picked: false,
            },
            numbers,
            map,
            chapters: chapters.collect(),
            closing: closing(self.input, self.outline, self.named),
            photos,
            hidden: BTreeSet::new(),
        };
        let told = told_of(&review, self.outline, self.input, self.named);
        for chapter in 0..review.chapters.len() {
            tell(&mut review, &told, chapter, |_| true);
        }
        (review, told)
    }

    /// Without its number, its text and the strips below its photos.
    fn chapter(&self, chapter: &Chapter, planned: &PlannedChapter) -> ReviewChapter {
        let days: Vec<&OutlineDay> = ticked(chapter).collect();
        let pages = planned.pages.iter().filter(|page| !page.photos.is_empty());
        let pages = pages.enumerate().map(|(at, page)| PhotoPage {
            cut: page.cut,
            photos: page.photos.iter().copied().map(Some).collect(),
            date: String::new(),
            place: String::new(),
            values: String::new(),
            cut_picked: false,
            own_place: None,
            made_as: MadeAs::Page(at),
        });
        ReviewChapter {
            title: chapter.title.clone(),
            when: days_line(days.iter().map(|day| day.date)),
            values: self.values(&days),
            colour: [0; 3],
            opener: planned.opener,
            way: self.way(chapter, &days),
            pages: pages.collect(),
            month: matches!(chapter.kind, ChapterKind::Month { .. }),
            ..ReviewChapter::default()
        }
    }

    /// What these days come to; a book for the family counts nothing.
    fn values(&self, days: &[&OutlineDay]) -> String {
        if self.order.kind == ReviewKind::Family {
            return String::new();
        }
        let tours: Vec<Uuid> = days.iter().flat_map(|day| &day.tours).copied().collect();
        let flights: Vec<Uuid> = days.iter().flat_map(|day| &day.flights).copied().collect();
        chapter_values(self.input, &tours, &flights)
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
