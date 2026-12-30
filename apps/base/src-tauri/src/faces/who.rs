//! Who is who, kept in memory for the page and the search: calculating it takes
//! seconds, while what the user says is laid over the last result at once.
//!
//! It is of one owner, and given to nobody else. When the account changes nothing
//! of it stays, nor is a calculation kept that began before.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use core_app::App;
use jiff::tz::TimeZone;
use photo_library::{
    FacePlace, FaceRow, Library, Limits, Owner, People, Person, Standing, Verdict, sort_out,
};
use rayon::ThreadPoolBuilder;
use uuid::Uuid;

use super::names::Names;
use super::threads;
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::library::local_of;

/// All that is known of the faces of an owner, but their prints. Without `Debug`: it
/// is private.
pub struct Who {
    /// Another one after every change, never the same again until Base ends.
    pub number: u64,
    /// With all that the user said by now.
    pub people: People,
    /// By their ids. Also here `taken_ms` is a local time, now also that of photos of
    /// tours.
    pub faces: HashMap<Uuid, FacePlace>,
    /// In the order they were made; the one without a name are those who do not matter.
    pub persons: Vec<Person>,
    pub verdicts: HashMap<Uuid, Vec<Verdict>>,
    /// How many groups and questions wait for the user.
    pub open: usize,
    /// See [`Who::names`].
    names: OnceLock<Names>,
}

impl Who {
    /// Who is on which photo. Put together when it is first asked for, which takes a
    /// moment; it is as old as the rest of this.
    pub fn names(&self) -> &Names {
        self.names.get_or_init(|| Names::of(self))
    }
}

/// When photos of tours were taken, in local time, by their contents.
type Times = HashMap<[u8; 32], i64>;

/// A calculation, without anything the user said since.
struct Sorted {
    people: People,
    times: Times,
    /// Changes of both databases before it was read.
    from: (u64, u64),
}

#[derive(Default)]
pub struct Memory {
    kept: Mutex<Kept>,
    /// Held from reading what the user said to keeping it, so that nothing older
    /// takes its place.
    laying: Mutex<()>,
    /// Held while it is calculated: whoever comes meanwhile waits, and mostly finds it
    /// done. Taken before a job is, never while one is held.
    calculating: Mutex<()>,
}

#[derive(Default)]
struct Kept {
    /// Rises when everything is forgotten.
    round: u64,
    /// The last [`Who::number`].
    number: u64,
    owner: Owner,
    /// Both of `owner`.
    sorted: Option<Arc<Sorted>>,
    who: Option<Arc<Who>>,
}

fn times_of_tours(
    app: &App,
    library: &Library,
    owner: Owner,
    zone: &TimeZone,
) -> CommandResult<Option<Times>> {
    let tours = app.tour_photos()?;
    if owner_of(tours.scope).ok() != Some(owner) {
        return Ok(None);
    }
    let prints = library.tour_prints(owner)?;
    let mut times = Times::new();
    for (photo, _) in tours.photos {
        let time = photo.time_ms.and_then(|ms| local_of(ms, zone));
        if let Some((print, time)) = prints.get(&photo.media).zip(time) {
            // Of several with the same content the first, whatever their order is.
            let first = times.entry(print.print).or_insert(time);
            *first = time.min(*first);
        }
    }
    Ok(Some(times))
}

impl Memory {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// What is known of the faces of this owner; `None` if nothing is yet.
    pub fn of(&self, owner: Owner) -> Option<Arc<Who>> {
        let kept = self.kept();
        kept.who.clone().filter(|_| kept.owner == owner)
    }

    /// Forgets all, whosever it is.
    pub fn forget(&self) {
        let mut kept = self.kept();
        *kept = Kept {
            round: kept.round + 1,
            number: kept.number,
            ..Kept::default()
        };
    }

    /// Lays what the user said by now over the last calculation. Takes a moment, not
    /// seconds.
    pub fn lay_over(&self, accounts: &Accounts, library: &Library) -> CommandResult<()> {
        let _job = accounts.job();
        let round = self.kept().round;
        self.lay(library, owner_of(accounts.scope())?, round, None)
    }

    /// The account must not change meanwhile. Nothing is kept if all was forgotten
    /// since `round`.
    fn lay(
        &self,
        library: &Library,
        owner: Owner,
        round: u64,
        new: Option<Sorted>,
    ) -> CommandResult<()> {
        let _laying = self.laying.lock().unwrap_or_else(PoisonError::into_inner);
        let sorted = match new {
            Some(new) => Some(Arc::new(new)),
            None => {
                let kept = self.kept();
                kept.sorted.clone().filter(|_| kept.owner == owner)
            }
        };
        let (persons, verdicts) = (library.persons(owner)?, library.verdicts(owner)?);
        let mut places = library.face_places(owner)?;
        let photos = places.iter().map(|face| (face.id, face.photo)).collect();
        let nobody = People::default();
        let people = sorted.as_ref().map_or(&nobody, |sorted| &sorted.people);
        let people = people.with(&photos, &persons, &verdicts);
        for face in &mut places {
            let time = sorted.as_ref().and_then(|s| s.times.get(&face.photo));
            face.taken_ms = face.taken_ms.or(time.copied());
        }
        let asked = people.named.values();
        let questions = asked.filter(|named| named.standing == Standing::Unsure);
        let mut who = Who {
            number: 0,
            open: people.groups.len() + questions.count(),
            people,
            faces: places.into_iter().map(|face| (face.id, face)).collect(),
            persons,
            verdicts,
            names: OnceLock::new(),
        };
        let mut kept = self.kept();
        if kept.round == round {
            kept.number += 1;
            who.number = kept.number;
            kept.owner = owner;
            kept.sorted = sorted;
            kept.who = Some(Arc::new(who));
        }
        Ok(())
    }

    /// Calculates anew who is who, unless nothing changed since the last time. Takes
    /// seconds: one at a time. If it fails, or another account is opened meanwhile,
    /// nothing changes.
    pub fn renew(
        &self,
        app: &App,
        accounts: &Accounts,
        library: &Library,
        zone: &TimeZone,
    ) -> CommandResult<()> {
        self.renew_while(app, accounts, library, zone, || {})
    }

    /// With what happens `meanwhile`, for tests.
    pub(super) fn renew_while(
        &self,
        app: &App,
        accounts: &Accounts,
        library: &Library,
        zone: &TimeZone,
        meanwhile: impl FnOnce(),
    ) -> CommandResult<()> {
        let calculating = self.calculating.lock();
        let _calculating = calculating.unwrap_or_else(PoisonError::into_inner);
        let (owner, round, before) = {
            let _job = accounts.job();
            let Ok(owner) = owner_of(accounts.scope()) else {
                return Ok(());
            };
            let kept = self.kept();
            let before = kept.sorted.as_ref().filter(|_| kept.owner == owner);
            (owner, kept.round, before.map(|sorted| sorted.from))
        };
        // Before anything is read: what changes since then is read the next time.
        let from = (library.changes(), app.photo_changes().1);
        if before == Some(from) {
            return Ok(());
        }
        if before.is_none() {
            // What the user confirmed is known at once.
            self.lay_over(accounts, library)?;
        }
        let mut faces = library.faces(owner)?;
        let times = match faces.is_empty() {
            true => Some(Times::new()),
            false => times_of_tours(app, library, owner, zone)?,
        };
        let Some(times) = times else { return Ok(()) };
        for face in &mut faces {
            face.taken_ms = face.taken_ms.or(times.get(&face.photo).copied());
        }
        let (persons, verdicts) = (library.persons(owner)?, library.verdicts(owner)?);
        let people = calculated(&faces, &persons, &verdicts)?;
        // They take more than 100 MB.
        drop(faces);
        meanwhile();
        let _job = accounts.job();
        if owner_of(accounts.scope()).ok() != Some(owner) {
            return Ok(());
        }
        let sorted = Sorted {
            people,
            times,
            from,
        };
        self.lay(library, owner, round, Some(sorted))
    }
}

/// On threads of its own, as few as the search has.
fn calculated(
    faces: &[FaceRow],
    persons: &[Person],
    verdicts: &HashMap<Uuid, Vec<Verdict>>,
) -> CommandResult<People> {
    let pool = ThreadPoolBuilder::new()
        .num_threads(threads())
        .thread_name(|n| format!("faces-who-{n}"));
    let pool = pool
        .build()
        .map_err(|_| CommandError::new("faces_failed", "no threads for the faces"))?;
    Ok(pool.install(|| sort_out(faces, persons, verdicts, Limits::default())))
}
