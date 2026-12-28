//! What the photos of the open account show, as a model described them, and
//! which photos nobody has described yet. Nothing of it is synchronised, so
//! nothing here wakes the synchronisation.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_storage::{LabelledPhoto, PhotoLabel};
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

/// What a list of photos says of their tour.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TourHead {
    pub name: Option<String>,
    pub started_at_ms: Option<i64>,
    pub created_at_ms: i64,
}

impl App {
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

    /// What a list of photos says of these tours; without those that are gone
    /// or cannot be read. The beginning of a tour is looked for among all its
    /// points, so name only tours that are shown.
    pub fn tour_heads(&self, tours: &HashSet<Uuid>) -> HashMap<Uuid, TourHead> {
        let inner = self.shared.inner();
        let head = |id: &Uuid| {
            let tour = inner.storage.track(*id).ok()?;
            let head = TourHead {
                name: tour.name,
                started_at_ms: tour.started_at_ms,
                created_at_ms: tour.created_at_ms,
            };
            Some((*id, head))
        };
        tours.iter().filter_map(head).collect()
    }
}
