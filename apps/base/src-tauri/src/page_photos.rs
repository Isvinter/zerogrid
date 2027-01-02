//! What the page of Base needs to change the photos in a finished calendar or review: where
//! they lie, and which others can be put there.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use core_book::calendar::{CalendarPhoto, FoundPhoto, NewPhoto, frame};
use core_book::when::LocalTime;
use core_book::{BookError, Crop, Rect, StoreError};
use serde::Serialize;
use uuid::Uuid;

use crate::error::{CommandError, CommandResult};
use crate::library::{self, Hit};
use crate::media;

/// In millimetres.
#[derive(Serialize)]
pub struct Size {
    width: f32,
    height: f32,
}

/// A4, wider than high.
pub const PAGE: Size = Size {
    width: 297.0,
    height: 210.0,
};

/// What is needed to choose the part of a photo. Without `Debug`, as all here: it is private.
#[derive(Serialize)]
pub struct ShownPhoto {
    /// In pixels, of the copy.
    pub width: u32,
    pub height: u32,
    /// The part shown.
    pub crop: Crop,
    /// Whether the user chose it.
    pub crop_edited: bool,
}

/// A photo in a field, with the part of it that is shown there.
pub fn shown_in(
    photos: &BTreeMap<Uuid, CalendarPhoto>,
    place: Rect,
    id: Uuid,
) -> Option<ShownPhoto> {
    let photo = photos.get(&id)?;
    let reckoned = || frame(&photo.shot(id), place).crop;
    Some(ShownPhoto {
        width: photo.width,
        height: photo.height,
        crop: photo.crop.unwrap_or_else(reckoned),
        crop_edited: photo.crop.is_some(),
    })
}

/// A photo that can be put on a page.
#[derive(Serialize)]
pub struct Candidate<P> {
    pub photo: Uuid,
    pub taken: Option<LocalTime>,
    /// Where it stands already: putting it elsewhere exchanges the two.
    pub at: Option<Place<P>>,
    pub picture: Picture,
}

#[derive(Serialize)]
pub struct Place<P> {
    pub page: P,
    pub field: usize,
}

/// The address of a small picture.
#[derive(Serialize)]
pub struct Picture {
    pub scheme: &'static str,
    pub path: String,
}

/// What a calendar or a review can offer for a page.
pub struct Offered<'a, P> {
    pub id: Uuid,
    /// That of its pictures.
    pub scheme: &'static str,
    /// Those it has.
    pub photos: &'a BTreeMap<Uuid, CalendarPhoto>,
    /// Where they stand.
    pub places: HashMap<Uuid, (P, usize)>,
    /// What is none for it. That is only offered if it stands on a page, to be exchanged.
    pub out: HashSet<Uuid>,
}

impl<P: Copy> Offered<'_, P> {
    fn is_offered(&self, photo: &Uuid) -> bool {
        !self.out.contains(photo) || self.places.contains_key(photo)
    }

    fn candidate(&self, photo: Uuid, taken: Option<LocalTime>, picture: Picture) -> Candidate<P> {
        let at = self.places.get(&photo);
        Candidate {
            photo,
            taken,
            at: at.map(|&(page, field)| Place { page, field }),
            picture,
        }
    }

    fn copy(&self, photo: Uuid) -> Picture {
        Picture {
            scheme: self.scheme,
            path: format!("{}/photo/{photo}?thumb", self.id),
        }
    }

    /// Of its own photos those of `which`. By date; those without one at the end.
    pub fn kept(&self, which: &BTreeSet<Uuid>) -> Vec<Candidate<P>> {
        let kept = self.photos.iter();
        let kept = kept.filter(|(photo, _)| which.contains(photo) && self.is_offered(photo));
        let kept = kept.map(|(id, photo)| self.candidate(*id, photo.taken, self.copy(*id)));
        let mut kept: Vec<Candidate<P>> = kept.collect();
        kept.sort_by_key(|one| (one.taken.is_none(), one.taken.map(|taken| taken.0)));
        kept
    }

    /// Of the photos of the library those that are not `kept`, in their order.
    pub fn others(
        &self,
        photos: Vec<(Hit, LocalTime)>,
        kept: &BTreeSet<Uuid>,
    ) -> Vec<Candidate<P>> {
        let others = photos.into_iter();
        let others = others.filter(|(hit, _)| !kept.contains(&hit.id) && self.is_offered(&hit.id));
        let others = others.map(|(Hit { id, tour }, taken)| {
            let picture = match self.photos.contains_key(&id) {
                true => self.copy(id),
                false => Picture {
                    scheme: if tour {
                        media::SCHEME
                    } else {
                        library::media::SCHEME
                    },
                    path: format!("{id}?thumb"),
                },
            };
            self.candidate(id, Some(taken), picture)
        });
        others.collect()
    }
}

/// The codes of a photo that is to come into a calendar or a review but cannot.
pub struct NoPhoto {
    /// Its file is not there.
    pub gone: &'static str,
    pub unreadable: &'static str,
    /// Of all else that goes wrong.
    pub failed: fn(StoreError) -> CommandError,
}

impl NoPhoto {
    fn gone(&self) -> CommandError {
        CommandError::new(self.gone, "the photo is not there")
    }

    /// The copy of a photo that was `found`, which `copy` makes.
    pub fn read_in(
        &self,
        found: Option<FoundPhoto>,
        copy: impl FnOnce(&FoundPhoto) -> Result<NewPhoto, StoreError>,
    ) -> CommandResult<NewPhoto> {
        let found = found.ok_or_else(|| self.gone())?;
        copy(&found).map_err(|error| match error {
            StoreError::Book(_) if !found.file.is_file() => self.gone(),
            StoreError::Book(BookError::Picture(_)) => {
                CommandError::new(self.unreadable, "the photo cannot be read")
            }
            // Of the disk, and may say where.
            StoreError::Book(_) => CommandError::new("io", "the photo cannot be copied"),
            error => (self.failed)(error),
        })
    }
}
