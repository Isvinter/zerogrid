//! A place with photos for each month, and calendars made of them.

use std::path::{Path, PathBuf};

use core_book::Progress;
use core_book::calendar::{Asked, CalendarOrder, Holidays, OwnDay, OwnKind, Period, Sources};

use super::super::Started;
use super::super::job::{Work, run};
use super::*;
use crate::book_models::ModelSettings;
use crate::library::find::tests::{Setup, west};

/// There is room on the disk.
pub(in crate::calendars) const MUCH: fn(&Path) -> std::io::Result<u64> = |_| Ok(u64::MAX);

/// How a run goes.
pub(in crate::calendars) struct How<'a> {
    pub models: Option<&'a ModelSettings>,
    /// Hears each step, before the next.
    pub tell: &'a (dyn Fn(&'static str, usize, usize) + Sync),
}

pub(in crate::calendars) const PLAIN: How = How {
    models: None,
    tell: &|_, _, _| {},
};

pub(in crate::calendars) struct Year {
    pub s: Setup,
    pub folder: PathBuf,
}

pub(in crate::calendars) fn asked() -> Asked {
    Asked {
        order: CalendarOrder {
            first: (2028, 1),
            title: "2028".to_owned(),
            below: "Unser Jahr".to_owned(),
            persons: Vec::new(),
            holidays: Holidays::default(),
        },
        period: Period::All,
        sources: Sources::default(),
    }
}

pub(in crate::calendars) fn birthday(name: &str, (month, day): (u8, u8)) -> OwnDay {
    OwnDay {
        id: Uuid::now_v7(),
        text: name.to_owned(),
        month,
        day,
        kind: OwnKind::Birthday { born: None },
    }
}

fn name(month: u8, day: u8) -> String {
    format!("IMG-2025{month:02}{day}-1.jpg")
}

impl Year {
    /// Photos of the 15th and the 20th of each month of 2025, all in one folder.
    pub fn new() -> Year {
        Year::of(Setup::new(), 1..=12)
    }

    pub fn empty() -> Year {
        Year::of(Setup::new(), [])
    }

    pub fn of(s: Setup, months: impl IntoIterator<Item = u8>) -> Year {
        let days = |month| [15, 20].map(|day| name(month, day));
        let names: Vec<String> = months.into_iter().flat_map(days).collect();
        let names: Vec<&str> = names.iter().map(|name| &**name).collect();
        let (_, folder) = s.folder("a", &names);
        Year { s, folder }
    }

    /// With the account of ALEX open; whoever makes it removes its folder.
    pub fn signed_in(name: &str) -> Year {
        let (place, accounts) = Place::signed_in(name);
        let s = Setup {
            accounts,
            ..Setup::of(place)
        };
        Year::of(s, 1..=12)
    }

    pub fn calendars(&self) -> &Calendars {
        &self.s.place.calendars
    }

    pub fn scope(&self) -> Scope {
        self.s.accounts.scope()
    }

    /// The first of the month.
    pub fn file(&self, month: u8) -> PathBuf {
        self.folder.join(name(month, 15))
    }

    pub fn photo(&self, month: u8) -> Uuid {
        self.s.id(&self.file(month))
    }

    /// The list of the open account.
    pub fn set_days(&self, days: &[OwnDay]) {
        let preset = Preset {
            own: days.to_vec(),
            ..Preset::default()
        };
        self.calendars().set_preset(self.scope(), &preset).unwrap();
    }

    /// As the thread of a calendar does it.
    pub fn run(&self, started: &Started, how: &How) {
        self.with_work(started, how, run);
    }

    pub fn with_work(&self, started: &Started, how: &How, run: impl FnOnce(&Work)) {
        let place = &self.s.place;
        run(&Work {
            app: &place.app,
            photos: &place.photos,
            store: &place.calendars.store,
            calendar: started.calendar,
            stop: &started.stop,
            know_who: &|| crate::faces::tests::renew(place, &self.s.accounts),
            zone: &west(),
            models: how.models,
            tell: &|stage, done, total| {
                place.calendars.progress(stage, done, total);
                (how.tell)(stage, done, total);
            },
        });
        place.calendars.end();
    }

    pub fn made_of(&self, asked: Asked) -> Uuid {
        let started = self.calendars().begin(self.scope(), asked, &MUCH);
        let started = started.unwrap();
        self.run(&started, &PLAIN);
        let state = self.calendars().store.state(started.calendar).unwrap();
        assert_eq!(state.stage, Progress::Finished, "{:?}", state.remarks);
        started.calendar
    }

    pub fn made(&self) -> Uuid {
        self.made_of(asked())
    }
}
