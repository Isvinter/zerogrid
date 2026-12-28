//! The work of a run. It knows nothing of the window: whoever runs it is told
//! how far it is.

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use photo_library::{Library, LibraryError, ReadProgress};
use serde::Serialize;
use uuid::Uuid;

use super::{Code, Photos, Started};
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::CommandError;

/// At most so often it is told how far a folder is, but for its begin and end.
const TELL_EVERY: Duration = Duration::from_millis(500);

/// What the page hears of a folder.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum Told {
    /// `total` 0: not known yet, or nothing is new.
    Reading {
        folder: Uuid,
        done: usize,
        total: usize,
    },
    Over {
        folder: Uuid,
        /// Always `true`.
        over: bool,
        /// Why it could not be read to the end, if that is a fault. A folder
        /// that is not connected is none.
        #[serde(skip_serializing_if = "Option::is_none")]
        problem: Option<Code>,
    },
}

impl Told {
    pub fn over(folder: Uuid, problem: Option<Code>) -> Told {
        Told::Over {
            folder,
            over: true,
            problem,
        }
    }
}

pub struct Work<'a> {
    pub photos: &'a Photos,
    pub accounts: &'a Accounts,
    pub started: &'a Started,
    pub tell: &'a (dyn Fn(Told) + Sync),
}

/// Ends a run that panics, or that another account ended.
struct End<'a>(&'a Work<'a>);

impl Drop for End<'_> {
    fn drop(&mut self) {
        for folder in self.0.photos.end(self.0.started) {
            self.0.tell_open(Told::over(folder, Some("unknown")));
        }
    }
}

/// Reads the folders of the run one after the other.
pub fn run(work: &Work) {
    let _end = End(work);
    let Ok(library) = &work.photos.library else {
        return;
    };
    let _turn = work.photos.turn();
    let skip = [work.photos.data_dir.clone()];
    while work.is_open()
        && let Some((folder, stop)) = work.photos.next(work.started)
    {
        work.read(library, folder, &skip, &stop);
    }
}

impl Work<'_> {
    fn is_open(&self) -> bool {
        owner_of(self.accounts.scope()).is_ok_and(|owner| owner == self.started.owner)
    }

    /// Another account hears nothing of the run.
    fn tell_open(&self, told: Told) {
        if self.is_open() {
            (self.tell)(told);
        }
    }

    fn read(&self, library: &Library, folder: Uuid, skip: &[PathBuf], stop: &Arc<AtomicBool>) {
        let last = Mutex::new(Instant::now());
        let tell = |ReadProgress { done, total }| {
            self.tell_open(Told::Reading {
                folder,
                done,
                total,
            });
        };
        tell(super::NOTHING_YET);
        let progress = |progress| {
            if !self.photos.note(stop, progress) {
                return;
            }
            let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
            if last.elapsed() >= TELL_EVERY {
                *last = Instant::now();
                drop(last);
                tell(progress);
            }
        };
        let read = library.read_folder(self.started.owner, folder, skip, stop, &progress);
        let problem = match read {
            // Moved or removed meanwhile: whoever did that knows.
            Ok(_) | Err(LibraryError::Moved | LibraryError::NotFound) => None,
            Err(e) => {
                eprintln!("error: a photo folder cannot be read to the end: {e}");
                Some(CommandError::from(e).code)
            }
        };
        if self.photos.over(stop) {
            self.tell_open(Told::over(folder, problem));
        }
    }
}
