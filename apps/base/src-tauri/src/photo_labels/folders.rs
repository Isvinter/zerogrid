//! The photos of all folders, as the runs and the page see them.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use core_app::{App, PhotoRange};
use core_storage::Scope;
use photo_library::{FolderState, Library, Owner, TourPrint};
use serde::Serialize;
use uuid::Uuid;

use super::{PhotoLabels, Progress};
use crate::books::owner_of;
use crate::error::CommandResult;
use crate::library::Photos;

/// How many seconds a photo takes, before any was timed.
const SECONDS_EACH: f64 = 2.0;

/// What the page shows of the labels of all photos, of tours and folders.
#[derive(Debug, PartialEq, Serialize)]
pub struct LibraryLabelState {
    /// Each content counts once, here and in `all`.
    pub labelled: usize,
    /// Without those that have no label and whose files are not here.
    pub all: usize,
    /// How many more have no label, as their folders are not connected.
    pub away: usize,
    pub running: Option<Progress>,
    /// A code: why the last run ended early.
    pub problem: Option<&'static str>,
    /// How long a photo takes, without waiting for books and texts.
    pub seconds_each: f64,
}

/// A content, wherever it is.
#[derive(PartialEq, Eq, Hash)]
enum Content {
    Known([u8; 32]),
    /// A photo of a tour whose file was not read yet.
    Tour(Uuid),
}

/// What is known of a content in all its places.
#[derive(Default)]
struct Known {
    labelled: bool,
    here: bool,
}

/// The folders that were connected when they were last looked at.
fn connected(library: &Library, owner: Owner) -> CommandResult<HashSet<Uuid>> {
    let folders = library.folders(owner)?.into_iter();
    let ready = folders.filter(|folder| folder.state == FolderState::Ready);
    Ok(ready.map(|folder| folder.id).collect())
}

/// A photo of the folders that a run can label.
pub struct Open {
    pub id: Uuid,
    /// Photos of tours that are known to be the same.
    pub tours: Vec<Uuid>,
}

/// Those without a label that are connected. The newest first.
pub fn open(app: &App, library: &Library, owner: Owner) -> CommandResult<Vec<Open>> {
    let connected = connected(library, owner)?;
    let mut of_tours: HashMap<[u8; 32], Vec<(Uuid, TourPrint)>> = HashMap::new();
    for (photo, print) in library.tour_prints(owner)? {
        of_tours
            .entry(print.print)
            .or_default()
            .push((photo, print));
    }
    let is_same = |(photo, print): &&(Uuid, TourPrint)| {
        app.photo_file(*photo)
            .is_some_and(|file| print.is_of(&file))
    };
    let mut photos = library.photos(owner)?;
    photos.retain(|photo| {
        let mut folders = photo.folders.iter();
        photo.label.is_none() && folders.any(|folder| connected.contains(folder))
    });
    let open = photos.into_iter().map(|photo| {
        let twins = of_tours.get(&photo.print).into_iter().flatten();
        Open {
            id: photo.id,
            tours: twins.filter(is_same).map(|(photo, _)| *photo).collect(),
        }
    });
    Ok(open.collect())
}

impl PhotoLabels {
    pub fn told_of_library(
        &self,
        app: &App,
        photos: &Photos,
        scope: Scope,
    ) -> CommandResult<LibraryLabelState> {
        let (library, owner) = (photos.library()?, owner_of(scope)?);
        let of_tours = app.photos_by_label(PhotoRange::All)?;
        let prints = library.tour_prints(owner)?;
        let connected = connected(library, owner)?;
        let mut contents: HashMap<Content, Known> = HashMap::new();
        let mut note = |content, labelled, here| {
            let known = contents.entry(content).or_default();
            known.labelled |= labelled;
            known.here |= here;
        };
        let of_tour = |photo: Uuid| match prints.get(&photo) {
            Some(known) => Content::Known(known.print),
            None => Content::Tour(photo),
        };
        for photo in &of_tours.labelled {
            note(of_tour(photo.media), true, true);
        }
        for photo in &of_tours.unlabelled {
            note(of_tour(*photo), false, true);
        }
        for photo in library.photos(owner)? {
            let here = photo
                .folders
                .iter()
                .any(|folder| connected.contains(folder));
            note(Content::Known(photo.print), photo.label.is_some(), here);
        }
        let labelled = contents.values().filter(|known| known.labelled).count();
        let away = contents
            .values()
            .filter(|known| !known.labelled && !known.here);
        let away = away.count();
        let state = self.state();
        Ok(LibraryLabelState {
            labelled,
            all: contents.len() - away,
            away,
            running: state.progress_of(owner),
            problem: state.problem,
            seconds_each: match state.took.len() {
                0 => SECONDS_EACH,
                n => state.took.iter().sum::<Duration>().as_secs_f64() / n as f64,
            },
        })
    }
}
