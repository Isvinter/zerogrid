//! Whether a folder is connected at this moment, without reading it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use uuid::Uuid;

use super::list::list;
use super::{Place, one_can_be_read};
use crate::store::Known;
use crate::{Library, LibraryError, Owner};

impl Library {
    /// Whether one of the folders that have the photo, or had it, is connected
    /// now: looked at on the disk, and judged as a reading does.
    pub fn is_folder_there(&self, owner: Owner, photo: Uuid) -> Result<bool, LibraryError> {
        for folder in self.folders_of(owner, photo)? {
            let (path, known) = match self.known_files(owner, folder) {
                Err(LibraryError::NotFound) => continue,
                known => known?,
            };
            if is_connected(&path, &known) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Some of the known files are tried first; only if none of them can be read it
/// is looked for others, as they may all have been renamed.
fn is_connected(path: &Path, known: &HashMap<PathBuf, Known>) -> bool {
    // Some disks are only mounted when their folder is entered.
    let Ok(place) = fs::read_dir(path).and_then(|_| Place::of(path)) else {
        return false;
    };
    let there = known.iter().filter(|(_, known)| known.is_there);
    let there: Vec<PathBuf> = there.map(|(path, _)| path.clone()).collect();
    if one_can_be_read(&place.real, &there) {
        return place.is_still_there();
    }
    let listing = list(&place, known, &[], &AtomicBool::new(false));
    matches!(listing, Ok(Some(listing)) if listing.is_disk_there(&place))
}
