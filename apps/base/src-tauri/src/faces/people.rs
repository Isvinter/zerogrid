//! What the user says of faces and persons, and what the page shows of them.
//!
//! Each change is a job, so the account stays until it is stored. They come one after
//! the other: the last answer can be taken back, unless something else was changed
//! since.

#[cfg(test)]
pub(super) mod tests;
mod view;

use std::sync::{MutexGuard, PoisonError};

use core_app::App;
use core_storage::Scope;
use photo_library::{Answer, Before, Library, LibraryError, Owner, Whom};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use self::view::{OnPhoto, Overview};
use super::Faces;
use super::commands::changed;
use crate::account::Accounts;
use crate::books::owner_of;
use crate::build::blocking;
use crate::error::CommandResult;
use crate::library::Photos;

/// The last answer: whose it is, and how it was before.
pub type Last = Option<(Owner, Before)>;

impl Faces {
    pub(super) fn last(&self) -> MutexGuard<'_, Last> {
        self.last.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Photos {
    /// Changes what is known of persons, for the open account, which stays until it is
    /// done. `change` gets what is known of the last answer, and gives what is known of
    /// it from now on.
    pub(super) fn change_people<T>(
        &self,
        accounts: &Accounts,
        change: impl FnOnce(&Library, Owner, Option<&Before>) -> CommandResult<(T, Option<Before>)>,
    ) -> CommandResult<T> {
        let _job = accounts.job();
        let owner = owner_of(accounts.scope())?;
        let mut last = self.faces.last();
        let before = last.as_ref().filter(|(whose, _)| *whose == owner);
        let (done, before) = change(self.library()?, owner, before.map(|(_, before)| before))?;
        *last = before.map(|before| (owner, before));
        Ok(done)
    }

    pub(super) fn answer(&self, accounts: &Accounts, answer: &Answer) -> CommandResult<Uuid> {
        self.change_people(accounts, |library, owner, _| {
            let (person, before) = library.answer(owner, answer)?;
            Ok((person, Some(before)))
        })
    }

    pub(super) fn take_back(&self, accounts: &Accounts) -> CommandResult<()> {
        self.change_people(accounts, |library, owner, last| {
            library.take_back(owner, last.ok_or(LibraryError::NotFound)?)?;
            Ok(((), None))
        })
    }

    fn undo(&self, accounts: &Accounts, face: Uuid) -> CommandResult<()> {
        self.change_people(accounts, |library, owner, _| {
            Ok((library.undecide(owner, face)?, None))
        })
    }

    fn rename_person(&self, accounts: &Accounts, person: Uuid, name: &str) -> CommandResult<Uuid> {
        self.change_people(accounts, |library, owner, _| {
            Ok((library.rename_person(owner, person, name)?, None))
        })
    }

    fn remove_person(&self, accounts: &Accounts, person: Uuid) -> CommandResult<()> {
        self.change_people(accounts, |library, owner, _| {
            Ok((library.remove_person(owner, person)?, None))
        })
    }

    /// Without effect if there is nobody who does not matter.
    fn unignore(&self, accounts: &Accounts) -> CommandResult<()> {
        self.change_people(accounts, |library, owner, _| {
            let persons = library.persons(owner)?;
            if let Some(ignored) = persons.iter().find(|person| person.name.is_none()) {
                library.remove_person(owner, ignored.id)?;
            }
            Ok(((), None))
        })
    }

    /// Stops the search, forgets all persons and faces, also those in memory, and turns
    /// the search off.
    fn forget_people(&self, accounts: &Accounts) -> CommandResult<()> {
        let _job = accounts.job();
        let (owner, library) = (owner_of(accounts.scope())?, self.library()?);
        self.faces.stop();
        library.forget_persons(owner)?;
        // Only now, so that nothing comes back that was read before.
        self.faces.close();
        self.forget_found();
        Ok(())
    }

    /// How many persons go with the account.
    pub fn person_count(&self, scope: Scope) -> CommandResult<usize> {
        Ok(self.library()?.person_count(owner_of(scope)?)?)
    }
}

/// The page sees what was changed when this returns; what follows for other faces is
/// worked out only then. Not while a job is held.
pub(super) fn tell_changed(handle: &AppHandle) {
    if let Err(e) = changed(handle) {
        // It is stored all the same.
        eprintln!("error: it is not known anew who is who: {}", e.code);
    }
}

/// Runs `change` in a thread of its own.
async fn with_people<T: Send + 'static>(
    handle: AppHandle,
    change: impl FnOnce(&Photos, &Accounts) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let done = change(&handle.state::<Photos>(), &handle.state::<Accounts>());
        if done.is_ok() {
            tell_changed(handle);
        }
        done
    })
    .await
}

/// All that is open under "Personen". Codes: `busy` if the account changed meanwhile.
#[tauri::command]
pub async fn people_overview(handle: AppHandle) -> CommandResult<Overview> {
    blocking(handle, |handle| {
        let photos = handle.state::<Photos>();
        photos.people(&handle.state::<App>(), &handle.state::<Accounts>())
    })
    .await
}

/// `faces` are the person of this name, made if there is none, `others` are not, and
/// `faces` are not `instead_of` either; returns who it is. Faces that are gone
/// meanwhile are left out. Codes: `person_name`, `not_found` if no face is left.
#[tauri::command]
pub async fn people_name(
    handle: AppHandle,
    faces: Vec<Uuid>,
    others: Vec<Uuid>,
    name: String,
    instead_of: Option<Uuid>,
) -> CommandResult<Uuid> {
    with_people(handle, move |photos, accounts| {
        let answer = Answer {
            whom: Whom::Named(&name),
            faces: &faces,
            others: &others,
            instead_of,
        };
        photos.answer(accounts, &answer)
    })
    .await
}

/// `faces` do not matter; `others` do. Codes: `not_found` if no face is left.
#[tauri::command]
pub async fn people_ignore(
    handle: AppHandle,
    faces: Vec<Uuid>,
    others: Vec<Uuid>,
) -> CommandResult<()> {
    with_people(handle, move |photos, accounts| {
        let answer = Answer {
            whom: Whom::Ignored,
            faces: &faces,
            others: &others,
            instead_of: None,
        };
        photos.answer(accounts, &answer).map(drop)
    })
    .await
}

/// Whether a face is this person. Codes: `not_found`.
#[tauri::command]
pub async fn people_answer(
    handle: AppHandle,
    face: Uuid,
    person: Uuid,
    yes: bool,
) -> CommandResult<()> {
    with_people(handle, move |photos, accounts| {
        let (it, nothing) = ([face], []);
        let (faces, others): (&[Uuid], &[Uuid]) = match yes {
            true => (&it, &nothing),
            false => (&nothing, &it),
        };
        let answer = Answer {
            whom: Whom::Known(person),
            faces,
            others,
            instead_of: None,
        };
        photos.answer(accounts, &answer).map(drop)
    })
    .await
}

/// Puts back what was before the last `people_name`, `people_ignore`, `people_answer` or
/// `people_add`, once. Codes: `not_found` if there was none, or anything else of
/// persons was changed since.
#[tauri::command]
pub async fn people_take_back(handle: AppHandle) -> CommandResult<()> {
    with_people(handle, |photos, accounts| photos.take_back(accounts)).await
}

/// Takes back all that was said of a face. Codes: `not_found`.
#[tauri::command]
pub async fn people_undo(handle: AppHandle, face: Uuid) -> CommandResult<()> {
    with_people(handle, move |photos, accounts| photos.undo(accounts, face)).await
}

/// Returns who has the name now: another one, if both became one. Codes:
/// `person_name`, `not_found`.
#[tauri::command]
pub async fn people_rename(handle: AppHandle, person: Uuid, name: String) -> CommandResult<Uuid> {
    with_people(handle, move |photos, accounts| {
        photos.rename_person(accounts, person, &name)
    })
    .await
}

/// Forgets a person and what was said of them; faces and photos stay. Codes:
/// `not_found`.
#[tauri::command]
pub async fn people_remove(handle: AppHandle, person: Uuid) -> CommandResult<()> {
    with_people(handle, move |photos, accounts| {
        photos.remove_person(accounts, person)
    })
    .await
}

/// Asks again about all faces that did not matter.
#[tauri::command]
pub async fn people_unignore(handle: AppHandle) -> CommandResult<()> {
    with_people(handle, |photos, accounts| photos.unignore(accounts)).await
}

/// Forgets all persons and faces of the account, and turns the search off.
#[tauri::command]
pub async fn people_forget_all(handle: AppHandle) -> CommandResult<()> {
    with_people(handle, |photos, accounts| photos.forget_people(accounts)).await
}

/// How many persons go with the open account, as `library_folder_count`.
#[tauri::command]
pub async fn people_count(handle: AppHandle) -> CommandResult<usize> {
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        handle.state::<Photos>().person_count(scope)
    })
    .await
}

/// The faces that the user said are this person, on photos that Base does not show: only
/// here a wrong one can be found, for `people_undo`. The newest first. Codes:
/// `not_found`, `busy` if the account changed meanwhile.
#[tauri::command]
pub async fn people_added(handle: AppHandle, person: Uuid) -> CommandResult<Vec<Uuid>> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        photos.people_added(&handle.state::<App>(), &handle.state::<Accounts>(), person)
    })
    .await
}

/// The faces on a photo; `tour` as in the hit. Codes: `not_found`, `busy` if the
/// account changed meanwhile.
#[tauri::command]
pub async fn people_on_photo(
    handle: AppHandle,
    id: Uuid,
    tour: bool,
) -> CommandResult<Vec<OnPhoto>> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        let (app, accounts) = (handle.state::<App>(), handle.state::<Accounts>());
        photos.people_on(&app, &accounts, id, tour)
    })
    .await
}
