//! Body data on the device and at the server: what the person entered, and
//! whether it goes to the other devices of the account (see
//! `sync/profile.rs` for the rules, `crypt.rs` for the key and the sealing).

pub(crate) mod crypt;

use core_storage::{Scope, Storage, StorageError};
use core_track::{BodyFields, BodyProfile};
use serde::Serialize;

use crate::app::now_ms;
use crate::sync::{body_sync, has_body_data};
use crate::{App, AppError};

/// Whether the body data go to the other devices of the account.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BodySync {
    /// No account: they stay on this device.
    DeviceOnly,
    /// They go to the server and come from it.
    Ready,
    /// The password is needed once: this device has no key, or the password
    /// was changed elsewhere. The body data here stay and count meanwhile.
    NeedsPassword,
    /// The server holds body data sealed with an older password, and there
    /// are none here to put in their place: they are to be entered anew.
    Unreadable,
}

/// The body data of the open account (or of the device without one) as the
/// page shows them.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BodyState {
    /// `None` until something was entered.
    pub fields: Option<BodyFields>,
    /// Birth year, height and a weight are known: energy can be estimated.
    pub complete: bool,
    pub sync: BodySync,
}

/// Body data that cannot be read are told as such.
fn damage(e: StorageError) -> AppError {
    match e.is_damage() {
        true => AppError::BodyDamaged,
        false => AppError::Storage(e),
    }
}

/// The year of `at_ms` where it is latest on earth, so that nobody's current
/// year is out of range.
fn latest_year(at_ms: i64) -> i32 {
    const AHEAD_S: i64 = 14 * 3600;
    let at_s = at_ms.div_euclid(1000).saturating_add(AHEAD_S);
    time::OffsetDateTime::from_unix_timestamp(at_s).map_or(i32::MAX, |t| t.year())
}

/// Nobody is signed in, or the open account has no access any more (signed
/// out with its entries kept, or forgotten by the server): its body data are
/// neither shown nor changed until it signs in again.
fn signed_out(storage: &Storage) -> Result<bool, AppError> {
    Ok(match storage.scope() {
        Scope::Nobody => true,
        Scope::Owner(user) => storage.account(user)?.is_none_or(|row| row.token.is_none()),
        Scope::Unowned => false,
    })
}

fn state_of(storage: &Storage) -> Result<BodyState, AppError> {
    if signed_out(storage)? {
        return Err(AppError::NotSignedIn);
    }
    let row = storage.body().map_err(damage)?;
    let profile = row
        .as_ref()
        .map(|row| &row.profile)
        .filter(|profile| has_body_data(profile));
    Ok(BodyState {
        fields: profile.map(BodyProfile::fields),
        complete: profile.is_some_and(BodyProfile::is_complete),
        sync: body_sync(storage, row.as_ref())?,
    })
}

impl App {
    /// The body data of the open account, or of the device without one.
    /// [`AppError::BodyDamaged`] if the stored ones cannot be read.
    pub fn body_state(&self) -> Result<BodyState, AppError> {
        state_of(&self.shared.inner().storage)
    }

    /// Takes over what the person entered; a weight that differs from the
    /// one valid today becomes the entry of the day that begins at
    /// `today_start_ms` (local midnight). Stored data that cannot be read are
    /// not overwritten: [`AppError::BodyDamaged`]. A value out of range:
    /// [`AppError::Body`], nothing is stored.
    pub fn save_body(
        &self,
        fields: &BodyFields,
        today_start_ms: i64,
    ) -> Result<BodyState, AppError> {
        let now = now_ms();
        let (state, changed, owned) = {
            let mut inner = self.shared.inner();
            if signed_out(&inner.storage)? {
                return Err(AppError::NotSignedIn);
            }
            let scope = inner.storage.scope();
            let row = inner.storage.body().map_err(damage)?;
            let mut profile = row.map_or_else(BodyProfile::new, |row| row.profile);
            let before = profile.clone();
            profile.apply(fields, today_start_ms, now, latest_year(now))?;
            let changed = profile != before;
            if changed {
                inner.storage.save_body(&profile, now)?;
            }
            let owned = changed && matches!(scope, Scope::Owner(_));
            (state_of(&inner.storage)?, changed, owned)
        };
        if owned {
            self.shared.changed_locally();
        }
        if changed {
            self.shared.listener.on_body_changed();
        }
        Ok(state)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_year_begins_before_utc() {
        // 2026-12-31 11:00 UTC is 2027-01-01 01:00 at UTC+14.
        assert_eq!(latest_year(1_798_714_800_000), 2027);
        assert_eq!(latest_year(1_798_714_800_000 - 4 * 3_600_000), 2026);
    }
}
