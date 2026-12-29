//! The threads of a run, which search the photos of one look at what is left.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use face_prints::{Face, FaceFinder};
use image::RgbImage;
use photo_library::{Library, NewFace, Seen};
use picture_tools::Failed;

use super::{Halt, Print, Work, lock};
use crate::error::CommandResult;
use crate::faces::model::code_of;
use crate::faces::{Code, Faces, VERSION, picture};

/// So many photos in a row that this computer cannot search, through no fault of
/// theirs, end the run.
const MOST_FAILURES: usize = 3;

/// How the search of a photo ended.
enum End {
    /// Its faces are stored; whether there are any.
    Searched(bool),
    /// It cannot be read. The next run tries again.
    Broken,
    /// It is not there any more, or is another one now.
    Gone,
    /// As [`End::Gone`], as its folder is not connected any more.
    Away,
    /// This computer is to blame.
    Failed(Code),
}

/// What the threads of a run share.
pub struct Shared<'a> {
    pub work: &'a Work<'a>,
    pub library: &'a Library,
    pub faces: &'a Faces,
    /// Opened by the first thread that needs it, while the others wait.
    pub finder: &'a OnceLock<Result<Box<dyn FaceFinder>, Code>>,
    pub queue: Mutex<std::vec::IntoIter<Print>>,
    pub noted: &'a Noted,
    /// No thread takes another photo.
    pub over: AtomicBool,
    pub halt: Mutex<Option<Halt>>,
}

/// What a run remembers of the photos it looked at.
pub struct Noted {
    /// None is tried twice.
    pub tried: Mutex<HashSet<Print>>,
    /// Of the last photo this computer failed at, if none could be searched since.
    pub problem: Mutex<Option<Code>>,
    pub failures: AtomicUsize,
    /// A folder went.
    pub away: AtomicBool,
    pub seen: Mutex<Seen>,
    pub renewed: Mutex<Instant>,
}

impl Noted {
    pub fn new() -> Noted {
        Noted {
            tried: Mutex::default(),
            problem: Mutex::default(),
            failures: AtomicUsize::default(),
            away: AtomicBool::default(),
            seen: Mutex::default(),
            renewed: Mutex::new(Instant::now()),
        }
    }
}

impl Shared<'_> {
    /// Searches what is in the queue, to its end or until the run is to look again.
    pub fn search(self) -> Result<(), Halt> {
        let wanted = lock(&self.queue).len().min(self.work.threads.max(1));
        std::thread::scope(|threads| {
            let started = (0..wanted).filter(|n| {
                let thread = std::thread::Builder::new().name(format!("faces-{n}"));
                thread.spawn_scoped(threads, || self.take_photos()).is_ok()
            });
            if started.count() == 0 {
                self.halt(Halt::Problem("faces_failed"));
            }
        });
        let halt = lock(&self.halt).take();
        halt.map_or(Ok(()), Err)
    }

    fn halt(&self, halt: Halt) {
        // First the reason: the others end for this one as soon as it is over.
        lock(&self.halt).get_or_insert(halt);
        self.over.store(true, Ordering::SeqCst);
    }

    /// The work of one thread.
    fn take_photos(&self) {
        /// If one panics, the others end too.
        struct Panics<'a>(&'a AtomicBool);
        impl Drop for Panics<'_> {
            fn drop(&mut self) {
                if std::thread::panicking() {
                    self.0.store(true, Ordering::SeqCst);
                }
            }
        }
        let _panics = Panics(&self.over);
        while !self.over.load(Ordering::SeqCst) && !self.faces.wants_look(self.work.started) {
            let Some(photo) = lock(&self.queue).next() else {
                return;
            };
            let ended = self.search_one(&photo).and_then(|end| {
                lock(&self.noted.tried).insert(photo);
                self.note(photo, end)
            });
            if let Err(halt) = ended {
                return self.halt(halt);
            }
        }
    }

    fn note(&self, photo: Print, end: End) -> Result<(), Halt> {
        self.work.go_on()?;
        let has_failed = matches!(end, End::Failed(_));
        self.faces.note_failed(self.work.started, photo, has_failed);
        let is_here = !matches!(end, End::Gone | End::Away);
        self.faces.change(self.work.started, |running| {
            running.left = running.left.saturating_sub(1);
            running.done += usize::from(is_here);
        });
        match end {
            End::Searched(has_faces) => {
                self.noted.failures.store(0, Ordering::SeqCst);
                *lock(&self.noted.problem) = None;
                if has_faces {
                    self.renew_sometimes();
                }
            }
            End::Broken | End::Gone => {}
            // The others of this folder are quickly seen to be away too.
            End::Away => self.noted.away.store(true, Ordering::SeqCst),
            End::Failed(code) => {
                *lock(&self.noted.problem) = Some(code);
                if self.noted.failures.fetch_add(1, Ordering::SeqCst) + 1 >= MOST_FAILURES {
                    return Err(Halt::Problem(code));
                }
            }
        }
        self.work.tell_open(false);
        Ok(())
    }

    fn renew_sometimes(&self) {
        let is_due = {
            let mut last = lock(&self.noted.renewed);
            let is_due = last.elapsed() >= self.work.renew_every;
            if is_due {
                *last = Instant::now();
            }
            is_due
        };
        if is_due {
            (self.work.renew)();
        }
    }

    fn search_one(&self, photo: &Print) -> Result<End, Halt> {
        let Some(file) = self.file(photo)? else {
            return self.gone(photo, End::Gone);
        };
        let picture = match picture::read(&file, &|| self.goes_on()) {
            Ok(picture) => picture,
            Err(failed) => {
                self.work.go_on()?;
                return match failed {
                    Failed::Picture(_) => match self.file(photo)? {
                        Some(now) if now == file => self.gone(photo, End::Broken),
                        _ => self.gone(photo, End::Gone),
                    },
                    // Only because another thread ended the run: the photo did not fail.
                    Failed::Stopped(_) if self.over.load(Ordering::SeqCst) => Err(Halt::Stopped),
                    // It would be so with every photo.
                    Failed::Start(_) => Err(Halt::Problem("picture_tool")),
                    Failed::Stopped(_) | Failed::TooLong(_) => {
                        self.gone(photo, End::Failed("faces_photo"))
                    }
                };
            }
        };
        self.work.go_on()?;
        let finder = self.finder.get_or_init(|| self.work.opened(self.faces));
        let finder = finder.as_ref().map_err(|code| Halt::Problem(code))?;
        self.work.go_on()?;
        let found = match finder.faces(&picture) {
            Ok(found) => found,
            Err(error) => return Ok(End::Failed(code_of(error))),
        };
        let found: Vec<NewFace> = found.iter().map(|face| kept(face, &picture)).collect();
        // Another photo may have taken its place while it was read.
        if self.file(photo)? != Some(file) {
            return self.gone(photo, End::Gone);
        }
        // Another account may have been opened meanwhile, or is just now.
        let _job = self.work.accounts.job();
        self.work.go_on()?;
        let owner = self.work.started.owner;
        let stored = self.library.put_faces(owner, photo, VERSION, &found)?;
        Ok(End::Searched(!stored.is_empty()))
    }

    fn goes_on(&self) -> bool {
        !self.over.load(Ordering::SeqCst) && self.work.goes_on()
    }

    /// A file with this content, as it was when that was read.
    fn file(&self, photo: &Print) -> CommandResult<Option<PathBuf>> {
        let owner = self.work.started.owner;
        for media in self.library.tours_with(owner, photo)? {
            let known = self.library.tour_print(owner, media)?;
            let file = self.work.app.photo_file(media);
            if let Some((known, file)) = known.zip(file)
                && known.print == *photo
                && known.is_of(&file)
            {
                return Ok(Some(file));
            }
        }
        match self.library.content_with(owner, photo)? {
            Some(content) => Ok(self.library.file(owner, content.id)?),
            None => Ok(None),
        }
    }

    /// `Away` if a folder with this photo went, else `end`.
    fn gone(&self, photo: &Print, end: End) -> Result<End, Halt> {
        let owner = self.work.started.owner;
        let Some(content) = self.library.content_with(owner, photo)? else {
            return Ok(end);
        };
        let mut seen = lock(&self.noted.seen);
        let gone = self.library.folders_gone(owner, content.id, &mut seen)?;
        Ok(if gone.is_empty() { end } else { End::Away })
    }
}

fn kept(face: &Face, photo: &RgbImage) -> NewFace {
    let area = face.area;
    NewFace {
        area: [area.x, area.y, area.w, area.h],
        width_px: face.width_px,
        score: face.score,
        print: face.print.clone(),
        picture: picture::of_face(photo, area),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::job::RENEW_EVERY;
    use crate::faces::tests::Setup;
    use crate::media::ffmpeg_available;

    #[test]
    fn a_photo_given_up_for_another_one_did_not_fail() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let setup = Setup::new();
        setup.folder("a", &[1]);
        let photos = &setup.place.photos;
        let library = photos.library().unwrap();
        let photo = library.unsearched(None, VERSION).unwrap()[0];
        let work = Work {
            app: &setup.place.app,
            accounts: &setup.accounts,
            photos,
            started: &setup.begin().unwrap(),
            threads: 2,
            open: &|_| panic!("opened"),
            tell: &|| {},
            renew: &|| {},
            renew_every: RENEW_EVERY,
        };
        let shared = Shared {
            work: &work,
            library,
            faces: &photos.faces,
            finder: &OnceLock::new(),
            queue: Mutex::new(vec![].into_iter()),
            noted: &Noted::new(),
            // Another thread has just ended the run, while this one reads.
            over: AtomicBool::new(true),
            halt: Mutex::default(),
        };
        assert!(matches!(shared.search_one(&photo), Err(Halt::Stopped)));
    }
}
