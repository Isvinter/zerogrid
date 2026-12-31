//! What there is now of the days of an old list, whether a new one has a place for it or not.

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap};

use time::Date;
use uuid::Uuid;

use super::super::home::home;
use super::super::pieces::pieces;
use super::super::{DayKind, OutlineDay, ReviewInput};

pub(in crate::review) struct Now {
    /// By recording and photo.
    all: HashMap<Uuid, Found>,
    /// What goes on, on the days after its first one.
    goes_on: HashMap<Date, Vec<DayKind>>,
}

struct Found {
    what: DayKind,
    /// Of a recording over several days all of them, in the order of time.
    dates: Vec<Date>,
}

impl Now {
    pub fn of(input: &ReviewInput) -> Now {
        let mut now = Now {
            all: HashMap::new(),
            goes_on: HashMap::new(),
        };
        for piece in pieces(input, Date::MIN..=Date::MAX, home(input)) {
            let (what, date) = (piece.what, piece.date);
            let photos = piece.photos.iter().map(|photo| photo.offer.id);
            for id in photos.chain(piece.recording) {
                let dates = Vec::new();
                let found = now.all.entry(id).or_insert(Found { what, dates });
                found.dates.push(date);
                if piece.recording == Some(id) && found.dates.len() > 1 {
                    now.goes_on.entry(date).or_default().push(what);
                }
            }
        }
        now
    }

    pub fn has(&self, id: &Uuid) -> bool {
        self.all.contains_key(id)
    }

    /// What there still is of a day, by the dates it has now: most often its own.
    pub fn by_date(&self, day: &OutlineDay) -> Vec<OutlineDay> {
        let found = day.ids().filter_map(|id| self.all.get(id));
        let mut dates: BTreeSet<Date> = found.map(|found| found.on(day.date)).collect();
        dates.insert(day.date);
        let of_date = dates.into_iter().filter_map(|date| {
            let is_then = |found: &Found| found.on(day.date) == date;
            let day = OutlineDay {
                date,
                ..day.clone()
            };
            self.left_of(day, is_then)
        });
        of_date.collect()
    }

    /// The same for a day that stays one, whatever dates it has: it is left out. It has the
    /// first of them if nothing in it is of its own any more.
    pub fn as_one(&self, mut day: OutlineDay) -> Option<OutlineDay> {
        let found = day.ids().filter_map(|id| self.all.get(id));
        let dates: BTreeSet<Date> = found.map(|found| found.on(day.date)).collect();
        if !dates.contains(&day.date) {
            day.date = dates.first().copied().unwrap_or(day.date);
        }
        self.left_of(day, |_| true)
    }

    /// What a day is by those of its photos that are on no recording.
    pub fn guessed(&self, day: &OutlineDay) -> DayKind {
        let found = day.photos.iter().filter_map(|id| self.all.get(id));
        let kinds = found.map(|found| found.what).filter(|w| !w.is_recorded());
        kinds
            .min_by_key(|what| what.rank())
            .unwrap_or(DayKind::Outdoors)
    }

    fn left_of(
        &self,
        mut day: OutlineDay,
        is_of_it: impl Fn(&Found) -> bool,
    ) -> Option<OutlineDay> {
        // Of a tour that is told of on its first day.
        let went_on = day.what.is_recorded() && day.recordings().next().is_none();
        for all in [&mut day.tours, &mut day.flights, &mut day.photos] {
            all.retain(|id| self.all.get(id).is_some_and(&is_of_it));
        }
        let going_on = self.goes_on.get(&day.date).into_iter().flatten().copied();
        let going_on: Vec<DayKind> = going_on.collect();
        if !day.is_anything() && (!went_on || going_on.is_empty()) {
            return None;
        }
        if day.what.is_recorded() {
            let kinds = day.ids().filter_map(|id| self.all.get(id));
            let mut kinds: Vec<DayKind> = kinds.map(|found| found.what).collect();
            if !kinds.contains(&day.what) && !going_on.contains(&day.what) {
                kinds.extend(going_on.iter().filter(|_| went_on));
                let first = kinds.into_iter();
                let first = first.min_by_key(|what| (what.rank(), Reverse(what.is_recorded())));
                day.what = first.unwrap_or(day.what);
            }
        }
        Some(day)
    }
}

impl Found {
    /// The day it is told of, if it was told of on this one.
    fn on(&self, date: Date) -> Date {
        match self.dates.contains(&date) {
            true => date,
            false => self.dates.first().copied().unwrap_or(date),
        }
    }
}
