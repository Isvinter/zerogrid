//! Adding a person with photos from anywhere: the user chooses files, sees the faces
//! on each and says which one is meant. The files are only read.
//!
//! What was found on a photo is kept in memory until the person is added, so that it
//! is the face the user saw that is stored, whatever becomes of the file meanwhile. Of
//! the others nothing is stored.

#[cfg(test)]
mod tests;

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use face_prints::{FaceFinder, ModelError};
use photo_library::{LibraryError, NewFace, Owner, TourPrint};
use picture_tools::{Failed, Format};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use super::commands::tell;
use super::job::Opened;
use super::model::{Status, code_of};
use super::people::tell_changed;
use super::{Code, Faces, picture};
use crate::account::Accounts;
use crate::books::owner_of;
use crate::build::blocking;
use crate::error::{CommandError, CommandResult};
use crate::library::Photos;

/// So many faces can be added at once.
const MOST_CHOSEN: usize = 20;
/// Of so many photos it is kept what is on them, the last ones.
const MOST_SEEN: usize = 60;
/// Larger files are not read. No camera makes such.
const MOST_BYTES: u64 = 200 << 20;

/// What has to do with adding a person.
#[derive(Default)]
pub struct Adding {
    seen: Mutex<Seen>,
    /// The model, as long as somebody waits for it. Held by the one who looks: one
    /// photo at a time.
    model: Mutex<Option<Box<dyn FaceFinder>>>,
    /// How many look at a photo or wait for that.
    wanted: AtomicUsize,
}

#[derive(Default)]
struct Seen {
    /// Rises when all is forgotten: what is looked at just now is not wanted any more.
    round: u64,
    /// The last one last.
    photos: VecDeque<Looked>,
}

struct Looked {
    owner: Owner,
    path: PathBuf,
    content: [u8; 32],
    faces: Vec<NewFace>,
}

/// A face on a photo that was looked at. Without `Debug`: it is private.
#[derive(Serialize)]
pub struct FaceView {
    index: usize,
    /// Left, top, width and height: fractions of the upright photo.
    area: [f32; 4],
    /// A small JPEG as a `data:` address; empty if there is none.
    picture: String,
}

/// Without `Debug`: it is private.
#[derive(Deserialize)]
pub struct Chosen {
    path: PathBuf,
    /// As in the [`FaceView`].
    index: usize,
}

impl Seen {
    /// In place of what was found in this file before.
    fn keep(&mut self, looked: Looked) {
        self.photos.retain(|known| known.path != looked.path);
        self.photos.push_back(looked);
        if self.photos.len() > MOST_SEEN {
            self.photos.pop_front();
        }
    }

    /// With the contents they are on; `None` if one was not seen, or not by them.
    fn picked(&self, owner: Owner, chosen: &[Chosen]) -> Option<Vec<([u8; 32], NewFace)>> {
        let pick = |chosen: &Chosen| {
            let is_it = |known: &&Looked| known.owner == owner && known.path == chosen.path;
            let looked = self.photos.iter().find(is_it)?;
            Some((looked.content, looked.faces.get(chosen.index)?.clone()))
        };
        chosen.iter().map(pick).collect()
    }
}

/// The turn of one who looks at a photo. The model leaves the memory with the last one.
struct Turn<'a> {
    adding: &'a Adding,
    model: MutexGuard<'a, Option<Box<dyn FaceFinder>>>,
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        if self.adding.wanted.fetch_sub(1, Ordering::SeqCst) == 1 {
            *self.model = None;
        }
    }
}

impl Turn<'_> {
    /// The faces on a photo with its content.
    fn search(
        &mut self,
        faces: &Faces,
        path: &Path,
        open: &dyn Fn(&Path) -> Opened,
        goes_on: &dyn Fn() -> bool,
    ) -> Result<([u8; 32], Vec<NewFace>), Code> {
        let read = TourPrint::read(path).ok_or("file_away")?;
        let photo = picture::read(path, goes_on).map_err(|failed| match failed {
            Failed::Picture(_) => "no_picture",
            Failed::Start(_) => "picture_tool",
            Failed::Stopped(_) | Failed::TooLong(_) => "faces_photo",
        })?;
        let model = match &mut *self.model {
            Some(model) => model,
            none => none.insert(open(faces.model.path()).map_err(|error| {
                // So that it can be loaded anew.
                if matches!(error, ModelError::Broken | ModelError::Unreadable(_)) {
                    faces.model.note_broken();
                }
                code_of(error)
            })?),
        };
        let found = model.faces(&photo).map_err(code_of)?;
        // Else the faces are of one content and the print of another.
        if !read.is_of(path) {
            return Err("file_away");
        }
        let found = found.into_iter().map(|face| NewFace {
            area: [face.area.x, face.area.y, face.area.w, face.area.h],
            width_px: face.width_px,
            score: face.score,
            picture: picture::of_face(&photo, face.area),
            print: face.print,
        });
        Ok((read.print, found.collect()))
    }
}

/// Without a word of the file: the path is private.
fn refused(code: Code) -> CommandError {
    CommandError::new(code, "no person can be added like this")
}

/// Whether there is a file that may be a photo.
fn check(path: &Path) -> CommandResult<()> {
    let meta = fs::metadata(path).map_err(|_| refused("file_away"))?;
    // Opening a pipe would wait.
    if !meta.is_file() {
        return Err(refused("no_picture"));
    }
    if meta.len() > MOST_BYTES {
        return Err(refused("photo_large"));
    }
    fs::File::open(path).map_err(|_| refused("file_away"))?;
    match Format::of(path) {
        Some(_) => Ok(()),
        None => Err(refused("no_picture")),
    }
}

impl FaceView {
    fn new((index, face): (usize, &NewFace)) -> FaceView {
        let picture = match face.picture.as_slice() {
            [] => String::new(),
            jpeg => format!("data:image/jpeg;base64,{}", STANDARD.encode(jpeg)),
        };
        FaceView {
            index,
            area: face.area,
            picture,
        }
    }
}

impl Adding {
    fn seen(&self) -> MutexGuard<'_, Seen> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn turn(&self) -> Turn<'_> {
        self.wanted.fetch_add(1, Ordering::SeqCst);
        Turn {
            adding: self,
            model: self.model.lock().unwrap_or_else(PoisonError::into_inner),
        }
    }

    /// Forgets what was looked at, and gives up what is just now.
    pub fn forget(&self) {
        let mut seen = self.seen();
        seen.round += 1;
        seen.photos.clear();
    }
}

impl Photos {
    /// `tell` is run if the model turned out to be broken: the page then has it loaded
    /// anew.
    fn look(
        &self,
        accounts: &Accounts,
        path: &Path,
        open: &dyn Fn(&Path) -> Opened,
        tell: &dyn Fn(),
    ) -> CommandResult<Vec<FaceView>> {
        let (faces, adding) = (&self.faces, &self.faces.adding);
        let (owner, round) = {
            let _job = accounts.job();
            let owner = owner_of(accounts.scope())?;
            if !self.library()?.faces_on(owner)? {
                return Err(LibraryError::FacesOff.into());
            }
            (owner, adding.seen().round)
        };
        match faces.model.status() {
            Status::Ready => {}
            Status::Missing | Status::Loading(_) => return Err(refused("faces_model_missing")),
            Status::Broken => return Err(refused("faces_model_broken")),
        }
        check(path)?;
        let goes_on = || {
            adding.seen().round == round && owner_of(accounts.scope()).is_ok_and(|now| now == owner)
        };
        let found = {
            let mut turn = adding.turn();
            goes_on()
                .then(|| turn.search(faces, path, open, &goes_on))
                .ok_or("busy")
                .and_then(|found| found)
        };
        if faces.model.status() == Status::Broken {
            tell();
        }
        let _job = accounts.job();
        // Whatever came of it: nobody waits for it any more.
        if !goes_on() {
            return Err(refused("busy"));
        }
        let (content, found) = found.map_err(refused)?;
        if found.is_empty() {
            return Err(refused("no_face"));
        }
        let views = found.iter().enumerate().map(FaceView::new).collect();
        adding.seen().keep(Looked {
            owner,
            path: path.to_owned(),
            content,
            faces: found,
        });
        Ok(views)
    }

    fn add_person(
        &self,
        accounts: &Accounts,
        name: &str,
        chosen: &[Chosen],
    ) -> CommandResult<Uuid> {
        if chosen.len() > MOST_CHOSEN {
            return Err(refused("too_many_photos"));
        }
        let adding = &self.faces.adding;
        let person = self.change_people(accounts, |library, owner, _| {
            let picked = adding.seen().picked(owner, chosen);
            let picked = picked.ok_or_else(|| refused("look_again"))?;
            let (person, before) = library.add_person(owner, name, &picked)?;
            Ok((person, Some(before)))
        })?;
        adding.forget();
        Ok(person)
    }
}

/// The faces on a photo that the user chose for `people_add`, the clearest first. Takes
/// about a second, one photo after the other; asked for together, they share the model.
/// Codes: `faces_off`, `faces_model_missing`, `faces_model_broken`,
/// `faces_model_unreadable`, `faces_failed`, `faces_photo`, `picture_tool`, `file_away`,
/// `no_picture`, `photo_large`, `no_face`, `busy` if the account changed meanwhile or
/// the dialog ended.
#[tauri::command]
pub async fn people_add_look(handle: AppHandle, path: PathBuf) -> CommandResult<Vec<FaceView>> {
    blocking(handle, move |handle| {
        let (photos, accounts) = (handle.state::<Photos>(), handle.state::<Accounts>());
        let open = |file: &Path| photos.faces.model.open(file);
        photos.look(&accounts, &path, &open, &|| tell(handle))
    })
    .await
}

/// These faces are the person of this name, made if there is none: all of them, or
/// nothing is stored. Returns who it is. `people_take_back` undoes it. Codes: `person_name`, `faces_off`,
/// `too_many_photos` above 20, `look_again` if a photo is not in memory any more,
/// `not_found` without a face.
#[tauri::command]
pub async fn people_add(
    handle: AppHandle,
    name: String,
    chosen: Vec<Chosen>,
) -> CommandResult<Uuid> {
    blocking(handle, move |handle| {
        let (photos, accounts) = (handle.state::<Photos>(), handle.state::<Accounts>());
        let person = photos.add_person(&accounts, &name, &chosen)?;
        tell_changed(handle);
        Ok(person)
    })
    .await
}

/// The dialog ended: nothing that was looked at stays in memory.
#[tauri::command]
pub async fn people_add_end(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| {
        handle.state::<Photos>().faces.adding.forget();
        Ok(())
    })
    .await
}
