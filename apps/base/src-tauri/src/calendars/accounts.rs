//! The calendars and birthdays follow the accounts.

use core_book::StoreError;
use core_storage::Scope;
use uuid::Uuid;

use super::Calendars;
use crate::following::Following;
use crate::library::notes::Notes;

impl Following for Calendars {
    const LEFT: &'static str = "calendars_left";
    const NAME: &'static str = "calendars or birthdays";

    fn notes(&self) -> &Notes {
        &self.notes
    }

    fn has_unowned(&self) -> bool {
        !self.count(Scope::Unowned).is_nothing()
    }

    fn give_to(&self, user: Uuid) -> Result<(), StoreError> {
        self.store.claim(user).map(drop)
    }

    fn delete_all_of(&self, user: Uuid) -> Result<(), StoreError> {
        self.store.delete_of(user).map(drop)
    }
}
