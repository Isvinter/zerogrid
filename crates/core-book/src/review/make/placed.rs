//! Which place stands below the photos of a page.

use std::collections::HashMap;

use uuid::Uuid;

use super::super::named::told;
use super::super::{Named, OutlineDay, Place, PlaceKind, ReviewInput};

/// The ticked days of a chapter, each with what was there as [`Named`] has it.
pub(super) type Days<'a> = Vec<(&'a OutlineDay, &'a [Place])>;

pub(super) struct Places<'a> {
    named: &'a Named,
    /// Whether the place of each photo is known.
    has_place: HashMap<Uuid, bool>,
}

/// A photo of a page.
struct Shown<'a> {
    /// What the strip says of it alone.
    strip: Option<&'a String>,
    has_place: bool,
    of_day: &'a [Place],
}

impl Shown<'_> {
    /// Whether it was taken there, or on a day that reached it. Without a place it could
    /// as well be of any other place of its day.
    fn belongs_to(&self, name: &str) -> bool {
        let mut reached = self.of_day.iter();
        match self.has_place {
            true => {
                self.strip.is_some_and(|strip| strip == name)
                    || reached.any(|place| place.kind != PlaceKind::Town && told(place) == name)
            }
            false => matches!(self.of_day, [only] if told(only) == name),
        }
    }
}

impl<'a> Places<'a> {
    pub fn of(input: &ReviewInput, named: &'a Named) -> Self {
        let photos = input.photos.iter();
        Places {
            named,
            has_place: photos
                .map(|photo| (photo.offer.id, photo.place.is_some()))
                .collect(),
        }
    }

    /// The place at least half of the photos belong to, or on a page of one day what was
    /// reached on it; else none, as a reader takes it for that of all photos.
    pub fn below(&self, photos: &[Uuid], days: &Days) -> String {
        let shown: Vec<Shown> = photos
            .iter()
            .map(|id| Shown {
                strip: self.named.strip.get(id),
                has_place: self.has_place.get(id).copied().unwrap_or(false),
                of_day: days
                    .iter()
                    .find(|(day, _)| day.photos.contains(id))
                    .map_or(&[], |(_, places)| places),
            })
            .collect();
        let names: Vec<&String> = shown.iter().filter_map(|photo| photo.strip).collect();
        // Of equal ones the first.
        let most = |times: &dyn Fn(&String) -> usize| {
            let names = names.iter().rev().copied();
            names.max_by_key(|name| times(name))
        };
        let on_page = |day: &&OutlineDay| photos.iter().any(|id| day.photos.contains(id));
        let mut on_page = days.iter().map(|(day, _)| *day).filter(on_page);
        if on_page.next().is_some() && on_page.next().is_none() {
            let name = most(&|name| names.iter().filter(|other| **other == name).count());
            let reached = |name: &&String| {
                let mut places = shown.iter().flat_map(|photo| photo.of_day);
                places.any(|place| place.kind != PlaceKind::Town && told(place) == **name)
            };
            if let Some(name) = name.filter(reached) {
                return name.clone();
            }
        }
        let belong = |name: &String| shown.iter().filter(|photo| photo.belongs_to(name)).count();
        let name = most(&belong).filter(|name| 2 * belong(name) >= photos.len());
        name.cloned().unwrap_or_default()
    }
}
