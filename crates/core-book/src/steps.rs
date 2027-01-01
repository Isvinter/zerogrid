//! Changing a calendar or a review, and taking that back step by step. Before each change
//! it goes whole into a file of its own, `step-<n>.json`; the highest number is the
//! latest. If the program ends between the two, that step is as it still is and does not
//! count.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::marker::PhantomData;
use std::path::PathBuf;

use serde::Serialize;
use serde::de::DeserializeOwned;
use uuid::Uuid;

use crate::calendar::NewPhoto;
use crate::calendar::choice::Photos;
use crate::folders::{Folders, id_of, read_version, sync_dir};
use crate::store::{PHOTOS, StoreError};

/// The most steps that can be taken back.
const MOST: usize = 50;

fn name_of(number: u64) -> String {
    format!("step-{number}.json")
}

/// What can be changed: a calendar, or a review.
pub(crate) trait Stepped: Clone + PartialEq + Serialize + DeserializeOwned {
    /// What the user can change in it.
    type Edit;
    /// The file it is in.
    const NOW: &'static str;
    /// And the one it is in as it was made, which no edit changes.
    const PROPOSAL: &'static str;
    /// That of the shape both are stored in, and the steps.
    const VERSION: u32;

    /// All it knows. Each has its copy.
    fn photos(&self) -> &Photos;
    fn photos_mut(&mut self) -> &mut Photos;
    /// The photo an edit puts somewhere, and the one that is there now.
    fn exchanged(&self, edit: &Self::Edit) -> Option<(Uuid, Option<Uuid>)>;
    /// The same edit with that photo under another id.
    fn bringing(edit: Self::Edit, photo: Uuid) -> Self::Edit;
    /// Why an edit cannot be done if nobody knows how this was made; `None` if it can.
    fn without_proposal(edit: &Self::Edit) -> Option<StoreError>;
}

/// The steps of one of them. Whoever changes something does all of it within
/// [`alone`](crate::folders::alone).
pub(crate) struct Steps<'a, T> {
    folders: &'a Folders,
    folder: PathBuf,
    of: PhantomData<T>,
}

impl<'a, T: Stepped> Steps<'a, T> {
    pub fn of(folders: &'a Folders, id: Uuid) -> Steps<'a, T> {
        Steps {
            folders,
            folder: folders.folder(id),
            of: PhantomData,
        }
    }

    /// What is changed, as it is stored.
    pub fn now(&self) -> Result<T, StoreError> {
        read_version(&self.folder.join(T::NOW), T::VERSION..=T::VERSION)
    }

    /// The same as it was made.
    pub fn proposal(&self) -> Result<T, StoreError> {
        read_version(&self.folder.join(T::PROPOSAL), T::VERSION..=T::VERSION)
    }

    /// What `apply` makes of `before` and of how it was made, with the photo that comes in
    /// for that. If that one is known already, under whatever id, it is the known one
    /// which changes places. Stores nothing: what this gives back is for [`Self::store`].
    pub fn edited(
        &self,
        before: &T,
        edit: T::Edit,
        new: Option<NewPhoto>,
        apply: impl FnOnce(&mut T, &T, T::Edit) -> Result<(), StoreError>,
    ) -> Result<(T, Option<NewPhoto>), StoreError> {
        let proposed = match self.proposal() {
            Err(StoreError::Io(why)) => return Err(StoreError::Io(why)),
            Err(_) => {
                if let Some(error) = T::without_proposal(&edit) {
                    return Err(error);
                }
                // For all else it only says which photos to keep: then all.
                before.clone()
            }
            Ok(proposed) => proposed,
        };
        let exchanged = before.exchanged(&edit);
        // One that the edit does not ask for stays away.
        let new = new.filter(|new| exchanged.is_some_and(|(with, _)| with == new.id));
        let copies = self.folder.join(PHOTOS);
        let known = new.as_ref();
        let known = known.and_then(|new| new.known_in(before.photos(), &copies));
        let (edit, new) = match known {
            Some(known) => (T::bringing(edit, known), None),
            None => (edit, new),
        };
        let mut now = before.clone();
        if let Some(new) = &new {
            new.make_known(now.photos_mut(), exchanged.and_then(|(_, there)| there));
        }
        apply(&mut now, &proposed, edit)?;
        let new = new.filter(|new| now.photos().contains_key(&new.id));
        Ok((now, new))
    }

    /// Stores `now`, and `before` as the step back to it. `new` is a photo that came into
    /// `now`. Nothing is stored if both are the same.
    pub fn store(&self, before: &T, now: &T, new: Option<NewPhoto>) -> Result<(), StoreError> {
        if now == before {
            return Ok(());
        }
        if let Some(new) = new {
            // Before the file that names it.
            new.put_into(&self.folder.join(PHOTOS))?;
        }
        let numbers = self.numbers()?;
        let last = numbers.last().copied();
        // One that is as it was before this was not finished: it does again.
        let is_kept = last.is_some_and(|last| self.step(last).is_ok_and(|s| s == *before));
        if !is_kept {
            let next = name_of(last.map_or(0, |last| last + 1));
            self.folders.write(&self.folder, &next, before)?;
        }
        // Makes the names of both files last.
        self.folders.write_lasting(&self.folder, T::NOW, now)?;
        let count = numbers.len() + usize::from(!is_kept);
        self.remove(numbers.into_iter().take(count.saturating_sub(MOST)));
        self.remove_unneeded(now);
        Ok(())
    }

    /// Takes back the last change that is kept, of any kind, and gives back what is there
    /// then; `None` if there is no such change.
    pub fn undo(&self) -> Result<Option<T>, StoreError> {
        let now = self.now()?;
        let Some((number, before)) = self.last(&now)? else {
            return Ok(None);
        };
        // Those above it are as it is now, and do not count. But they would once it is
        // another one, so they go before; if they cannot, nothing is taken back.
        let numbers = self.numbers()?.into_iter().rev();
        for above in numbers.take_while(|other| *other > number) {
            fs::remove_file(self.folder.join(name_of(above)))?;
        }
        self.folders.write_lasting(&self.folder, T::NOW, &before)?;
        // It is as what is there by now; should it stay, it does not count.
        self.remove([number].into_iter());
        self.remove_unneeded(&before);
        Ok(Some(before))
    }

    /// Forgets all steps, for what is made anew: they would bring back another one.
    pub fn forget(&self) -> Result<(), StoreError> {
        for number in self.numbers()? {
            fs::remove_file(self.folder.join(name_of(number)))?;
        }
        Ok(())
    }

    /// Whether there is a change to be taken back from `now`, which is what is stored.
    pub fn can_undo(&self, now: &T) -> bool {
        self.last(now).is_ok_and(|step| step.is_some())
    }

    /// The numbers of the steps, the oldest first.
    pub fn numbers(&self) -> io::Result<Vec<u64>> {
        let mut numbers = Vec::new();
        for entry in fs::read_dir(&self.folder)? {
            let name = entry?.file_name();
            let number = name.to_str().and_then(|name| name.strip_prefix("step-"));
            let number = number.and_then(|name| name.strip_suffix(".json"));
            numbers.extend(number.and_then(|number| number.parse::<u64>().ok()));
        }
        numbers.sort_unstable();
        Ok(numbers)
    }

    fn step(&self, number: u64) -> Result<T, StoreError> {
        let file = self.folder.join(name_of(number));
        read_version(&file, T::VERSION..=T::VERSION)
    }

    /// The latest step that is another one than `now`. Behind one that cannot be read
    /// there is none.
    fn last(&self, now: &T) -> Result<Option<(u64, T)>, StoreError> {
        for number in self.numbers()?.into_iter().rev().take(MOST) {
            match self.step(number) {
                Ok(step) if step == *now => {}
                Ok(step) => return Ok(Some((number, step))),
                Err(StoreError::Io(why)) => return Err(StoreError::Io(why)),
                Err(_) => return Ok(None),
            }
        }
        Ok(None)
    }

    /// Those that stay by mistake are too old to count, or go the next time.
    fn remove(&self, numbers: impl Iterator<Item = u64>) {
        for number in numbers {
            let _ = fs::remove_file(self.folder.join(name_of(number)));
        }
    }

    /// Removes the copies that neither `now`, which is what is stored, nor its proposal nor
    /// a step names. Copies that stay by mistake only take room, so in doubt they do.
    fn remove_unneeded(&self, now: &T) {
        let copies = self.folder.join(PHOTOS);
        let is_named = |of: &T, id: &Uuid| of.photos().contains_key(id);
        let mut others = BTreeSet::new();
        for entry in fs::read_dir(&copies).into_iter().flatten().flatten() {
            let name = entry.file_name();
            let photo = name.to_str().and_then(|name| name.strip_suffix(".jpg"));
            others.extend(photo.and_then(id_of).filter(|id| !is_named(now, id)));
        }
        if others.is_empty() {
            return;
        }
        let Ok(proposal) = self.proposal() else {
            return;
        };
        others.retain(|id| !is_named(&proposal, id));
        let Ok(mut numbers) = self.numbers() else {
            return;
        };
        while let Some(number) = numbers.pop().filter(|_| !others.is_empty()) {
            match self.step(number) {
                Ok(step) => others.retain(|id| !is_named(&step, id)),
                Err(StoreError::Io(_)) => return,
                // Nobody gets behind this one any more.
                Err(_) => {
                    numbers.push(number);
                    self.remove(numbers.drain(..));
                }
            }
        }
        // A power cut must not bring back a step whose copies are gone.
        if others.is_empty() || sync_dir(&self.folder).is_err() {
            return;
        }
        for photo in others {
            let _ = fs::remove_file(copies.join(format!("{photo}.jpg")));
        }
    }
}
