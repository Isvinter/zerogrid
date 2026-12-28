//! The work of a run. It knows nothing of the window: whoever runs it is told
//! how far it is.

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_app::App;
use core_book::{
    BookError, DESCRIBE_VERSION, Describer, Description, ModelError, copy_for_book, for_model,
};
use core_storage::PhotoLabel;
use uuid::Uuid;

use super::{Next, PhotoLabels, Progress, Started};
use crate::account::Accounts;
use crate::books::{Books, owner_of};
use crate::error::CommandError;
use crate::pictures;

/// At most so often it is told how far the run is, but for the end and for
/// when it begins or stops to wait.
const TELL_EVERY: Duration = Duration::from_millis(500);
/// How often a run that waits for a book looks whether it may go on.
const POLL: Duration = Duration::from_millis(200);
/// So many photos in a row that this computer cannot prepare, through no fault
/// of theirs, end the run.
const MOST_FAILURES: usize = 3;

type Code = &'static str;
pub type Opened = Result<Box<dyn Describer>, Code>;

pub struct Work<'a> {
    pub app: &'a App,
    pub accounts: &'a Accounts,
    pub books: &'a Books,
    pub labels: &'a PhotoLabels,
    pub started: &'a Started,
    pub tell: &'a dyn Fn(Progress),
}

/// Why the run does not go on.
enum Halt {
    /// Stopped, or another account is open.
    Stopped,
    Problem(Code),
}

/// Ends a run that panics.
struct End<'a>(&'a Work<'a>);

impl Drop for End<'_> {
    fn drop(&mut self) {
        self.0
            .tell_open(self.0.labels.end(self.0.started, Some("unknown")));
    }
}

/// Labels the photos of the run one after the other. `opened` hears whether
/// there is a model for it, before the first one.
pub fn run(work: &Work, open: impl FnOnce() -> Opened, opened: impl FnOnce(Result<(), Code>)) {
    let _end = End(work);
    let describer = match open() {
        Ok(describer) => describer,
        Err(code) => {
            work.tell_open(work.labels.refuse(work.started, code));
            return opened(Err(code));
        }
    };
    opened(Ok(()));
    let _turn = work.labels.turn();
    let halted = work.label_all(&*describer);
    let problem = match halted {
        Ok(()) | Err(Halt::Stopped) => None,
        Err(Halt::Problem(code)) => Some(code),
    };
    work.tell_open(work.labels.end(work.started, problem));
}

impl Work<'_> {
    fn is_open(&self) -> bool {
        owner_of(self.accounts.scope()).is_ok_and(|owner| owner == self.started.owner)
    }

    fn go_on(&self) -> Result<(), Halt> {
        match self.started.stop.load(Ordering::SeqCst) || !self.is_open() {
            true => Err(Halt::Stopped),
            false => Ok(()),
        }
    }

    /// Until no book is made and no text written.
    fn wait_for_books(&self) -> Result<(), Halt> {
        self.go_on()?;
        while self.books.is_busy() {
            self.tell_open(self.labels.set_waiting(self.started, true));
            std::thread::sleep(POLL);
            self.go_on()?;
        }
        self.tell_open(self.labels.set_waiting(self.started, false));
        Ok(())
    }

    /// Another account hears nothing of the run.
    fn tell_open(&self, progress: Option<Progress>) {
        if let Some(progress) = progress.filter(|_| self.is_open()) {
            (self.tell)(progress);
        }
    }

    fn label_all(&self, describer: &dyn Describer) -> Result<(), Halt> {
        self.tell_open(self.labels.progress(self.started));
        let mut told = Instant::now();
        let mut failures = 0;
        // Of the last photo that could not be prepared, if none could since.
        let mut problem = None;
        loop {
            self.go_on()?;
            let busy = self.books.is_busy();
            let photo = match self.labels.next(self.started, busy, problem) {
                Next::Photo(photo) => photo,
                Next::Wait => {
                    self.wait_for_books()?;
                    continue;
                }
                Next::Over(progress) => {
                    self.tell_open(Some(progress));
                    return Ok(());
                }
                Next::Stopped => return Err(Halt::Stopped),
            };
            match self.prepared(photo) {
                Ok(Some(jpeg)) => {
                    (failures, problem) = (0, None);
                    self.label(photo, &jpeg, describer)?;
                }
                Ok(None) => {}
                Err(error) => {
                    failures += 1;
                    self.labels.failed(photo);
                    eprintln!("error: a photo cannot be prepared for the model: {error}");
                    let code = CommandError::photo(error).code;
                    if failures == MOST_FAILURES {
                        return Err(Halt::Problem(code));
                    }
                    problem = Some(code);
                }
            }
            let progress = self.labels.done(self.started);
            if told.elapsed() >= TELL_EVERY {
                self.tell_open(progress);
                told = Instant::now();
            }
        }
    }

    /// The photo as the model gets it; `None` if it is gone or cannot be read,
    /// an error if the computer is to blame.
    fn prepared(&self, photo: Uuid) -> Result<Option<Vec<u8>>, BookError> {
        let Some(file) = self.app.photo_file(photo) else {
            return Ok(None);
        };
        match small(self.app, &file) {
            Ok(jpeg) => Ok(Some(jpeg)),
            Err(BookError::Picture(_)) => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Stores what the model says of a photo, if that is any good.
    fn label(&self, photo: Uuid, jpeg: &[u8], describer: &dyn Describer) -> Result<(), Halt> {
        // A book may have been started while the photo was prepared.
        self.wait_for_books()?;
        // Meanwhile it may have gone, or got its label from the run before.
        if !matches!(self.app.photo_label(photo), Ok(None)) {
            return Ok(());
        }
        let said = match describer.describe(jpeg) {
            Ok(description) => label_of(description, describer.model()),
            // The next run tries again.
            Err(ModelError::Answer(_)) => return Ok(()),
            Err(ModelError::Gone(_)) => return Err(Halt::Problem("model_gone")),
        };
        // Another account may have been opened meanwhile, or is just now.
        let _job = self.accounts.job();
        self.go_on()?;
        // If the photo is gone, nothing is stored, and that is all right.
        let stored = self.app.set_photo_label(photo, &said);
        stored.map_err(|e| {
            eprintln!("error: a label cannot be stored: {e}");
            Halt::Problem(CommandError::from(e).code)
        })?;
        Ok(())
    }
}

/// The small JPEG of a photo as books give it to a model. The copy on the way
/// there is gone afterwards.
fn small(app: &App, photo: &Path) -> Result<Vec<u8>, BookError> {
    let work = pictures::Work::new(app);
    std::fs::create_dir_all(work.path()).map_err(|e| BookError::Io(e.to_string()))?;
    let copy = work.path().join("photo.jpg");
    copy_for_book(photo, &copy)?;
    for_model(&copy)
}

pub fn label_of(description: Description, model: &str) -> PhotoLabel {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    let now_ms = now.unwrap_or_default().as_millis();
    PhotoLabel {
        kind: description.shows.as_str().to_owned(),
        people: description.people,
        words: description.words,
        sentence: description.sentence,
        model: model.to_owned(),
        version: DESCRIBE_VERSION,
        made_at_ms: i64::try_from(now_ms).unwrap_or_default(),
    }
}
