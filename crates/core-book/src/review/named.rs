//! What the map calls the places of a review: peaks, passes, huts and towns. Nothing
//! within 15 km of home.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use time::Date;
use uuid::Uuid;

use super::along::{distance, highest, is_crest};
use super::home::{home, is_away, metres};
use super::titles::titles;
use super::{
    Ground, LinePoint, Outline, OutlineDay, PhotoFrom, Place, PlaceKind, ReviewInput, ReviewPhoto,
    ReviewTour,
};
use PlaceKind::{Hut, Pass, Peak, Town};

/// How near the highest point of a tour, or photos, are to a peak that was climbed.
const PEAK_M: f64 = 150.0;
/// And how much lower the highest point may be.
const BELOW_PEAK_M: f32 = 60.0;
/// So many photos tell a peak where no recording does.
const PHOTOS_ON_PEAK: usize = 2;
/// Of two peaks the one that is so much higher counts.
const CLEARLY_HIGHER_M: i32 = 30;
const PASS_M: f64 = 100.0;
const HUT_M: f64 = 100.0;
/// A photo is told by a town so near, and by what else its day has.
const TOWN_M: f64 = 5_000.0;

/// The side of the fields the map is asked for, in degrees, and how far it is from the
/// middle of one to all that is near one of its places.
const FIELD: f64 = 0.02;
const AROUND_FIELD_M: f64 = TOWN_M + 1_600.0;
/// Something of one name this near is the same.
const SAME_M: f64 = 500.0;
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

/// What the map says of an [`Outline`]. Nothing in it is within 15 km of home.
#[derive(Clone, Default, PartialEq)]
pub struct Named {
    /// By photo, what the strip below it says; without those nobody knows a name for.
    pub strip: BTreeMap<Uuid, String>,
    /// For each day of all chapters, one after the other, what was there: peaks, passes,
    /// huts, then the towns of its photos.
    pub days: Vec<(Date, Vec<Place>)>,
    /// For each chapter a title: a name if one is clear, else the one it has.
    pub titles: Vec<String>,
}

/// Finds the names. The same input gives the same names.
pub fn name_places(input: &ReviewInput, outline: &Outline, ground: &dyn Ground) -> Named {
    let mut names = Names {
        tours: input.tours.iter().map(|tour| (tour.id, tour)).collect(),
        map: Map {
            ground,
            home: home(input),
            fields: HashMap::new(),
        },
    };
    let photos: HashMap<Uuid, &ReviewPhoto> = input
        .photos
        .iter()
        .map(|photo| (photo.offer.id, photo))
        .collect();
    let mut named = Named::default();
    for day in outline.chapters.iter().flat_map(|chapter| &chapter.days) {
        let photos = day.photos.iter().filter_map(|id| photos.get(id).copied());
        let photos: Vec<&ReviewPhoto> = photos.collect();
        let sights = names.of_day(day, &photos);
        let mut places = [&sights.peaks[..], &sights.passes, &sights.huts].concat();
        for photo in photos {
            let Some(place) = names.of_photo(photo, &sights) else {
                continue;
            };
            named.strip.insert(photo.offer.id, told(&place));
            add(&mut places, place);
        }
        named.days.push((day.date, places));
    }
    named.titles = titles(&outline.chapters, &named.days);
    named
}

/// "Beispielspitze, 2.104 m". Only peaks and passes have their height told.
fn told(place: &Place) -> String {
    match (place.kind, place.ele) {
        (Peak | Pass, Some(ele @ 1000..)) => {
            format!("{}, {}.{:03} m", place.name, ele / 1000, ele % 1000)
        }
        (Peak | Pass, Some(ele)) => format!("{}, {ele} m", place.name),
        _ => place.name.clone(),
    }
}

/// What was seen on a day, none of it near home.
#[derive(Default)]
struct Sights {
    peaks: Vec<Place>,
    passes: Vec<Place>,
    huts: Vec<Place>,
    /// What stands for a tour as a whole: its peak, or else its only pass.
    of_tours: HashMap<Uuid, Place>,
}

struct Names<'a> {
    tours: HashMap<Uuid, &'a ReviewTour>,
    map: Map<'a>,
}

impl Names<'_> {
    fn of_day(&mut self, day: &OutlineDay, photos: &[&ReviewPhoto]) -> Sights {
        let mut sights = Sights::default();
        // Of a tour over several days only the first one lists it, of a month none.
        let on = photos.iter().filter_map(|photo| match photo.from {
            PhotoFrom::Tour(id) => Some(id),
            _ => None,
        });
        let mut seen = HashSet::new();
        let mut with_heights = HashSet::new();
        for id in day.tours.iter().copied().chain(on) {
            let Some(tour) = self.tours.get(&id).filter(|_| seen.insert(id)) else {
                continue;
            };
            let line = line_of(tour, day.date);
            if highest(&line).is_some() {
                with_heights.insert(id);
            }
            let peak = self.peak_of(&line);
            let (passes, huts) = self.on_the_way(&line);
            let whole = peak.clone().or_else(|| match &passes[..] {
                [pass] => Some(pass.clone()),
                _ => None,
            });
            sights.of_tours.extend(whole.map(|place| (id, place)));
            peak.into_iter().for_each(|p| add(&mut sights.peaks, p));
            passes.into_iter().for_each(|p| add(&mut sights.passes, p));
            huts.into_iter().for_each(|p| add(&mut sights.huts, p));
        }
        // Who flies over a peak or a hut was not there.
        let flown = |photo: &ReviewPhoto| matches!(photo.from, PhotoFrom::Flight(_));
        let mut free = Vec::new();
        for photo in photos.iter().filter(|photo| !flown(photo)) {
            let Some(at) = photo.place else {
                continue;
            };
            let hut = self.map.near(at, Hut, HUT_M).into_iter().next();
            let hut = hut.filter(|hut| self.map.may_tell(hut));
            hut.into_iter().for_each(|hut| add(&mut sights.huts, hut));
            let recorded = matches!(photo.from, PhotoFrom::Tour(id) if with_heights.contains(&id));
            if !recorded {
                free.push(at);
            }
        }
        let peak = self.peak_of_photos(&free);
        peak.into_iter().for_each(|p| add(&mut sights.peaks, p));
        sights
    }

    /// The peak at the highest point of a line.
    fn peak_of(&mut self, line: &[LinePoint]) -> Option<Place> {
        let top = highest(line)?;
        let least = |ele: i32| ele as f32 - BELOW_PEAK_M;
        let mut peaks = self.map.near(top.at, Peak, PEAK_M);
        peaks.retain(|peak| peak.ele.is_none_or(|ele| top.ele >= Some(least(ele))));
        clearly_highest(peaks).filter(|peak| self.map.may_tell(peak))
    }

    fn peak_of_photos(&mut self, places: &[[f64; 2]]) -> Option<Place> {
        let mut peaks: Vec<(Place, usize)> = Vec::new();
        for at in places {
            for peak in self.map.near(*at, Peak, PEAK_M) {
                match peaks.iter_mut().find(|(known, _)| same(known, &peak)) {
                    Some((_, photos)) => *photos += 1,
                    None => peaks.push((peak, 1)),
                }
            }
        }
        peaks.retain(|(_, photos)| *photos >= PHOTOS_ON_PEAK);
        let peaks = peaks.into_iter().map(|(peak, _)| peak).collect();
        clearly_highest(peaks).filter(|peak| self.map.may_tell(peak))
    }

    /// Passes and huts a line comes by, in no particular order but always the same.
    fn on_the_way(&mut self, line: &[LinePoint]) -> (Vec<Place>, Vec<Place>) {
        let (mut passes, mut huts) = (Vec::new(), Vec::new());
        for place in self.map.along(line) {
            match place.kind {
                Pass if distance(line, place.at) <= PASS_M && is_crest(line, place.at) => {
                    passes.push(place);
                }
                Hut if distance(line, place.at) <= HUT_M => huts.push(place),
                _ => {}
            }
        }
        (passes, huts)
    }

    fn of_photo(&mut self, photo: &ReviewPhoto, sights: &Sights) -> Option<Place> {
        let Some(at) = photo.place else {
            // It was on the tour; of others nobody knows where they were.
            return match photo.from {
                PhotoFrom::Tour(id) => sights.of_tours.get(&id).cloned(),
                _ => None,
            };
        };
        if !is_away(self.map.home, at) {
            return None;
        }
        if !matches!(photo.from, PhotoFrom::Flight(_)) {
            let kinds = [&sights.peaks, &sights.passes, &sights.huts];
            let near = |places: &&Vec<Place>| {
                let near = places.iter().map(|place| (metres(at, place.at), place));
                let near = near.filter(|(away, _)| *away <= TOWN_M);
                near.min_by(|a, b| a.0.total_cmp(&b.0))
                    .map(|(_, place)| place.clone())
            };
            if let Some(place) = kinds.iter().find_map(near) {
                return Some(place);
            }
        }
        // If the nearest may not be told, the next one would be wrong.
        let nearest = self.map.near(at, Town, TOWN_M).into_iter().next();
        nearest.filter(|town| self.map.may_tell(town))
    }
}

/// The part of the line on a day, if the tour took longer than one.
fn line_of(tour: &ReviewTour, date: Date) -> Vec<LinePoint> {
    let long = tour.end.0.saturating_sub(tour.start.0) > DAY_MS;
    let on_day = |point: &LinePoint| point.time.is_some_and(|time| time.date() == date);
    let points = tour.line.iter().copied();
    points.filter(|point| !long || on_day(point)).collect()
}

/// The only one, or the one that is clearly higher than all others.
fn clearly_highest(mut peaks: Vec<Place>) -> Option<Place> {
    if peaks.len() > 1 {
        if peaks.iter().any(|peak| peak.ele.is_none()) {
            return None;
        }
        peaks.sort_by_key(|peak| std::cmp::Reverse(peak.ele));
        if peaks[0].ele? - peaks[1].ele? < CLEARLY_HIGHER_M {
            return None;
        }
    }
    peaks.into_iter().next()
}

fn same(a: &Place, b: &Place) -> bool {
    a.kind == b.kind && a.name == b.name && metres(a.at, b.at) <= SAME_M
}

fn add(places: &mut Vec<Place>, place: Place) {
    if !places.iter().any(|known| same(known, &place)) {
        places.push(place);
    }
}

/// The map, asked once for each field.
struct Map<'a> {
    ground: &'a dyn Ground,
    home: Option<[f64; 2]>,
    /// All that is near one of the places of a field, also what is near home.
    fields: HashMap<(i32, i32), Vec<Place>>,
}

impl Map<'_> {
    /// Everything named goes through here.
    fn may_tell(&self, place: &Place) -> bool {
        is_away(self.home, place.at)
    }

    /// What is on the map around a place; nothing if that is not on earth.
    fn around(&mut self, at: [f64; 2]) -> &[Place] {
        let Some(field) = field(at) else {
            return &[];
        };
        self.fields.entry(field).or_insert_with(|| {
            let middle = |field: i32| (f64::from(field) + 0.5) * FIELD;
            let middle = [middle(field.0).min(90.0), middle(field.1).min(180.0)];
            self.ground.places(middle, AROUND_FIELD_M)
        })
    }

    /// What is within `metres`, no more than [`TOWN_M`], the nearest first. Not yet whether
    /// it may be told.
    fn near(&mut self, at: [f64; 2], kind: PlaceKind, within_m: f64) -> Vec<Place> {
        let places = self.around(at).iter().filter(|place| place.kind == kind);
        let places = places.map(|place| (metres(at, place.at), place));
        let mut places: Vec<_> = places.filter(|(away, _)| *away <= within_m).collect();
        places.sort_by(|a, b| a.0.total_cmp(&b.0));
        places.into_iter().map(|(_, place)| place.clone()).collect()
    }

    /// Passes and huts in the fields of a line that may be told.
    fn along(&mut self, line: &[LinePoint]) -> Vec<Place> {
        let mut found = Vec::new();
        let mut seen = HashSet::new();
        for point in line {
            if !field(point.at).is_some_and(|field| seen.insert(field)) {
                continue;
            }
            for place in self.around(point.at) {
                if matches!(place.kind, Pass | Hut) {
                    let known = found.iter().any(|known| same(known, place));
                    if !known {
                        found.push(place.clone());
                    }
                }
            }
        }
        found.retain(|place| self.may_tell(place));
        found
    }
}

fn field([lat, lon]: [f64; 2]) -> Option<(i32, i32)> {
    let number = |degrees: f64| (degrees / FIELD).floor() as i32;
    let on_earth = lat.abs() <= 90.0 && lon.abs() <= 180.0;
    on_earth.then(|| (number(lat), number(lon)))
}

/// How much there is of each.
impl fmt::Debug for Named {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Named")
            .field("strip", &self.strip.len())
            .field("days", &self.days.len())
            .field("titles", &self.titles.len())
            .finish()
    }
}

#[cfg(test)]
mod tests;
