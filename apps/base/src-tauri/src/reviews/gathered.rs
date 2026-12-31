//! What a review is made of, as it is now. Gathering it takes seconds, so it stays in
//! memory for the one review whose list is open. No lock is held meanwhile: what was
//! gathered for an account that is not open any more is thrown away.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_app::App;
use core_book::review::{
    Chapter, Ground, Named, NoGround, Outline, ReviewAsked, ReviewInput, fingerprint, name_places,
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

/// Another one after every change of a tour, a photo, a person or a tick of a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    scope: Scope,
    changes: (u64, u64),
}

/// Without `Debug`: all of it is private.
pub struct Gathered {
    review: Uuid,
    state: State,
    pub input: ReviewInput,
    /// The [`fingerprint`] of the input.
    pub made_from: Uuid,
    pub maps: OpenMaps,
    /// The names for the chapters as they were asked for last.
    named: Mutex<Option<(Vec<Chapter>, Arc<Named>)>>,
}

/// The installed maps, as far as they can be read.
pub struct OpenMaps(Result<Maps, ()>);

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
        Ok(State {
            scope,
            changes: (tours, self.photos.library()?.changes()),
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
        OpenMaps(Maps::open(data_dir).map_err(|e| eprintln!("error: {e}")))
    }

    /// Without maps places have no names.
    pub fn ground(&self) -> &dyn Ground {
        match &self.0 {
            Ok(maps) => maps,
            Err(()) => &NoGround,
        }
    }

    /// What is missing for the user, in German.
    pub fn problem(&self) -> Option<String> {
        const WITHOUT: &str = "Namen von dort fehlen vielleicht";
        let Ok(maps) = &self.0 else {
            let told = "Die Karten lassen sich nicht lesen. Namen von Orten und das Relief fehlen";
            return Some(told.to_owned());
        };
        match maps.unread_regions() {
            0 => None,
            1 => Some(format!(
                "Zu 1 Region der installierten Karten lässt sich die Suche nicht lesen. {WITHOUT}"
            )),
            n => Some(format!(
                "Zu {n} Regionen der installierten Karten lässt sich die Suche nicht lesen. \
                 {WITHOUT}"
            )),
        }
    }
}

impl Gathered {
    /// What the user should know of it, beside the hints of the list.
    pub fn problems(&self) -> Vec<String> {
        let problems = self.input.problems.iter().cloned();
        problems.chain(self.maps.problem()).collect()
    }

    /// What the maps say of these chapters. Quick after a tick or a word for the text, as
    /// they change no name.
    pub fn named(&self, outline: &Outline) -> Arc<Named> {
        let of: Vec<Chapter> = outline.chapters.iter().map(without_ticks).collect();
        let mut named = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        match &*named {
            Some((known, names)) if *known == of => Arc::clone(names),
            _ => {
                let names = Arc::new(name_places(&self.input, outline, self.maps.ground()));
                *named = Some((of, Arc::clone(&names)));
                names
            }
        }
    }
}

#[cfg(test)]
impl Gathered {
    /// As if the maps called each chapter of the outline this.
    pub fn name_for_tests(&self, outline: &Outline, name: &str) {
        let named = Named {
            titles: vec![name.to_owned(); outline.chapters.len()],
            ..Named::default()
        };
        let of = outline.chapters.iter().map(without_ticks).collect();
        let mut known = self.named.lock().unwrap_or_else(PoisonError::into_inner);
        *known = Some((of, Arc::new(named)));
    }
}

fn without_ticks(chapter: &Chapter) -> Chapter {
    let mut chapter = Chapter {
        ticked: true,
        keywords: String::new(),
        ..chapter.clone()
    };
    for day in &mut chapter.days {
        day.ticked = true;
    }
    chapter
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
