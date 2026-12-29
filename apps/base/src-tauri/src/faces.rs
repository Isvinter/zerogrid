//! The faces on the photos of tours and folders: a run in the background finds them
//! with two models on this computer, and who is who is worked out from what the user
//! said of some. Nothing of it leaves the computer; the one request is that for the
//! model, which the user starts.
//!
//! There is one run at most, of one account, and only for who turned it on. A
//! stopped one is over at once for everybody else: what it still finds is not stored.
//! The next one waits for its end, as each needs the models in memory.
//!
//! All of it hangs on [`Photos`](crate::library::Photos), whose library it fills.

pub mod add;
pub mod commands;
mod job;
mod model;
mod names;
pub mod people;
pub(crate) mod picture;
#[cfg(test)]
pub(crate) mod tests;
mod who;
#[cfg(test)]
mod who_tests;

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use core_app::App;
use core_storage::Scope;
use jiff::tz::TimeZone;
use photo_library::{Library, Owner};
use serde::Serialize;

use self::add::Adding;
use self::model::{ModelFile, Play, Status};
use self::people::Last;
use self::who::Memory;
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::stats::Refresher;

pub use self::names::{Known, Names};
pub use self::who::Who;

/// Rises when the search finds other faces or makes other prints: then all photos
/// are searched again.
pub const VERSION: u32 = 1;
/// At most so often it is told how far the run or the loading is, but for its begin
/// and end.
const TELL_EVERY: Duration = Duration::from_millis(500);

type Code = &'static str;

pub struct Faces {
    model: ModelFile,
    /// Never held for long: the window takes it when it closes.
    state: Mutex<State>,
    /// Held by a run that searches: a new one waits for the end of a stopped one.
    turn: Mutex<()>,
    /// When something was told last. Held while it is, so that nothing older is
    /// told after something newer.
    told: Mutex<Option<Instant>>,
    who: Memory,
    /// Held while anything is changed that the user said, so that this is of the last
    /// change.
    last: Mutex<Last>,
    adding: Adding,
    /// At most one thread works out who is who.
    renewing: Refresher,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    /// Why the last run ended early, and whose it was.
    problem: Option<(Owner, Code)>,
    /// The user stopped the search: it does not begin by itself until Base starts.
    paused: bool,
    /// Contents this computer failed at since Base started: they come last, so that
    /// they do not keep the others from being searched.
    failed: HashSet<[u8; 32]>,
}

struct Running {
    owner: Owner,
    stop: Arc<AtomicBool>,
    /// Something may be new: the run is to look once more what is to be searched.
    look: bool,
    done: usize,
    left: usize,
}

/// A run that counts as running until it is over or stopped.
pub(crate) struct Started {
    owner: Owner,
    stop: Arc<AtomicBool>,
}

/// How many photos were looked at, also those that cannot be read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    done: usize,
    /// Those that can be searched now. 0: not known yet.
    total: usize,
}

/// What the page shows of the search.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FacesState {
    /// `missing`, `loading`, `ready` or `broken`.
    model: &'static str,
    /// Of the model, while it is loaded.
    fraction: Option<f64>,
    on: bool,
    /// Stopped by the user until Base starts again or they go on.
    paused: bool,
    running: Option<Progress>,
    /// How many groups and questions wait for the user.
    open: usize,
    /// Why the last run or loading ended early. `folder_away`: all else is searched.
    problem: Option<Code>,
}

/// How many threads may work at faces: a quarter of what the computer has.
fn threads() -> usize {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    (cores / 4).clamp(1, 8)
}

impl State {
    /// The run, unless it was stopped or another one took its place.
    fn of(&mut self, started: &Started) -> Option<&mut Running> {
        let running = self.running.as_mut();
        running.filter(|running| Arc::ptr_eq(&running.stop, &started.stop))
    }

    fn end(&mut self, started: &Started, problem: Option<Code>) {
        if self.of(started).is_some() {
            self.running = None;
            self.problem = problem.map(|code| (started.owner, code));
        }
    }

    fn stop(&mut self) {
        if let Some(running) = self.running.take() {
            running.stop.store(true, Ordering::SeqCst);
        }
    }
}

impl Faces {
    pub fn at(data_dir: &Path) -> Faces {
        Faces::with(ModelFile::at(data_dir))
    }

    /// For the self-test, with a finder in place of the model.
    pub fn played(data_dir: &Path, play: Play) -> Faces {
        Faces::with(ModelFile::played(data_dir, play))
    }

    fn with(model: ModelFile) -> Faces {
        Faces {
            model,
            state: Mutex::default(),
            turn: Mutex::default(),
            told: Mutex::default(),
            who: Memory::default(),
            last: Mutex::default(),
            adding: Adding::default(),
            renewing: Refresher::default(),
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Who is who for this owner, as far as it is known now; `None` if nothing is
    /// yet, which changes soon after Base starts or an account opens.
    pub fn who(&self, owner: Owner) -> Option<Arc<Who>> {
        self.who.of(owner)
    }

    /// What the page shows. Asks the database and the disk next to nothing.
    fn told(&self, library: &Library, scope: Scope) -> CommandResult<FacesState> {
        let owner = owner_of(scope)?;
        let on = library.faces_on(owner)?;
        let (model, fraction) = match self.model.status() {
            Status::Missing => ("missing", None),
            Status::Loading(fraction) => ("loading", Some(fraction)),
            Status::Ready => ("ready", None),
            Status::Broken => ("broken", None),
        };
        let open = self.who(owner).map_or(0, |who| who.open);
        let of_model = self.model.problem();
        let state = self.state();
        let running = state.running.as_ref().filter(|run| run.owner == owner);
        let of_run = state.problem.filter(|(whose, _)| *whose == owner);
        Ok(FacesState {
            model,
            fraction,
            on,
            paused: state.paused,
            running: running.map(|run| Progress {
                done: run.done,
                total: run.done + run.left,
            }),
            open,
            problem: of_model.or(of_run.map(|(_, code)| code)),
        })
    }

    /// Has something told, unless that was done just before; `at_once`: also then.
    fn tell(&self, at_once: bool, tell: impl FnOnce()) {
        let mut last = self.told.lock().unwrap_or_else(PoisonError::into_inner);
        if at_once || last.is_none_or(|last| last.elapsed() >= TELL_EVERY) {
            *last = Some(Instant::now());
            tell();
        }
    }

    // --- the run ---

    /// Notes a run, which the user asked for. `None`: there is one, which looks once
    /// more for what is new. The account must not change meanwhile. Codes:
    /// `faces_off`, `faces_model_missing`, `faces_model_broken`.
    fn begin(&self, library: &Library, scope: Scope) -> CommandResult<Option<Started>> {
        let owner = owner_of(scope)?;
        let refused = match self.model.status() {
            _ if !library.faces_on(owner)? => "faces_off",
            Status::Missing | Status::Loading(_) => "faces_model_missing",
            Status::Broken => "faces_model_broken",
            Status::Ready => {
                self.state().paused = false;
                return Ok(self.begin_of(owner));
            }
        };
        Err(CommandError::new(refused, "no faces can be searched"))
    }

    /// As [`Faces::begin`], if it is on, not stopped by the user, and the model is
    /// there; else nothing happens.
    fn begin_by_itself(&self, library: &Library, scope: Scope) -> CommandResult<Option<Started>> {
        let owner = owner_of(scope)?;
        let is_wanted = library.faces_on(owner)? && !self.state().paused;
        let begins = is_wanted && self.model.status() == Status::Ready;
        Ok(begins.then(|| self.begin_of(owner)).flatten())
    }

    fn begin_of(&self, owner: Owner) -> Option<Started> {
        let mut state = self.state();
        if let Some(running) = state.running.as_mut().filter(|run| run.owner == owner) {
            running.look = true;
            return None;
        }
        state.stop();
        state.problem = None;
        let stop = Arc::new(AtomicBool::new(false));
        state.running = Some(Running {
            owner,
            stop: Arc::clone(&stop),
            look: false,
            done: 0,
            left: 0,
        });
        Some(Started { owner, stop })
    }

    /// Works out at once who is who, if anything changed since. Takes seconds then.
    pub fn renew(
        &self,
        app: &App,
        accounts: &Accounts,
        library: &Library,
        zone: &TimeZone,
    ) -> CommandResult<()> {
        self.who.renew(app, accounts, library, zone)
    }

    /// Stops the run, whosever it is; waits for nothing.
    pub fn stop(&self) {
        self.state().stop();
    }

    /// Stops the run and does not begin one by itself any more.
    fn pause(&self) {
        let mut state = self.state();
        state.stop();
        state.paused = true;
    }

    /// Whoever turns it on also wants it to go on; turned off, the run ends. The
    /// account must not change meanwhile.
    fn set_on(&self, library: &Library, scope: Scope, on: bool) -> CommandResult<()> {
        library.set_faces_on(owner_of(scope)?, on)?;
        match on {
            true => self.state().paused = false,
            false => self.stop(),
        }
        Ok(())
    }

    /// Stops the run and forgets all that memory has of persons: another account
    /// opens, or this one loses all that is known of them.
    pub fn close(&self) {
        let mut state = self.state();
        state.stop();
        state.failed.clear();
        drop(state);
        self.who.forget();
        *self.last() = None;
        self.adding.forget();
    }

    /// Base ends.
    pub fn shut_down(&self) {
        self.stop();
        self.adding.forget();
        self.model.cancel();
    }

    /// Changes the run, if it still runs.
    fn change(&self, started: &Started, change: impl FnOnce(&mut Running)) {
        if let Some(running) = self.state().of(started) {
            change(running);
        }
    }

    /// Notes whether this computer failed at a content, if the run still runs.
    fn note_failed(&self, started: &Started, photo: [u8; 32], has_failed: bool) {
        let mut state = self.state();
        if state.of(started).is_none() {
            return;
        }
        match has_failed {
            true => state.failed.insert(photo),
            false => state.failed.remove(&photo),
        };
    }

    /// Whether the run is to look once more; once.
    fn takes_look(&self, started: &Started) -> bool {
        let mut state = self.state();
        let running = state.of(started);
        running.is_some_and(|running| std::mem::take(&mut running.look))
    }

    fn wants_look(&self, started: &Started) -> bool {
        self.state().of(started).is_some_and(|running| running.look)
    }

    /// The run is over, unless it is to look once more: one step, so that nothing is
    /// lost that comes just then. `false`: it goes on.
    fn finish(&self, started: &Started, problem: Option<Code>) -> bool {
        let mut state = self.state();
        if state.of(started).is_some_and(|running| running.look) {
            return false;
        }
        state.end(started, problem);
        true
    }

    /// Ends the run, if it still runs.
    fn end(&self, started: &Started, problem: Option<Code>) {
        self.state().end(started, problem);
    }
}
