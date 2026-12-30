//! Photos the user found, which come into a calendar that is made.

use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use uuid::Uuid;

use super::Calendars;
use crate::BookError;
use crate::calendar::{Calendar, CalendarEdit, CalendarPhoto, tones};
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

/// A photo that is to come into a calendar with [`Calendars::edit`]. Until then its
/// copy has another name, and goes if it does not come.
#[derive(Debug)]
pub struct NewPhoto {
    pub(super) id: Uuid,
    pub(super) photo: CalendarPhoto,
    pub(super) copy: Part,
}

/// A file that is only there as long as this is, unless it gets another name.
#[derive(Debug)]
pub(super) struct Part(pub(super) PathBuf);

impl Drop for Part {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

impl NewPhoto {
    pub(super) fn make_known(&self, calendar: &mut Calendar, edit: &CalendarEdit) {
        // It counts as much as the one it comes for, so it most likely gets its field.
        let gone = edit.brings().and_then(|(_, page, field)| {
            let photo = calendar.on_page(page).into_iter().nth(field)??;
            calendar.photos.get(&photo)
        });
        let weight = gone.map_or(UNJUDGED, |photo| photo.weight);
        let photo = CalendarPhoto {
            weight,
            ..self.photo.clone()
        };
        calendar.photos.insert(self.id, photo);
    }

    /// Gives the copy its name in `photos`, for good. A copy from before, of a step,
    /// is replaced, not written into: a copy of the calendar may share it.
    pub(super) fn put_into(self, photos: &Path) -> Result<(), StoreError> {
        fs::rename(&self.copy.0, photos.join(format!("{}.jpg", self.id)))?;
        Ok(sync_dir(photos)?)
    }
}

impl Calendars {
    /// Copies and measures a photo for a calendar. Takes a while, and nobody waits for
    /// it meanwhile.
    pub fn new_photo(&self, id: Uuid, found: &FoundPhoto) -> Result<NewPhoto, StoreError> {
        // Only into the folder of a calendar. What a crash leaves is cleared away.
        self.state(id)?;
        let photos = self.folder(id).join(PHOTOS);
        let name = format!("{}.{}.part", found.id, Uuid::now_v7());
        let copy = Part(photos.join(name));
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
            photo,
            copy,
        })
    }
}

/// The copy was just written, so the photo is not to blame.
fn unread(error: BookError) -> BookError {
    BookError::Io(error.to_string())
}
