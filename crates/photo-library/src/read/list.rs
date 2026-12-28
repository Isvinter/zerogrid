//! What there is in a folder, before anything is read.

use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::fs::{self, DirEntry};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use picture_tools::{EXTENSIONS, Format};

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
    pub left_out: LeftOut,
}

pub(super) struct Found {
    pub path: PathBuf,
    pub mtime_ns: i64,
    /// Of an unchanged one.
    pub print: Option<[u8; 32]>,
}

/// Fails if the folder itself cannot be read; `None` if it was stopped.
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
            Err(_) => {
                listing.left_out.unreadable += 1;
                listing.unread.push(dir);
                continue;
            }
        };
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
                Ok(kind) if kind.is_file() => listing.add(&entry, path, known),
                Ok(_) => {}
                // It may be a folder too. What it is will show the next time.
                Err(_) => {
                    listing.left_out.unreadable += 1;
                    listing.unread.push(path);
                }
            }
        }
    }
    Ok(Some(listing))
}

impl Listing {
    fn add(&mut self, entry: &DirEntry, path: PathBuf, known: &HashMap<PathBuf, Known>) {
        let extension = path.extension().map(OsStr::to_ascii_lowercase);
        let is_one_of = |names: &[&str]| {
            let extension = extension.as_deref();
            extension.is_some_and(|ext| names.iter().any(|name| ext == *name))
        };
        let meta = entry.metadata().ok();
        let state = meta.and_then(|meta| Some((meta.len(), mtime_ns(&meta)?)));
        let Some((size, mtime_ns)) = state else {
            self.left_out.unreadable += 1;
            self.seen.insert(path);
            return;
        };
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
        } else if is_one_of(&EXTENSIONS) || Format::of(&entry.path()).is_some() {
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
    }
}
