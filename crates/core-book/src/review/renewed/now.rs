//! What a new list says of the days of an old one.

use std::collections::HashMap;

use time::Date;
use uuid::Uuid;

use super::super::{DayKind, Outline, OutlineDay};

pub(super) struct Now<'a> {
    /// By recording and photo the day that has it, of what is in between as well.
    days: HashMap<Uuid, &'a OutlineDay>,
    /// Days on which nothing begins, as a tour goes on.
    goes_on: HashMap<Date, DayKind>,
}

impl<'a> Now<'a> {
    pub fn of(fresh: &'a Outline) -> Now<'a> {
        let of_chapters = fresh.chapters.iter().flat_map(|chapter| &chapter.days);
        let goes_on = of_chapters.clone().filter(|day| goes_on(day));
        let between = fresh.between_days.iter().flatten();
        let days = of_chapters.chain(&fresh.loose).chain(between);
        Now {
            goes_on: goes_on.map(|day| (day.date, day.what)).collect(),
            days: days
                .flat_map(|day| day.ids().map(move |id| (*id, day)))
                .collect(),
        }
    }

    /// What there still is of a day; `None` if there is nothing. `dated`: what is of another
    /// date now is none of it.
    pub fn left_of(&self, mut day: OutlineDay, dated: bool) -> Option<OutlineDay> {
        let went_on = goes_on(&day);
        let date = day.date;
        for all in [&mut day.tours, &mut day.flights, &mut day.photos] {
            all.retain(|id| {
                let now = self.days.get(id);
                now.is_some_and(|now| !dated || now.date == date)
            });
        }
        if !day.is_anything() {
            // It may have been no more than a day on which a tour went on.
            let what = self.goes_on.get(&date).filter(|_| went_on);
            return what.map(|what| OutlineDay { what: *what, ..day });
        }
        if day.what.is_recorded() {
            let kinds = day.ids().filter_map(|id| self.days.get(id));
            let kinds: Vec<DayKind> = kinds.map(|day| day.what).collect();
            if !kinds.contains(&day.what) {
                let first = kinds.into_iter().min_by_key(|what| what.rank());
                day.what = first.unwrap_or(day.what);
            }
        }
        Some(day)
    }
}

fn goes_on(day: &OutlineDay) -> bool {
    day.what.is_recorded() && day.recordings().next().is_none()
}
