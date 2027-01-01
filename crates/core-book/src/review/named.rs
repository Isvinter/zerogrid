//! What the map calls the places of a review: peaks, passes, huts and towns. Nothing
//! within 15 km of home.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

use core_track::Activity;
use time::Date;
use uuid::Uuid;

use super::home::{AROUND_HOME_M, home, metres};
use super::naming::Sort;
use super::taken::without_photos;
use super::titles::{Stay, titles};
use super::{
    Chapter, Ground, Outline, OutlineDay, PhotoFrom, Place, PlaceKind, ReviewInput, ReviewPhoto,
};
use PlaceKind::{Hut, Pass, Peak, Town};
use map::Map;
use sights::{Recordings, Sights};

mod map;
mod sights;

/// A photo is told by a town so near, and by what else its day has.
pub(super) const TOWN_M: f64 = 5_000.0;
/// By a peak or a pass only so near if it was taken on wheels.
const ON_WHEELS_M: f64 = 2_000.0;
/// Something of one name this near is the same.
const SAME_M: f64 = 500.0;

/// What the map says of an [`Outline`]. Nothing in it is within 15 km of home but what
/// `near_home` has, and that is never shown.
#[derive(Clone, Default, PartialEq)]
pub struct Named {
    /// By photo, what the strip below it says; without those nobody knows a name for.
    pub strip: BTreeMap<Uuid, String>,
    /// For each day of all chapters, one after the other, what was there: peaks, passes,
    /// huts, then the towns of its photos.
    pub days: Vec<(Date, Vec<Place>)>,
    /// For each chapter a title: a name if one is clear, else the one it has.
    pub titles: Vec<String>,
    /// The settlements within 15 km of home, which no text of a model may say.
    pub near_home: Vec<String>,
}

/// Finds the names. The same input gives the same names.
pub fn name_places(input: &ReviewInput, outline: &Outline, ground: &dyn Ground) -> Named {
    name_places_again(input, outline, ground, &mut KnownNames::default())
}

/// What the map said of the days it was asked for. Holds for one input and one ground only.
#[derive(Default)]
pub struct KnownNames {
    /// By date, as a day may be there with other photos after an edit. None is thrown away:
    /// a day that is left out may be taken back.
    days: HashMap<Date, Vec<(OutlineDay, OfDay)>>,
    near_home: Option<Vec<String>>,
}

/// What the map says of a day. No other day matters for it, nor in which chapter it is; only
/// the titles are of all days together.
struct OfDay {
    strip: Vec<(Uuid, String)>,
    places: Vec<Place>,
    stay: Stay,
}

/// As [`name_places`] with the same result, but the map is only asked for days that are not
/// `known` yet, which then has them too.
pub fn name_places_again(
    input: &ReviewInput,
    outline: &Outline,
    ground: &dyn Ground,
    known: &mut KnownNames,
) -> Named {
    let outline = &*without_photos(outline);
    let days = || outline.chapters.iter().flat_map(|chapter| &chapter.days);
    let new: Vec<&OutlineDay> = days().filter(|day| known.day(day).is_none()).collect();
    if !new.is_empty() {
        let mut finder = Finder::of(input, ground);
        for day in new {
            let found = finder.day(day);
            known
                .days
                .entry(day.date)
                .or_default()
                .push((day.clone(), found));
        }
    }
    let near_home = known
        .near_home
        .get_or_insert_with(|| names_near_home(input, ground));
    let mut named = Named {
        near_home: near_home.clone(),
        ..Named::default()
    };
    let mut stays = Vec::new();
    // All of them are known by now.
    for (day, found) in days().filter_map(|day| Some((day, known.day(day)?))) {
        named.strip.extend(found.strip.iter().cloned());
        named.days.push((day.date, found.places.clone()));
        stays.push(found.stay.clone());
    }
    named.titles = titles(&outline.chapters, &named.days, &stays);
    named
}

impl Named {
    /// Each chapter with what was there on each of its days. They are those of `outline`,
    /// by which the names were found.
    pub(super) fn by_chapter<'a>(
        &'a self,
        outline: &'a Outline,
    ) -> impl Iterator<Item = (&'a Chapter, &'a [(Date, Vec<Place>)])> {
        let mut left = &self.days[..];
        outline.chapters.iter().map(move |chapter| {
            let (these, rest) = left.split_at(chapter.days.len().min(left.len()));
            left = rest;
            (chapter, these)
        })
    }
}

impl KnownNames {
    fn day(&self, day: &OutlineDay) -> Option<&OfDay> {
        let mut same_date = self.days.get(&day.date)?.iter();
        let found = same_date.find(|(known, _)| has_the_same(known, day));
        found.map(|(_, found)| found)
    }
}

/// Whether nothing differs but the tick, of which the map knows nothing.
fn has_the_same(a: &OutlineDay, b: &OutlineDay) -> bool {
    let OutlineDay {
        date,
        what,
        tours,
        flights,
        photos,
        ticked: _,
    } = a;
    (*date, *what) == (b.date, b.what)
        && (tours, flights, photos) == (&b.tours, &b.flights, &b.photos)
}

/// Asks the map for days.
struct Finder<'a> {
    recordings: Recordings<'a>,
    photos: HashMap<Uuid, &'a ReviewPhoto>,
    map: Map<'a>,
}

impl<'a> Finder<'a> {
    fn of(input: &'a ReviewInput, ground: &'a dyn Ground) -> Self {
        let photos = input.photos.iter();
        Finder {
            recordings: Recordings::of(input),
            photos: photos.map(|photo| (photo.offer.id, photo)).collect(),
            map: Map::new(ground, home(input)),
        }
    }

    fn day(&mut self, day: &OutlineDay) -> OfDay {
        let Finder {
            recordings,
            photos,
            map,
        } = self;
        let photos = day.photos.iter().filter_map(|id| photos.get(id).copied());
        let photos: Vec<&ReviewPhoto> = photos.collect();
        let sights = recordings.sights(day, &photos, map);
        let stay = stay(&photos, map);
        let mut places = [&sights.peaks[..], &sights.passes, &sights.huts].concat();
        let mut strip = Vec::new();
        for photo in photos {
            let wheels = match photo.from {
                PhotoFrom::Tour(id) => {
                    let tour = recordings.tours.get(&id);
                    tour.is_some_and(|tour| on_wheels(tour.activity))
                }
                _ => Sort::of(day.what).is_some_and(Sort::on_wheels),
            };
            let Some(place) = place_of(photo, wheels, &sights, map) else {
                continue;
            };
            strip.push((photo.offer.id, told(&place)));
            add(&mut places, place);
        }
        OfDay {
            strip,
            places,
            stay,
        }
    }
}

/// The outline with the names from the map as titles, but for those of the user. It is to be
/// shown and printed, not to be stored: a name would stay after its day has gone.
pub fn entitled(mut outline: Outline, named: &Named) -> Outline {
    for (chapter, title) in outline.chapters.iter_mut().zip(&named.titles) {
        if !chapter.own_title {
            chapter.title.clone_from(title);
        }
    }
    outline
}

/// [`Named::near_home`] alone, for a text that is written again. It is reckoned each time,
/// never stored and never shown.
pub fn names_near_home(input: &ReviewInput, ground: &dyn Ground) -> Vec<String> {
    let places = home(input).map(|home| ground.places(home, AROUND_HOME_M));
    let mut names = Vec::new();
    for place in places.into_iter().flatten().filter(|p| p.kind == Town) {
        if !names.contains(&place.name) {
            names.push(place.name);
        }
    }
    names
}

/// "Beispielspitze, 2.104 m". Only peaks and passes have their height told.
pub(super) fn told(place: &Place) -> String {
    match (place.kind, place.ele) {
        (Peak | Pass, Some(ele @ 1000..)) => {
            format!("{}, {}.{:03} m", place.name, ele / 1000, ele % 1000)
        }
        (Peak | Pass, Some(ele)) => format!("{}, {ele} m", place.name),
        _ => place.name.clone(),
    }
}

fn place_of(photo: &ReviewPhoto, wheels: bool, sights: &Sights, map: &mut Map) -> Option<Place> {
    let Some(at) = photo.place else {
        // It was on the tour; of others nobody knows where they were.
        return match photo.from {
            PhotoFrom::Tour(id) => sights.of_tours.get(&id).cloned(),
            _ => None,
        };
    };
    if !map.is_away(at) {
        return None;
    }
    if !matches!(photo.from, PhotoFrom::Flight(_)) {
        let within_m = if wheels { ON_WHEELS_M } else { TOWN_M };
        let kinds = [&sights.peaks, &sights.passes, &sights.huts];
        let near = |places: &&Vec<Place>| {
            let near = places.iter().map(|place| (metres(at, place.at), place));
            let near = near.filter(|(away, _)| *away <= within_m);
            let nearest = near.min_by(|a, b| a.0.total_cmp(&b.0));
            nearest.map(|(_, place)| place.clone())
        };
        if let Some(place) = kinds.iter().find_map(near) {
            return Some(place);
        }
    }
    town_at(at, map)
}

fn town_at(at: [f64; 2], map: &mut Map) -> Option<Place> {
    // If the nearest may not be told, the next one would be wrong.
    let nearest = map.near(at, Town, TOWN_M).into_iter().next();
    nearest
        .map(|(_, town)| town)
        .filter(|town| map.may_tell(town))
}

/// The town of a day by all its photos, also those that a peak tells. From a flight people
/// see towns they are not in.
fn stay(photos: &[&ReviewPhoto], map: &mut Map) -> Stay {
    let on_ground = photos.iter();
    let on_ground = on_ground.filter(|photo| !matches!(photo.from, PhotoFrom::Flight(_)));
    let places: Vec<_> = on_ground.filter_map(|photo| photo.place).collect();
    if !places.iter().any(|at| map.is_away(*at)) {
        return Stay::Unknown;
    }
    let mut towns: Vec<(Place, usize)> = Vec::new();
    for at in &places {
        let Some(town) = town_at(*at, map).filter(|_| map.is_away(*at)) else {
            continue;
        };
        match towns.iter_mut().find(|(known, _)| same(known, &town)) {
            Some((_, photos)) => *photos += 1,
            None => towns.push((town, 1)),
        }
    }
    let mut towns = towns.into_iter();
    match towns.find(|(_, photos)| 2 * photos > places.len()) {
        Some((town, _)) => Stay::In(town),
        None => Stay::OnTheWay,
    }
}

fn on_wheels(activity: Activity) -> bool {
    matches!(
        activity,
        Activity::Bike | Activity::Mtb | Activity::Longboard
    )
}

fn same(a: &Place, b: &Place) -> bool {
    a.kind == b.kind && a.name == b.name && metres(a.at, b.at) <= SAME_M
}

fn add(places: &mut Vec<Place>, place: Place) {
    if !places.iter().any(|known| same(known, &place)) {
        places.push(place);
    }
}

/// Only how many days.
impl fmt::Debug for KnownNames {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("KnownNames")
            .field("days", &self.days.values().map(Vec::len).sum::<usize>())
            .finish_non_exhaustive()
    }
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
