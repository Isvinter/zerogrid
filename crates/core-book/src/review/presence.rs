//! When somebody is known to have been away from home, and when at home.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::RangeInclusive;

use time::Date;
use uuid::Uuid;

use super::home::is_away;
use super::pieces::day_of;
use super::{PhotoFrom, ReviewInput};
use crate::calendar::has_clock;
use crate::when::LocalTime;

pub(super) struct Presence {
    /// The first and the last time of each day.
    away: BTreeMap<Date, (LocalTime, LocalTime)>,
    /// In the order of time.
    at_home: Vec<LocalTime>,
}

impl Presence {
    /// Recordings tell it where they begin and end, and by the way; photos if they have
    /// a time and a place. What is left out of the book tells it as well.
    pub fn of(input: &ReviewInput, home: Option<[f64; 2]>) -> Presence {
        let mut presence = Presence {
            away: BTreeMap::new(),
            at_home: Vec::new(),
        };
        let tours = input.tours.iter().map(|t| (t.id, t.start, t.end, &t.line));
        let flights = input
            .flights
            .iter()
            .map(|f| (f.values.id, f.start, f.end, &f.line));
        let mut told: HashMap<Uuid, RangeInclusive<LocalTime>> = HashMap::new();
        for (id, start, end, line) in tours.chain(flights) {
            let (Some(first), Some(last)) = (line.first(), line.last()) else {
                continue;
            };
            // Midnight means that only the day is known.
            if !(has_clock(start) && has_clock(end)) {
                continue;
            }
            told.insert(id, start..=end);
            for (time, at) in [(start, first.at), (end, last.at)] {
                match is_away(home, at) {
                    true => presence.add_away(day_of(start, end, time), time),
                    false => presence.at_home.push(time),
                }
            }
            let timed = line.iter().filter_map(|point| {
                let time = point.time?;
                Some((day_of(start, end, time), time, point.at))
            });
            let timed: Vec<_> = timed.collect();
            for of_day in timed.chunk_by(|a, b| a.0 == b.0) {
                let away = |(_, _, at): &&(Date, LocalTime, [f64; 2])| is_away(home, *at);
                let ends = [of_day.iter().find(away), of_day.iter().rfind(away)];
                for (day, time, _) in ends.into_iter().flatten() {
                    presence.add_away(*day, *time);
                }
            }
        }

        let mut photos_at_home = Vec::new();
        for photo in &input.photos {
            let taken = photo.offer.taken;
            let Some(place) = photo.place.filter(|_| has_clock(taken)) else {
                continue;
            };
            // As long as it runs its line tells it better, and of which day it is.
            let told = match photo.from {
                PhotoFrom::Tour(id) | PhotoFrom::Flight(id) => told.get(&id),
                PhotoFrom::None => None,
            };
            let told = told.is_some_and(|times| times.contains(&taken));
            match is_away(home, place) {
                true if told => {}
                true => presence.add_away(taken.date(), taken),
                false => photos_at_home.push(taken),
            }
        }
        presence
            .at_home
            .extend(presence.of_one_camera(photos_at_home));
        presence.at_home.sort_unstable();
        presence
    }

    fn add_away(&mut self, date: Date, time: LocalTime) {
        let (first, last) = self.away.entry(date).or_insert((time, time));
        (*first, *last) = ((*first).min(time), (*last).max(time));
    }

    /// Without the days when photos were taken at home while somebody was away: then
    /// there are two cameras, and none of that day tells who was at home.
    fn of_one_camera(&self, at_home: Vec<LocalTime>) -> Vec<LocalTime> {
        let meanwhile = |time: &&LocalTime| {
            let away = self.away_on(time.date());
            away.is_some_and(|(first, last)| first < **time && **time < last)
        };
        let two: HashSet<Date> = at_home.iter().filter(meanwhile).map(|t| t.date()).collect();
        let mut at_home = at_home;
        at_home.retain(|time| !two.contains(&time.date()));
        at_home
    }

    /// The first and the last time somebody is known to have been away that day.
    pub fn away_on(&self, date: Date) -> Option<(LocalTime, LocalTime)> {
        self.away.get(&date).copied()
    }

    pub fn at_home_between(&self, after: LocalTime, before: LocalTime) -> bool {
        let next = self.at_home.partition_point(|time| *time <= after);
        self.at_home.get(next).is_some_and(|time| *time < before)
    }
}
