//! Photo calendars and the list of birthdays they show. Both belong to the
//! account they were made in and go with it, see [`accounts`].

mod accounts;
#[cfg(test)]
mod tests;

use std::path::Path;

use core_book::calendar::{Calendars as Store, Preset};
use core_storage::Scope;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::account::Accounts;
use crate::books::owner_of;
use crate::build::blocking;
use crate::error::CommandResult;
use crate::library::notes::Notes;

const PENDING: &str = "calendars-pending.json";

/// Managed state: the stored calendars.
pub struct Calendars {
    store: Store,
    notes: Notes,
}

/// What goes with an account.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Count {
    pub calendars: usize,
    /// Birthdays and other days of the list.
    pub own_days: usize,
    /// Whether that list cannot be read, so that nobody knows how many there are.
    pub days_unread: bool,
}

impl Count {
    pub fn is_nothing(self) -> bool {
        self == Count::default()
    }
}

impl Calendars {
    pub fn new(data_dir: &Path) -> Calendars {
        Calendars {
            store: Store::at(data_dir),
            notes: Notes::at(data_dir, PENDING),
        }
    }

    /// Nothing while nobody is signed in. Calendars that cannot be read do not count:
    /// nobody knows whose they are.
    pub fn count(&self, scope: Scope) -> Count {
        let Ok(owner) = owner_of(scope) else {
            return Count::default();
        };
        let calendars = self.store.list(owner);
        let calendars = calendars.iter().filter(|entry| entry.state.is_some());
        let preset = self.store.preset(owner);
        Count {
            calendars: calendars.count(),
            own_days: preset.as_ref().map_or(0, |preset| preset.own.len()),
            days_unread: preset.is_err(),
        }
    }

    fn preset(&self, scope: Scope) -> CommandResult<PresetView> {
        let owner = owner_of(scope)?;
        let is_meant = owner.is_some_and(|user| self.are_meant_for(user));
        Ok(PresetView {
            preset: self.store.preset(owner)?,
            left_unread: is_meant && self.store.preset(None).is_err(),
        })
    }
}

/// The list of birthdays and what else a form begins with.
#[derive(Debug, Serialize)]
pub struct PresetView {
    #[serde(flatten)]
    preset: Preset,
    /// Whether a list made without an account was to become this one's, but cannot be
    /// read. It lies there still.
    left_unread: bool,
}

/// What would go with the open account.
#[tauri::command]
pub async fn calendars_of_account(handle: AppHandle) -> CommandResult<Count> {
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        Ok(handle.state::<Calendars>().count(scope))
    })
    .await
}

/// Codes: `days_damaged`, `days_newer`.
#[tauri::command]
pub async fn calendar_preset(handle: AppHandle) -> CommandResult<PresetView> {
    blocking(handle, |handle| {
        let scope = handle.state::<Accounts>().scope();
        handle.state::<Calendars>().preset(scope)
    })
    .await
}
