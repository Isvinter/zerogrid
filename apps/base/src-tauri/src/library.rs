//! The photo folders the user named, in Base: a run in the background reads
//! them one after the other, and they go with their account.
//!
//! There is one run at most, of one account. A stopped one is over at once for
//! everybody else, though it may be at its last photos for up to a minute;
//! nobody waits for that but the next run, in its own thread.
//!
//! If the database cannot be opened, Base starts all the same: whoever asks for
//! the photos hears why.

pub mod commands;
mod job;
#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_app::App;
use core_storage::Scope;
use photo_library::{Folder, FolderState, LeftOut, Library, LibraryError, ReadProgress};
use serde::Serialize;
use uuid::Uuid;

use crate::books::{owner_of, write_whole};
use crate::error::{CommandError, CommandResult};

/// Accounts that were removed from this device, but whose folders may still be
/// there.
const REMOVED: &str = "photos-removed.json";
const NOTHING_YET: ReadProgress = ReadProgress { done: 0, total: 0 };

type Code = &'static str;

/// Managed state: the library, of which there must be only one, and the run.
pub struct Photos {
    library: Result<Library, Code>,
    data_dir: PathBuf,
    run: Mutex<Option<Run>>,
    /// Held by a run that reads: a new one waits for the end of a stopped one.
    turn: Mutex<()>,
}

struct Run {
    owner: Option<Uuid>,
    /// Tells it from other runs.
    id: Arc<()>,
    open: VecDeque<Uuid>,
    now: Option<Now>,
}

/// The folder that is being read.
struct Now {
    folder: Uuid,
    /// Its own: the run goes on when a folder is moved or removed.
    stop: Arc<AtomicBool>,
    progress: ReadProgress,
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
        let library = Library::open(data_dir).map_err(|e| {
            eprintln!("error: the photo folders cannot be opened: {e}");
            match e {
                LibraryError::SchemaTooNew { .. } => "library_newer",
                _ => "library_broken",
            }
        });
        Photos {
            library,
            data_dir: data_dir.to_owned(),
            run: Mutex::default(),
            turn: Mutex::default(),
        }
    }

    fn library(&self) -> CommandResult<&Library> {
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

    /// As [`Photos::move_to`].
    fn remove(&self, scope: Scope, folder: Uuid) -> CommandResult<bool> {
        self.library()?.remove_folder(owner_of(scope)?, folder)?;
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
        // Held until it is done, so that no reading begins.
        let run = self.run();
        let is_busy = |run: &Run| run.owner == owner && (run.now.is_some() || !run.open.is_empty());
        if run.as_ref().is_some_and(is_busy) {
            return Err(CommandError::new(
                "library_reading",
                "a folder is being read",
            ));
        }
        Ok(library.tidy(owner)?)
    }

    // --- the run ---

    /// Notes that this folder, or all, are to be read. A single one is next.
    /// `None` if there is nothing to do, or a run that does it as well.
    fn begin(&self, scope: Scope, folder: Option<Uuid>) -> CommandResult<Option<Started>> {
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

    /// The next folder with its flag to stop. `None`: the run is over, from now
    /// on; looking for one and ending are one step, so that none is lost that is
    /// added just then.
    fn next(&self, started: &Started) -> Option<(Uuid, Arc<AtomicBool>)> {
        let mut guard = self.run();
        let run = guard
            .as_mut()
            .filter(|run| Arc::ptr_eq(&run.id, &started.id))?;
        let Some(folder) = run.open.pop_front() else {
            *guard = None;
            return None;
        };
        let stop = Arc::new(AtomicBool::new(false));
        run.now = Some(Now {
            folder,
            stop: Arc::clone(&stop),
            progress: NOTHING_YET,
        });
        Some((folder, stop))
    }

    /// `false`: this reading is over for everybody else.
    fn note(&self, stop: &Arc<AtomicBool>, progress: ReadProgress) -> bool {
        let mut run = self.run();
        let now = run.as_mut().and_then(|run| run.now.as_mut());
        let now = now.filter(|now| Arc::ptr_eq(&now.stop, stop));
        now.map(|now| now.progress = progress).is_some()
    }

    /// The folder was read; `false` as for [`Photos::note`].
    fn over(&self, stop: &Arc<AtomicBool>) -> bool {
        let mut run = self.run();
        let now = run.as_mut().map(|run| &mut run.now);
        now.and_then(|now| now.take_if(|now| Arc::ptr_eq(&now.stop, stop)))
            .is_some()
    }

    // --- the accounts ---

    /// The folders added without an account become those of the open one.
    pub fn claim(&self, scope: Scope) {
        if let (Scope::Owner(user), Ok(library)) = (scope, &self.library)
            && let Err(e) = library.claim(user)
        {
            // Tried again at the next start.
            eprintln!("error: photo folders without an account stay without one: {e}");
        }
    }

    /// Forgets the folders of an account that was removed from this device.
    pub fn forget(&self, user: Uuid) -> CommandResult<()> {
        let left = |e: CommandError| CommandError::new("library_left", e.message);
        let library = self.library().map_err(left)?;
        library.delete_of(user).map_err(|e| left(e.into()))?;
        self.note_removed(|users| users.retain(|other| *other != user));
        Ok(())
    }

    /// Notes that an account is about to be removed: should it end before
    /// [`Photos::forget`] is done, the next start does it.
    pub fn will_forget(&self, user: Uuid) {
        self.note_removed(|users| {
            if !users.contains(&user) {
                users.push(user);
            }
        });
    }

    /// Does what was left of a removal. An account that is still on this device
    /// was not removed after all.
    pub fn finish_removals(&self, app: &App) {
        let removed = self.removed();
        if removed.is_empty() {
            return;
        }
        let here = match app.accounts() {
            Ok(overview) => overview.accounts,
            Err(e) => return eprintln!("error: cannot read the accounts: {e}"),
        };
        for user in removed {
            if here.iter().any(|account| account.user_id == user) {
                self.note_removed(|users| users.retain(|other| *other != user));
            } else if let Err(e) = self.forget(user) {
                eprintln!(
                    "error: photo folders of a removed account are left: {}",
                    e.message
                );
            }
        }
    }

    fn removed(&self) -> Vec<Uuid> {
        let json = fs::read(self.data_dir.join(REMOVED)).unwrap_or_default();
        serde_json::from_slice(&json).unwrap_or_default()
    }

    fn note_removed(&self, change: impl FnOnce(&mut Vec<Uuid>)) {
        let before = self.removed();
        let mut users = before.clone();
        change(&mut users);
        if users == before {
            return;
        }
        let file = self.data_dir.join(REMOVED);
        let noted = match users.is_empty() {
            true => fs::remove_file(&file),
            false => serde_json::to_vec(&users)
                .map_err(Into::into)
                .and_then(|json| write_whole(&file, &json)),
        };
        if let Err(e) = noted {
            eprintln!("error: the removal of an account cannot be noted: {e}");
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
