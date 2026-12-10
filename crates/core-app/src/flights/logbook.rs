//! What the pilot enters: flights without a track, the fields of all flights
//! and the starting value of the log.

use core_storage::{FlightFields, FlightRow, HandTime, Launch, Scope, Storage, StorageError};
use core_track::{Activity, Track};
use serde::{Deserialize, Serialize};
use time::{Date, Month};
use uuid::Uuid;

use super::flight_values;
use super::same::settled;
use crate::app::now_ms;
use crate::{App, AppError};

/// Settings key holding the [`StartValue`] as JSON for the entries without
/// owner; an account's key adds `:` and its id, see [`start_value_key`].
const START_VALUE_KEY: &str = "flight_start_value";
const MAX_START_FLIGHTS: u32 = 100_000;
const MAX_START_MINUTES: u32 = 6_000_000;
const MAX_DURATION_S: u32 = 24 * 60 * 60;

/// Flights before the log began; they count in the total.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartValue {
    pub flights: u32,
    /// Their time in the air, if known.
    pub minutes: Option<u32>,
}

/// A new value of one field of a flight. A blank text removes the value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "field", content = "value", rename_all = "snake_case")]
pub enum FlightChange {
    Pilot(String),
    Glider(String),
    Launch(Option<Launch>),
    TakeoffSite(String),
    LandingSite(String),
    /// Only for flights entered by hand.
    Hand(HandTime),
}

impl App {
    /// Adds a flight without a track.
    pub fn add_flight(&self, hand: HandTime) -> Result<Uuid, AppError> {
        check_hand(&hand)?;
        let _files = self.shared.flight_files();
        let mut inner = self.shared.inner();
        settled(&self.shared.data_dir, &mut inner.storage, |storage| {
            let fields = prefilled(storage, None, None)?;
            let (track, stats) = (Track::default(), flight_values());
            let id = storage.import_track(&track, Activity::Flight, &stats, now_ms())?;
            let edited_at = next_edit(storage)?;
            storage.put_flight(&FlightRow {
                track_id: id,
                by_hand: true,
                confirmed: true,
                hand: Some(hand),
                fields,
                active: None,
                data_json: None,
                edited_at,
            })?;
            Ok(id)
        })
    }

    /// Changes one field of a confirmed flight and leaves the others.
    pub fn change_flight(&self, id: Uuid, change: FlightChange) -> Result<(), AppError> {
        // Only these can matter for the questions.
        if matches!(change, FlightChange::Hand(_)) {
            let _files = self.shared.flight_files();
            let mut inner = self.shared.inner();
            return settled(&self.shared.data_dir, &mut inner.storage, |storage| {
                change_row(storage, id, change)
            });
        }
        let mut inner = self.shared.inner();
        let changed = inner
            .storage
            .transaction(|storage| change_row(storage, id, change));
        changed.map_err(|aborted| aborted.error)
    }

    /// Sets the start value of the current account; signed out it fails
    /// with `StorageError::NoOwner`.
    pub fn set_start_value(&self, value: StartValue) -> Result<(), AppError> {
        if value.flights > MAX_START_FLIGHTS || value.minutes > Some(MAX_START_MINUTES) {
            return Err(AppError::FlightInvalid("the starting value is too large"));
        }
        let json = serde_json::to_string(&value)
            .map_err(|e| StorageError::Invalid(format!("starting value: {e}")))?;
        let mut inner = self.shared.inner();
        let key = start_value_key(inner.storage.scope()).ok_or(StorageError::NoOwner)?;
        Ok(inner.storage.set_setting(&key, &json, now_ms())?)
    }
}

fn change_row(storage: &mut Storage, id: Uuid, change: FlightChange) -> Result<(), AppError> {
    storage.track(id)?;
    let mut flight = storage
        .flight(id)?
        .ok_or(AppError::FlightInvalid("not a flight"))?;
    let fields = &mut flight.fields;
    match change {
        FlightChange::Pilot(text) => fields.pilot = filled(&text),
        FlightChange::Glider(text) => fields.glider = filled(&text),
        FlightChange::Launch(Some(Launch::Other(text))) => {
            fields.launch = filled(&text).map(Launch::Other);
        }
        FlightChange::Launch(launch) => fields.launch = launch,
        FlightChange::TakeoffSite(text) => fields.takeoff_site = filled(&text),
        FlightChange::LandingSite(text) => fields.landing_site = filled(&text),
        FlightChange::Hand(hand) => {
            check_hand(&hand)?;
            if !flight.by_hand {
                return Err(AppError::FlightInvalid(
                    "its times come from its recordings",
                ));
            }
            flight.hand = Some(hand);
        }
    }
    put_edited(storage, flight)
}

/// The start value of the scope's account; the default signed out or if
/// there is none. Settings are not synchronised, so it stays on the device.
///
/// The start value from before accounts belongs to the entries without
/// owner. The first read of an account without one of its own takes it over
/// if every flight on the device is the account's (at least one): it is
/// that pilot's. Otherwise it stays where it is.
pub(crate) fn start_value(storage: &mut Storage) -> Result<StartValue, StorageError> {
    let Some(key) = start_value_key(storage.scope()) else {
        return Ok(StartValue::default());
    };
    let json = match storage.setting(&key)? {
        Some(json) => Some(json),
        None => take_over_start_value(storage, &key)?,
    };
    let Some(json) = json else {
        return Ok(StartValue::default());
    };
    serde_json::from_str(&json)
        .map_err(|e| StorageError::Corrupt(format!("starting value of the flight log: {e}")))
}

/// The settings key of the start value of `scope`; `None` signed out.
fn start_value_key(scope: Scope) -> Option<String> {
    match scope {
        Scope::Unowned => Some(START_VALUE_KEY.to_owned()),
        Scope::Owner(user) => Some(format!("{START_VALUE_KEY}:{}", user.simple())),
        Scope::Nobody => None,
    }
}

/// Moves the start value without owner to `key`, the account's, if all
/// flights on the device are the account's; the moved value, if any.
fn take_over_start_value(storage: &mut Storage, key: &str) -> Result<Option<String>, StorageError> {
    let Scope::Owner(user) = storage.scope() else {
        return Ok(None);
    };
    let moved = storage.transaction(|storage| {
        if storage.setting(key)?.is_some() {
            return Ok(None);
        }
        let Some(old) = storage.setting(START_VALUE_KEY)? else {
            return Ok(None);
        };
        let owners = storage.flight_owners_of_all_owners()?;
        if owners.is_empty() || owners.iter().any(|owner| *owner != Some(user)) {
            return Ok(None);
        }
        storage.set_setting(key, &old, now_ms())?;
        storage.delete_setting(START_VALUE_KEY)?;
        Ok::<_, StorageError>(Some(old))
    });
    moved.map_err(|aborted| aborted.error)
}

/// Fields of a new flight: from the file, else (always for the launch) from
/// the last edited flight that can be read.
pub(crate) fn prefilled(
    storage: &Storage,
    pilot: Option<&str>,
    glider: Option<&str>,
) -> Result<FlightFields, StorageError> {
    let last = storage.last_edited_flight()?;
    let last = last.map(|flight| flight.fields).unwrap_or_default();
    Ok(FlightFields {
        pilot: pilot.and_then(filled).or(last.pilot),
        glider: glider.and_then(filled).or(last.glider),
        launch: last.launch,
        takeoff_site: None,
        landing_site: None,
    })
}

/// To be called with a change to the track of `id`: if it is a flight, it is
/// the last edited one from now on, or refused if it is not confirmed.
pub(crate) fn edited(storage: &mut Storage, id: Uuid) -> Result<(), AppError> {
    match storage.flight(id)? {
        Some(flight) => put_edited(storage, flight),
        None => Ok(()),
    }
}

/// An unconfirmed flight may turn out to be another one, and its fields would
/// be lost with it.
fn put_edited(storage: &mut Storage, flight: FlightRow) -> Result<(), AppError> {
    if !flight.confirmed {
        return Err(AppError::FlightInvalid("the flight is not confirmed yet"));
    }
    let edited_at = next_edit(storage)?;
    storage.put_flight(&FlightRow {
        edited_at,
        ..flight
    })?;
    Ok(())
}

/// Now, but always after every earlier edit, whatever the clock says.
pub(super) fn next_edit(storage: &Storage) -> Result<i64, StorageError> {
    let after_last = storage.last_flight_edit()?.map(|t| t.saturating_add(1));
    Ok(now_ms().max(after_last.unwrap_or(i64::MIN)))
}

/// The text without spaces around it; `None` if nothing is left.
fn filled(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

fn check_hand(hand: &HandTime) -> Result<(), AppError> {
    if !is_date(&hand.date) {
        return Err(AppError::FlightInvalid("no such date"));
    }
    match hand.duration_s {
        Some(0) => Err(AppError::FlightInvalid("the duration is zero")),
        Some(s) if s > MAX_DURATION_S => {
            Err(AppError::FlightInvalid("the duration is over 24 hours"))
        }
        _ => Ok(()),
    }
}

/// Whether `text` is `YYYY-MM-DD` and names a day that exists.
fn is_date(text: &str) -> bool {
    let number = |digits: &str| -> Option<u16> {
        let only_digits = digits.bytes().all(|b| b.is_ascii_digit());
        only_digits.then(|| digits.parse().ok()).flatten()
    };
    let parse = || {
        let [year, month, day] = text.split('-').collect::<Vec<_>>().try_into().ok()?;
        if [year, month, day].map(str::len) != [4, 2, 2] {
            return None;
        }
        let month = Month::try_from(u8::try_from(number(month)?).ok()?).ok()?;
        let day = u8::try_from(number(day)?).ok()?;
        Date::from_calendar_date(i32::from(number(year)?), month, day).ok()
    };
    parse().is_some()
}
