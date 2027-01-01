//! What the form for a new review can offer.

use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;

use photo_library::FolderState;
use serde::Serialize;
use uuid::Uuid;

use crate::books::owner_of;
use crate::error::CommandResult;
use crate::library::local_of;
use crate::reviews::account_changed;
use crate::reviews::gathered::Sources;

#[derive(Serialize)]
pub struct ReviewForm {
    /// Those with a tour, a flight or a photo, the latest first.
    pub(in crate::reviews) years: Vec<i32>,
    /// Those with a name, by it.
    pub(in crate::reviews) persons: Vec<PersonForm>,
    pub(in crate::reviews) folders: Vec<FolderForm>,
}

#[derive(Serialize)]
pub(in crate::reviews) struct PersonForm {
    pub(in crate::reviews) id: Uuid,
    pub(in crate::reviews) name: String,
}

#[derive(Serialize)]
pub(in crate::reviews) struct FolderForm {
    pub(in crate::reviews) id: Uuid,
    pub(in crate::reviews) path: PathBuf,
    pub(in crate::reviews) photos: usize,
    /// Whether it is not connected.
    pub(in crate::reviews) away: bool,
    /// Whether all its photos count as taken outdoors.
    pub(in crate::reviews) always_outdoor: bool,
}

/// Only how many: names and paths are private.
impl fmt::Debug for ReviewForm {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("ReviewForm")
            .field("years", &self.years.len())
            .field("persons", &self.persons.len())
            .field("folders", &self.folders.len())
            .finish()
    }
}

impl ReviewForm {
    pub(in crate::reviews) fn of(from: &Sources) -> CommandResult<ReviewForm> {
        ReviewForm::of_while(from, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(in crate::reviews) fn of_while(
        from: &Sources,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<ReviewForm> {
        let scope = from.scope();
        let owner = owner_of(scope)?;
        let (folders, ticked) = from.folders()?;
        let persons = from.photos.library()?.persons(owner)?.into_iter();
        let persons = persons.filter_map(|person| {
            let (id, name) = (person.id, person.name?);
            Some(PersonForm { id, name })
        });
        let mut persons: Vec<PersonForm> = persons.collect();
        persons.sort_by_cached_key(|person| (person.name.to_lowercase(), person.id));
        let folders = folders.into_iter().map(|folder| FolderForm {
            id: folder.id,
            photos: folder.photos,
            away: folder.state == FolderState::Away,
            always_outdoor: ticked.contains(&folder.id),
            path: folder.path,
        });
        let form = ReviewForm {
            years: years(from, meanwhile)?.into_iter().rev().collect(),
            persons,
            folders: folders.collect(),
        };
        match from.scope() == scope {
            true => Ok(form),
            false => Err(account_changed()),
        }
    }
}

fn years(from: &Sources, meanwhile: impl FnOnce()) -> CommandResult<BTreeSet<i32>> {
    let years = from.photos.years_while(from.app, from.zone, meanwhile);
    let mut years = years.map_err(|e| match e.code {
        "busy" => account_changed(),
        _ => e,
    })?;
    let recorded = from.app.tours_overview()?;
    let year_of = |ms: i64| {
        let local = core_book::LocalTime(local_of(ms, from.zone)?);
        Some(local.date().year())
    };
    let begins = recorded.tracks.iter().map(|track| track.started_at_ms);
    let begins = begins.chain(recorded.flights.iter().map(|flight| flight.start_ms));
    years.extend(begins.flatten().filter_map(year_of));
    // "2026-06-01", of flights entered by hand.
    let by_hand = recorded.flights.iter().filter_map(|flight| {
        let day = flight.date.as_ref()?;
        day.split('-').next()?.parse::<i32>().ok()
    });
    years.extend(by_hand);
    // A review is of no other.
    years.retain(|year| (1900..=2100).contains(year));
    Ok(years)
}
