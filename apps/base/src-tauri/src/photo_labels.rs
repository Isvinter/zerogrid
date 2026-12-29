//! What the photos of the tours and of the photo folders show: a run in the
//! background has a model on this computer describe them once, and searches then
//! ask only the database.
//!
//! There is one run at most, of one account. It waits between two photos
//! while a book or a calendar is made or a text written, and a while after a
//! text (see [`Books::is_busy`]); nobody waits for it. A stopped run is over at once for
//! everybody else: what the model still says about its last photo is not stored.
//!
//! [`Books::is_busy`]: crate::books::Books::is_busy

pub mod commands;
mod find;
#[cfg(test)]
mod folder_tests;
mod folders;
mod handover;
mod job;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tour_tests;

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use core_app::{App, PhotoRange};
use core_storage::Scope;
use serde::Serialize;
use uuid::Uuid;

use crate::books::owner_of;
use crate::error::CommandResult;
use crate::library::Photos;
use crate::stats::Refresher;

pub use self::find::{LabelView, USABLE_MS, described};
#[cfg(test)]
pub use self::handover::hand_over;
pub use self::handover::{read_tours, to_tour};

/// So many of the last photos tell how long one takes.
const TIMED: usize = 20;

/// A photo a run is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Target {
    Tour(Uuid),
    /// Of a photo folder.
    Folder(Uuid),
}

/// The photos a run is to label.
#[derive(Clone, Copy)]
struct Wanted<'a> {
    /// `None`: of all tours.
    tours: Option<&'a [Uuid]>,
    /// Those of all photo folders too.
    folders: bool,
}

/// Managed state: the run and what ended the last one.
#[derive(Default)]
pub struct PhotoLabels {
    state: Mutex<State>,
    /// Held by a run that asks the model: a new one waits for the last answer
    /// to one that was stopped.
    turn: Mutex<()>,
    /// At most one thread reads the photos of tours for their contents.
    reading_tours: Refresher,
}

#[derive(Default)]
struct State {
    running: Option<Running>,
    problem: Option<&'static str>,
    /// Photos this computer could not prepare since Base was started, through
    /// no fault that is known, or the model gave no usable answer for. They come
    /// last, or they would end each run before the others have their turn.
    failed: HashSet<Target>,
    /// How long the last photos took that the model answered, without waiting.
    took: VecDeque<Duration>,
}

struct Running {
    owner: Option<Uuid>,
    stop: Arc<AtomicBool>,
    /// Whether somebody asked for it, who then hears why it cannot be done.
    by_user: bool,
    /// Those of tours first.
    open: VecDeque<Target>,
    /// All that were ever in `open`: none is tried twice.
    taken: HashSet<Target>,
    done: usize,
    waiting: bool,
}

/// How many photos the run is done with, also those without a good answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Progress {
    done: usize,
    total: usize,
    /// Whether it waits for a book or a text, see [`Next::Wait`].
    waiting: bool,
}

/// A run that counts as running until it is over or stopped.
struct Started {
    owner: Option<Uuid>,
    stop: Arc<AtomicBool>,
}

/// What a run does next.
#[derive(Debug, PartialEq)]
enum Next {
    Photo(Target),
    /// There is one, but not while a book or a calendar is made or a text written,
    /// nor right after a text.
    Wait,
    /// It was the last one; from now on there is no run.
    Over(Progress),
    /// The run was stopped before.
    Stopped,
}

/// What the page shows of the labels of some tours.
#[derive(Debug, PartialEq, Serialize)]
pub struct LabelState {
    labelled: usize,
    /// Without those that have neither a label nor their file here.
    all: usize,
    missing_files: usize,
    running: Option<Progress>,
    /// A code: why the last run ended early.
    problem: Option<&'static str>,
}

fn range_of(tours: Option<&[Uuid]>) -> PhotoRange<'_> {
    tours.map_or(PhotoRange::All, PhotoRange::Tours)
}

impl Running {
    /// `photos`: those of folders with the newest first.
    fn add(&mut self, photos: Vec<Target>, failed: &HashSet<Target>) {
        let places: HashMap<Target, usize> = (photos.iter().copied().zip(0..)).collect();
        for photo in photos {
            if self.taken.insert(photo) {
                self.open.push_back(photo);
            }
        }
        // Stable: photos of tours stay in their order, and so do those of folders
        // that `photos` does not name.
        let open = self.open.make_contiguous();
        open.sort_by_cached_key(|photo| match photo {
            Target::Tour(_) => (false, failed.contains(photo), 0),
            Target::Folder(_) => {
                let place = places.get(photo).copied().unwrap_or(usize::MAX);
                (true, failed.contains(photo), place)
            }
        });
    }

    fn progress(&self) -> Progress {
        Progress {
            done: self.done,
            total: self.taken.len(),
            waiting: self.waiting,
        }
    }
}

impl State {
    /// The run, unless it was stopped or another one took its place.
    fn of(&mut self, started: &Started) -> Option<&mut Running> {
        let running = self.running.as_mut();
        running.filter(|running| Arc::ptr_eq(&running.stop, &started.stop))
    }

    /// How far the run is, if it is one of this account.
    fn progress_of(&self, owner: Option<Uuid>) -> Option<Progress> {
        let running = self.running.as_ref().filter(|r| r.owner == owner);
        running.map(Running::progress)
    }

    /// Nobody hears of a problem who did not ask for the run.
    fn end(&mut self, problem: Option<&'static str>) -> Option<Progress> {
        let running = self.running.take();
        let by_user = running.as_ref().is_some_and(|running| running.by_user);
        self.problem = problem.filter(|_| by_user);
        running.map(|running| Progress {
            waiting: false,
            ..running.progress()
        })
    }
}

impl PhotoLabels {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes a run over those of the wanted photos that have no label yet.
    /// `None` if there is nothing to do, or a run that does them as well. The
    /// account must not change meanwhile.
    fn begin_with(
        &self,
        app: &App,
        library: &Photos,
        scope: Scope,
        wanted: Wanted,
        by_user: bool,
    ) -> CommandResult<Option<Started>> {
        let owner = owner_of(scope)?;
        let of_tours = app.photos_by_label(range_of(wanted.tours))?.unlabelled;
        let in_folders = match wanted.folders {
            true => folders::open(app, library.library()?, owner)?,
            false => Vec::new(),
        };
        let mut guard = self.state();
        let state = &mut *guard;
        let mut photos: Vec<Target> = of_tours.into_iter().map(Target::Tour).collect();
        // A photo of a folder that is one of these gets its label from there.
        let running = state.running.iter().filter(|r| r.owner == owner);
        let of_tours: HashSet<Target> = running
            .flat_map(|running| &running.open)
            .chain(&photos)
            .copied()
            .collect();
        let is_one = |photo: &Uuid| of_tours.contains(&Target::Tour(*photo));
        for photo in in_folders {
            if !photo.tours.iter().any(is_one) {
                photos.push(Target::Folder(photo.id));
            }
        }
        if let Some(running) = state.running.as_mut().filter(|r| r.owner == owner) {
            running.add(photos, &state.failed);
            running.by_user |= by_user;
            return Ok(None);
        }
        if let Some(other) = state.running.take() {
            other.stop.store(true, Ordering::SeqCst);
        }
        if photos.is_empty() {
            // That there is nothing to do may be due to just that.
            state.problem = state.problem.filter(|code| *code == "folder_away");
            return Ok(None);
        }
        state.problem = None;
        let stop = Arc::new(AtomicBool::new(false));
        let mut running = Running {
            owner,
            stop: Arc::clone(&stop),
            by_user,
            open: VecDeque::new(),
            taken: HashSet::new(),
            done: 0,
            waiting: false,
        };
        running.add(photos, &state.failed);
        state.running = Some(running);
        Ok(Some(Started { owner, stop }))
    }

    /// Stops the run, whosever it is; waits for nothing. Returns how far it was.
    pub fn stop(&self) -> Option<Progress> {
        let mut state = self.state();
        if let Some(running) = &state.running {
            running.stop.store(true, Ordering::SeqCst);
        }
        state.end(None)
    }

    /// The next photo of the run, unless the model is `busy`. Looking for one and
    /// ending are one step, so that none is lost that is added just then; and a
    /// run that has none left ends whatever the model does.
    fn next(&self, started: &Started, busy: bool, problem: Option<&'static str>) -> Next {
        let mut state = self.state();
        let Some(running) = state.of(started) else {
            return Next::Stopped;
        };
        if busy && !running.open.is_empty() {
            return Next::Wait;
        }
        if let Some(photo) = running.open.pop_front() {
            return Next::Photo(photo);
        }
        state.end(problem).map_or(Next::Stopped, Next::Over)
    }

    /// Notes whether the run waits; returns what is to be told if that is new.
    fn set_waiting(&self, started: &Started, waiting: bool) -> Option<Progress> {
        let mut state = self.state();
        let running = state.of(started)?;
        let was = std::mem::replace(&mut running.waiting, waiting);
        (was != waiting).then(|| running.progress())
    }

    /// The photo could not be prepared, or got no usable answer.
    fn failed(&self, photo: Target) {
        self.state().failed.insert(photo);
    }

    /// Takes a photo out of the run that has not had its turn.
    fn leave_out(&self, started: &Started, photo: Target) {
        let mut state = self.state();
        let Some(running) = state.of(started) else {
            return;
        };
        if let Some(at) = running.open.iter().position(|open| *open == photo) {
            running.open.remove(at);
            running.taken.remove(&photo);
        }
    }

    /// Takes photos of folders out of the run, but for those `left`: also `now`,
    /// which has its turn.
    fn keep_in_folders(&self, started: &Started, now: Target, left: &HashSet<Uuid>) {
        let mut state = self.state();
        let Some(running) = state.of(started) else {
            return;
        };
        let Running { open, taken, .. } = running;
        open.retain(|photo| {
            let stays = matches!(photo, Target::Folder(id) if left.contains(id))
                || matches!(photo, Target::Tour(_));
            if !stays {
                taken.remove(photo);
            }
            stays
        });
        taken.remove(&now);
    }

    /// The model answered for a photo.
    fn took(&self, time: Duration) {
        let took = &mut self.state().took;
        took.push_back(time);
        if took.len() > TIMED {
            took.pop_front();
        }
    }

    /// The run is done with a photo.
    fn done(&self, started: &Started) -> Option<Progress> {
        let mut state = self.state();
        let running = state.of(started)?;
        running.done += 1;
        Some(running.progress())
    }

    fn progress(&self, started: &Started) -> Option<Progress> {
        self.state().of(started).map(|running| running.progress())
    }

    /// Ends the run early; `None` if it is over already.
    fn end(&self, started: &Started, problem: Option<&'static str>) -> Option<Progress> {
        let mut state = self.state();
        state.of(started)?;
        state.end(problem)
    }

    fn told(&self, app: &App, scope: Scope, tours: Option<&[Uuid]>) -> CommandResult<LabelState> {
        let photos = app.photos_by_label(range_of(tours))?;
        let labelled = photos.labelled.len();
        let state = self.state();
        Ok(LabelState {
            labelled,
            all: labelled + photos.unlabelled.len(),
            missing_files: photos.missing_files,
            running: owner_of(scope)
                .ok()
                .and_then(|owner| state.progress_of(owner)),
            problem: state.problem,
        })
    }
}
