//! Photos the user found, which come into a calendar or a review that is made.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::Calendars;
use crate::BookError;
use crate::calendar::choice::Photos;
use crate::calendar::{CalendarPhoto, tones};
use crate::folders::sync_dir;
use crate::picture::copy_for_book;
use crate::store::{PHOTOS, StoreError};
use crate::when::LocalTime;

/// Of a photo in an empty field, which nobody has judged: neither good nor bad.
const UNJUDGED: f32 = 0.5;

/// Any photo there is, whenever it was taken.
#[derive(Clone, PartialEq)]
pub struct FoundPhoto {
    pub id: Uuid,
    pub file: PathBuf,
    /// Midnight, if only the day is known.
    pub taken: Option<LocalTime>,
    /// As those of an [`Offer`](crate::calendar::Offer).
    pub faces: Vec<[f32; 4]>,
    /// Other ids of the same content: it may be in a calendar under one of them.
    pub also: Vec<Uuid>,
}

/// Without file and time, which are private.
impl fmt::Debug for FoundPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("FoundPhoto")
            .field("id", &self.id)
            .field("faces", &self.faces.len())
            .finish_non_exhaustive()
    }
}

/// A photo that is to come into a calendar with [`Calendars::edit`], or into a review. Until
/// then its copy has another name, and goes if it does not come.
pub struct NewPhoto {
    pub(crate) id: Uuid,
    pub(super) also: Vec<Uuid>,
    pub(super) photo: CalendarPhoto,
    pub(super) copy: Part,
}

/// Without its copy: a path is private.
impl fmt::Debug for NewPhoto {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("NewPhoto")
            .field("id", &self.id)
            .field("photo", &self.photo)
            .finish_non_exhaustive()
    }
}

/// A file that is only there as long as this is, unless it gets another name.
pub(super) struct Part(pub(super) PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl NewPhoto {
    /// Copies and measures a photo for the folder of copies of a calendar or a review.
    /// Takes a while.
    pub(crate) fn of(found: &FoundPhoto, copies: &Path) -> Result<NewPhoto, StoreError> {
        let name = format!("{}.{}.part", found.id, Uuid::now_v7());
        let copy = Part(copies.join(name));
        let measured = copy_for_book(&found.file, &copy.0)?;
        let photo = CalendarPhoto {
            taken: found.taken,
            width: measured.width,
            height: measured.height,
            middle: measured.middle,
            faces: found.faces.clone(),
            weight: UNJUDGED,
            crop: None,
            // For none: only those of the shortlist fill a field by themselves.
            months: Vec::new(),
            tones: tones(&copy.0).map_err(unread)?,
        };
        Ok(NewPhoto {
            id: found.id,
            also: found.also.clone(),
            photo,
            copy,
        })
    }

    /// The id under which this photo is known already to who has these `photos`, with their
    /// copies in `copies`: its own, one the library knows for the same content, or that of
    /// a photo with the same copy.
    pub(crate) fn known_in(&self, photos: &Photos, copies: &Path) -> Option<Uuid> {
        let is_there = |id: &&Uuid| photos.contains_key(*id);
        let mut ids = [&self.id].into_iter().chain(&self.also);
        if let Some(id) = ids.find(is_there) {
            return Some(*id);
        }
        let size = |file: &Path| Some(fs::metadata(file).ok()?.len());
        let new_size = size(&self.copy.0)?;
        let file = |id: &Uuid| copies.join(format!("{id}.jpg"));
        let as_long = photos.keys().map(|id| (id, file(id)));
        let mut as_long = as_long
            .filter(|(_, copy)| size(copy) == Some(new_size))
            .peekable();
        as_long.peek()?;
        let new = fs::read(&self.copy.0).ok()?;
        let same = as_long.find(|(_, copy)| fs::read(copy).is_ok_and(|old| old == new));
        same.map(|(id, _)| *id)
    }

    /// Adds it to `photos`. It counts as much as the one it comes for, so it most likely
    /// gets its field.
    pub(crate) fn make_known(&self, photos: &mut Photos, comes_for: Option<Uuid>) {
        let gone = comes_for.and_then(|id| photos.get(&id));
        let weight = gone.map_or(UNJUDGED, |photo| photo.weight);
        let photo = CalendarPhoto {
            weight,
            ..self.photo.clone()
        };
        photos.insert(self.id, photo);
    }

    /// Gives the copy its name in `photos`, for good. A copy from before, of a step,
    /// is replaced, not written into: a copy of the whole may share it.
    pub(crate) fn put_into(&self, photos: &Path) -> Result<(), StoreError> {
        fs::rename(&self.copy.0, photos.join(format!("{}.jpg", self.id)))?;
        Ok(sync_dir(photos)?)
    }
}

#[cfg(test)]
impl NewPhoto {
    /// As [`NewPhoto::of`] leaves it, with this for its copy.
    pub(crate) fn made_up(
        id: Uuid,
        also: &[Uuid],
        photo: CalendarPhoto,
        copies: &Path,
        content: &str,
    ) -> NewPhoto {
        let copy = Part(copies.join(format!("{id}.{}.part", Uuid::now_v7())));
        fs::write(&copy.0, content).unwrap();
        NewPhoto {
            id,
            also: also.to_vec(),
            photo,
            copy,
        }
    }
}

impl Calendars {
    /// Copies and measures a photo for a calendar. Takes a while, and nobody waits for
    /// it meanwhile.
    pub fn new_photo(&self, id: Uuid, found: &FoundPhoto) -> Result<NewPhoto, StoreError> {
        // Only into the folder of a calendar. What a crash leaves is cleared away.
        self.state(id)?;
        NewPhoto::of(found, &self.folder(id).join(PHOTOS))
    }
}

/// The copy was just written, so the photo is not to blame.
fn unread(error: BookError) -> BookError {
    BookError::Io(error.to_string())
}
