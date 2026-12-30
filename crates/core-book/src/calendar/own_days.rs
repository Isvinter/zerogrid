//! The birthdays and other days of an account, which all its calendars show,
//! and what else its next form begins with: `calendars/preset-<user>.json`, or
//! `preset.json` without an account.

use std::collections::BTreeSet;
use std::fmt;
use std::fs;
use std::io;
use std::ops::RangeInclusive;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use time::{Date, Month};
use uuid::Uuid;

use super::{Asked, Calendar, Calendars, Holidays, OwnDay, OwnKind, Period, Sources};
use crate::folders::{alone, read_version, sync_dir};
use crate::store::StoreError;

const PRESET_VERSION: u32 = 1;
/// The most characters of a name or a text.
pub const DAY_CHARS: usize = 80;
/// The most days of a list.
pub const MOST_DAYS: usize = 200;
/// Those a birthday or another day can be of.
const YEARS: RangeInclusive<i32> = 1900..=2100;
/// Stands for all lists in [`alone`]: a change of one waits for the others, too.
const LISTS: Uuid = Uuid::nil();

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    pub own: Vec<OwnDay>,
    /// `None`: nothing was chosen yet. Without holidays is a choice, too.
    pub holidays: Option<Holidays>,
    pub period: Period,
    pub sources: Sources,
}

/// Only how many days.
impl fmt::Debug for Preset {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Preset")
            .field("own", &self.own.len())
            .field("holidays", &self.holidays)
            .field("period", &self.period)
            .field("sources", &self.sources)
            .finish()
    }
}

/// Why a list of days is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DayError {
    #[error("the text of a day needs 1 to {DAY_CHARS} characters that can be printed")]
    Text,
    #[error("a day is in no calendar")]
    Date,
    #[error("a year is not from 1900 to 2100")]
    Year,
    #[error("there are more than {MOST_DAYS} days")]
    TooMany,
}

/// As it is stored.
#[derive(Serialize, Deserialize)]
struct Stored {
    version: u32,
    #[serde(default)]
    preset: Preset,
}

impl Calendars {
    /// The defaults if nothing was stored yet.
    pub fn preset(&self, owner: Option<Uuid>) -> Result<Preset, StoreError> {
        Ok(self.read_preset(owner)?.unwrap_or_default())
    }

    /// Refuses a list with a day that cannot be, and does not write over one that
    /// cannot be read. Texts are stored without the blanks around them, each day
    /// once and with an id of its own: returns them so.
    pub fn set_preset(&self, owner: Option<Uuid>, preset: &Preset) -> Result<Preset, StoreError> {
        alone(LISTS, || {
            let before = self.read_preset(owner)?.unwrap_or_default();
            // Two lists that became one may have more: they can get shorter.
            if preset.own.len() > MOST_DAYS.max(before.own.len()) {
                return Err(DayError::TooMany.into());
            }
            let own = preset.own.iter().map(OwnDay::checked);
            let preset = Preset {
                own: own.collect::<Result<_, _>>()?,
                ..preset.clone()
            };
            let preset = preset.numbered();
            self.write_preset(owner, preset.clone())?;
            Ok(preset)
        })
    }

    /// The next form begins with what this one asked for. The list of days stays as
    /// it is, and nothing is written if that cannot be read.
    pub fn remember(&self, owner: Option<Uuid>, asked: &Asked) -> Result<(), StoreError> {
        alone(LISTS, || {
            let before = self.read_preset(owner)?.unwrap_or_default();
            let preset = Preset {
                own: before.own,
                holidays: Some(asked.order.holidays.clone()),
                period: asked.period,
                sources: asked.sources.clone(),
            };
            self.write_preset(owner, preset)
        })
    }

    /// The list of nobody becomes `user`'s, or a part of it.
    pub(super) fn claim_preset(&self, user: Uuid) -> Result<(), StoreError> {
        alone(LISTS, || {
            let Some(nobodys) = self.read_preset(None)? else {
                return Ok(());
            };
            let preset = match self.read_preset(Some(user))? {
                Some(own) => own.numbered().with(nobodys.numbered()),
                None => nobodys.numbered(),
            };
            self.write_preset(Some(user), preset)?;
            // Should the program end before this, nothing comes twice.
            self.remove_preset(None)
        })
    }

    pub(super) fn delete_preset(&self, user: Uuid) -> Result<(), StoreError> {
        alone(LISTS, || self.remove_preset(Some(user)))
    }

    fn preset_file(&self, owner: Option<Uuid>) -> PathBuf {
        self.folders.root().join(preset_name(owner))
    }

    fn read_preset(&self, owner: Option<Uuid>) -> Result<Option<Preset>, StoreError> {
        let file = self.preset_file(owner);
        match read_version::<Stored>(&file, PRESET_VERSION..=PRESET_VERSION) {
            Ok(stored) => Ok(Some(stored.preset)),
            Err(StoreError::Gone) => Ok(None),
            Err(StoreError::Damaged) => Err(StoreError::DaysDamaged),
            Err(StoreError::Newer) => Err(StoreError::DaysNewer),
            Err(error) => Err(error),
        }
    }

    fn write_preset(&self, owner: Option<Uuid>, preset: Preset) -> Result<(), StoreError> {
        let folder = self.folders.root();
        fs::create_dir_all(folder)?;
        let stored = Stored {
            version: PRESET_VERSION,
            preset,
        };
        self.folders
            .write_lasting(folder, &preset_name(owner), &stored)
    }

    fn remove_preset(&self, owner: Option<Uuid>) -> Result<(), StoreError> {
        match fs::remove_file(self.preset_file(owner)) {
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            removed => Ok(removed.and_then(|()| sync_dir(self.folders.root()))?),
        }
    }
}

fn preset_name(owner: Option<Uuid>) -> String {
    match owner {
        None => "preset.json".to_owned(),
        Some(user) => format!("preset-{user}.json"),
    }
}

impl Preset {
    /// Gives days without an id a new one, and those whose id is taken.
    fn numbered(mut self) -> Preset {
        let mut taken = BTreeSet::from([Uuid::nil()]);
        for mut day in std::mem::take(&mut self.own) {
            if !taken.insert(day.id) {
                day.id = Uuid::now_v7();
            }
            self.add(day);
        }
        self
    }

    /// Adds a day unless it is there already; of two birthdays one may know the
    /// year.
    fn add(&mut self, day: OwnDay) {
        match self.own.iter_mut().find(|own| own.is_same_day(&day)) {
            None => self.own.push(day),
            Some(own) => {
                if let OwnKind::Birthday { born: None } = own.kind {
                    own.kind = day.kind;
                }
            }
        }
    }

    /// Takes the days of another one that it does not have, and the Land if none
    /// was chosen yet. Both are numbered.
    fn with(mut self, other: Preset) -> Preset {
        let before: BTreeSet<Uuid> = self.own.iter().map(|day| day.id).collect();
        for day in other.own {
            // One with an id from here was taken over before, and what the user
            // changed since stays.
            if !before.contains(&day.id) {
                self.add(day);
            }
        }
        self.holidays = self.holidays.or(other.holidays);
        self
    }
}

impl Calendar {
    /// Whether the list of days says something else by now than this calendar does,
    /// whatever their ids and their order are.
    pub fn has_other_days(&self, list: &[OwnDay]) -> bool {
        // The strip shows an age, so here the year of birth counts.
        let is_same = |a: &OwnDay, b: &OwnDay| a.kind == b.kind && a.is_same_day(b);
        let is_in = |day: &OwnDay, days: &[OwnDay]| days.iter().any(|other| is_same(day, other));
        self.own.len() != list.len()
            || !self.own.iter().all(|day| is_in(day, list))
            || !list.iter().all(|day| is_in(day, &self.own))
    }

    /// Shows the days of the list from now on. What was hidden stays hidden, also if
    /// its day was entered anew.
    pub fn take_days(&mut self, list: &[OwnDay]) {
        let hidden = self.own.iter().filter(|day| self.hidden.contains(&day.id));
        let hidden: Vec<&OwnDay> = hidden.collect();
        let is_hidden = |day: &&OwnDay| {
            let mut hidden = hidden.iter();
            hidden.any(|other| other.id == day.id || other.is_same_day(day))
        };
        let hidden = list.iter().filter(is_hidden).map(|day| day.id).collect();
        self.hidden = hidden;
        self.own = list.to_vec();
    }
}

impl OwnDay {
    /// Whether both say the same, whatever their ids: a birthday is the same with
    /// and without its year.
    fn is_same_day(&self, other: &OwnDay) -> bool {
        let is_same_kind = match (self.kind, other.kind) {
            (OwnKind::Birthday { born: a }, OwnKind::Birthday { born: b }) => {
                a == b || a.is_none() || b.is_none()
            }
            (a, b) => a == b,
        };
        let what = |day: &OwnDay| (day.month, day.day);
        is_same_kind && self.text == other.text && what(self) == what(other)
    }

    /// As it is stored, if it can be.
    fn checked(&self) -> Result<OwnDay, DayError> {
        let text = self.text.trim();
        // Those that part lines are no control characters to Unicode.
        let is_bad = |c: char| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}');
        if text.is_empty() || text.chars().count() > DAY_CHARS || text.contains(is_bad) {
            return Err(DayError::Text);
        }
        // In a leap year, for the 29th of February.
        let is_day = Month::try_from(self.month)
            .is_ok_and(|month| Date::from_calendar_date(2028, month, self.day).is_ok());
        if !is_day {
            return Err(DayError::Date);
        }
        match self.kind {
            OwnKind::Birthday { born: Some(year) } | OwnKind::Once(year)
                if !YEARS.contains(&year) =>
            {
                Err(DayError::Year)
            }
            _ => Ok(OwnDay {
                text: text.to_owned(),
                ..self.clone()
            }),
        }
    }
}

#[cfg(test)]
mod tests;
