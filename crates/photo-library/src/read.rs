//! Reads a folder: lists its files, reads the photos that are new or changed,
//! and notes what is missing. In the folder nothing is ever written.

mod enter;
mod list;
#[cfg(test)]
mod tests;
mod whole;

use std::cmp::Reverse;
use std::collections::HashMap;
use std::fs;
use std::io::{self, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::{SystemTime, UNIX_EPOCH};

use picture_tools::metadata::{PictureExif, read_exif};
use picture_tools::{Format, TOOLS, Tools, run};
use sha2::{Digest, Sha256};
use time::{PrimitiveDateTime, Time};
use uuid::Uuid;

use crate::date::day_of_name;
use crate::preview::Previews;
use crate::store::{Ending, NewFile, Unreadable, mtime_ns};
use crate::{Library, LibraryError, Owner, Taken};
pub use enter::Seen;
use list::{Found, list};

/// How many files are read at the same time.
const THREADS: usize = 4;
/// How many files are stored at once.
const BATCH: usize = 50;
/// After how many I/O errors in a row it is looked whether the disk is still there.
const FAULTS: usize = 10;
/// How many files are tried for that.
const PROBES: usize = 5;

/// Of the files that have to be read; those that are as they were do not count.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadProgress {
    pub done: usize,
    pub total: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadEnd {
    Done,
    /// What was read is kept; the next reading goes on from there.
    Stopped,
    /// The folder is not connected, or went away meanwhile. Nothing is missing.
    Away,
}

/// SHA-256 of the content.
pub fn print_of(file: &Path) -> io::Result<[u8; 32]> {
    let mut file = fs::File::open(file)?;
    let (mut hash, mut buffer) = (Sha256::new(), vec![0; 1 << 17]);
    loop {
        match file.read(&mut buffer) {
            Ok(0) => return Ok(hash.finalize().into()),
            Ok(read) => hash.update(&buffer[..read]),
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
}

/// Why a photo was not read. It is tried again the next time, a broken one only if
/// it changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unread {
    /// It can be read, but is no whole picture.
    Broken,
    /// It cannot be opened, or changed or went meanwhile: what it is now is not known.
    Closed,
    /// An I/O error: a bad place on the disk, or the disk went.
    Disk,
}

impl Unread {
    /// Whether an error says something of the disk, not of one file or folder.
    fn is_of_disk(error: &io::Error) -> bool {
        use io::ErrorKind::{InvalidFilename, NotADirectory, NotFound, PermissionDenied};
        // The last two: a path that is too long, and a folder that became a file.
        let of_file = [NotFound, PermissionDenied, InvalidFilename, NotADirectory];
        !of_file.contains(&error.kind())
    }
}

impl From<io::Error> for Unread {
    fn from(error: io::Error) -> Self {
        match Unread::is_of_disk(&error) {
            true => Unread::Disk,
            false => Unread::Closed,
        }
    }
}

fn open(file: &Path) -> io::Result<fs::File> {
    #[cfg(test)]
    if tests::is_faulty(file) {
        // EIO, which no file on a sound disk gives.
        return Err(io::Error::from_raw_os_error(5));
    }
    fs::File::open(file)
}

/// As [`Format::of`], which does not tell what cannot be read from what is no picture.
fn format_of(file: &Path) -> io::Result<Option<Format>> {
    let mut head = Vec::with_capacity(64);
    open(file)?.take(64).read_to_end(&mut head)?;
    Ok(Format::from_head(&head))
}

/// Size and time of change of a file that is no link.
fn state_of(file: &Path) -> Result<(u64, i64), Unread> {
    let meta = fs::symlink_metadata(file)?;
    if !meta.is_file() {
        return Err(Unread::Closed);
    }
    Ok((meta.len(), mtime_ns(&meta).ok_or(Unread::Broken)?))
}

fn taken(exif: &PictureExif, path: &Path) -> Option<Taken> {
    let ms = |clock: PrimitiveDateTime| clock.assume_utc().unix_timestamp() * 1000;
    // As the clock of the camera showed it.
    if let Some(clock) = exif.taken {
        return Some(Taken {
            local_ms: ms(clock),
            day_only: false,
        });
    }
    let day = day_of_name(&path.file_name()?.to_string_lossy())?;
    Some(Taken {
        local_ms: ms(PrimitiveDateTime::new(day, Time::MIDNIGHT)),
        day_only: true,
    })
}

/// Reads one photo below `root`.
fn read_photo(
    root: &Path,
    found: &Found,
    previews: &Previews,
    tools: Tools<'_>,
) -> Result<NewFile, Unread> {
    let file = root.join(&found.path);
    let before = state_of(&file)?;
    let read = read_content(&file, found, before, previews, tools);
    // Where it changed meanwhile, nothing that was read counts, nor what failed.
    match state_of(&file)? == before {
        true => read,
        false => Err(Unread::Closed),
    }
}

fn read_content(
    file: &Path,
    found: &Found,
    (size, mtime_ns): (u64, i64),
    previews: &Previews,
    tools: Tools<'_>,
) -> Result<NewFile, Unread> {
    let format = format_of(file)?.ok_or(Unread::Broken)?;
    if !whole::is_whole(file, format)? {
        return Err(Unread::Broken);
    }
    // Hashed anew also if it was known: it may have changed since it was listed.
    let print = print_of(file)?;
    let exif = read_exif(file);
    let preview = match previews.has(&print) {
        true => None,
        false => previews
            .make(file, format, tools)
            .map_err(|_| Unread::Broken)?,
    };
    Ok(NewFile {
        path: found.path.clone(),
        size,
        mtime_ns,
        print,
        taken: taken(&exif, &found.path),
        place: exif.place.map(|(lat, lon)| [lat, lon]),
        preview,
    })
}

/// Where a folder really is.
struct Place {
    path: PathBuf,
    real: PathBuf,
    device: u64,
}

impl Place {
    fn of(path: &Path) -> io::Result<Place> {
        let real = fs::canonicalize(path)?;
        let device = fs::metadata(&real)?.dev();
        Ok(Place {
            path: path.to_owned(),
            real,
            device,
        })
    }

    /// An empty mount point is on another device than the disk that was there.
    fn is_still_there(&self) -> bool {
        Place::of(&self.path).is_ok_and(|now| now.real == self.real && now.device == self.device)
            && fs::read_dir(&self.real)
                .is_ok_and(|mut entries| !matches!(entries.next(), Some(Err(_))))
    }
}

fn now_ms() -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH);
    now.map_or(0, |now| now.as_millis() as i64)
}

/// Whether one of some files, spread over all, can be read: then the disk is there,
/// and what cannot be read lies at bad places on it.
///
/// The memory of the system may answer for a disk that is gone. Then the reading
/// goes on and ends with files that could not be opened, so nothing is marked as
/// missing.
fn one_can_be_read(root: &Path, files: &[PathBuf]) -> bool {
    spread(files).any(|path| read_a_piece(&root.join(path)).is_ok_and(|read| read > 0))
}

pub(crate) fn spread<T>(all: &[T]) -> impl Iterator<Item = &T> {
    all.iter().step_by(all.len().div_ceil(PROBES).max(1))
}

/// Reads from the middle: the beginning is more often still in memory.
fn read_a_piece(file: &Path) -> io::Result<usize> {
    let mut file = open(file)?;
    let middle = file.metadata()?.len() / 2;
    file.seek(SeekFrom::Start(middle))?;
    file.read(&mut [0; 4096])
}

/// I/O errors with nothing read in between.
#[derive(Default)]
struct Faults(usize);

impl Faults {
    /// Whether they are so many that the disk may have gone.
    fn one_more(&mut self) -> bool {
        self.0 += 1;
        self.0 >= FAULTS
    }

    fn none(&mut self) {
        self.0 = 0;
    }
}

/// Photos that could not be read.
#[derive(Default)]
struct Failed {
    files: Vec<Unreadable>,
    /// Whether one of them could not even be opened.
    closed: bool,
}

/// What a reading is given.
struct Job<'a> {
    skip: &'a [PathBuf],
    stop: &'a AtomicBool,
    tell: &'a (dyn Fn(ReadProgress) + Sync),
    tools: Tools<'a>,
    /// Whether files that are as they were when they were no whole picture are
    /// tried again.
    anew: bool,
}

impl Library {
    /// The preview of a content, whether it is there or not.
    pub fn preview(&self, print: &[u8; 32]) -> PathBuf {
        self.previews.path(print)
    }

    /// Reads what is new or changed in the folder and notes what is missing.
    /// `skip`: folders never entered (Base's own data). Newest files first.
    /// Fails with `Moved` or `NotFound` if the folder was moved or removed
    /// meanwhile; what was stored before that stays with it.
    pub fn read_folder(
        &self,
        owner: Owner,
        folder: Uuid,
        skip: &[PathBuf],
        stop: &AtomicBool,
        tell: &(dyn Fn(ReadProgress) + Sync),
    ) -> Result<ReadEnd, LibraryError> {
        self.read_so(owner, folder, skip, stop, tell, true)
    }

    /// As [`Library::read_folder`], but without files that are as they were when
    /// they were no whole pictures.
    pub fn read_new(
        &self,
        owner: Owner,
        folder: Uuid,
        skip: &[PathBuf],
        stop: &AtomicBool,
        tell: &(dyn Fn(ReadProgress) + Sync),
    ) -> Result<ReadEnd, LibraryError> {
        self.read_so(owner, folder, skip, stop, tell, false)
    }

    fn read_so(
        &self,
        owner: Owner,
        folder: Uuid,
        skip: &[PathBuf],
        stop: &AtomicBool,
        tell: &(dyn Fn(ReadProgress) + Sync),
        anew: bool,
    ) -> Result<ReadEnd, LibraryError> {
        let tools = TOOLS;
        self.read_with(
            owner,
            folder,
            &Job {
                skip,
                stop,
                tell,
                tools,
                anew,
            },
        )
    }

    fn read_with(
        &self,
        owner: Owner,
        folder: Uuid,
        job: &Job<'_>,
    ) -> Result<ReadEnd, LibraryError> {
        let (path, known) = self.known_files(owner, folder)?;
        let broken = match job.anew {
            true => HashMap::new(),
            false => self.broken_files(owner, folder)?,
        };
        let away = || {
            self.set_away(owner, folder, &path)?;
            Ok(ReadEnd::Away)
        };
        // Some disks are only mounted when their folder is entered.
        let entered = fs::read_dir(&path).and_then(|_| Place::of(&path));
        let Ok(place) = entered else {
            return away();
        };
        let skip = job.skip.iter().filter_map(|dir| fs::canonicalize(dir).ok());
        let skip: Vec<PathBuf> = skip.collect();
        let listing = match list(&place, &known, &broken, &skip, job.stop) {
            Ok(Some(listing)) => listing,
            Ok(None) => return Ok(ReadEnd::Stopped),
            Err(_) => return away(),
        };
        if listing.is_bare() && !known.is_empty() {
            return away();
        }

        let good = spread(&listing.unchanged).map(|found| found.path.clone());
        let good: Vec<PathBuf> = good.collect();
        let mut to_read = listing.changed;
        let mut bare = listing.unchanged;
        bare.retain(|found| {
            let print = found.print.as_ref();
            print.is_some_and(|print| !self.previews.has(print))
        });
        let (mut unreadable, mut closed) = (listing.unreadable, listing.closed);
        // Known photos of which no preview can be made.
        bare.retain(|found| {
            let is_broken = broken.get(&found.path) == Some(&(found.size, found.mtime_ns));
            if is_broken {
                unreadable.push(found.broken());
            }
            !is_broken
        });
        // Without ffmpeg none can be made; one try tells it for all.
        let try_it = || {
            run(
                Command::new(job.tools.ffmpeg).arg("-version"),
                job.tools.limit,
            )
        };
        if !bare.is_empty() && !matches!(try_it(), Err(picture_tools::Failed::Start(_))) {
            to_read.append(&mut bare);
        }
        to_read.sort_by_key(|found| Reverse(found.mtime_ns));

        let store = |files: &[NewFile]| self.put_files(owner, folder, &path, files);
        match self.read_photos(&place, &to_read, &good, job, &store)? {
            Ok(failed) => {
                unreadable.extend(failed.files);
                closed |= failed.closed;
            }
            Err(ReadEnd::Away) => return away(),
            Err(end) => return Ok(end),
        }
        if !place.is_still_there() {
            return away();
        }
        let is_unread = |path: &Path| listing.unread.iter().any(|dir| path.starts_with(dir));
        let gone: Vec<PathBuf> = known
            .into_iter()
            .filter(|(path, known)| {
                known.is_there && !listing.seen.contains(path) && !is_unread(path)
            })
            .map(|(path, _)| path)
            .collect();
        let mut left_out = listing.left_out;
        left_out.unreadable = unreadable.len();
        let ending = Ending {
            real: &place.real,
            gone: &gone,
            complete: !closed,
            left_out,
            unreadable: &unreadable,
            now_ms: now_ms(),
        };
        self.end_reading(owner, folder, &path, &ending)?;
        Ok(ReadEnd::Done)
    }

    /// Reads these photos and stores them in batches; returns what could not
    /// be read, or why it ended early. `good`: files that could be read before.
    fn read_photos(
        &self,
        place: &Place,
        photos: &[Found],
        good: &[PathBuf],
        job: &Job<'_>,
        store: &dyn Fn(&[NewFile]) -> Result<(), LibraryError>,
    ) -> Result<Result<Failed, ReadEnd>, LibraryError> {
        let total = photos.len();
        let (stop, tools) = (job.stop, job.tools);
        (job.tell)(ReadProgress { done: 0, total });
        let next = AtomicUsize::new(0);
        std::thread::scope(|scope| {
            // Short, so that the threads do not run ahead of what is stored.
            let (send, receive) = mpsc::sync_channel(THREADS);
            for _ in 0..THREADS.min(total) {
                let (send, next) = (send.clone(), &next);
                scope.spawn(move || {
                    while !stop.load(Ordering::Relaxed)
                        && let Some(found) = photos.get(next.fetch_add(1, Ordering::Relaxed))
                    {
                        let read = read_photo(&place.real, found, &self.previews, tools);
                        // Nobody waits for it any more after an early end.
                        if send.send((found, read)).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(send);
            let (mut read, mut done, mut failed) = (Vec::new(), 0, Failed::default());
            let (mut faults, mut read_well) = (Faults::default(), Vec::new());
            // Where nothing was read yet, a good one may still come.
            let open = |done| -> Vec<PathBuf> {
                let open = photos.iter().skip(done);
                open.map(|found| found.path.clone()).collect()
            };
            // Moved into the loop: its end, also an early one, ends the threads.
            for (found, photo) in receive {
                done += 1;
                let is_away = match photo {
                    Err(Unread::Disk) if faults.one_more() => {
                        faults.none();
                        let good = match (good, read_well.as_slice()) {
                            ([], []) => &open(done),
                            ([], read_well) => read_well,
                            (good, _) => good,
                        };
                        !one_can_be_read(&place.real, good)
                    }
                    Err(Unread::Disk) => false,
                    // Says nothing of the disk.
                    Err(Unread::Closed) => false,
                    Ok(_) | Err(Unread::Broken) => {
                        faults.none();
                        false
                    }
                };
                match photo {
                    Ok(photo) => {
                        read_well.push(photo.path.clone());
                        read.push(photo);
                    }
                    Err(why) if !is_away && place.is_still_there() => {
                        // As it was listed: if it changed since, it is tried again.
                        failed.files.push(match why {
                            Unread::Broken => found.broken(),
                            Unread::Closed | Unread::Disk => Unreadable {
                                path: found.path.clone(),
                                broken: None,
                            },
                        });
                        failed.closed |= why != Unread::Broken;
                    }
                    Err(_) => {
                        store(&read)?;
                        return Ok(Err(ReadEnd::Away));
                    }
                }
                if read.len() == BATCH {
                    store(&read)?;
                    read.clear();
                }
                (job.tell)(ReadProgress { done, total });
            }
            store(&read)?;
            Ok(match done == total {
                true => Ok(failed),
                false => Err(ReadEnd::Stopped),
            })
        })
    }
}
