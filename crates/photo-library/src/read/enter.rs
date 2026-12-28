//! Whether a folder is connected at this moment, without reading it.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;

use uuid::Uuid;

use super::list::list;
use super::{Place, Unread, one_can_be_read, read_a_piece};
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
            if connected(&path, &known).is_some() {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// Folders that were found connected, so that a deleted photo does not have all
/// of its folder looked at again.
#[derive(Default)]
pub struct Seen(HashMap<Uuid, Place>);

impl Library {
    /// For a photo whose file is not there or could not be read: which of the
    /// folders that have it went. They are noted as away, if a reading did not do
    /// that before.
    pub fn folders_gone(
        &self,
        owner: Owner,
        photo: Uuid,
        seen: &mut Seen,
    ) -> Result<Vec<Uuid>, LibraryError> {
        let mut gone = Vec::new();
        for file in self.files_of(owner, photo)? {
            let folder = file.folder;
            if gone.contains(&folder) {
                continue;
            }
            if !file.is_ready {
                gone.push(folder);
                continue;
            }
            if file.is_there() {
                // The system may still list the files of a disk that fails.
                match read_a_piece(&file.path) {
                    Err(e) if Unread::is_of_disk(&e) => {}
                    _ => continue,
                }
            } else if seen.0.get(&folder).is_some_and(Place::is_still_there) {
                continue;
            }
            let (path, known) = match self.known_files(owner, folder) {
                Err(LibraryError::NotFound) => continue,
                known => known?,
            };
            if let Some(place) = connected(&path, &known) {
                seen.0.insert(folder, place);
                continue;
            }
            match self.set_away(owner, folder, &path) {
                Ok(()) => gone.push(folder),
                Err(LibraryError::NotFound | LibraryError::Moved) => {}
                Err(e) => return Err(e),
            }
        }
        Ok(gone)
    }
}

/// Some of the known files are tried first; only if none of them can be read it
/// is looked for others, as they may all have been renamed.
fn connected(path: &Path, known: &HashMap<PathBuf, Known>) -> Option<Place> {
    // Some disks are only mounted when their folder is entered.
    let place = fs::read_dir(path).and_then(|_| Place::of(path)).ok()?;
    let there = known.iter().filter(|(_, known)| known.is_there);
    let there: Vec<PathBuf> = there.map(|(path, _)| path.clone()).collect();
    if one_can_be_read(&place.real, &there) {
        return place.is_still_there().then_some(place);
    }
    let listing = list(&place, known, &HashMap::new(), &[], &AtomicBool::new(false));
    let is_there = matches!(listing, Ok(Some(listing)) if listing.is_disk_there(&place));
    is_there.then_some(place)
}
