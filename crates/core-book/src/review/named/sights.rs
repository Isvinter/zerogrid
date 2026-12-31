//! What was reached on a day.

use std::collections::{HashMap, HashSet};

use time::Date;
use uuid::Uuid;

use super::map::Map;
use super::{Hut, Pass, Peak, add, on_wheels, same};
use crate::review::along::{crest, distance, highest, nearest};
use crate::review::{
    LinePoint, OutlineDay, PhotoFrom, Place, ReviewInput, ReviewPhoto, ReviewTour,
};
use crate::when::LocalTime;

/// How far the highest point of a tour, or photos, may be from a peak that was climbed.
const PEAK_M: f64 = 150.0;
/// So near they may be this far below it.
const ON_PEAK_M: f64 = 80.0;
const BELOW_NEAR_PEAK_M: f32 = 60.0;
/// Further off it is easily a col beside the peak.
const BELOW_PEAK_M: f32 = 30.0;
/// So many photos tell a peak where no recording does.
const PHOTOS_ON_PEAK: usize = 2;
/// Of two peaks the one that is so much higher counts.
const CLEARLY_HIGHER_M: i32 = 30;
/// How near a line comes to a pass, how much its crest and the pass may differ in
/// height, and how much if it is the highest of all.
const PASS_M: f64 = 100.0;
const PASS_HEIGHT_M: f32 = 60.0;
const TOP_PASS_HEIGHT_M: f32 = 30.0;
const HUT_M: f64 = 100.0;

/// None of it is near home.
#[derive(Default)]
pub(super) struct Sights {
    pub peaks: Vec<Place>,
    /// These in the order in which a tour came by.
    pub passes: Vec<Place>,
    pub huts: Vec<Place>,
    /// What stands for a tour as a whole: its highest place, or else its only pass.
    pub of_tours: HashMap<Uuid, Place>,
}

/// What is known without looking at the map.
pub(super) struct Recordings<'a> {
    pub tours: HashMap<Uuid, &'a ReviewTour>,
    /// First and last days of flights, and of tours that know heights.
    flights: Vec<(Date, Date)>,
    heights: Vec<(Date, Date)>,
}

impl<'a> Recordings<'a> {
    pub fn of(input: &'a ReviewInput) -> Self {
        let days = |start: LocalTime, end: LocalTime| (start.date(), end.date());
        let with_heights = input.tours.iter();
        let with_heights = with_heights.filter(|tour| highest(&tour.line).is_some());
        Recordings {
            tours: input.tours.iter().map(|tour| (tour.id, tour)).collect(),
            flights: input.flights.iter().map(|f| days(f.start, f.end)).collect(),
            heights: with_heights.map(|t| days(t.start, t.end)).collect(),
        }
    }

    /// The sights of a day with its photos.
    pub fn sights(&self, day: &OutlineDay, photos: &[&ReviewPhoto], map: &mut Map) -> Sights {
        let mut sights = Sights::default();
        // Of a tour over several days only the first one lists it, of a month none.
        let on = photos.iter().filter_map(|photo| match photo.from {
            PhotoFrom::Tour(id) => Some(id),
            _ => None,
        });
        let mut seen = HashSet::new();
        for id in day.tours.iter().copied().chain(on) {
            let Some(tour) = self.tours.get(&id).filter(|_| seen.insert(id)) else {
                continue;
            };
            sights.add_tour(tour, &line_of(tour, day.date), map);
        }
        let on_day = |days: &[(Date, Date)]| {
            let mut days = days.iter();
            days.any(|(first, last)| (*first..=*last).contains(&day.date))
        };
        let flown = on_day(&self.flights);
        // Where people were on such a day is known, and it was elsewhere.
        let known = flown || on_day(&self.heights);
        let mut free = Vec::new();
        for photo in photos {
            // Who flies over a peak or a hut was not there.
            let in_the_air = match photo.from {
                PhotoFrom::Flight(_) => true,
                PhotoFrom::Tour(_) => false,
                PhotoFrom::LeftOut | PhotoFrom::None => flown,
            };
            let Some(at) = photo.place.filter(|_| !in_the_air) else {
                continue;
            };
            let hut = map.near(at, Hut, HUT_M).into_iter().next();
            let hut = hut.map(|(_, hut)| hut).filter(|hut| map.may_tell(hut));
            hut.into_iter().for_each(|hut| add(&mut sights.huts, hut));
            if !known {
                free.push(at);
            }
        }
        let peak = peak_of_photos(&free, map);
        peak.into_iter().for_each(|p| add(&mut sights.peaks, p));
        sights
    }
}

impl Sights {
    fn add_tour(&mut self, tour: &ReviewTour, line: &[LinePoint], map: &mut Map) {
        let top = top(line, map);
        let (passes, huts) = on_the_way(line, map);
        let whole = match (&top, &passes[..]) {
            // If the highest place may not be told, no other one stands for it.
            (Some(top), _) => map.may_tell(top).then(|| top.clone()),
            (None, [pass]) => Some(pass.clone()),
            (None, _) => None,
        };
        // On wheels a pass is soon left behind, and says nothing of all the rest.
        let whole = whole.filter(|_| !on_wheels(tour.activity));
        self.of_tours.extend(whole.map(|place| (tour.id, place)));
        passes.into_iter().for_each(|p| add(&mut self.passes, p));
        huts.into_iter().for_each(|p| add(&mut self.huts, p));
        if let Some(top) = top.filter(|top| map.may_tell(top)) {
            match top.kind {
                Peak => add(&mut self.peaks, top),
                _ => add(&mut self.passes, top),
            }
        }
    }
}

/// The peak at the highest point of a line, or the pass if that is nearer. Not yet
/// whether it may be told.
fn top(line: &[LinePoint], map: &mut Map) -> Option<Place> {
    let top = highest(line)?;
    let recorded = top.ele?;
    let below = |ele: Option<i32>| ele.map(|ele| ele as f32 - recorded);
    let mut peaks = map.near(top.at, Peak, PEAK_M);
    peaks.retain(|(away, peak)| match below(peak.ele) {
        Some(below) if *away <= ON_PEAK_M => below <= BELOW_NEAR_PEAK_M,
        Some(below) => below <= BELOW_PEAK_M,
        None => *away <= ON_PEAK_M,
    });
    let nearest = peaks.first()?.0;
    let mut passes = map.near(top.at, Pass, PEAK_M).into_iter();
    let pass = passes.find(|(away, pass)| {
        let as_high = below(pass.ele).is_some_and(|below| below.abs() <= TOP_PASS_HEIGHT_M);
        *away < nearest && as_high && distance(line, pass.at) <= PASS_M
    });
    if let Some((_, pass)) = pass {
        return Some(pass);
    }
    let peaks = peaks.into_iter().map(|(_, peak)| peak).collect();
    clearly_highest(peaks, Some(recorded))
}

fn peak_of_photos(places: &[[f64; 2]], map: &mut Map) -> Option<Place> {
    let mut peaks: Vec<(Place, usize)> = Vec::new();
    for at in places {
        let mut counted = Vec::new();
        for (away, peak) in map.near(*at, Peak, PEAK_M) {
            let as_high = |ground: f32, ele: i32| ele as f32 - ground <= BELOW_PEAK_M;
            let on_it = away <= ON_PEAK_M
                || peak
                    .ele
                    .is_some_and(|ele| map.height(*at).is_some_and(|ground| as_high(ground, ele)));
            if !on_it || counted.iter().any(|known| same(known, &peak)) {
                continue;
            }
            counted.push(peak.clone());
            match peaks.iter_mut().find(|(known, _)| same(known, &peak)) {
                Some((_, photos)) => *photos += 1,
                None => peaks.push((peak, 1)),
            }
        }
    }
    peaks.retain(|(_, photos)| *photos >= PHOTOS_ON_PEAK);
    let peaks = peaks.into_iter().map(|(peak, _)| peak).collect();
    clearly_highest(peaks, None).filter(|peak| map.may_tell(peak))
}

/// The only one, or the one that is clearly higher than all others and whose height is
/// nearer to the recorded one.
fn clearly_highest(mut peaks: Vec<Place>, recorded: Option<f32>) -> Option<Place> {
    if peaks.len() > 1 {
        peaks.sort_by_key(|peak| std::cmp::Reverse(peak.ele));
        let heights: Option<Vec<i32>> = peaks.iter().map(|peak| peak.ele).collect();
        let heights = heights?;
        let highest = heights[0];
        let off = |ele: i32| recorded.map_or(0.0, |recorded| (ele as f32 - recorded).abs());
        let clear = |other: &i32| {
            let fits = recorded.is_none() || off(highest) < off(*other);
            fits && highest - other >= CLEARLY_HIGHER_M
        };
        if !heights[1..].iter().all(clear) {
            return None;
        }
    }
    peaks.into_iter().next()
}

/// Passes and huts a line comes by, in that order. Only then what is there twice goes: it
/// may be the other one that was reached.
fn on_the_way(line: &[LinePoint], map: &mut Map) -> (Vec<Place>, Vec<Place>) {
    let reached = |place: &Place| match place.kind {
        Pass if distance(line, place.at) <= PASS_M => crest(line, place.at).is_some_and(|crest| {
            let off = place.ele.map(|ele| (ele as f32 - crest).abs());
            off.is_none_or(|off| off <= PASS_HEIGHT_M)
        }),
        Hut => distance(line, place.at) <= HUT_M,
        _ => false,
    };
    let mut places = map.along(line);
    places.retain(reached);
    places.sort_by_cached_key(|place| nearest(line, place.at));
    let (mut passes, mut huts) = (Vec::new(), Vec::new());
    for place in places {
        match place.kind {
            Pass => add(&mut passes, place),
            _ => add(&mut huts, place),
        }
    }
    (passes, huts)
}

/// The part of the line on a day, if the tour ended on another one. Without times nobody
/// knows which part that is.
fn line_of(tour: &ReviewTour, date: Date) -> Vec<LinePoint> {
    let whole = tour.start.date() == tour.end.date();
    if whole || tour.line.iter().all(|point| point.time.is_none()) {
        return tour.line.clone();
    }
    let on_day = |point: &&LinePoint| point.time.is_some_and(|time| time.date() == date);
    tour.line.iter().filter(on_day).copied().collect()
}
