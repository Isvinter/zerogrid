//! What is being made, a book, a calendar or a review: only one at a time, whosever it
//! is, for all need the same model and most of the processors. With what their runs
//! have in common.

use std::io;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use core_book::{BookError, Halt, Progress, Stage, Unread, Why};
use serde::Serialize;
use uuid::Uuid;

use crate::error::{CommandError, CommandResult};

/// The stages at the begin and at the end of a run.
pub const PHOTOS: &str = "photos";
pub const PAGES: &str = "pages";
/// In bytes: what the copies of a calendar or a review can take until those it does not
/// need are removed.
const ROOM: u64 = 1_500_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Book,
    Calendar,
    Review,
}

/// How far a run is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Step {
    pub stage: &'static str,
    pub done: usize,
    /// 0: not known yet.
    pub total: usize,
}

struct Running {
    what: What,
    id: Uuid,
    owner: Option<Uuid>,
    stop: Arc<AtomicBool>,
    step: Step,
}

/// The one place for what is being made.
#[derive(Default)]
pub struct Making(Mutex<Option<Running>>);

/// Nothing is being made, and nobody else can begin while this lives.
pub struct Free<'a>(MutexGuard<'a, Option<Running>>);

impl Free<'_> {
    /// From now on until [`Making::end`] it counts as being made. Returns the flag
    /// that stops it.
    pub fn begin(mut self, what: What, id: Uuid, owner: Option<Uuid>) -> Arc<AtomicBool> {
        let stop = Arc::new(AtomicBool::new(false));
        *self.0 = Some(Running {
            what,
            id,
            owner,
            stop: Arc::clone(&stop),
            step: Step {
                stage: PHOTOS,
                done: 0,
                total: 0,
            },
        });
        stop
    }
}

/// Of all: the page need not know which of them it is.
pub fn busy() -> CommandError {
    let message = "a book, a calendar or a review is being made";
    CommandError::new("book_busy", message)
}

/// How many bytes are free at a place.
pub type FreeSpace<'a> = &'a dyn Fn(&Path) -> io::Result<u64>;

/// Whether there may not be enough for the copies that are not made yet; `has`: the bytes
/// of those that are. If nobody knows, the disk will say so.
pub fn is_short_of_room(data_dir: &Path, has: u64, free: FreeSpace) -> bool {
    free(data_dir).is_ok_and(|free| free < ROOM.saturating_sub(has))
}

/// The bytes of the copies a run has made by now.
pub fn copied(folder: &Path) -> u64 {
    let copies = std::fs::read_dir(folder.join(core_book::PHOTOS));
    let copies = copies.into_iter().flatten();
    let sizes = copies.filter_map(|file| Some(file.ok()?.metadata().ok()?.len()));
    sizes.sum()
}

impl Making {
    fn running(&self) -> MutexGuard<'_, Option<Running>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn is_busy(&self) -> bool {
        self.running().is_some()
    }

    /// Whether it is this one that is being made.
    pub fn is_making(&self, id: Uuid) -> bool {
        self.running().as_ref().is_some_and(|run| run.id == id)
    }

    /// Fails with `book_busy` if something is being made.
    pub fn free(&self) -> CommandResult<Free<'_>> {
        let running = self.running();
        match running.is_some() {
            true => Err(busy()),
            false => Ok(Free(running)),
        }
    }

    /// Its thread is over.
    pub fn end(&self) {
        *self.running() = None;
    }

    /// Stops what is being made, whosever it is; does not wait.
    pub fn stop(&self) {
        if let Some(running) = self.running().as_ref() {
            running.stop.store(true, Ordering::SeqCst);
        }
    }

    /// As [`Making::stop`], if it is such a thing of this owner.
    pub fn cancel(&self, what: What, owner: Option<Uuid>) {
        let running = self.running();
        let mut running = running.iter();
        if let Some(running) = running.find(|run| run.what == what && run.owner == owner) {
            running.stop.store(true, Ordering::SeqCst);
        }
    }

    /// Notes how far it is; returns which one that is.
    pub fn note(&self, step: Step) -> Option<Uuid> {
        let mut running = self.running();
        let running = running.as_mut()?;
        running.step = step;
        Some(running.id)
    }

    /// Which such thing of this owner is being made, and how far it is.
    pub fn of(&self, what: What, owner: Option<Uuid>) -> Option<(Uuid, Step)> {
        let running = self.running();
        let mut running = running.iter();
        let running = running.find(|run| run.what == what && run.owner == owner)?;
        Some((running.id, running.step))
    }
}

/// A code: `finished`, or why it is not.
pub fn code_of(stage: Progress) -> &'static str {
    match stage {
        Progress::Finished => "finished",
        Progress::Unfinished(Why::Stopped) => "stopped",
        Progress::Unfinished(Why::ModelGone) => "model_gone",
        Progress::Unfinished(Why::Failed) => "failed",
    }
}

/// A code: why it cannot be read.
pub fn code_of_unread(why: Unread) -> &'static str {
    match why {
        Unread::Damaged => "damaged",
        Unread::Newer => "newer",
    }
}

pub fn name_of(stage: Stage) -> &'static str {
    match stage {
        Stage::Photos => PHOTOS,
        Stage::Judge => "judge",
        Stage::Captions => "captions",
        Stage::Texts => "texts",
    }
}

/// Why nothing was made yet, with words for the user.
pub struct Halted {
    pub why: Why,
    pub remarks: Vec<String>,
}

pub const STOPPED: Halted = Halted {
    why: Why::Stopped,
    remarks: Vec::new(),
};

pub const NOT_WRITTEN: &str = "Lesen oder Schreiben ist gescheitert. Vielleicht ist kein Platz \
                               mehr auf der Festplatte, oder das Programm ffmpeg fehlt.";
pub const NOTHING_FOR_BOOK: &str =
    "Für ein Buch ist nichts da: kein Foto, keine Strecke, keine Notiz.";

impl Halted {
    pub fn failed(remark: &str) -> Halted {
        Halted {
            why: Why::Failed,
            remarks: vec![remark.to_owned()],
        }
    }

    pub fn gone(remark: String) -> Halted {
        Halted {
            why: Why::ModelGone,
            remarks: vec![remark],
        }
    }

    /// What is stored of it. Whatever happened after a stop, such as photos that
    /// went with their account, is not told: the user goes on or not.
    pub fn told(self, is_stopped: bool) -> (Progress, Vec<String>) {
        let Halted { why, remarks } = if is_stopped { STOPPED } else { self };
        (Progress::Unfinished(why), remarks)
    }
}

impl From<BookError> for Halted {
    fn from(error: BookError) -> Self {
        Halted::failed(match error {
            BookError::NoContent(_) => NOTHING_FOR_BOOK,
            BookError::Flight(_) => "Ein Flug kann nicht in ein Buch.",
            BookError::Folder(_) | BookError::Tour(_) => {
                "Eine Tour lässt sich nicht lesen. Vielleicht ist sie gelöscht."
            }
            BookError::Picture(_) => "Ein Foto lässt sich nicht vorbereiten.",
            BookError::Typeset(_) => "Die Seiten lassen sich nicht setzen.",
            BookError::Io(why) => {
                eprintln!("error: a book, a calendar or a review cannot be made: {why}");
                NOT_WRITTEN
            }
        })
    }
}

impl From<Halt> for Halted {
    fn from(halt: Halt) -> Self {
        match halt {
            Halt::Stopped => STOPPED,
            Halt::Gone => Halted::gone("Das Modell antwortet nicht mehr.".to_owned()),
            Halt::Failed(error) => error.into(),
        }
    }
}
