//! The reviews follow the accounts.

use core_book::StoreError;
use core_storage::Scope;
use uuid::Uuid;

use super::Reviews;
use crate::following::Following;
use crate::library::notes::Notes;

impl Following for Reviews {
    const LEFT: &'static str = "reviews_left";
    const NAME: &'static str = "reviews";

    fn notes(&self) -> &Notes {
        &self.notes
    }

    fn has_unowned(&self) -> bool {
        self.count(Scope::Unowned) > 0
    }

    fn give_to(&self, user: Uuid) -> Result<(), StoreError> {
        self.store.claim(user).map(drop)
    }

    fn delete_all_of(&self, user: Uuid) -> Result<(), StoreError> {
        self.store.delete_of(user).map(drop)
    }
}
