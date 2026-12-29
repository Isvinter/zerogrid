//! Photo calendars and the list of birthdays they show. Both belong to the
//! account they were made in and go with it, see [`accounts`].

mod accounts;
#[cfg(test)]
mod tests;

use std::path::Path;

use core_book::calendar::Calendars as Store;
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

    /// Nothing while nobody is signed in. What cannot be read does not count.
    pub fn count(&self, scope: Scope) -> Count {
        let Ok(owner) = owner_of(scope) else {
            return Count::default();
        };
        let calendars = self.store.list(owner);
        let calendars = calendars.iter().filter(|entry| entry.state.is_some());
        let preset = self.store.preset(owner).unwrap_or_default();
        Count {
            calendars: calendars.count(),
            own_days: preset.own.len(),
        }
    }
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
