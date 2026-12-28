//! What there is in a folder, before anything is read.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use picture_tools::EXTENSIONS;

use super::{Faults, Place, Unread, format_of, one_can_be_read};
use crate::LeftOut;
use crate::store::{Known, Unreadable, mtime_ns};

const VIDEOS: [&str; 13] = [
    "3gp", "avi", "m2ts", "m4v", "mkv", "mov", "mp4", "mpeg", "mpg", "mts", "vob", "webm", "wmv",
];
/// Photos as cameras keep them.
const RAW: [&str; 22] = [
    "3fr", "arw", "cr2", "cr3", "crw", "dcr", "dng", "erf", "iiq", "kdc", "mrw", "nef", "nrw",
    "orf", "pef", "raf", "raw", "rw2", "rwl", "sr2", "srf", "srw",
];
/// Folders that systems hide without a dot: what the user threw away, and what
/// was found after a fault.
const OF_THE_SYSTEM: [&str; 3] = ["$RECYCLE.BIN", "System Volume Information", "lost+found"];

/// Paths are relative to the folder.
#[derive(Default)]
pub(super) struct Listing {
    /// Photos that are new or changed.
    pub changed: Vec<Found>,
    /// Photos that are as they were read.
    pub unchanged: Vec<Found>,
    /// Known files that are still there, whatever they are now.
    pub seen: HashSet<PathBuf>,
    /// Folders that could not be read to the end.
    pub unread: Vec<PathBuf>,
    /// Whether a folder or file could not be opened: what is gone elsewhere may
    /// be in there.
    pub closed: bool,
    /// What could not be opened or is not whole, without photos that were to be read.
    pub unreadable: Vec<Unreadable>,
    faults: Faults,
    /// Whether there were many faults, but no known file yet to try the disk with.
    in_doubt: bool,
    /// Without the number of `unreadable`.
    pub left_out: LeftOut,
}

pub(super) struct Found {
    pub path: PathBuf,
    pub size: u64,
    pub mtime_ns: i64,
    /// Of an unchanged one.
    pub print: Option<[u8; 32]>,
}

impl Found {
    /// That it is no whole picture.
    pub(super) fn broken(&self) -> Unreadable {
        Unreadable {
            path: self.path.clone(),
            broken: Some((self.size, self.mtime_ns)),
        }
    }
}

/// `broken`: files that are not read again if they are as they were.
/// Fails if the folder itself cannot be read or its disk went;
/// `None` if it was stopped.
pub(super) fn list(
    place: &Place,
    known: &HashMap<PathBuf, Known>,
    broken: &HashMap<PathBuf, (u64, i64)>,
    skip: &[PathBuf],
    stop: &AtomicBool,
) -> io::Result<Option<Listing>> {
    let mut listing = Listing::default();
    let mut open = vec![PathBuf::new()];
    while let Some(dir) = open.pop() {
        let full = place.real.join(&dir);
        if skip.iter().any(|skip| full.starts_with(skip)) {
            continue;
        }
        let entries = fs::read_dir(&full).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        let entries = match entries {
            Ok(entries) => entries,
            Err(e) if dir.as_os_str().is_empty() => return Err(e),
            Err(e) => {
                listing.leave_closed(e, &dir, place)?;
                listing.unread.push(dir);
                continue;
            }
        };
        listing.faults.none();
        for entry in entries {
            if stop.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let name = entry.file_name();
            if name.as_bytes().starts_with(b".") {
                continue;
            }
            let path = dir.join(&name);
            match entry.file_type() {
                Ok(kind) if kind.is_symlink() => listing.left_out.links += 1,
                Ok(kind) if kind.is_dir() => {
                    if !OF_THE_SYSTEM.iter().any(|system| name == *system) {
                        open.push(path);
                    }
                }
                Ok(kind) if kind.is_file() => listing.add(place, &entry, path, known, broken)?,
                Ok(_) => {}
                // It may be a folder too. What it is will show the next time.
                Err(e) => {
                    listing.leave_closed(e, &path, place)?;
                    listing.unread.push(path);
                }
            }
        }
    }
    if listing.in_doubt && !listing.is_disk_there(place) {
        return Err(io::ErrorKind::Other.into());
    }
    Ok(Some(listing))
}

impl Listing {
    /// Notes what could not be opened; fails if the disk went.
    fn leave_closed(&mut self, error: io::Error, path: &Path, place: &Place) -> io::Result<()> {
        if Unread::is_of_disk(&error) && self.faults.one_more() {
            self.faults.none();
            if self.unchanged.is_empty() {
                self.in_doubt = true;
            } else if !self.is_disk_there(place) {
                return Err(error);
            }
        }
        self.unreadable.push(Unreadable {
            path: path.to_owned(),
            broken: None,
        });
        self.closed = true;
        Ok(())
    }

    /// The files that are still broken as they were.
    fn broken(&self) -> impl Iterator<Item = &PathBuf> {
        let broken = self.unreadable.iter().filter(|file| file.broken.is_some());
        broken.map(|file| &file.path)
    }

    /// Whether there is no photo, not even a broken one.
    pub(super) fn is_bare(&self) -> bool {
        self.changed.is_empty() && self.unchanged.is_empty() && self.broken().next().is_none()
    }

    /// Whether one of the photos can be read; without any there is no telling.
    pub(super) fn is_disk_there(&self, place: &Place) -> bool {
        let of = |files: &[Found]| files.iter().map(|found| found.path.clone()).collect();
        let files: Vec<PathBuf> = match (self.unchanged.as_slice(), self.changed.as_slice()) {
            ([], []) => self.broken().cloned().collect(),
            ([], changed) => of(changed),
            (unchanged, _) => of(unchanged),
        };
        place.is_still_there() && one_can_be_read(&place.real, &files)
    }

    fn add(
        &mut self,
        place: &Place,
        entry: &DirEntry,
        path: PathBuf,
        known: &HashMap<PathBuf, Known>,
        broken: &HashMap<PathBuf, (u64, i64)>,
    ) -> io::Result<()> {
        let extension = path.extension().map(OsStr::to_ascii_lowercase);
        let is_one_of = |names: &[&str]| {
            let extension = extension.as_deref();
            extension.is_some_and(|ext| names.iter().any(|name| ext == *name))
        };
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                self.seen.insert(path.clone());
                return self.leave_closed(e, &path, place);
            }
        };
        // Without a time that can be stored it is read, and then left out.
        let (size, mtime_ns) = (meta.len(), mtime_ns(&meta).unwrap_or(i64::MIN));
        let known = known.get(&path);
        if let Some(known) = known
            && known.is_there
            && (known.size, known.mtime_ns) == (size, mtime_ns)
        {
            self.seen.insert(path.clone());
            self.unchanged.push(Found {
                path,
                size,
                mtime_ns,
                print: Some(known.print),
            });
            return Ok(());
        }
        let state = Some((size, mtime_ns));
        if broken.get(&path).copied() == state {
            self.seen.insert(path.clone());
            self.unreadable.push(Unreadable {
                path,
                broken: state,
            });
            return Ok(());
        }
        let is_photo = is_one_of(&EXTENSIONS)
            || match format_of(&entry.path()) {
                Ok(format) => {
                    self.faults.none();
                    format.is_some()
                }
                // Its name says that it is none.
                Err(e) if !Unread::is_of_disk(&e) && (is_one_of(&VIDEOS) || is_one_of(&RAW)) => {
                    false
                }
                Err(e) => {
                    self.seen.insert(path.clone());
                    return self.leave_closed(e, &path, place);
                }
            };
        if is_photo {
            self.seen.insert(path.clone());
            self.changed.push(Found {
                path,
                size,
                mtime_ns,
                print: None,
            });
        } else if is_one_of(&VIDEOS) {
            self.left_out.videos += 1;
        } else if is_one_of(&RAW) {
            self.left_out.raw += 1;
        } else if known.is_some() && size == 0 {
            // Only begun to be copied, perhaps.
            self.seen.insert(path.clone());
            self.unreadable.push(Unreadable { path, broken: None });
        }
        Ok(())
    }
}
