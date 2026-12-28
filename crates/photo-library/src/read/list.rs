//! What there is in a folder, before anything is read.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use picture_tools::EXTENSIONS;

use super::{Faults, Unread, format_of};
use crate::LeftOut;
use crate::store::{Known, mtime_ns};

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
    faults: Faults,
    pub left_out: LeftOut,
}

pub(super) struct Found {
    pub path: PathBuf,
    pub mtime_ns: i64,
    /// Of an unchanged one.
    pub print: Option<[u8; 32]>,
}

/// Fails if the folder itself cannot be read or its disk went;
/// `None` if it was stopped.
pub(super) fn list(
    root: &Path,
    known: &HashMap<PathBuf, Known>,
    skip: &[PathBuf],
    stop: &AtomicBool,
) -> io::Result<Option<Listing>> {
    let mut listing = Listing::default();
    let mut open = vec![PathBuf::new()];
    while let Some(dir) = open.pop() {
        let full = root.join(&dir);
        if skip.iter().any(|skip| full.starts_with(skip)) {
            continue;
        }
        let entries = fs::read_dir(&full).and_then(Iterator::collect::<io::Result<Vec<_>>>);
        let entries = match entries {
            Ok(entries) => entries,
            Err(e) if dir.as_os_str().is_empty() => return Err(e),
            Err(e) => {
                listing.leave_closed(e)?;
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
                Ok(kind) if kind.is_file() => listing.add(&entry, path, known)?,
                Ok(_) => {}
                // It may be a folder too. What it is will show the next time.
                Err(e) => {
                    listing.leave_closed(e)?;
                    listing.unread.push(path);
                }
            }
        }
    }
    Ok(Some(listing))
}

impl Listing {
    /// Counts what could not be opened; fails if the disk went.
    pub fn leave_closed(&mut self, error: io::Error) -> io::Result<()> {
        if Unread::is_of_disk(&error) && self.faults.one_more() {
            return Err(error);
        }
        self.left_out.unreadable += 1;
        self.closed = true;
        Ok(())
    }

    fn add(
        &mut self,
        entry: &DirEntry,
        path: PathBuf,
        known: &HashMap<PathBuf, Known>,
    ) -> io::Result<()> {
        let extension = path.extension().map(OsStr::to_ascii_lowercase);
        let is_one_of = |names: &[&str]| {
            let extension = extension.as_deref();
            extension.is_some_and(|ext| names.iter().any(|name| ext == *name))
        };
        let meta = match entry.metadata() {
            Ok(meta) => meta,
            Err(e) => {
                self.seen.insert(path);
                return self.leave_closed(e);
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
                mtime_ns,
                print: Some(known.print),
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
                    self.seen.insert(path);
                    return self.leave_closed(e);
                }
            };
        if is_photo {
            self.seen.insert(path.clone());
            self.changed.push(Found {
                path,
                mtime_ns,
                print: None,
            });
        } else if is_one_of(&VIDEOS) {
            self.left_out.videos += 1;
        } else if is_one_of(&RAW) {
            self.left_out.raw += 1;
        } else if known.is_some() && size == 0 {
            // Only begun to be copied, perhaps.
            self.left_out.unreadable += 1;
            self.seen.insert(path);
        }
        Ok(())
    }
}
