//! The photo folders follow the accounts: taken over at a sign-in, forgotten with
//! an account that is removed.

use core_app::App;
use core_storage::Scope;
use uuid::Uuid;

use super::{Photos, notes};
use crate::account::Accounts;
use crate::error::{CommandError, CommandResult};

impl Photos {
    /// The folders, persons and faces without an account become those of the open one,
    /// or of the one they were meant for before, if that could not be done then.
    pub fn claim(&self, scope: Scope) {
        let Scope::Owner(user) = scope else {
            return;
        };
        let user = self.notes.read().claim_for.unwrap_or(user);
        let claimed = self.library().and_then(|library| {
            if library.counts(None)?.0 > 0 || library.has_people(None)? {
                self.notes.change(|pending| pending.claim_for = Some(user));
            }
            Ok(library.claim(user)?)
        });
        match claimed {
            Ok(()) => self.notes.change(|pending| pending.claim_for = None),
            Err(e) => {
                // Tried again at the next start.
                self.notes.change(|pending| pending.claim_for = Some(user));
                eprintln!(
                    "error: photo folders without an account stay without one: {}",
                    e.code
                );
            }
        }
    }

    /// Whether an account is still to get the folders without one, which failed.
    pub fn are_meant_for_somebody(&self) -> bool {
        self.notes.read().claim_for.is_some()
    }

    /// Forgets the folders of an account that was removed from this device.
    pub fn forget(&self, user: Uuid) -> CommandResult<()> {
        let forgotten = self
            .library()
            .and_then(|library| Ok(library.delete_of(user)?));
        forgotten.map_err(|e| CommandError::new("library_left", e.message))?;
        self.will_not_forget(user);
        Ok(())
    }

    /// Notes that an account is about to be removed: should Base end before
    /// [`Photos::forget`] is done, the next start does it.
    pub fn will_forget(&self, user: Uuid) {
        if self.notes.read().claim_for == Some(user) {
            // What was meant for it goes with it. If that fails again it is of nobody,
            // and the next sign-in asks: what is added later must not go too.
            let claimed = self.library().and_then(|library| Ok(library.claim(user)?));
            if let Err(e) = claimed {
                eprintln!("error: photo folders stay without an account: {}", e.code);
            }
        }
        self.notes.change(|pending| {
            pending.claim_for.take_if(|meant| *meant == user);
            if !pending.removed.contains(&user) {
                pending.removed.push(user);
            }
        });
    }

    /// The account is removed with all, or was not removed after all.
    pub fn will_not_forget(&self, user: Uuid) {
        let others = |pending: &mut notes::Pending| pending.removed.retain(|other| *other != user);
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
                    "error: photo folders of a removed account are left: {}",
                    e.message
                );
            }
        }
    }
}
