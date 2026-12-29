//! The work of a run. It knows nothing of the window: whoever runs it is told
//! how far it is.

use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use photo_library::{Library, LibraryError, ReadEnd, ReadProgress};
use serde::Serialize;
use uuid::Uuid;

use super::{Code, Next, Photos, Started};
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::CommandError;

/// At most so often it is told how far a folder is, but for its begin and end, and
/// the first time it is known how many photos there are.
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
    /// Has it looked, in a thread of its own, which photos are in tours as well.
    pub read_tours: &'a (dyn Fn() + Sync),
    /// Must not wait for anything: a stop waits for it.
    pub tell: &'a (dyn Fn(Told) + Sync),
    /// Holds the reading up before each step.
    #[cfg(test)]
    pub hold: &'a (dyn Fn() + Sync),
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
    let mut any_read = false;
    while work.is_open()
        && let Some(next) = work.photos.next(work.started)
    {
        any_read |= work.read(library, &next, &skip);
    }
    if any_read {
        (work.read_tours)();
    }
}

impl Work<'_> {
    fn is_open(&self) -> bool {
        owner_of(self.accounts.scope()).is_ok_and(|owner| owner == self.started.owner)
    }

    fn hold(&self) {
        #[cfg(test)]
        (self.hold)();
    }

    /// Another account hears nothing of the run.
    fn tell_open(&self, told: Told) {
        if self.is_open() {
            (self.tell)(told);
        }
    }

    /// Whether the folder was read to the end.
    fn read(&self, library: &Library, next: &Next, skip: &[PathBuf]) -> bool {
        let (folder, stop) = (next.folder, &next.stop);
        // Before the first event, so that the next is not due at once, but for the
        // one that tells how many photos there are.
        let last = Mutex::new((Instant::now(), 0));
        let tell = |ReadProgress { done, total }| {
            self.tell_open(Told::Reading {
                folder,
                done,
                total,
            });
        };
        self.hold();
        let (photos, nothing) = (self.photos, super::NOTHING_YET);
        photos.note(stop, nothing, || tell(nothing));
        let progress = |progress| {
            self.hold();
            photos.note(stop, progress, || {
                let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
                let is_first = last.1 == 0 && progress.total > 0;
                if is_first || last.0.elapsed() >= TELL_EVERY {
                    *last = (Instant::now(), progress.total);
                    tell(progress);
                }
            });
        };
        let owner = self.started.owner;
        let read = match next.by_hand {
            true => library.read_folder(owner, folder, skip, stop, &progress),
            false => library.read_new(owner, folder, skip, stop, &progress),
        };
        let is_read = matches!(read, Ok(ReadEnd::Done));
        let problem = match read {
            // Moved or removed meanwhile: whoever did that knows.
            Ok(_) | Err(LibraryError::Moved | LibraryError::NotFound) => None,
            Err(e) => {
                eprintln!("error: a photo folder cannot be read to the end: {e}");
                Some(CommandError::from(e).code)
            }
        };
        photos.over(stop, || self.tell_open(Told::over(folder, problem)));
        is_read
    }
}
