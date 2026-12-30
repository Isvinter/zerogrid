//! The work of a run. It knows nothing of the window: whoever runs it is told
//! how far it is.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_app::App;
use core_book::{
    BookError, DESCRIBE_VERSION, Describer, Description, ModelError, copy_for_book, for_model,
};
use core_storage::PhotoLabel;
use photo_library::print_of;
use uuid::Uuid;

use super::handover::{Files, Twins};
use super::{Next, PhotoLabels, Progress, Started, Target, folders};
use crate::account::Accounts;
use crate::books::{Books, owner_of};
use crate::error::{CommandError, CommandResult};
use crate::library::Photos;
use crate::pictures;

/// At most so often it is told how far the run is, but for the end, for when it
/// begins or stops to wait, and before a request: that can take long.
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
    pub photos: &'a Photos,
    pub labels: &'a PhotoLabels,
    pub started: &'a Started,
    pub tell: &'a dyn Fn(Progress),
    /// Called when a photo was prepared, before that counts.
    #[cfg(test)]
    pub prepared: &'a dyn Fn(),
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
            work.tell_open(work.labels.end(work.started, Some(code)));
            return opened(Err(code));
        }
    };
    opened(Ok(()));
    let go_on = || work.go_on().is_ok();
    let twins = Twins::of(
        work.app,
        work.accounts,
        work.photos,
        work.started.owner,
        &go_on,
    );
    hand_over(&twins);
    let turn = work.labels.turn();
    let halted = work.label_all(&twins, &*describer);
    let problem = match halted {
        Ok(()) | Err(Halt::Stopped) => None,
        Err(Halt::Problem(code)) => Some(code),
    };
    work.tell_open(work.labels.end(work.started, problem));
    drop(turn);
    hand_over(&twins);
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

    /// Until no book or calendar is made and no text written, nor one a short while
    /// ago.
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

    fn label_all(&self, twins: &Twins, describer: &dyn Describer) -> Result<(), Halt> {
        self.tell_open(self.labels.progress(self.started));
        let mut told = Instant::now();
        // Whether more was done since than was told.
        let mut held = false;
        let mut failures = 0;
        // Of the last photo that could not be prepared, if none could since.
        let mut problem = None;
        // Why photos were left out, if a folder went.
        let mut away = None;
        loop {
            self.go_on()?;
            let busy = self.books.is_busy();
            let photo = match self.labels.next(self.started, busy, problem.or(away)) {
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
            let mut wanted = self.wants_label(twins, photo)?;
            if wanted {
                match twins.take_over(photo) {
                    Ok(taken) => wanted = !taken,
                    Err(e) => {
                        twins.complain(&e);
                    }
                }
            }
            let began = Instant::now();
            let prepared = match wanted {
                true => self.prepared(twins, photo),
                false => Ok(None),
            };
            let prepared_in = began.elapsed();
            match prepared {
                Ok(Some(jpeg)) => {
                    (failures, problem) = (0, None);
                    self.leave_out_twin(twins, photo);
                    self.label(twins, photo, &jpeg, prepared_in, describer, &mut held)?;
                }
                Ok(None) => {
                    if wanted && self.leave_out_gone(twins, photo) {
                        away = Some("folder_away");
                        continue;
                    }
                }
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
            held = told.elapsed() < TELL_EVERY;
            if !held {
                self.tell_open(progress);
                told = Instant::now();
            }
        }
    }

    /// What the model says of a tour photo now holds for the same one in a folder,
    /// which may not have been known when the run began.
    fn leave_out_twin(&self, twins: &Twins, photo: Target) {
        if matches!(photo, Target::Folder(_)) {
            return;
        }
        match twins.in_folder(photo) {
            Ok(Some(twin)) => self.labels.leave_out(self.started, Target::Folder(twin)),
            Ok(None) => {}
            Err(e) => {
                twins.complain(&e);
            }
        }
    }

    /// Whether the photo was not prepared because its folder went. Then all are
    /// taken out of the run that are in no other folder, this one too.
    fn leave_out_gone(&self, twins: &Twins, photo: Target) -> bool {
        let Target::Folder(id) = photo else {
            return false;
        };
        let left = || -> CommandResult<Option<HashSet<Uuid>>> {
            if !twins.is_folder_gone(id)? {
                return Ok(None);
            }
            let library = self.photos.library()?;
            let left = folders::open(self.app, library, self.started.owner)?;
            Ok(Some(left.into_iter().map(|photo| photo.id).collect()))
        };
        match left() {
            Ok(Some(left)) => {
                self.labels.keep_in_folders(self.started, photo, &left);
                true
            }
            Ok(None) => false,
            Err(e) => {
                twins.complain(&e);
                false
            }
        }
    }

    /// `false`: the photo is gone, or has got its label meanwhile.
    fn wants_label(&self, twins: &Twins, photo: Target) -> Result<bool, Halt> {
        twins.lacks_label(photo).map_err(|e| {
            eprintln!("error: a label cannot be read: {}", e.code);
            Halt::Problem(e.code)
        })
    }

    /// The photo as the model gets it; `None` if it is gone or cannot be read,
    /// an error if the computer is to blame.
    fn prepared(&self, twins: &Twins, photo: Target) -> Result<Option<Vec<u8>>, BookError> {
        let Some(file) = twins.file(photo) else {
            return Ok(None);
        };
        let small = small(self.app, &file);
        #[cfg(test)]
        (self.prepared)();
        match small {
            // In a folder it may have become another photo meanwhile.
            Ok(jpeg) => Ok((twins.file(photo) == Some(file)).then_some(jpeg)),
            Err(BookError::Picture(_)) => Ok(None),
            // The disk of a folder may go at any time.
            Err(_) if matches!(photo, Target::Folder(_)) && print_of(&file).is_err() => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Stores what the model says of a photo, if that is any good. `held`: how
    /// far the run is has yet to be told. `prepared_in`: how long that took.
    fn label(
        &self,
        twins: &Twins,
        photo: Target,
        jpeg: &[u8],
        prepared_in: Duration,
        describer: &dyn Describer,
        held: &mut bool,
    ) -> Result<(), Halt> {
        // A book may have been started while the photo was prepared.
        self.wait_for_books()?;
        // Meanwhile it may have gone, or got its label from the run before.
        if !self.wants_label(twins, photo)? {
            return Ok(());
        }
        if std::mem::take(held) {
            self.tell_open(self.labels.progress(self.started));
        }
        let asked = Instant::now();
        let said = match describer.describe(jpeg) {
            Ok(description) => label_of(description, describer.model()),
            // The next run tries again, after the others.
            Err(ModelError::Answer(_)) => {
                self.labels.failed(photo);
                return Ok(());
            }
            Err(ModelError::Gone(_)) => return Err(Halt::Problem("model_gone")),
        };
        self.labels.took(prepared_in + asked.elapsed());
        {
            // Another account may have been opened meanwhile, or is just now.
            let _job = self.accounts.job();
            self.go_on()?;
            // Nor is a label replaced that came from elsewhere.
            if !self.wants_label(twins, photo)? {
                return Ok(());
            }
            // If the photo is gone, nothing is stored, and that is all right.
            twins.store(photo, &said).map_err(|e| {
                eprintln!("error: a label cannot be stored: {}", e.code);
                Halt::Problem(e.code)
            })?;
        }
        // At once: the photo may be deleted before the run is over.
        if let Err(e) = twins.share(photo, &said) {
            twins.complain(&e);
        }
        Ok(())
    }
}

/// The run does its own work also if this fails.
fn hand_over(twins: &Twins) {
    if let Err(e) = twins.hand_over(Files::Known) {
        twins.complain(&e);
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
