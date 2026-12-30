//! The photo folders the user named, in Base: a run in the background reads
//! them one after the other, and they go with their account.
//!
//! There is one run at most, of one account. A stopped one is over at once for
//! everybody else, though it may be at its last photos for up to a minute;
//! nobody waits for that but the next run, in its own thread.
//!
//! If the database cannot be opened, Base starts all the same: whoever asks for
//! the photos hears why.

mod accounts;
pub mod commands;
pub(crate) mod find;
mod job;
pub mod media;
pub(crate) mod notes;
pub mod offers;
pub mod on_tour;
mod photo;
pub mod pick;
#[cfg(test)]
pub(crate) mod tests;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use core_storage::Scope;
use photo_library::{Folder, FolderState, LeftOut, Library, LibraryError, ReadProgress, TourPrint};
use serde::Serialize;
use uuid::Uuid;

pub use self::find::{Hit, local_of, zone};
use self::notes::Notes;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::faces::Faces;

const NOTHING_YET: ReadProgress = ReadProgress { done: 0, total: 0 };

const PENDING: &str = "photos-pending.json";

type Code = &'static str;

/// Managed state: the library, of which there must be only one, the run, and what
/// has to do with the faces on its photos.
pub struct Photos {
    library: Result<Library, Code>,
    pub faces: Faces,
    data_dir: PathBuf,
    notes: Notes,
    /// Never held for long: the window takes it when it closes.
    run: Mutex<Option<Run>>,
    /// How many are tidying or remove a folder just now; changes only under `run`.
    /// The reading of no folder begins meanwhile.
    tidying: AtomicUsize,
    tidied: Condvar,
    /// Held by a run that reads: a new one waits for the end of a stopped one.
    turn: Mutex<()>,
    /// What the last search read. Held only to take it out or put it in.
    found: Mutex<Option<Arc<find::All>>>,
    /// The contents of photos of tours and flights that were read to compare them with
    /// those of the folders. Held as `found`.
    own_prints: Mutex<HashMap<Uuid, TourPrint>>,
}

struct Run {
    owner: Option<Uuid>,
    /// Tells it from other runs.
    id: Arc<()>,
    open: VecDeque<Uuid>,
    /// Those that the user asked for; the others are looked at by themselves.
    by_hand: HashSet<Uuid>,
    now: Option<Now>,
}

/// The folder that is being read.
struct Now {
    folder: Uuid,
    /// Its own: the run goes on when a folder is moved or removed.
    stop: Arc<AtomicBool>,
    progress: ReadProgress,
}

/// What the run does next.
struct Next {
    folder: Uuid,
    stop: Arc<AtomicBool>,
    /// Asked for by the user: also what was broken is tried again.
    by_hand: bool,
}

/// While it lives, the reading of no folder begins.
pub struct Tidying<'a>(&'a Photos);

impl Drop for Tidying<'_> {
    fn drop(&mut self) {
        let _run = self.0.run();
        self.0.tidying.fetch_sub(1, Ordering::SeqCst);
        self.0.tidied.notify_all();
    }
}

/// A run that has the thread it needs.
struct Started {
    owner: Option<Uuid>,
    id: Arc<()>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct FolderView {
    id: Uuid,
    path: String,
    photos: usize,
    missing: usize,
    left_out: LeftOutView,
    read_at_ms: Option<i64>,
    /// Not connected when it was last read.
    away: bool,
    /// Also while it waits for its turn. `total` 0: not known yet.
    reading: Option<Reading>,
}

#[derive(Debug, PartialEq, Serialize)]
struct LeftOutView {
    videos: usize,
    raw: usize,
    links: usize,
    unreadable: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
struct Reading {
    done: usize,
    total: usize,
}

impl From<ReadProgress> for Reading {
    fn from(ReadProgress { done, total }: ReadProgress) -> Self {
        Reading { done, total }
    }
}

impl FolderView {
    fn new(folder: Folder, reading: Option<Reading>) -> Self {
        let LeftOut {
            videos,
            raw,
            links,
            unreadable,
        } = folder.left_out;
        FolderView {
            id: folder.id,
            path: folder.path.to_string_lossy().into_owned(),
            photos: folder.photos,
            missing: folder.missing,
            left_out: LeftOutView {
                videos,
                raw,
                links,
                unreadable,
            },
            read_at_ms: folder.read_at_ms,
            away: folder.state == FolderState::Away,
            reading,
        }
    }
}

impl Run {
    fn is_now(&self, folder: Uuid) -> bool {
        self.now.as_ref().is_some_and(|now| now.folder == folder)
    }

    fn progress(&self, folder: Uuid) -> Option<Reading> {
        match &self.now {
            Some(now) if now.folder == folder => Some(now.progress.into()),
            _ => self.open.contains(&folder).then(|| NOTHING_YET.into()),
        }
    }

    /// Takes the folder out, whether it is read or waits; `false`: it did neither.
    fn drop_folder(&mut self, folder: Uuid) -> bool {
        if let Some(now) = self.now.take_if(|now| now.folder == folder) {
            now.stop.store(true, Ordering::SeqCst);
            return true;
        }
        let before = self.open.len();
        self.open.retain(|open| *open != folder);
        self.open.len() < before
    }
}

/// A folder that can be opened, outside of Base's own data.
fn check_folder(path: &Path, data_dir: &Path) -> CommandResult<()> {
    if let Err(e) = fs::read_dir(path) {
        return Err(match e.kind() {
            ErrorKind::NotFound | ErrorKind::NotADirectory => LibraryError::NoFolder.into(),
            _ => CommandError::new("folder_unreadable", "the folder cannot be read"),
        });
    }
    let real = |path| fs::canonicalize(path).ok();
    match real(path).zip(real(data_dir)) {
        Some((path, data)) if path.starts_with(&data) => Err(CommandError::new(
            "in_data_folder",
            "the folder is in the data of Base",
        )),
        _ => Ok(()),
    }
}

impl Photos {
    pub fn open(data_dir: &Path) -> Photos {
        Photos::open_with(data_dir, Faces::at(data_dir))
    }

    /// The self-test has faces of its own.
    pub fn open_with(data_dir: &Path, faces: Faces) -> Photos {
        let library = Library::open(data_dir).map_err(|e| {
            eprintln!("error: the photo folders cannot be opened: {e}");
            match CommandError::from(e).code {
                code @ ("library_broken" | "library_newer") => code,
                // The file may be all right: nobody should throw it away.
                _ => "library_unavailable",
            }
        });
        Photos {
            library,
            faces,
            data_dir: data_dir.to_owned(),
            notes: Notes::at(data_dir, PENDING),
            run: Mutex::default(),
            tidying: AtomicUsize::default(),
            tidied: Condvar::default(),
            turn: Mutex::default(),
            found: Mutex::default(),
            own_prints: Mutex::default(),
        }
    }

    pub fn library(&self) -> CommandResult<&Library> {
        let library = self.library.as_ref();
        library.map_err(|code| CommandError::new(code, "the photo folders cannot be opened"))
    }

    fn run(&self) -> MutexGuard<'_, Option<Run>> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    // --- the folders; the account must not change meanwhile ---

    fn folders(&self, scope: Scope) -> CommandResult<Vec<FolderView>> {
        let owner = owner_of(scope)?;
        let folders = self.library()?.folders(owner)?;
        let run = self.run();
        let run = run.as_ref().filter(|run| run.owner == owner);
        let view = |folder: Folder| {
            let reading = run.and_then(|run| run.progress(folder.id));
            FolderView::new(folder, reading)
        };
        Ok(folders.into_iter().map(view).collect())
    }

    pub fn count(&self, scope: Scope) -> CommandResult<usize> {
        let (folders, _) = self.library()?.counts(owner_of(scope)?)?;
        Ok(folders)
    }

    fn add(&self, scope: Scope, path: &Path) -> CommandResult<Uuid> {
        let (owner, library) = (owner_of(scope)?, self.library()?);
        check_folder(path, &self.data_dir)?;
        Ok(library.add_folder(owner, path)?)
    }

    /// `true`: it was to be read, and is no longer.
    fn move_to(&self, scope: Scope, folder: Uuid, path: &Path) -> CommandResult<bool> {
        let (owner, library) = (owner_of(scope)?, self.library()?);
        check_folder(path, &self.data_dir)?;
        library.move_folder(owner, folder, path)?;
        Ok(self.drop_folder(folder))
    }

    /// As [`Photos::move_to`]. Not while another folder is read or waits: photos
    /// that were moved there are not known there yet, and would lose their labels.
    fn remove(&self, scope: Scope, folder: Uuid) -> CommandResult<bool> {
        let (owner, library) = (owner_of(scope)?, self.library()?);
        let _tidying = self.tidying(owner, Some(folder))?;
        library.remove_folder(owner, folder)?;
        Ok(self.drop_folder(folder))
    }

    fn drop_folder(&self, folder: Uuid) -> bool {
        let mut run = self.run();
        run.as_mut().is_some_and(|run| run.drop_folder(folder))
    }

    /// Forgets the photos that are missing; returns how many. Not while a folder
    /// is read: what is missing may just turn up elsewhere.
    fn tidy(&self, scope: Scope) -> CommandResult<usize> {
        let (owner, library) = (owner_of(scope)?, self.library()?);
        let _tidying = self.tidying(owner, None)?;
        Ok(library.tidy(owner)?)
    }

    /// Fails with `library_reading` if a folder of the owner is read or waits,
    /// other than `but`.
    pub fn tidying(&self, owner: Option<Uuid>, but: Option<Uuid>) -> CommandResult<Tidying<'_>> {
        let run = self.run();
        let run = run.iter().filter(|run| run.owner == owner);
        let mut busy = run.flat_map(|run| {
            let now = run.now.as_ref().map(|now| &now.folder);
            now.into_iter().chain(&run.open)
        });
        if busy.any(|folder| Some(*folder) != but) {
            return Err(CommandError::new(
                "library_reading",
                "a folder is being read",
            ));
        }
        self.tidying.fetch_add(1, Ordering::SeqCst);
        Ok(Tidying(self))
    }

    /// What could not be read in a folder, for display only: names that are no text
    /// are not whole.
    fn unreadable(&self, scope: Scope, folder: Uuid) -> CommandResult<Vec<String>> {
        let files = self.library()?.unreadable(owner_of(scope)?, folder)?;
        let text = |file: PathBuf| file.to_string_lossy().into_owned();
        Ok(files.into_iter().map(text).collect())
    }

    /// How many photos [`Photos::tidy`] would forget now.
    fn tidy_count(&self, scope: Scope) -> CommandResult<usize> {
        Ok(self.library()?.tidy_count(owner_of(scope)?)?)
    }

    // --- the run ---

    /// Notes that this folder, or all, are to be read. A single one is next.
    /// `None` if there is nothing to do, or a run that does it as well.
    fn begin(&self, scope: Scope, folder: Option<Uuid>) -> CommandResult<Option<Started>> {
        self.begin_so(scope, folder, true)
    }

    fn begin_so(
        &self,
        scope: Scope,
        folder: Option<Uuid>,
        by_hand: bool,
    ) -> CommandResult<Option<Started>> {
        let owner = owner_of(scope)?;
        let known = self.library()?.folders(owner)?;
        let mut wanted: Vec<Uuid> = known.into_iter().map(|folder| folder.id).collect();
        if let Some(folder) = folder {
            wanted.retain(|id| *id == folder);
            if wanted.is_empty() {
                return Err(LibraryError::NotFound.into());
            }
        }
        let mut guard = self.run();
        if let Some(run) = guard.as_mut().filter(|run| run.owner == owner) {
            wanted.retain(|id| !run.is_now(*id));
            if by_hand {
                run.by_hand.extend(&wanted);
            }
            match folder {
                Some(_) => {
                    run.open.retain(|id| !wanted.contains(id));
                    wanted.into_iter().for_each(|id| run.open.push_front(id));
                }
                None => {
                    wanted.retain(|id| !run.open.contains(id));
                    run.open.extend(wanted);
                }
            }
            return Ok(None);
        }
        stop_run(guard.take());
        if wanted.is_empty() {
            return Ok(None);
        }
        let id = Arc::new(());
        *guard = Some(Run {
            owner,
            id: Arc::clone(&id),
            by_hand: wanted.iter().copied().filter(|_| by_hand).collect(),
            open: wanted.into(),
            now: None,
        });
        Ok(Some(Started { owner, id }))
    }

    /// Stops the run, whosever it is; waits for nothing. Returns the folders that
    /// were being read or waited.
    pub fn stop(&self) -> Vec<Uuid> {
        stop_run(self.run().take())
    }

    /// As [`Photos::stop`], but only this run.
    fn end(&self, started: &Started) -> Vec<Uuid> {
        let is_it = |run: &mut Run| Arc::ptr_eq(&run.id, &started.id);
        stop_run(self.run().take_if(is_it))
    }

    /// As [`Photos::begin`] for all, when Base starts or an account opens.
    fn begin_by_itself(&self, scope: Scope) -> CommandResult<Option<Started>> {
        self.begin_so(scope, None, false)
    }

    /// The next folder with its flag to stop, once nobody tidies. `None`: the run
    /// is over, from now on; looking for one and ending are one step, so that none
    /// is lost that is added just then.
    fn next(&self, started: &Started) -> Option<Next> {
        let mut guard = self.run();
        while self.tidying.load(Ordering::SeqCst) > 0 {
            let waited = self.tidied.wait(guard);
            guard = waited.unwrap_or_else(PoisonError::into_inner);
        }
        let run = guard
            .as_mut()
            .filter(|run| Arc::ptr_eq(&run.id, &started.id))?;
        let Some(folder) = run.open.pop_front() else {
            *guard = None;
            return None;
        };
        let by_hand = run.by_hand.remove(&folder);
        let stop = Arc::new(AtomicBool::new(false));
        run.now = Some(Now {
            folder,
            stop: Arc::clone(&stop),
            progress: NOTHING_YET,
        });
        Some(Next {
            folder,
            stop,
            by_hand,
        })
    }

    /// Notes how far a folder is, and has it told, unless this reading is over for
    /// everybody else. One step: a stop comes before the event or after it.
    fn note(&self, stop: &Arc<AtomicBool>, progress: ReadProgress, tell: impl FnOnce()) {
        let mut run = self.run();
        let now = run.as_mut().and_then(|run| run.now.as_mut());
        if let Some(now) = now.filter(|now| Arc::ptr_eq(&now.stop, stop)) {
            now.progress = progress;
            tell();
        }
    }

    /// The folder was read; told as in [`Photos::note`].
    fn over(&self, stop: &Arc<AtomicBool>, tell: impl FnOnce()) {
        let mut run = self.run();
        let now = run.as_mut().map(|run| &mut run.now);
        let over = now.and_then(|now| now.take_if(|now| Arc::ptr_eq(&now.stop, stop)));
        if over.is_some() {
            tell();
        }
    }
}

fn stop_run(run: Option<Run>) -> Vec<Uuid> {
    let Some(run) = run else {
        return Vec::new();
    };
    let now = run.now.map(|now| {
        now.stop.store(true, Ordering::SeqCst);
        now.folder
    });
    now.into_iter().chain(run.open).collect()
}
