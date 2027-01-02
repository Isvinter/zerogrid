//! What a review is made of, as it is now. Gathering it takes seconds, so it stays in
//! memory for the one review whose list is open. No lock is held meanwhile: what was
//! gathered for an account that is not open any more is thrown away.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_app::App;
use core_book::review::{
    Ground, KnownNames, Named, NoGround, Outline, ReviewAsked, ReviewInput, fingerprint,
    name_places_again,
};
use core_storage::Scope;
use jiff::tz::TimeZone;
use photo_library::Folder;
use review_source::{Asked, Maps, SourceError, gather};
use uuid::Uuid;

use super::account_changed;
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::library::Photos;

/// Where it comes from.
#[derive(Clone, Copy)]
pub struct Sources<'a> {
    pub app: &'a App,
    pub photos: &'a Photos,
    pub accounts: &'a Accounts,
    pub zone: &'a TimeZone,
}

/// Another one after every change of a tour, a photo, a person, a tick of a folder or a map,
/// and when the disk of a photo folder was taken off or is back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    scope: Scope,
    changes: (u64, u64),
    /// The photo folders that are not connected, of which no change tells.
    away: Vec<Uuid>,
    /// Id and version of each region that is installed and switched on.
    regions: Vec<(String, String)>,
}

/// Without `Debug`: all of it is private.
pub struct Gathered {
    review: Uuid,
    state: State,
    pub input: ReviewInput,
    /// The [`fingerprint`] of the input.
    pub made_from: Uuid,
    pub maps: OpenMaps,
    /// What the maps said of the days of the list so far.
    named: Mutex<KnownNames>,
}

/// Gathers all of a period for an account, see [`Sources::gather`].
pub type Gathering<'a> = dyn Fn(Scope, &ReviewAsked) -> CommandResult<Gathered> + 'a;

/// The installed maps, as far as they can be read.
pub struct OpenMaps {
    ground: Box<dyn Ground + Send + Sync>,
    /// What is missing for the user, in German.
    problem: Option<String>,
}

/// Of the review whose list is open.
#[derive(Default)]
pub struct Kept(Mutex<Option<Arc<Gathered>>>);

impl From<SourceError> for CommandError {
    fn from(error: SourceError) -> Self {
        match error {
            SourceError::NotSignedIn => CommandError::new("not_signed_in", error.to_string()),
            SourceError::AccountChanged => account_changed(),
            SourceError::App(why) => why.into(),
            SourceError::Library(why) => why.into(),
            SourceError::Maps(code) => CommandError::new(code, "the maps cannot be read"),
        }
    }
}

impl Sources<'_> {
    pub fn scope(&self) -> Scope {
        self.accounts.scope()
    }

    /// The photo folders of the account, and which of them are ticked as always outdoors.
    /// Ticks that were made before it signed in come with them.
    pub fn folders(&self) -> CommandResult<(Vec<Folder>, BTreeSet<Uuid>)> {
        let _job = self.accounts.job();
        self.folders_in_job()
    }

    /// `not_found` for a folder that is not of the account.
    pub fn set_outdoor(&self, folder: Uuid, on: bool) -> CommandResult<()> {
        let _job = self.accounts.job();
        let (folders, _) = self.folders_in_job()?;
        if !folders.iter().any(|known| known.id == folder) {
            return Err(CommandError::new("not_found", "there is no such folder"));
        }
        Ok(self.app.set_outdoor_folder(folder, on)?)
    }

    fn folders_in_job(&self) -> CommandResult<(Vec<Folder>, BTreeSet<Uuid>)> {
        let owner = owner_of(self.scope())?;
        let folders = self.photos.library()?.folders(owner)?;
        let ids = folders.iter().map(|folder| folder.id).collect();
        self.app.take_outdoor_folders(&ids)?;
        let ticked = self.app.outdoor_folders()?;
        Ok((folders, &ticked & &ids))
    }

    fn state(&self) -> CommandResult<State> {
        let (scope, tours) = self.app.photo_changes();
        let regions = self.app.map_overview().regions.into_iter();
        let regions = regions.filter(|region| region.enabled);
        let library = self.photos.library()?;
        Ok(State {
            scope,
            changes: (tours, library.changes()),
            away: library.away(owner_of(scope)?)?,
            regions: regions.map(|region| (region.id, region.version)).collect(),
        })
    }

    /// All of the period for the account of `scope`; `account_changed` if that is not open
    /// any more. The review it is for is still to be told.
    pub fn gather(
        &self,
        scope: Scope,
        asked: &ReviewAsked,
        data_dir: &Path,
    ) -> CommandResult<Gathered> {
        let (_, always_outdoor) = self.folders()?;
        // Before what it stands for: if something changes in between, it is gathered again
        // the next time.
        let state = self.state()?;
        if state.scope != scope {
            return Err(account_changed());
        }
        let source = Asked {
            from: asked.order.from,
            to: asked.order.to,
            tours: asked.tours,
            flights: asked.flights,
            folders: asked.folders.clone(),
            always_outdoor,
        };
        let input = gather(self.app, self.photos.library()?, &source, &|ms| {
            offset_min(self.zone, ms)
        })?;
        Ok(Gathered {
            review: Uuid::nil(),
            state,
            made_from: fingerprint(&input),
            input,
            maps: OpenMaps::of(data_dir),
            named: Mutex::default(),
        })
    }
}

/// How far the clocks of the computer are ahead of UTC at a time.
fn offset_min(zone: &TimeZone, ms: i64) -> i32 {
    let time = jiff::Timestamp::from_millisecond(ms);
    time.map_or(0, |time| zone.to_offset(time).seconds() / 60)
}

impl OpenMaps {
    fn of(data_dir: &Path) -> OpenMaps {
        match Maps::open(data_dir) {
            Ok(maps) => OpenMaps {
                problem: unread(maps.unread_regions()),
                ground: Box::new(maps),
            },
            Err(e) => {
                eprintln!("error: {e}");
                let told = "Die Karten lassen sich nicht lesen. Namen von Orten und das Relief \
                            fehlen";
                // Without maps places have no names.
                OpenMaps {
                    ground: Box::new(NoGround),
                    problem: Some(told.to_owned()),
                }
            }
        }
    }

    pub fn ground(&self) -> &dyn Ground {
        &*self.ground
    }

    /// Whether all that are installed can be read.
    pub fn are_read(&self) -> bool {
        self.problem.is_none()
    }
}

fn unread(regions: usize) -> Option<String> {
    const WITHOUT: &str = "Namen von dort fehlen vielleicht";
    match regions {
        0 => None,
        1 => Some(format!(
            "Zu 1 Region der installierten Karten lässt sich die Suche nicht lesen. {WITHOUT}"
        )),
        n => Some(format!(
            "Zu {n} Regionen der installierten Karten lässt sich die Suche nicht lesen. {WITHOUT}"
        )),
    }
}

impl Gathered {
    /// What the user should know of it, beside the hints of the list.
    pub fn problems(&self) -> Vec<String> {
        let problems = self.input.problems.iter().cloned();
        problems.chain(self.maps.problem.clone()).collect()
    }

    /// What the maps say of these chapters. Slow the first time; after a change they are
    /// only asked for days that are new.
    pub fn named(&self, outline: &Outline) -> Named {
        let mut known = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        name_places_again(&self.input, outline, self.maps.ground(), &mut known)
    }
}

#[cfg(test)]
impl Gathered {
    /// As if this were the installed maps.
    pub fn on(self, ground: impl Ground + Send + Sync + 'static) -> Gathered {
        let maps = OpenMaps {
            ground: Box::new(ground),
            problem: None,
        };
        Gathered { maps, ..self }
    }

    /// As if the search of one more region could not be read.
    pub fn with_one_unread(self) -> Gathered {
        let maps = OpenMaps {
            problem: unread(1),
            ..self.maps
        };
        Gathered { maps, ..self }
    }
}

impl Kept {
    fn memory(&self) -> MutexGuard<'_, Option<Arc<Gathered>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Instead of that of another review. The account must not change meanwhile.
    pub fn put(&self, review: Uuid, gathered: Gathered) -> Arc<Gathered> {
        let gathered = Arc::new(Gathered { review, ..gathered });
        *self.memory() = Some(Arc::clone(&gathered));
        gathered
    }

    /// Whatever changed since.
    pub fn of(&self, scope: Scope, review: Uuid) -> Option<Arc<Gathered>> {
        let kept = self.memory().clone();
        kept.filter(|kept| (kept.state.scope, kept.review) == (scope, review))
    }

    /// Only if nothing changed since.
    pub fn as_now(
        &self,
        from: &Sources,
        scope: Scope,
        review: Uuid,
    ) -> CommandResult<Option<Arc<Gathered>>> {
        let Some(kept) = self.of(scope, review) else {
            return Ok(None);
        };
        // Ticks that wait to come with their folders are a change too.
        from.folders()?;
        let now = from.state()?;
        Ok(Some(kept).filter(|kept| kept.state == now))
    }

    pub fn forget(&self) {
        *self.memory() = None;
    }

    pub fn forget_one(&self, review: Uuid) {
        self.memory().take_if(|kept| kept.review == review);
    }
}
