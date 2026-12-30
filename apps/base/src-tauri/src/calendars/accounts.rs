//! The calendars and birthdays follow the accounts, as the photo folders do:
//! taken over at a sign-in, forgotten with an account that is removed. What
//! fails is noted, and done at the next start.

use core_app::App;
use core_storage::Scope;
use uuid::Uuid;

use super::Calendars;
use crate::account::Accounts;
use crate::error::{CommandError, CommandResult};
use crate::library::notes::Pending;

impl Calendars {
    /// The calendars and birthdays without an account become those of the open one,
    /// or of the one they were meant for before, if that could not be done then.
    pub fn claim(&self, scope: Scope) {
        let Scope::Owner(user) = scope else {
            return;
        };
        let user = self.notes.read().claim_for.unwrap_or(user);
        if !self.count(Scope::Unowned).is_nothing() {
            self.notes.change(|pending| pending.claim_for = Some(user));
        }
        match self.store.claim(user) {
            Ok(_) => self.notes.change(|pending| pending.claim_for = None),
            Err(e) => {
                // Tried again at the next start.
                self.notes.change(|pending| pending.claim_for = Some(user));
                eprintln!("error: calendars or birthdays stay without an account: {e}");
            }
        }
    }

    /// Whether an account is still to get those without one, which failed.
    pub fn are_meant_for_somebody(&self) -> bool {
        self.notes.read().claim_for.is_some()
    }

    /// Deletes what an account had that was removed from this device.
    pub fn forget(&self, user: Uuid) -> CommandResult<()> {
        let deleted = self.store.delete_of(user);
        deleted.map_err(|e| CommandError::new("calendars_left", e.to_string()))?;
        self.will_not_forget(user);
        Ok(())
    }

    /// Notes that an account is about to be removed: should Base end before
    /// [`Calendars::forget`] is done, the next start does it.
    pub fn will_forget(&self, user: Uuid) {
        if self.are_meant_for(user) {
            // What was meant for it goes with it. If that fails again it is of nobody,
            // and the next sign-in asks: what is added later must not go too.
            if let Err(e) = self.store.claim(user) {
                eprintln!("error: calendars or birthdays stay without an account: {e}");
            }
        }
        self.notes.change(|pending| {
            pending.claim_for.take_if(|meant| *meant == user);
            if !pending.removed.contains(&user) {
                pending.removed.push(user);
            }
        });
    }

    pub(super) fn are_meant_for(&self, user: Uuid) -> bool {
        self.notes.read().claim_for == Some(user)
    }

    /// The account is removed with all, or was not removed after all.
    pub fn will_not_forget(&self, user: Uuid) {
        let others = |pending: &mut Pending| pending.removed.retain(|other| *other != user);
        self.notes.change(others);
    }

    /// Does what was left when Base ended. No account changes meanwhile.
    pub fn finish_pending(&self, app: &App, accounts: &Accounts) {
        let _job = accounts.job();
        self.finish_removals(app);
        if let Some(user) = self.notes.read().claim_for {
            self.claim(Scope::Owner(user));
        }
        self.claim(accounts.scope());
    }

    fn finish_removals(&self, app: &App) {
        let removed = self.notes.read().removed;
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
                eprintln!(
                    "error: calendars of a removed account are left: {}",
                    e.message
                );
            }
        }
    }
}
