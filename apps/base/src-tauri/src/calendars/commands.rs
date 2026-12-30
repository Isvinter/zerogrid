//! What the page can ask for, and the thread a calendar is made in.
//!
//! Codes of all: `not_signed_in`, `not_found`, `calendar_damaged`, `calendar_newer`,
//! `io`; of the list of birthdays `days_damaged` and `days_newer`.

use std::collections::BTreeSet;
use std::path::Path;

use core_app::App;
use core_book::calendar::{Asked, CalendarEdit, Holidays, Preset};
use core_storage::Scope;
use jiff::Timestamp;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use super::check::{CalendarCheck, check};
use super::edit::{Candidates, checked};
use super::forms::{CalendarsOverview, OpenCalendar, PresetView};
use super::job::{self, Work};
use super::{Calendars, Count, Started};
use crate::account::Accounts;
use crate::books::{Books, owner_of};
use crate::build::blocking;
use crate::error::CommandResult;
use crate::faces::commands::renew_in_background;
use crate::library::{Photos, zone};
use crate::pdf_file::SavedPdf;

const CHANGED_EVENT: &str = "calendars:changed";
const PROGRESS_EVENT: &str = "calendars:progress";

fn changed(handle: &AppHandle) {
    if let Err(e) = handle.emit(CHANGED_EVENT, ()) {
        eprintln!("error: cannot emit {CHANGED_EVENT}: {e}");
    }
}

/// Ends a run, also when it panics.
struct End(AppHandle);

impl Drop for End {
    fn drop(&mut self) {
        self.0.state::<Calendars>().end();
        changed(&self.0);
    }
}

fn make(handle: &AppHandle, started: &Started, plain: bool) {
    let _end = End(handle.clone());
    let calendars = handle.state::<Calendars>();
    let (app, photos) = (handle.state::<App>(), handle.state::<Photos>());
    let accounts = handle.state::<Accounts>();
    let is_open = || owner_of(accounts.scope()).is_ok_and(|owner| owner == started.owner);
    let settings = (!plain).then(|| handle.state::<Books>().settings());
    let zone = zone();
    job::run(&Work {
        app: &app,
        photos: &photos,
        store: &calendars.store,
        calendar: started.calendar,
        stop: &started.stop,
        know_who: &|| {
            let library = photos.library();
            let renewed = library.and_then(|l| photos.faces.renew(&app, &accounts, l, &zone));
            if let Err(e) = renewed {
                eprintln!("error: a calendar is made without who is who: {}", e.code);
            }
        },
        zone: &zone,
        models: settings.as_ref(),
        tell: &|stage, done, total| {
            let progress = calendars.progress(stage, done, total);
            if let Some(progress) = progress.filter(|_| is_open())
                && let Err(e) = handle.emit(PROGRESS_EVENT, progress)
            {
                eprintln!("error: cannot emit {PROGRESS_EVENT}: {e}");
            }
        },
    });
}

/// Runs `operation` with the calendars and the scope of the page.
async fn with_calendars<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&Calendars, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let scope = handle.state::<Accounts>().scope();
        operation(&handle.state::<Calendars>(), scope)
    })
    .await
}

/// As [`with_calendars`], for what stores something: no other account can be opened
/// meanwhile, so nothing is stored for one that is gone.
async fn storing<T: Send + 'static>(
    handle: AppHandle,
    operation: impl FnOnce(&Calendars, Scope) -> CommandResult<T> + Send + 'static,
) -> CommandResult<T> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let _job = accounts.job();
        operation(&handle.state::<Calendars>(), accounts.scope())
    })
    .await
}

/// Starts to make a calendar in the background.
async fn begin(
    handle: AppHandle,
    plain: bool,
    begin: impl FnOnce(&Calendars, Scope) -> CommandResult<Started> + Send + 'static,
) -> CommandResult<Uuid> {
    let started = storing(handle.clone(), begin).await?;
    let calendar = started.calendar;
    changed(&handle);
    tauri::async_runtime::spawn_blocking(move || make(&handle, &started, plain));
    Ok(calendar)
}

/// The calendars of the account, the newest first, and the one that is being made.
#[tauri::command]
pub async fn calendars_overview(handle: AppHandle) -> CommandResult<CalendarsOverview> {
    with_calendars(handle, |calendars, scope| Ok(calendars.overview(scope))).await
}

/// What a calendar would be made of. Quick enough to be asked after every change of
/// the form; but for the models, which are asked for again after a while. `busy` if
/// the account changed meanwhile.
#[tauri::command]
pub async fn calendar_check(handle: AppHandle, asked: Asked) -> CommandResult<CalendarCheck> {
    blocking(handle, move |handle| {
        let photos = handle.state::<Photos>();
        let now_ms = Timestamp::now().as_millisecond();
        let app = handle.state::<App>();
        let offers = photos.offers(&app, &asked.sources, &asked.period, &zone(), now_ms)?;
        let scope = handle.state::<Accounts>().scope();
        if owner_of(scope).is_ok_and(|owner| photos.faces.who(owner).is_none()) {
            // Right after the start: the next answer may know more.
            renew_in_background(handle);
        }
        let settings = handle.state::<Books>().settings();
        let models = handle.state::<Calendars>().models.now(&settings);
        Ok(check(asked.order.first.1, offers, models))
    })
    .await
}

/// Returns at once; the calendar is made in the background. `plain`: without a model.
/// `book_busy` while a book or a calendar is being made, `calendar_no_space`,
/// `calendar_too_long` with `most` for the title or the line below it.
#[tauri::command]
pub async fn calendar_create(handle: AppHandle, asked: Asked, plain: bool) -> CommandResult<Uuid> {
    begin(handle, plain, move |calendars, scope| {
        calendars.begin(scope, asked, &core_share::free_space)
    })
    .await
}

/// The calendar stops soon: a photo or a request to the model is finished first.
#[tauri::command]
pub async fn calendar_cancel(handle: AppHandle) -> CommandResult<()> {
    with_calendars(handle, |calendars, scope| calendars.cancel(scope)).await
}

/// Codes: as `calendar_create`, and `calendar_finished`.
#[tauri::command]
pub async fn calendar_resume(handle: AppHandle, id: Uuid, plain: bool) -> CommandResult<()> {
    let resumed = begin(handle, plain, move |calendars, scope| {
        calendars.begin_again(scope, id, &core_share::free_space)
    });
    resumed.await.map(drop)
}

/// A calendar with its pages; one that is not finished has none.
#[tauri::command]
pub async fn calendar_open(handle: AppHandle, id: Uuid) -> CommandResult<OpenCalendar> {
    with_calendars(handle, move |calendars, scope| calendars.open(scope, id)).await
}

/// Saves the calendar at `path`, to look at or for a printer. `.pdf` is added if it is
/// missing; `exists` if there is a file of that name then, `in_data_folder`,
/// `calendar_pages`.
#[tauri::command]
pub async fn calendar_pdf(
    handle: AppHandle,
    id: Uuid,
    print: bool,
    path: String,
) -> CommandResult<SavedPdf> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let calendars = handle.state::<Calendars>();
        calendars.save_pdf(&|| accounts.scope(), id, print, Path::new(&path))
    })
    .await
}

/// `book_busy` for the one that is being made: cancel it first.
#[tauri::command]
pub async fn calendar_delete(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    let deleted = storing(handle.clone(), move |calendars, scope| {
        calendars.delete(scope, id)
    });
    deleted.await?;
    changed(&handle);
    Ok(())
}

/// The list of birthdays, and what the next form begins with.
#[tauri::command]
pub async fn calendar_preset(handle: AppHandle) -> CommandResult<PresetView> {
    with_calendars(handle, |calendars, scope| calendars.preset(scope)).await
}

/// Replaces the list and the rest, and gives back what is stored: new days have an id
/// then, and each day is there once. Codes: `day_text`, `day_date`, `day_year`,
/// `days_too_many`; nothing is stored then.
#[tauri::command]
pub async fn calendar_set_preset(handle: AppHandle, preset: Preset) -> CommandResult<PresetView> {
    storing(handle, move |calendars, scope| {
        calendars.set_preset(scope, &preset)
    })
    .await
}

/// Takes what changed in the list of birthdays into this calendar and gives it back.
/// If that fails, nothing changed, but for `io`, as with a book. `book_busy` only for
/// the one that is being made. `calendars:changed` does not follow.
#[tauri::command]
pub async fn calendar_take_days(handle: AppHandle, id: Uuid) -> CommandResult<OpenCalendar> {
    storing(handle, move |calendars, scope| {
        calendars.take_days(scope, id)
    })
    .await
}

/// The holidays of this calendar, and the ids of its own days that it does not show.
/// As `calendar_take_days`.
#[tauri::command]
pub async fn calendar_set_days(
    handle: AppHandle,
    id: Uuid,
    holidays: Holidays,
    hidden: BTreeSet<Uuid>,
) -> CommandResult<OpenCalendar> {
    storing(handle, move |calendars, scope| {
        calendars.set_days(scope, id, holidays, hidden)
    })
    .await
}

/// Changes the calendar and gives it back; one that changes nothing is no step to take
/// back. `edit` as [`CalendarEdit`], with sheets and fields from 0; a photo of the
/// search that is put in is read in first. If the calendar has it under another id, it
/// is found under that in the answer. `calendar_changed` if a field shows another photo
/// by now than `seen`: to be opened again. If it fails, nothing changed, but for `io`,
/// as with a book. `book_busy` only for the one that is being made.
/// `calendars:changed` does not follow. Codes besides: `calendar_not_here`,
/// `calendar_no_other`, `calendar_crop`, `calendar_no_proposal`, `calendar_too_long`
/// with `most`, `calendar_photo_gone`, `calendar_photo`, `busy`.
#[tauri::command]
pub async fn calendar_edit(
    handle: AppHandle,
    id: Uuid,
    edit: CalendarEdit,
) -> CommandResult<OpenCalendar> {
    let edit = checked(edit)?;
    let bringing = edit.clone();
    let new = blocking(handle.clone(), move |handle| {
        let scope = handle.state::<Accounts>().scope();
        let calendars = handle.state::<Calendars>();
        calendars.new_photo(scope, id, &bringing, |photo| {
            let (app, photos) = (handle.state::<App>(), handle.state::<Photos>());
            photos.found(&app, owner_of(scope)?, photo, &zone())
        })
    });
    let new = new.await?;
    storing(handle, move |calendars, scope| {
        calendars.edit(scope, id, edit, new)
    })
    .await
}

/// Takes back the last of up to 50 changes, of any kind, and gives the calendar back;
/// as it is if there is none, see `undo` there. Else as `calendar_edit`.
#[tauri::command]
pub async fn calendar_undo(handle: AppHandle, id: Uuid) -> CommandResult<OpenCalendar> {
    storing(handle, move |calendars, scope| calendars.undo(scope, id)).await
}

/// Makes a second calendar with another title, and opens that. Codes besides:
/// `calendar_too_long` with `most`, `calendar_no_space`, `book_busy`.
#[tauri::command]
pub async fn calendar_copy(
    handle: AppHandle,
    id: Uuid,
    title: String,
) -> CommandResult<OpenCalendar> {
    let copied = storing(handle.clone(), move |calendars, scope| {
        calendars.copy(scope, id, &title, &core_share::free_space)
    });
    let copied = copied.await?;
    changed(&handle);
    Ok(copied)
}

/// The photos a sheet can have, from 0, or the cover without one. Codes besides:
/// `calendar_not_here`.
#[tauri::command]
pub async fn calendar_candidates(
    handle: AppHandle,
    id: Uuid,
    sheet: Option<usize>,
) -> CommandResult<Candidates> {
    blocking(handle, move |handle| {
        let accounts = handle.state::<Accounts>();
        let calendars = handle.state::<Calendars>();
        let (app, photos) = (handle.state::<App>(), handle.state::<Photos>());
        let of = (&*app, &*photos, &zone());
        calendars.candidates(of, &|| accounts.scope(), id, sheet)
    })
    .await
}

/// What would go with the open account.
#[tauri::command]
pub async fn calendars_of_account(handle: AppHandle) -> CommandResult<Count> {
    with_calendars(handle, |calendars, scope| Ok(calendars.count(scope))).await
}
