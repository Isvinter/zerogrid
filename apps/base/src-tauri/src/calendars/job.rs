//! The work of making a calendar, from looking for photos to the stored calendar. It
//! knows nothing of the window, as that of a book: whoever runs it is told how far it
//! is, and the store what became of it. Nothing it tells names a person, a day or a
//! file.

use std::sync::atomic::{AtomicBool, Ordering};

use core_app::App;
use core_book::calendar::{Again, Asked, Calendar, Calendars as Store, OwnDay, produce_calendar};
use core_book::{BookError, Done, Judge, OnGone, Progress, Run, StoreError, Why};
use jiff::tz::TimeZone;
use uuid::Uuid;

use crate::book_models::{self, ModelSettings};
use crate::error::CommandError;
use crate::library::Photos;
use crate::library::offers::Offers;
use crate::making::{Halted, NOT_WRITTEN, PAGES, PHOTOS, STOPPED, name_of};

const NOTHING: &str = "In diesem Zeitraum und diesen Quellen ist kein Foto mit einem Datum, das \
                       sich gerade lesen lässt.";
const NO_LIBRARY: &str = "Die Liste der Fotos lässt sich nicht lesen.";
const NO_DAYS: &str =
    "Die Geburtstagsliste lässt sich nicht lesen. Ihre Einträge fehlen im Kalender.";

/// One run for a calendar that is not finished.
pub struct Work<'a> {
    pub app: &'a App,
    pub photos: &'a Photos,
    pub store: &'a Store,
    pub calendar: Uuid,
    pub stop: &'a AtomicBool,
    /// Has worked out who is who, as far as that changed.
    pub know_who: &'a dyn Fn(),
    pub zone: &'a TimeZone,
    /// `None`: without a model; what it did before stays.
    pub models: Option<&'a ModelSettings>,
    /// Hears the stage and how many of all are done; of 0 it is not known yet.
    pub tell: &'a (dyn Fn(&'static str, usize, usize) + Sync),
}

fn not_stored(error: StoreError) -> Halted {
    Halted::failed(match error {
        StoreError::Damaged => "Der Kalender ist beschädigt.",
        StoreError::Newer => "Der Kalender ist von einer neueren Version von Base.",
        // Nobody reads it: there is no calendar any more.
        StoreError::Gone => "Der Kalender ist gelöscht.",
        StoreError::Finished => "Der Kalender ist schon fertig.",
        StoreError::Book(error) => return error.into(),
        // Neither is a calendar edited or copied while it is made, nor is the list of
        // days edited; and it is no review.
        StoreError::Edit(_)
        | StoreError::CalendarEdit(_)
        | StoreError::ReviewEdit(_)
        | StoreError::NotTold
        | StoreError::NoSpace
        | StoreError::DaysDamaged
        | StoreError::DaysNewer
        | StoreError::Days(_) => NOT_WRITTEN,
        StoreError::Io(why) => {
            eprintln!("error: a calendar cannot be stored: {why}");
            NOT_WRITTEN
        }
    })
}

/// Goes on with the calendar until it is finished or something halts it, and stores
/// which of the two.
pub fn run(work: &Work) {
    if let Err(halted) = make(work) {
        note_halt(work, halted);
    }
}

fn note_halt(work: &Work, halted: Halted) {
    if work.store.calendar(work.calendar).is_ok() {
        // It only needs to be noted as finished, with the remarks that are there.
        return;
    }
    let (stage, remarks) = halted.told(work.is_stopped());
    match work.store.set_stage(work.calendar, stage, remarks) {
        // Deleted meanwhile.
        Ok(()) | Err(StoreError::Gone) => {}
        Err(e) => eprintln!("error: cannot store why a calendar is not finished: {e}"),
    }
}

impl Work<'_> {
    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Before another account is opened the run is stopped, so what was read before
    /// this is of the account of the calendar.
    fn go_on(&self) -> Result<(), Halted> {
        match self.is_stopped() {
            true => Err(STOPPED),
            false => Ok(()),
        }
    }

    /// Unfinished as long as it is not finished; the remarks are kept for the end.
    fn note(&self, remarks: Vec<String>) -> Result<(), Halted> {
        let stage = Progress::Unfinished(Why::Stopped);
        let noted = self.store.set_stage(self.calendar, stage, remarks);
        noted.map_err(not_stored)
    }
}

fn make(work: &Work) -> Result<(), Halted> {
    let Work {
        store,
        calendar: id,
        ..
    } = *work;
    let state = store.state(id).map_err(not_stored)?;
    let (asked, mut done) = match store.begin_again(id) {
        Ok(Again::GoOn(asked, done)) => (asked, done),
        // The program ended just before it could note that.
        Ok(Again::Made(calendar)) => return finish(work, &calendar, state.remarks),
        Err(StoreError::Finished) => return Ok(()),
        Err(error) => return Err(not_stored(error)),
    };
    // What an earlier run said does not count any more.
    work.note(Vec::new())?;
    (work.tell)(PHOTOS, 0, 0);
    let offers = offers(work, &asked, state.created_ms)?;
    let mut remarks: Vec<String> = folders_away(offers.away.len()).into_iter().collect();
    if offers.photos.is_empty() {
        remarks.insert(0, NOTHING.to_owned());
        return Err(Halted {
            why: Why::Failed,
            remarks,
        });
    }
    let own = own_days(work, state.owner, &mut remarks);
    work.go_on()?;

    let judge = judge(work, &mut remarks)?;
    let (calendar, told) = produce_calendar(
        &asked.order,
        &own,
        &offers.photos,
        &store.folder(id),
        judge.as_deref(),
        &mut done,
        &Run {
            progress: &|stage, n, all| (work.tell)(name_of(stage), n, all),
            keep: &|done: &Done| {
                let kept = store.keep(id, done);
                kept.map_err(|e| BookError::Io(e.to_string()))
            },
            stop: work.stop,
            on_gone: OnGone::Stop,
        },
    )?;
    // Before the others: what came of the photos matters most.
    remarks.splice(0..0, told);
    if calendar.photos.is_empty() {
        return Err(Halted {
            why: Why::Failed,
            remarks,
        });
    }
    // Before the calendar is there: should the program end in between, the next run
    // only finishes it, and has them from here.
    work.note(remarks.clone())?;
    (work.tell)(PAGES, 0, 1);
    finish(work, &calendar, remarks)?;
    (work.tell)(PAGES, 1, 1);
    Ok(())
}

/// One that is finished already is what was wanted.
fn finish(work: &Work, calendar: &Calendar, remarks: Vec<String>) -> Result<(), Halted> {
    match work.store.finish(work.calendar, calendar, remarks) {
        Ok(()) | Err(StoreError::Finished) => Ok(()),
        Err(error) => Err(not_stored(error)),
    }
}

/// The photos as they are now, of the period as it was when the calendar was begun: a
/// run that goes on another day makes the same one.
fn offers(work: &Work, asked: &Asked, begun_ms: i64) -> Result<Offers, Halted> {
    (work.know_who)();
    work.go_on()?;
    let Asked {
        sources, period, ..
    } = asked;
    let photos = work.photos;
    let offers = photos.offers(work.app, sources, period, work.zone, begun_ms);
    work.go_on()?;
    offers.map_err(|CommandError { code, .. }| {
        eprintln!("error: no photos can be found for a calendar: {code}");
        Halted::failed(NO_LIBRARY)
    })
}

fn own_days(work: &Work, owner: Option<Uuid>, remarks: &mut Vec<String>) -> Vec<OwnDay> {
    match work.store.preset(owner) {
        Ok(preset) => preset.own,
        Err(_) => {
            remarks.push(NO_DAYS.to_owned());
            Vec::new()
        }
    }
}

fn judge(work: &Work, remarks: &mut Vec<String>) -> Result<Option<Box<dyn Judge>>, Halted> {
    let Some(settings) = work.models else {
        return Ok(None);
    };
    let (judge, remark) = book_models::judge(settings).map_err(Halted::gone)?;
    remarks.extend(remark);
    Ok(Some(judge))
}

fn folders_away(count: usize) -> Option<String> {
    match count {
        0 => None,
        1 => Some("Ein Fotoordner ist nicht angeschlossen. Seine Fotos fehlen.".to_owned()),
        n => Some(format!(
            "{n} Fotoordner sind nicht angeschlossen. Ihre Fotos fehlen."
        )),
    }
}

#[cfg(test)]
mod tests;
