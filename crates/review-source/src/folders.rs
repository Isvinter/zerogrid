//! The photos of the folders, and where they are now.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use core_app::TourPath;
use core_book::{LocalTime, read_taken};
use photo_library::{Library, LibraryError, LibraryPhoto, Owner};
use uuid::Uuid;

use crate::Asked;
use crate::way::{NEAR_M, PLACED_MS};

const HOUR_MS: i64 = 3_600_000;
/// How far clocks are behind UTC and ahead of it at most.
const BEHIND_MS: i64 = 12 * HOUR_MS;
const AHEAD_MS: i64 = 14 * HOUR_MS;
/// The most files opened to learn the clock of one recording.
const OPENED: usize = 30;

/// Without `Debug`: it is private.
pub struct Folders {
    pub photos: Vec<LibraryPhoto>,
    files: HashMap<Uuid, PathBuf>,
    away: HashSet<Uuid>,
}

impl Folders {
    pub fn read(library: &Library, owner: Owner) -> Result<Folders, LibraryError> {
        let reachable = library.reachable(owner)?;
        Ok(Folders {
            photos: library.photos(owner)?,
            files: reachable.files,
            away: reachable.away.into_iter().collect(),
        })
    }

    /// `None` if no folder that has it is connected.
    pub fn file(&self, photo: &LibraryPhoto) -> Option<&Path> {
        self.files.get(&photo.id).map(PathBuf::as_path)
    }

    /// How many of those asked for are not connected.
    pub fn away(&self, asked: &Asked) -> usize {
        self.away.iter().filter(|id| asked.has_folder(id)).count()
    }

    /// When a photo was taken on this path between two UTC times, by its place and what
    /// its file says of the clock, and how far that was ahead of UTC. Any folder may
    /// have it: the days of a tour are the same whatever a review is made from.
    pub fn clock_on(&self, path: &TourPath, (begin, end): (i64, i64)) -> Option<(LocalTime, i32)> {
        let near = begin.saturating_sub(PLACED_MS)..=end.saturating_add(PLACED_MS);
        let around = near.start().saturating_sub(BEHIND_MS)..=near.end().saturating_add(AHEAD_MS);
        let on_it = self.photos.iter().filter_map(|photo| {
            let taken = photo.taken.filter(|taken| !taken.day_only)?;
            let [lat, lon] = photo.place?;
            let fits = around.contains(&taken.local_ms) && path.is_near(lat, lon, NEAR_M);
            self.file(photo).filter(|_| fits)
        });
        on_it.take(OPENED).find_map(|file| {
            let taken = read_taken(file)?;
            let offset = taken.offset_min?;
            let utc = taken.local.0 - i64::from(offset) * 60_000;
            near.contains(&utc).then_some((taken.local, offset))
        })
    }
}
