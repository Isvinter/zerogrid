//! The work of a run. It knows nothing of the window: whoever runs it is told that
//! there is something to tell.
//!
//! What is searched is a content, not a file: it may be in tours, in folders or in
//! both. Which are left is asked of the library, so a run goes on where the last one
//! ended.

mod pass;

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use core_app::App;
use face_prints::{FaceFinder, ModelError};
use photo_library::{FolderState, Library};

use self::pass::{Noted, Shared};
use super::model::code_of;
use super::{Code, Faces, Started, VERSION};
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::CommandError;
use crate::library::Photos;

/// How often it is worked out anew who is who, while faces are found.
pub const RENEW_EVERY: Duration = Duration::from_secs(30);

type Print = [u8; 32];
pub type Opened = Result<Box<dyn FaceFinder>, ModelError>;

pub struct Work<'a> {
    pub app: &'a App,
    pub accounts: &'a Accounts,
    pub photos: &'a Photos,
    pub started: &'a Started,
    /// How many photos are searched side by side.
    pub threads: usize,
    /// Opens the model in this file, once a photo could be read.
    pub open: &'a (dyn Fn(&Path) -> Opened + Sync),
    /// The state is to be told. Must not wait for a run.
    pub tell: &'a (dyn Fn() + Sync),
    /// Has it worked out, in a thread of its own, who is who.
    pub renew: &'a (dyn Fn() + Sync),
    pub renew_every: Duration,
}

/// Why the run does not go on.
enum Halt {
    /// Stopped, or another account is open.
    Stopped,
    Problem(Code),
}

impl From<CommandError> for Halt {
    fn from(error: CommandError) -> Self {
        // The code alone.
        eprintln!("error: the search for faces ends: {}", error.code);
        Halt::Problem(error.code)
    }
}

impl From<photo_library::LibraryError> for Halt {
    fn from(error: photo_library::LibraryError) -> Self {
        CommandError::from(error).into()
    }
}

/// What is to be searched.
struct Plan {
    /// In the order of the library, the newest first; then those that failed before.
    open: Vec<Print>,
    /// Whether there is more in folders that are not connected.
    away: bool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Ends a run that panics.
struct Ended<'a>(&'a Work<'a>);

impl Drop for Ended<'_> {
    fn drop(&mut self) {
        let faces = &self.0.photos.faces;
        faces.end(self.0.started, Some("unknown"));
        self.0.tell_open(true);
    }
}

/// Searches all that was not searched yet.
pub fn run(work: &Work) {
    let _ended = Ended(work);
    let faces = &work.photos.faces;
    let _turn = faces.turn();
    work.tell_open(true);
    let problem = match work.search_all(faces) {
        Ok(()) | Err(Halt::Stopped) => None,
        Err(Halt::Problem(code)) => Some(code),
    };
    faces.end(work.started, problem);
    // The model has left the memory by now.
    if work.is_open() {
        (work.renew)();
    }
}

impl Work<'_> {
    fn is_open(&self) -> bool {
        owner_of(self.accounts.scope()).is_ok_and(|owner| owner == self.started.owner)
    }

    fn goes_on(&self) -> bool {
        !self.started.stop.load(Ordering::SeqCst) && self.is_open()
    }

    fn go_on(&self) -> Result<(), Halt> {
        self.goes_on().then_some(()).ok_or(Halt::Stopped)
    }

    /// Another account hears nothing of the run.
    fn tell_open(&self, at_once: bool) {
        if self.is_open() {
            self.photos.faces.tell(at_once, self.tell);
        }
    }

    fn search_all(&self, faces: &Faces) -> Result<(), Halt> {
        let library = self.photos.library()?;
        let finder = OnceLock::new();
        let noted = Noted {
            tried: Mutex::default(),
            problem: Mutex::default(),
            failures: AtomicUsize::default(),
            away: AtomicBool::default(),
            seen: Mutex::default(),
            renewed: Mutex::new(Instant::now()),
        };
        loop {
            self.go_on()?;
            faces.takes_look(self.started);
            let Plan { open, away } = self.plan(library, &lock(&noted.tried))?;
            faces.change(self.started, |running| running.left = open.len());
            if open.is_empty() {
                let away = away || noted.away.load(Ordering::SeqCst);
                let problem = lock(&noted.problem).or(away.then_some("folder_away"));
                match faces.finish(self.started, problem) {
                    true => return Ok(()),
                    false => continue,
                }
            }
            self.tell_open(true);
            Shared {
                work: self,
                library,
                faces,
                finder: &finder,
                queue: Mutex::new(open.into_iter()),
                noted: &noted,
                over: AtomicBool::default(),
                halt: Mutex::default(),
            }
            .search()?;
        }
    }

    fn opened(&self, faces: &Faces) -> Result<Box<dyn FaceFinder>, Code> {
        (self.open)(faces.model.path()).map_err(|error| {
            // So that it can be loaded anew.
            if matches!(error, ModelError::Broken | ModelError::Unreadable(_)) {
                faces.model.note_broken();
            }
            let code = code_of(error);
            eprintln!("error: the model for faces cannot be opened: {code}");
            code
        })
    }

    /// What was not searched and is here, as far as the library knows, but for those
    /// `tried`.
    fn plan(&self, library: &Library, tried: &HashSet<Print>) -> Result<Plan, Halt> {
        let owner = self.started.owner;
        let mut open = library.unsearched(owner, VERSION)?;
        open.retain(|photo| !tried.contains(photo));
        if open.is_empty() {
            return Ok(Plan { open, away: false });
        }
        let folders = library.folders(owner)?.into_iter();
        let ready = folders.filter(|folder| folder.state == FolderState::Ready);
        let ready: HashSet<_> = ready.map(|folder| folder.id).collect();
        let (mut here, mut away) = (HashSet::new(), HashSet::new());
        for photo in library.photos(owner)? {
            let is_ready = photo.folders.iter().any(|folder| ready.contains(folder));
            let place = if is_ready { &mut here } else { &mut away };
            place.insert(photo.print);
        }
        for (media, print) in library.tour_prints(owner)? {
            if !here.contains(&print.print) && self.app.photo_file(media).is_some() {
                here.insert(print.print);
            }
        }
        let is_away = |photo: &Print| !here.contains(photo) && away.contains(photo);
        let is_more_away = open.iter().any(is_away);
        open.retain(|photo| here.contains(photo));
        let state = self.photos.faces.state();
        // The others keep their order.
        open.sort_by_key(|photo| state.failed.contains(photo));
        Ok(Plan {
            open,
            away: is_more_away,
        })
    }
}
