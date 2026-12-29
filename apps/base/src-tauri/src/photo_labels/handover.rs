//! The same photo may lie in a folder and in tours, whose photos are in another
//! database. What is known of one holds for all: the model is asked once.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_app::{App, AppError, TourPhotos};
use core_storage::{PhotoLabel, StorageError, TourPhoto};
use photo_library::{Label, Library, Owner, Seen, TourPrint};
use uuid::Uuid;

use super::Target;
use crate::account::Accounts;
use crate::books::owner_of;
use crate::error::{CommandError, CommandResult};
use crate::library::Photos;

/// What is done about files of tours whose content is not known.
#[derive(Clone, Copy, PartialEq)]
pub enum Files {
    /// They are left alone.
    Known,
    /// They are read, which takes a while for all of them.
    Read,
}

/// Reads the photos of tours that are new or changed, and hands labels over. Ends
/// early when another account is opened.
pub fn read_tours(app: &App, accounts: &Accounts, photos: &Photos) {
    let Ok(owner) = owner_of(accounts.scope()) else {
        return;
    };
    let go_on = || owner_of(accounts.scope()).is_ok_and(|open| open == owner);
    let twins = Twins::of(app, accounts, photos, owner, &go_on);
    if let Err(e) = twins.hand_over(Files::Read) {
        twins.complain(&e);
    }
}

/// Reads the photos of tours at once and hands labels over; returns how many.
#[cfg(test)]
pub fn hand_over(
    app: &App,
    accounts: &Accounts,
    photos: &Photos,
    owner: Owner,
    go_on: &dyn Fn() -> bool,
) -> CommandResult<usize> {
    Twins::of(app, accounts, photos, owner, go_on).hand_over(Files::Read)
}

/// Photos with the same content. Its functions wait for a change of the account,
/// so none may be called while a job is held.
pub struct Twins<'a> {
    app: &'a App,
    accounts: &'a Accounts,
    photos: &'a Photos,
    /// `None` if it cannot be opened: then no photo has a twin.
    library: Option<&'a Library>,
    owner: Owner,
    go_on: &'a dyn Fn() -> bool,
    /// Whether the owner has folders or has faces searched. Else files are read only
    /// if a photo was deleted.
    on: Cell<bool>,
    complained: Cell<bool>,
    seen: RefCell<Seen>,
}

impl<'a> Twins<'a> {
    pub fn of(
        app: &'a App,
        accounts: &'a Accounts,
        photos: &'a Photos,
        owner: Owner,
        go_on: &'a dyn Fn() -> bool,
    ) -> Self {
        Twins {
            app,
            accounts,
            photos,
            library: photos.library().ok(),
            owner,
            go_on,
            on: Cell::new(false),
            complained: Cell::new(false),
            seen: RefCell::default(),
        }
    }

    /// The library, if the photos of tours matter to it. That may change at any time.
    fn library(&self) -> CommandResult<Option<&'a Library>> {
        let Some(library) = self.library else {
            return Ok(None);
        };
        if !self.on.get() {
            if library.counts(self.owner)?.0 == 0 && !library.faces_on(self.owner)? {
                return Ok(None);
            }
            self.on.set(true);
        }
        Ok(Some(library))
    }

    /// To be asked while a job is held.
    fn may_store(&self) -> bool {
        (self.go_on)() && owner_of(self.accounts.scope()).is_ok_and(|open| open == self.owner)
    }

    /// Says once what is wrong with the library: it may be asked for each photo.
    /// Returns whether it was said.
    pub fn complain(&self, error: &CommandError) -> bool {
        let is_new = !self.complained.replace(true);
        if is_new {
            eprintln!("error: labels are not handed over: {}", error.code);
        }
        is_new
    }

    /// All photos of tours, with whether their files are here. `None`: another
    /// account is open. To be asked while a job is held.
    fn tour_photos(&self) -> CommandResult<Option<Vec<(TourPhoto, bool)>>> {
        let TourPhotos { scope, photos, .. } = self.app.tour_photos()?;
        let is_mine = self.may_store() && owner_of(scope).ok() == Some(self.owner);
        Ok(is_mine.then_some(photos))
    }

    /// The photos with a known content that the user deleted. Those that are only not
    /// here do not count: a sync may bring them back, as after an older backup was
    /// restored. To be asked while a job is held.
    fn deleted(&self, library: &Library) -> CommandResult<HashSet<Uuid>> {
        let (scope, mut deleted) = self.app.deleted_photos()?;
        let is_mine = || self.may_store() && owner_of(scope).ok() == Some(self.owner);
        // The tours of an account that could not take over its photos are not here.
        if deleted.is_empty() || !is_mine() || self.photos.are_meant_for_somebody() {
            return Ok(HashSet::new());
        }
        let known = library.tour_prints(self.owner)?;
        deleted.retain(|photo| known.contains_key(photo));
        Ok(deleted)
    }

    /// Forgets what is known of deleted photos, for good also what the user said of
    /// their faces. One of them may be in another tour or a folder by now, so nothing
    /// is while a folder is read or waits, nor before the contents of all other photos
    /// of tours are read. If that cannot be now, the next look does it.
    fn forget_deleted(&self, files: Files) -> CommandResult<()> {
        let Some(library) = self.library else {
            return Ok(());
        };
        let photos = {
            let _job = self.accounts.job();
            if self.deleted(library)?.is_empty() || self.photos.tidying(self.owner, None).is_err() {
                return Ok(());
            }
            self.tour_photos()?.unwrap_or_default()
        };
        let mut unreadable = HashSet::new();
        for (photo, _) in photos.into_iter().filter(|(_, here)| *here) {
            if !(self.go_on)() {
                return Ok(());
            }
            if self.print(library, photo.media, files)?.is_none() {
                if files == Files::Known {
                    return Ok(());
                }
                unreadable.insert(photo.media);
            }
        }
        let _job = self.accounts.job();
        // Meanwhile a folder or a photo may have come. No folder is read until the end.
        let Ok(_tidying) = self.photos.tidying(self.owner, None) else {
            return Ok(());
        };
        let Some(photos) = self.tour_photos()? else {
            return Ok(());
        };
        let known = library.tour_prints(self.owner)?;
        let is_new = |(photo, here): &(TourPhoto, bool)| {
            *here && !known.contains_key(&photo.media) && !unreadable.contains(&photo.media)
        };
        if photos.iter().any(is_new) {
            return Ok(());
        }
        Ok(library.forget_tour_prints(self.owner, &self.deleted(library)?)?)
    }

    /// Gives a photo the label the same content has elsewhere; both ways. Returns
    /// how many. No lock is held while a file is read, and `go_on` is asked between
    /// two of them.
    pub fn hand_over(&self, files: Files) -> CommandResult<usize> {
        self.forget_deleted(files)?;
        let Some(library) = self.library()? else {
            return Ok(0);
        };
        let photos = {
            let _job = self.accounts.job();
            self.tour_photos()?.unwrap_or_default()
        };
        let (mut labelled, mut unlabelled) = (Vec::new(), Vec::new());
        for (photo, here) in photos {
            match photo.label {
                Some(label) => labelled.push((photo.media, label)),
                None if here => unlabelled.push(photo.media),
                None => {}
            }
        }
        let mut given = 0;
        let mut of_tours = HashMap::new();
        for (photo, label) in labelled {
            if !(self.go_on)() {
                return Ok(given);
            }
            let Some(print) = self.print(library, photo, files)? else {
                continue;
            };
            let twin = library.content_with(self.owner, &print)?;
            if let Some(twin) = twin.filter(|twin| twin.label.is_none()) {
                given += usize::from(self.give(Target::Folder(twin.id), &label)?);
            }
            of_tours.insert(print, label);
        }
        for photo in unlabelled {
            if !(self.go_on)() {
                return Ok(given);
            }
            let Some(print) = self.print(library, photo, files)? else {
                continue;
            };
            let label = match of_tours.get(&print) {
                Some(label) => Some(label.clone()),
                None => self.label_in_folder(library, &print)?,
            };
            if let Some(label) = label {
                given += usize::from(self.give(Target::Tour(photo), &label)?);
            }
        }
        Ok(given)
    }

    /// Gives the photo the label of a twin; `false` if none has one.
    pub fn take_over(&self, photo: Target) -> CommandResult<bool> {
        let Some((library, print)) = self.content(photo)? else {
            return Ok(false);
        };
        if let Some(label) = self.label_in_folder(library, &print)? {
            return self.give(photo, &label);
        }
        for twin in library.tours_with(self.owner, &print)? {
            if let Some(Some(label)) = tour_label(self.app, twin)? {
                return self.give(photo, &label);
            }
        }
        Ok(false)
    }

    /// Gives the label of this photo to all its twins without one.
    pub fn share(&self, photo: Target, label: &PhotoLabel) -> CommandResult<()> {
        let Some((library, print)) = self.content(photo)? else {
            return Ok(());
        };
        if let Some(twin) = library.content_with(self.owner, &print)? {
            self.give(Target::Folder(twin.id), label)?;
        }
        for twin in library.tours_with(self.owner, &print)? {
            self.give(Target::Tour(twin), label)?;
        }
        Ok(())
    }

    /// The photo of the folders with the content of this one.
    pub fn in_folder(&self, photo: Target) -> CommandResult<Option<Uuid>> {
        let Some((library, print)) = self.content(photo)? else {
            return Ok(None);
        };
        Ok(library
            .content_with(self.owner, &print)?
            .map(|twin| twin.id))
    }

    /// The file of a photo, if it is there, and in a folder as it was read.
    pub fn file(&self, photo: Target) -> Option<PathBuf> {
        match photo {
            Target::Tour(photo) => self.app.photo_file(photo),
            Target::Folder(photo) => self.library?.file(self.owner, photo).unwrap_or_else(|e| {
                self.complain(&e.into());
                None
            }),
        }
    }

    /// Whether a folder with this photo, which could not be prepared, went. The
    /// disk is looked at, so no lock is held.
    pub fn is_folder_gone(&self, photo: Uuid) -> CommandResult<bool> {
        let Some(library) = self.library else {
            return Ok(false);
        };
        let gone = library.folders_gone(self.owner, photo, &mut self.seen.borrow_mut())?;
        Ok(!gone.is_empty())
    }

    /// `false`: the photo is gone, or has a label.
    pub fn lacks_label(&self, photo: Target) -> CommandResult<bool> {
        match photo {
            Target::Tour(photo) => Ok(tour_label(self.app, photo)?.is_some_and(|l| l.is_none())),
            Target::Folder(photo) => {
                let content = match self.library {
                    Some(library) => library.content(self.owner, photo)?,
                    None => None,
                };
                Ok(content.is_some_and(|content| content.label.is_none()))
            }
        }
    }

    /// Stores a label, if the photo is still there. Takes no job: whoever holds one
    /// has made sure that the account is the right one.
    pub fn store(&self, photo: Target, label: &PhotoLabel) -> CommandResult<bool> {
        match (photo, self.library) {
            (Target::Tour(photo), _) => Ok(self.app.set_photo_label(photo, label)?),
            (Target::Folder(photo), Some(library)) => {
                Ok(library.set_label(self.owner, photo, &to_folder(label))?)
            }
            (Target::Folder(_), None) => Ok(false),
        }
    }

    fn give(&self, photo: Target, label: &PhotoLabel) -> CommandResult<bool> {
        let _job = self.accounts.job();
        Ok(self.may_store() && self.lacks_label(photo)? && self.store(photo, label)?)
    }

    fn content(&self, photo: Target) -> CommandResult<Option<(&'a Library, [u8; 32])>> {
        let Some(library) = self.library()? else {
            return Ok(None);
        };
        let print = match photo {
            Target::Tour(photo) => self.print(library, photo, Files::Read)?,
            Target::Folder(photo) => library.content(self.owner, photo)?.map(|c| c.print),
        };
        Ok(print.map(|print| (library, print)))
    }

    fn label_in_folder(
        &self,
        library: &Library,
        print: &[u8; 32],
    ) -> CommandResult<Option<PhotoLabel>> {
        let twin = library.content_with(self.owner, print)?;
        Ok(twin.and_then(|twin| twin.label).map(to_tour))
    }

    /// The content of a tour photo, if it is known or the file may be read. Without
    /// the file, what is known of it holds.
    fn print(
        &self,
        library: &Library,
        photo: Uuid,
        files: Files,
    ) -> CommandResult<Option<[u8; 32]>> {
        // Asked each time: another thread may have read the file meanwhile.
        let known = library.tour_print(self.owner, photo)?;
        let Some(file) = self.app.photo_file(photo) else {
            return Ok(known.map(|known| known.print));
        };
        if let Some(known) = known.filter(|known| known.is_of(&file)) {
            return Ok(Some(known.print));
        }
        if files == Files::Known {
            return Ok(None);
        }
        let Some(read) = TourPrint::read(&file) else {
            return Ok(None);
        };
        let _job = self.accounts.job();
        if !self.may_store() {
            return Ok(None);
        }
        library.put_tour_print(self.owner, photo, &read)?;
        Ok(Some(read.print))
    }
}

/// `None`: the photo is gone.
fn tour_label(app: &App, photo: Uuid) -> CommandResult<Option<Option<PhotoLabel>>> {
    match app.photo_label(photo) {
        Ok(label) => Ok(Some(label)),
        Err(AppError::Storage(StorageError::NotFound(_))) => Ok(None),
        Err(e) => Err(e.into()),
    }
}

fn to_folder(label: &PhotoLabel) -> Label {
    Label {
        kind: label.kind.clone(),
        people: label.people,
        words: label.words.clone(),
        sentence: label.sentence.clone(),
        model: label.model.clone(),
        version: label.version,
        made_at_ms: label.made_at_ms,
    }
}

pub fn to_tour(label: Label) -> PhotoLabel {
    PhotoLabel {
        kind: label.kind,
        people: label.people,
        words: label.words,
        sentence: label.sentence,
        model: label.model,
        version: label.version,
        made_at_ms: label.made_at_ms,
    }
}
