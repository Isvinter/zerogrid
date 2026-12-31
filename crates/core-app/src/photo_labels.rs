//! What the photos of the open account show, as a model described them, and
//! which photos nobody has described yet. Nothing of it is synchronised, so
//! nothing here wakes the synchronisation.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_storage::{LabelledPhoto, PhotoLabel, Scope, StorageError, TourHead, TourPhoto};
use uuid::Uuid;

use crate::media::is_media_path;
use crate::{App, AppError};

/// Among which photos of tours to look; those of others are never found.
#[derive(Debug, Clone, Copy)]
pub enum PhotoRange<'a> {
    All,
    Tours(&'a [Uuid]),
    Photos(&'a [Uuid]),
}

/// Photos of tours, the ones with a label and the ones without, both read at
/// the same moment.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PhotosByLabel {
    pub labelled: Vec<LabelledPhoto>,
    /// Those whose files are here.
    pub unlabelled: Vec<Uuid>,
    /// How many others have no label, as their files are not here.
    pub missing_files: usize,
}

/// All photos of the tours, and whose they are.
#[derive(Debug, Clone, PartialEq)]
pub struct TourPhotos {
    pub scope: Scope,
    /// As [`App::photo_changes`] had it when they were read.
    pub changes: u64,
    /// With whether the file is here.
    pub photos: Vec<(TourPhoto, bool)>,
}

impl App {
    /// Whose tours are seen now, and a number that is another one after every
    /// change of the database: what [`App::tour_photos`] gave holds until then.
    pub fn photo_changes(&self) -> (Scope, u64) {
        let inner = self.shared.inner();
        (inner.storage.scope(), inner.storage.changes())
    }

    /// The photos of all tours, with a label and without. Reads all labels.
    pub fn tour_photos(&self) -> Result<TourPhotos, AppError> {
        let (scope, changes, photos) = {
            let inner = self.shared.inner();
            let storage = &inner.storage;
            (
                storage.scope(),
                storage.changes(),
                storage.tour_photos(None)?,
            )
        };
        // The disk is asked without the lock.
        let photos = photos.into_iter().map(|photo| self.with_file(photo));
        Ok(TourPhotos {
            scope,
            changes,
            photos: photos.collect(),
        })
    }

    /// Whose tours are seen now, and their photos that were deleted, alone or with
    /// their tour. Only of these it is sure: others may just not be here (yet).
    pub fn deleted_photos(&self) -> Result<(Scope, HashSet<Uuid>), AppError> {
        let inner = self.shared.inner();
        Ok((inner.storage.scope(), inner.storage.deleted_photos()?))
    }

    /// The photos of tours in this range, in the order of all; whether their files are
    /// there is not looked at.
    pub fn photos_within(&self, range: PhotoRange) -> Result<Vec<TourPhoto>, AppError> {
        let tours = match range {
            PhotoRange::Tours(tours) => Some(tours),
            PhotoRange::All | PhotoRange::Photos(_) => None,
        };
        let mut photos = self.shared.inner().storage.tour_photos(tours)?;
        if let PhotoRange::Photos(only) = range {
            let only: HashSet<&Uuid> = only.iter().collect();
            photos.retain(|photo| only.contains(&photo.media));
        }
        Ok(photos)
    }

    /// One of [`App::tour_photos`].
    pub fn tour_photo(&self, media: Uuid) -> Result<(TourPhoto, bool), AppError> {
        let photos = {
            let inner = self.shared.inner();
            let tour = inner.storage.media(media)?.track_id;
            inner.storage.tour_photos(Some(&[tour]))?
        };
        let photo = photos.into_iter().find(|photo| photo.media == media);
        let photo = photo.ok_or(StorageError::NotFound(media))?;
        Ok(self.with_file(photo))
    }

    fn with_file(&self, photo: TourPhoto) -> (TourPhoto, bool) {
        let here = self.has_file(&photo);
        (photo, here)
    }

    /// Whether the file of the photo is here now.
    pub fn has_file(&self, photo: &TourPhoto) -> bool {
        let file = photo.file.as_deref().filter(|file| is_media_path(file));
        file.is_some_and(|file| self.shared.data_dir.join(file).is_file())
    }

    /// Reads all labels in the range: not for each step of something long.
    pub fn photos_by_label(&self, range: PhotoRange) -> Result<PhotosByLabel, AppError> {
        let tours = match range {
            PhotoRange::Tours(tours) => Some(tours),
            PhotoRange::All | PhotoRange::Photos(_) => None,
        };
        let only: Option<HashSet<Uuid>> = match range {
            PhotoRange::Photos(photos) => Some(photos.iter().copied().collect()),
            PhotoRange::All | PhotoRange::Tours(_) => None,
        };
        let asked_for = |id: &Uuid| only.as_ref().is_none_or(|only| only.contains(id));
        let mut found = PhotosByLabel::default();
        let mut files = Vec::new();
        {
            let inner = self.shared.inner();
            let storage = &inner.storage;
            found.labelled = storage.photo_labels(tours)?;
            found.labelled.retain(|photo| asked_for(&photo.media));
            // Tour by tour: asking for each photo takes ten times as long.
            let mut of_tour: HashMap<Uuid, Option<String>> = HashMap::new();
            for id in storage.photos_without_label(tours)? {
                if !asked_for(&id) {
                    continue;
                }
                if !of_tour.contains_key(&id) {
                    let media = storage.list_media(storage.media(id)?.track_id)?;
                    of_tour = media.into_iter().map(|m| (m.id, m.file)).collect();
                }
                files.push((id, of_tour.remove(&id).flatten()));
            }
        }
        // The disk is asked without the lock.
        for (id, file) in files {
            let file = file.filter(|file| is_media_path(file));
            match file.is_some_and(|file| self.shared.data_dir.join(file).is_file()) {
                true => found.unlabelled.push(id),
                false => found.missing_files += 1,
            }
        }
        Ok(found)
    }

    /// The label of one photo, if it has one.
    pub fn photo_label(&self, media: Uuid) -> Result<Option<PhotoLabel>, AppError> {
        let inner = self.shared.inner();
        let tour = inner.storage.media(media)?.track_id;
        let labels = inner.storage.photo_labels(Some(&[tour]))?;
        let found = labels.into_iter().find(|photo| photo.media == media);
        Ok(found.map(|photo| photo.label))
    }

    /// `false`: the photo is gone, or not one of a tour of the open account.
    pub fn set_photo_label(&self, media: Uuid, label: &PhotoLabel) -> Result<bool, AppError> {
        Ok(self.shared.inner().storage.set_photo_label(media, label)?)
    }

    /// The file of a photo, if it is here.
    pub fn photo_file(&self, media: Uuid) -> Option<PathBuf> {
        self.media_path(media).filter(|file| file.is_file())
    }

    /// Name and beginning of these tours; without those that are gone.
    pub fn tour_heads(&self, tours: &HashSet<Uuid>) -> Result<HashMap<Uuid, TourHead>, AppError> {
        let tours: Vec<Uuid> = tours.iter().copied().collect();
        let heads = self.shared.inner().storage.tour_heads(&tours)?;
        Ok(heads.into_iter().map(|head| (head.id, head)).collect())
    }

    /// Where each tour of the open account begins, latitude and longitude; without those
    /// that have no points here. Quick, as no line is read.
    pub fn tour_begins(&self) -> Result<HashMap<Uuid, [f64; 2]>, AppError> {
        let begins = self.shared.inner().storage.tour_begins()?;
        Ok(begins.into_iter().collect())
    }
}
