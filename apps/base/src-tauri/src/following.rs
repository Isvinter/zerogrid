//! What is not in the database of the entries follows the accounts, as the calendars and
//! the reviews: taken over at a sign-in, forgotten with an account that is removed. What
//! fails is noted, and done at the next start.

use core_app::App;
use core_book::StoreError;
use core_storage::Scope;
use uuid::Uuid;

use crate::account::Accounts;
use crate::error::{CommandError, CommandResult};
use crate::library::notes::{Notes, Pending};

pub trait Following {
    /// The code if some are left of an account that was removed.
    const LEFT: &'static str;
    /// What the terminal calls them.
    const NAME: &'static str;

    fn notes(&self) -> &Notes;

    /// Whether there are some without an account.
    fn has_unowned(&self) -> bool;

    /// Gives those without an account to this one.
    fn give_to(&self, user: Uuid) -> Result<(), StoreError>;

    fn delete_all_of(&self, user: Uuid) -> Result<(), StoreError>;

    /// Those without an account become those of the open one, or of the one they were
    /// meant for before, if that could not be done then.
    fn claim(&self, scope: Scope) {
        let Scope::Owner(user) = scope else {
            return;
        };
        let user = self.notes().read().claim_for.unwrap_or(user);
        if self.has_unowned() {
            self.notes()
                .change(|pending| pending.claim_for = Some(user));
        }
        match self.give_to(user) {
            Ok(()) => self.notes().change(|pending| pending.claim_for = None),
            Err(e) => {
                // Tried again at the next start.
                self.notes()
                    .change(|pending| pending.claim_for = Some(user));
                eprintln!("error: {} stay without an account: {e}", Self::NAME);
            }
        }
    }

    /// Whether an account is still to get those without one, which failed.
    fn are_meant_for_somebody(&self) -> bool {
        self.notes().read().claim_for.is_some()
    }

    fn are_meant_for(&self, user: Uuid) -> bool {
        self.notes().read().claim_for == Some(user)
    }

    /// Deletes what an account had that was removed from this device.
    fn forget(&self, user: Uuid) -> CommandResult<()> {
        let deleted = self.delete_all_of(user);
        deleted.map_err(|e| CommandError::new(Self::LEFT, e.to_string()))?;
        self.will_not_forget(user);
        Ok(())
    }

    /// Notes that an account is about to be removed: should Base end before
    /// [`Following::forget`] is done, the next start does it.
    fn will_forget(&self, user: Uuid) {
        if self.are_meant_for(user) {
            // What was meant for it goes with it. If that fails again it is of nobody,
            // and the next sign-in asks: what is added later must not go too.
            if let Err(e) = self.give_to(user) {
                eprintln!("error: {} stay without an account: {e}", Self::NAME);
            }
        }
        self.notes().change(|pending| {
            pending.claim_for.take_if(|meant| *meant == user);
            if !pending.removed.contains(&user) {
                pending.removed.push(user);
            }
        });
    }

    /// The account is removed with all, or was not removed after all.
    fn will_not_forget(&self, user: Uuid) {
        let others = |pending: &mut Pending| pending.removed.retain(|other| *other != user);
        self.notes().change(others);
    }

    /// Does what was left when Base ended. No account changes meanwhile.
    fn finish_pending(&self, app: &App, accounts: &Accounts) {
        let _job = accounts.job();
        self.finish_removals(app);
        if let Some(user) = self.notes().read().claim_for {
            self.claim(Scope::Owner(user));
        }
        self.claim(accounts.scope());
    }

    fn finish_removals(&self, app: &App) {
        let removed = self.notes().read().removed;
        if removed.is_empty() {
            return;
        }
        let here = match app.accounts() {
            Ok(overview) => overview.accounts,
            Err(e) => return eprintln!("error: cannot read the accounts: {e}"),
        };
        for user in removed {
            if here.iter().any(|account| account.user_id == user) {
                self.will_not_forget(user);
            } else if let Err(e) = self.forget(user) {
                let what = Self::NAME;
                eprintln!("error: {what} of a removed account are left: {}", e.message);
            }
        }
    }
}
