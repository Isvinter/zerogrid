//! Finding photos of tours and photo folders at once, by what they show and
//! when they were taken. No error says what was looked for.
//!
//! What is known of the photos is read once and kept in memory. Both databases
//! count their changes, so nothing has to say when it is out of date: another
//! number, or another account, and it is read again. Who is on them is not part of
//! it: that comes with [`Who`](crate::faces::Who) and changes on its own, so neither
//! has the other read again.

#[cfg(test)]
pub(crate) mod tests;

use std::cmp::Reverse;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::{Arc, MutexGuard, PoisonError};

use core_app::{App, TourPhotos};
use core_book::{Description, Search, Shows};
use core_storage::{Scope, TourPhoto};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use photo_library::{Library, LibraryPhoto};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::Photos;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::faces::{Known, Names, Who};
use crate::photo_labels::{USABLE_MS, described, to_tour};

/// Without `Debug`: the words are private.
#[derive(Deserialize)]
pub struct Query {
    pub text: String,
    /// The stored name of a kind; `people` finds all photos with people.
    pub shows: Option<String>,
    pub source: Source,
    /// The first and the last one.
    pub years: Option<(i32, i32)>,
    /// 1 to 12, of all those years.
    pub month: Option<u8>,
    /// Only photos this person is on for sure.
    pub person: Option<Uuid>,
}

/// `"all"`, `"tours"` or `{"folder": …}`.
#[derive(Clone, Copy, PartialEq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    All,
    Tours,
    Folder(Uuid),
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Found {
    /// The newest first, and so within a month; those without a date at the end.
    pub months: Vec<Month>,
    /// All photos of the source and the period, whatever they show.
    pub total: usize,
    /// How many of those have no label.
    pub unlabelled: usize,
    /// The first and the last year of the source, whatever the period is.
    pub years: Option<(i32, i32)>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Month {
    /// `2026-02`; `None`: without a date.
    pub month: Option<String>,
    pub photos: Vec<Hit>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Hit {
    pub id: Uuid,
    /// Else it is one of a photo folder.
    pub tour: bool,
}

/// All photos of an account, the newest first; each content once.
pub(super) struct All {
    state: State,
    pub photos: Vec<Photo>,
}

/// What the photos were read from.
#[derive(PartialEq)]
struct State {
    scope: Scope,
    /// Changes of the databases of the tours and of the folders.
    changes: (u64, u64),
    /// The months of the photos of tours follow it.
    zone: TimeZone,
}

/// Without `Debug`: where it is and what it shows is private.
pub(super) struct Photo {
    pub hit: Hit,
    pub when: Option<When>,
    /// Of `when`, only the day is known.
    pub day_only: bool,
    /// Latitude and longitude, of a photo of a folder.
    pub place: Option<[f64; 2]>,
    /// Those that have it, also if it is shown as a photo of a tour.
    pub folders: Vec<Uuid>,
    pub label: Option<Description>,
    /// Its content; `None` for a photo of a tour that was not read yet.
    pub print: Option<[u8; 32]>,
    /// In the data folder, if it is one of a tour and was there when this was read.
    pub file: Option<String>,
    /// It is one of a folder, and also one of a tour whose file was not there.
    pub in_tour: bool,
}

pub(super) struct When {
    pub local_ms: i64,
    year: i32,
    pub month: u8,
}

/// The time zone of this computer.
pub fn zone() -> TimeZone {
    TimeZone::try_system().unwrap_or(TimeZone::UTC)
}

/// The local time of a moment; `None` for one no calendar here can show.
pub fn local_of(ms: i64, zone: &TimeZone) -> Option<i64> {
    let ms = Some(ms).filter(|ms| USABLE_MS.contains(ms))?;
    let offset = zone.to_offset(Timestamp::from_millisecond(ms).ok()?);
    Some(ms + i64::from(offset.seconds()) * 1000)
}

/// Date and time of a local time.
pub(super) fn civil_of(local_ms: i64) -> Option<DateTime> {
    let ms = Timestamp::from_millisecond(local_ms).ok()?;
    let time = TimeZone::UTC.to_datetime(ms);
    (1..=9999).contains(&time.year()).then_some(time)
}

impl Photo {
    fn new(
        hit: Hit,
        local_ms: Option<i64>,
        folders: Vec<Uuid>,
        label: Option<Description>,
        print: Option<[u8; 32]>,
    ) -> Self {
        let when = local_ms.and_then(|local_ms| {
            let time = civil_of(local_ms)?;
            Some(When {
                local_ms,
                year: time.year().into(),
                month: time.month().unsigned_abs(),
            })
        });
        Photo {
            hit,
            when,
            day_only: false,
            place: None,
            folders,
            label,
            print,
            file: None,
            in_tour: false,
        }
    }

    fn of_tour(
        photo: TourPhoto,
        here: bool,
        print: Option<[u8; 32]>,
        twin: Option<LibraryPhoto>,
        zone: &TimeZone,
    ) -> Self {
        let (folders, label) = twin.map_or_else(Default::default, |t| (t.folders, t.label));
        let hit = Hit {
            id: photo.media,
            tour: true,
        };
        let local_ms = photo.time_ms.and_then(|ms| local_of(ms, zone));
        let label = photo.label.or(label.map(to_tour));
        Photo {
            file: photo.file.filter(|_| here),
            ..Photo::new(hit, local_ms, folders, label.map(described), print)
        }
    }

    fn of_folder(photo: LibraryPhoto, in_tour: bool) -> Self {
        let hit = Hit {
            id: photo.id,
            tour: false,
        };
        let local_ms = photo.taken.map(|taken| taken.local_ms);
        let label = photo.label.map(to_tour).map(described);
        Photo {
            day_only: photo.taken.is_some_and(|taken| taken.day_only),
            place: photo.place,
            in_tour,
            ..Photo::new(hit, local_ms, photo.folders, label, Some(photo.print))
        }
    }

    fn is_of(&self, source: Source) -> bool {
        match source {
            Source::All => true,
            Source::Tours => self.hit.tour,
            Source::Folder(folder) => self.folders.contains(&folder),
        }
    }

    /// Those without a date are in no period.
    fn is_in(&self, years: Option<(i32, i32)>, month: Option<u8>) -> bool {
        match &self.when {
            Some(when) => {
                years.is_none_or(|(first, last)| (first..=last).contains(&when.year))
                    && month.is_none_or(|month| month == when.month)
            }
            None => years.is_none() && month.is_none(),
        }
    }
}

impl All {
    pub fn scope(&self) -> Scope {
        self.state.scope
    }

    fn read(app: &App, library: &Library, zone: &TimeZone) -> CommandResult<All> {
        // The numbers before the photos: if something changes in between, they are
        // read again the next time. The tours say whose they are; so are the folders.
        let folders = library.photo_changes();
        let TourPhotos {
            scope,
            changes,
            photos: mut of_tours,
        } = app.tour_photos()?;
        let owner = owner_of(scope)?;
        let prints = library.tour_prints(owner)?;
        let of_folders = library.photos(owner)?.into_iter();
        let mut of_folders: HashMap<_, _> = of_folders.map(|photo| (photo.print, photo)).collect();
        // Of several with one content the first counts: one whose file is here.
        of_tours.sort_by_key(|(_, here)| !here);
        let (mut taken, mut away) = (HashSet::new(), HashSet::new());
        let mut photos = Vec::with_capacity(of_tours.len() + of_folders.len());
        for (photo, here) in of_tours {
            let print = prints.get(&photo.media).map(|known| known.print);
            let is_in_folder = print.is_some_and(|print| of_folders.contains_key(&print));
            // There is nothing to see of it, or more of the one in the folder.
            if !here && (photo.label.is_none() || is_in_folder) {
                away.extend(print);
                continue;
            }
            if print.is_some_and(|print| !taken.insert(print)) {
                continue;
            }
            let twin = print.and_then(|print| of_folders.remove(&print));
            photos.push(Photo::of_tour(photo, here, print, twin, zone));
        }
        let of_folders = of_folders.into_values();
        photos.extend(of_folders.map(|photo| {
            let in_tour = away.contains(&photo.print);
            Photo::of_folder(photo, in_tour)
        }));
        photos.sort_unstable_by_key(|Photo { hit, when, .. }| {
            let time = when.as_ref().map(|when| when.local_ms);
            // `None` is the least.
            (Reverse(time), !hit.tour, hit.id)
        });
        Ok(All {
            state: State {
                scope,
                changes: (changes, folders),
                zone: zone.clone(),
            },
            photos,
        })
    }

    fn find(&self, query: &Query, search: &Search, names: &Names) -> Found {
        let of_source = || self.photos.iter().filter(|photo| photo.is_of(query.source));
        let years = || of_source().filter_map(|photo| Some(photo.when.as_ref()?.year));
        let asked: Vec<&Photo> = of_source()
            .filter(|photo| photo.is_in(query.years, query.month))
            .collect();
        let fits = |photo: &&Photo| {
            let print = photo.print.iter();
            let people: Vec<&Known> = print.flat_map(|print| names.on(print)).collect();
            let is_on = |person| people.iter().any(|known| known.id == person);
            query.person.is_none_or(is_on) && search.fits_with(photo.label.as_ref(), &people)
        };
        let hits = match search.takes_all() && query.person.is_none() {
            true => asked.clone(),
            false => asked.par_iter().copied().filter(fits).collect(),
        };
        let month_of = |photo: &Photo| photo.when.as_ref().map(|when| (when.year, when.month));
        let months = hits.chunk_by(|a, b| month_of(a) == month_of(b));
        let months = months.map(|photos| Month {
            month: photos
                .first()
                .and_then(|photo| month_of(photo))
                .map(|(year, month)| format!("{year:04}-{month:02}")),
            photos: photos.iter().map(|photo| photo.hit).collect(),
        });
        Found {
            months: months.collect(),
            total: asked.len(),
            unlabelled: asked.iter().filter(|photo| photo.label.is_none()).count(),
            years: years().min().zip(years().max()),
        }
    }
}

impl Photos {
    fn memory(&self) -> MutexGuard<'_, Option<Arc<All>>> {
        self.found.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The photos as they are now.
    pub(super) fn all(&self, app: &App, zone: &TimeZone) -> CommandResult<Arc<All>> {
        let library = self.library()?;
        let (scope, changes) = app.photo_changes();
        let state = State {
            scope,
            changes: (changes, library.photo_changes()),
            zone: zone.clone(),
        };
        let kept = self.memory().clone();
        if let Some(all) = kept.filter(|all| all.state == state) {
            return Ok(all);
        }
        // Two may read at once: better than one waiting for the other.
        let all = Arc::new(All::read(app, library, zone)?);
        *self.memory() = Some(Arc::clone(&all));
        Ok(all)
    }

    /// The years with a photo that has a date. `busy` if the account changed `meanwhile`,
    /// which is for tests.
    pub fn years_while(
        &self,
        app: &App,
        zone: &TimeZone,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<BTreeSet<i32>> {
        let all = self.all(app, zone)?;
        let when = all.photos.iter().filter_map(|photo| photo.when.as_ref());
        let years = when.map(|when| when.year).collect();
        meanwhile();
        self.is_still_of(app, &all)?;
        Ok(years)
    }

    /// `busy` if the account changed meanwhile.
    pub fn find(&self, app: &App, query: &Query, zone: &TimeZone) -> CommandResult<Found> {
        self.find_while(app, query, zone, || {})
    }

    /// With what happens `meanwhile`, for tests.
    fn find_while(
        &self,
        app: &App,
        query: &Query,
        zone: &TimeZone,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<Found> {
        let shows = query.shows.as_deref().map(str::parse::<Shows>).transpose();
        let shows = shows.map_err(|_| CommandError::new("invalid", "there is no such kind"))?;
        let all = self.all(app, zone)?;
        // Of the same owner as the photos.
        let who = self.faces.who(owner_of(all.state.scope)?);
        let nobody = Names::default();
        let names = who.as_deref().map_or(&nobody, Who::names);
        let found = all.find(query, &Search::new(&query.text, shows), names);
        meanwhile();
        self.is_still_of(app, &all)?;
        Ok(found)
    }

    /// `busy` if another account is open by now.
    pub(super) fn is_still_of(&self, app: &App, all: &All) -> CommandResult<()> {
        if app.photo_changes().0 == all.state.scope {
            return Ok(());
        }
        // It may have come into memory after the change.
        self.forget_found();
        Err(CommandError::new("busy", "the account changed meanwhile"))
    }

    /// Nothing of the photos stays in memory.
    pub fn forget_found(&self) {
        *self.memory() = None;
        self.own_prints().clear();
    }
}
