//! Changing a finished book: the edits of the page, the photos that can take
//! the place of another one, and texts written anew.

use std::collections::{BTreeSet, HashSet};
use std::fs::File;
use std::path::Path;

use core_app::{App, PhotoRange};
use core_book::{
    Book, Done, Edit, EditError, Measured, ModelError, PHOTOS, Photo, Source, Spot, StoreError,
    WISH_CHARS, Which, add_photo, apply, copy_for_book, days, is_no_photo, kept_out, rewrite,
    spots, texts_on,
};
use core_storage::Scope;
use tempfile::TempPath;
use uuid::Uuid;

use super::forms::{Candidate, Candidates, OpenBook};
use super::{Books, not_found, without_path};
use crate::book_models::writer;
use crate::error::{CommandError, CommandResult};
use crate::making::busy;

#[cfg(test)]
mod tests;

/// A photo of the tours that is to come into the book, with its copy under
/// another name yet.
struct NewPhoto {
    /// Its place in [`Book::days`].
    day: usize,
    photo: Photo,
    measured: Measured,
    copy: TempPath,
}

impl NewPhoto {
    /// Within a change of the book, as [`core_book::Store::tidy`] wants it.
    fn put_into(self, book: &mut Book, photos: &Path) -> Result<(), StoreError> {
        // Another change may have brought it meanwhile.
        if book.photos.contains_key(&self.photo.id) {
            return Ok(());
        }
        let copy = photos.join(format!("{}.jpg", self.photo.id));
        self.copy.persist(copy).map_err(|e| e.error)?;
        // Else a power cut could leave a book without its photo.
        File::open(photos)?.sync_all()?;
        add_photo(book, self.day, &self.photo, &self.measured);
        Ok(())
    }
}

impl Books {
    /// Changes a book and gives it back; if that fails, nothing changed, but for
    /// `io`: the disk may have failed after the change was stored. The one that is
    /// being made is `book_busy`, whatever else is being made.
    pub(super) fn edit(
        &self,
        app: &App,
        scope: Scope,
        id: Uuid,
        edit: Edit,
    ) -> CommandResult<OpenBook> {
        // Whose it is comes first: another account does not learn of it.
        self.state(scope, id)?;
        if self.making.is_making(id) {
            return Err(busy());
        }
        let book = self.store.book(id)?;
        let new = self.new_photo(app, id, &book, &edit)?;
        self.store_edit(id, edit, new)?;
        self.open(scope, id)
    }

    /// Changes the stored book, with the photo that comes into it for that.
    fn store_edit(&self, id: Uuid, edit: Edit, new: Option<NewPhoto>) -> CommandResult<()> {
        let brings_one = new.is_some();
        let photos = self.store.folder(id).join(PHOTOS);
        let changed = self.store.change(id, |book| {
            if let Some(new) = new {
                new.put_into(book, &photos)?;
            }
            Ok(apply(book, edit)?)
        });
        // The copy of an edit that failed goes, and what a crash left. One that
        // another edit brings has its name only once its book names it.
        if brings_one {
            self.store.tidy(id);
        }
        Ok(changed?)
    }

    /// The photo an edit names that is not in the book, copied and measured;
    /// `None` if it needs none.
    fn new_photo(
        &self,
        app: &App,
        id: Uuid,
        book: &Book,
        edit: &Edit,
    ) -> CommandResult<Option<NewPhoto>> {
        let Edit::Replace {
            spread,
            photo,
            with: Some(with),
        } = *edit
        else {
            return Ok(None);
        };
        if book.photos.contains_key(&with) {
            return Ok(None);
        }
        let day = day_of(book, spread, photo)?;
        let mut of_day = photos_of(&self.source(id).unwrap_or_default(), day).into_iter();
        let mut photo = of_day.find(|p| p.id == with).ok_or(EditError::NotHere)?;
        photo.file = app
            .media_path(with)
            .filter(|file| file.is_file())
            .ok_or_else(|| CommandError::new("book_photo_gone", "the photo is not there"))?;
        let copy = tempfile::Builder::new()
            // Cleared away by the store, should Base end in between.
            .suffix(".part")
            .tempfile_in(self.store.folder(id).join(PHOTOS))
            .map_err(|e| StoreError::from(without_path(e)))?
            .into_temp_path();
        let measured = copy_for_book(&photo.file, &copy).map_err(CommandError::photo)?;
        Ok(Some(NewPhoto {
            day,
            photo,
            measured,
            copy,
        }))
    }

    /// What a book was made of; `None` if that cannot be read. The book is healthy
    /// all the same.
    fn source(&self, id: Uuid) -> Option<Source> {
        let source = self.store.source(id, &|_| None);
        source
            .map_err(|e| eprintln!("error: the source of a book cannot be read: {e}"))
            .ok()
    }

    /// The photos of its tours whose words tell that they are none for a book. They may have
    /// got these after it was made.
    fn out_by_words(&self, app: &App, id: Uuid) -> CommandResult<Vec<Uuid>> {
        let tours = self.store.state(id)?.order.tours;
        let photos = app.photos_within(PhotoRange::Tours(&tours))?.into_iter();
        let out = photos.filter(|photo| {
            let label = photo.label.as_ref();
            label.is_some_and(|label| is_no_photo(&label.words))
        });
        Ok(out.map(|photo| photo.media).collect())
    }

    /// What can stand in the place of `photo`, shown on `spread` or, without
    /// one, on the cover: the others of its day, or all others of the book.
    pub(super) fn candidates(
        &self,
        app: &App,
        scope: Scope,
        id: Uuid,
        spread: Option<usize>,
        photo: Uuid,
    ) -> CommandResult<Candidates> {
        let book = self.book(scope, id)?;
        let seen: BTreeSet<Uuid> = (0..book.spreads.len())
            .filter(|&i| !book.spreads[i].left_out())
            .flat_map(|i| spots(&book, i))
            .filter_map(|(spot, _)| match spot {
                Spot::Photo(photo) => Some(photo),
                _ => None,
            })
            .collect();
        let known = self.store.done(id).map_err(CommandError::from);
        let known = known.and_then(|done| Ok((done, self.out_by_words(app, id)?)));
        let (done, by_words, unread) = match known {
            Ok((done, by_words)) => (done, by_words, None),
            // Nobody can tell which are none for a book, so all may be.
            Err(error) => (Done::default(), Vec::new(), Some(error.code)),
        };
        let mut out: HashSet<Uuid> = book.photos.keys().copied().collect();
        out.retain(|photo| done.is_out(*photo));
        out.extend(by_words);
        let (of_book, of_tours) = match spread {
            Some(spread) => {
                let day = day_of(&book, spread, photo)?;
                let source = self.source(id).unwrap_or_default();
                out.extend(kept_out(&source, &done));
                (book.days[day].photos.clone(), photos_of(&source, day))
            }
            None if *book.cover.shown() == Some(photo) => {
                let days = book.days.iter();
                (days.flat_map(|day| day.photos.clone()).collect(), vec![])
            }
            None => return Err(EditError::NotHere.into()),
        };
        let is_unfit = |photo: &Uuid| {
            let is_out = unread.is_some() || out.contains(photo);
            is_out && !seen.contains(photo)
        };
        let mut photos: Vec<Candidate> = of_book
            .into_iter()
            .filter(|other| *other != photo)
            .map(|photo| Candidate {
                photo,
                used: seen.contains(&photo),
                taken: book.photos.get(&photo).and_then(|p| p.taken),
                in_book: true,
                unfit: is_unfit(&photo),
            })
            .collect();
        // What could not be read then is told in the remarks of the book.
        let unreadable = done.unreadable;
        let mut gone = 0;
        for new in of_tours {
            if book.photos.contains_key(&new.id) || unreadable.contains_key(&new.id) {
                continue;
            }
            match app.media_path(new.id).is_some_and(|file| file.is_file()) {
                true => photos.push(Candidate {
                    photo: new.id,
                    used: false,
                    taken: new.taken,
                    in_book: false,
                    unfit: is_unfit(&new.id),
                }),
                false => gone += 1,
            }
        }
        photos.sort_by_key(|p| (p.used, p.taken.is_none(), p.taken));
        Ok(Candidates {
            photos,
            gone,
            unread,
        })
    }

    /// Another text from the model for a place of a book; stores nothing, and
    /// the book can be changed meanwhile. `None`: the model had none that is
    /// good enough, or there is nothing to write from. `wish`: what the user wants
    /// of it. One at a time, and not while a book is being made: the model has
    /// one thing to do at a time.
    pub(super) fn rewrite(
        &self,
        scope: &dyn Fn() -> Scope,
        id: Uuid,
        which: Which,
        wish: Option<&str>,
    ) -> CommandResult<Option<String>> {
        let asked_by = scope();
        let book = self.book(asked_by, id)?;
        if wish.is_some_and(|wish| wish.chars().count() > WISH_CHARS) {
            return Err(CommandError::new("wish_too_long", "the wish is too long"));
        }
        if self.making.is_busy() {
            return Err(busy());
        }
        let _alone = self.alone().ok_or_else(|| {
            CommandError::new("book_rewriting", "a text is being written already")
        })?;
        let is_there = match which {
            Which::Title => true,
            Which::Caption(photo) => book.photos.contains_key(&photo),
            _ => (0..book.spreads.len()).any(|i| texts_on(&book, i).contains(&which)),
        };
        if !is_there {
            return Err(EditError::NotHere.into());
        }
        let of_caption = matches!(which, Which::Caption(_));
        let writer = writer(&self.settings(), of_caption)
            .map_err(|code| CommandError::new(code, "no model can write"))?;
        // A caption needs nothing of the source: the photo is in the book.
        let source = match of_caption {
            true => Some(Source::default()),
            false => self.source(id),
        };
        let text = source.map_or(Ok(None), |source| {
            let dir = self.store.folder(id);
            rewrite(&source, &book, &dir, which, wish, &*writer)
        });
        // Another account may have been opened meanwhile, or the book deleted.
        if scope() != asked_by {
            return Err(not_found());
        }
        self.state(asked_by, id)?;
        text.map_err(|e| match e {
            ModelError::Gone(why) | ModelError::Answer(why) => CommandError::new("model_gone", why),
        })
    }
}

/// The photos of a day of the tours, as they were when the book was made.
fn photos_of(source: &Source, day: usize) -> Vec<Photo> {
    let mut days = days(source);
    match day < days.len() {
        true => days.swap_remove(day).photos,
        false => Vec::new(),
    }
}

/// The place in [`Book::days`] of a photo seen on a spread.
fn day_of(book: &Book, spread: usize, photo: Uuid) -> Result<usize, EditError> {
    let mut spots = spots(book, spread).into_iter();
    let is_seen = spots.any(|(spot, _)| spot == Spot::Photo(photo));
    let mut days = book.days.iter();
    days.position(|day| is_seen && day.photos.contains(&photo))
        .ok_or(EditError::NotHere)
}
