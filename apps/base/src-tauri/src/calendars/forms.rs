//! The calendars as the page has them.

use std::collections::BTreeSet;
use std::fmt;

use core_book::calendar::{
    Asked, Calendar, CalendarEntry, Cut, DayEntry, Holidays, LeftOut, OwnDay, Page, Preset, coarse,
    colours_of, cut_off, frame, is_as_proposed, no_room, page_fields, page_key, title_places,
};
use core_book::{Crop, Rect, StoreError};
use serde::Serialize;
use uuid::Uuid;

use crate::error::CommandError;
use crate::making::{Step, code_of, code_of_unread};

/// In millimetres: A4, wider than high.
const PAGE: Size = Size {
    width: 297.0,
    height: 210.0,
};

/// The list of birthdays and what else a form begins with.
#[derive(Debug, Serialize)]
pub struct PresetView {
    #[serde(flatten)]
    pub(super) preset: Preset,
    /// Whether a list made without an account was to become this one's, but cannot be
    /// read. It lies there still.
    pub(super) left_unread: bool,
}

/// How far the calendar is that is being made.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RunningCalendar {
    pub(super) calendar: Uuid,
    #[serde(flatten)]
    pub(super) step: Step,
}

/// A calendar in the list.
#[derive(PartialEq, Serialize)]
pub struct EntryForm {
    pub(super) id: Uuid,
    pub(super) title: String,
    /// Year and month of its first sheet; `None` if it cannot be read.
    pub(super) first: Option<(i32, u8)>,
    /// The key of the picture of its cover, once there is a calendar.
    pub(super) cover: Option<String>,
    /// `finished`, or why it is not: `stopped`, `model_gone`, `failed`.
    /// `None`: nobody knows, and it can only be deleted.
    pub(super) stage: Option<&'static str>,
    pub(super) created_ms: Option<i64>,
    /// Why it cannot be read, if so: `damaged` or `newer`.
    pub(super) unread: Option<&'static str>,
}

/// Without the title, which is private.
impl fmt::Debug for EntryForm {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("EntryForm")
            .field("id", &self.id)
            .field("stage", &self.stage)
            .field("unread", &self.unread)
            .finish_non_exhaustive()
    }
}

impl From<CalendarEntry> for EntryForm {
    fn from(entry: CalendarEntry) -> EntryForm {
        let state = entry.state.as_ref();
        EntryForm {
            id: entry.id,
            title: entry.title,
            first: state.map(|state| state.asked.order.first),
            cover: entry.cover,
            stage: state.map(|state| code_of(state.stage)),
            created_ms: state.map(|state| state.created_ms),
            unread: entry.unread.map(code_of_unread),
        }
    }
}

#[derive(Debug, Default, Serialize)]
pub struct CalendarsOverview {
    pub(super) calendars: Vec<EntryForm>,
    pub(super) running: Option<RunningCalendar>,
}

#[derive(Serialize)]
pub struct OpenCalendar {
    pub(super) entry: EntryForm,
    /// What the form asked for, to begin a new one with.
    pub(super) asked: Asked,
    pub(super) remarks: Vec<String>,
    /// Whether a change can be taken back.
    pub(super) undo: bool,
    /// `None` if the calendar is not finished.
    pub(super) made: Option<Made>,
}

/// Only which one it is: the rest is private.
impl fmt::Debug for OpenCalendar {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("OpenCalendar")
            .field("entry", &self.entry)
            .finish_non_exhaustive()
    }
}

/// What there is to see of it. Without `Debug`, as all it has: it is private.
#[derive(Serialize)]
pub(super) struct Made {
    pub(super) title: String,
    pub(super) below: String,
    /// Whether they are too long for the cover and end in "…" there.
    pub(super) title_cut_off: bool,
    pub(super) below_cut_off: bool,
    /// Where they stand on the cover; `None` for an empty one.
    pub(super) title_at: Option<Area>,
    pub(super) below_at: Option<Area>,
    pub(super) size: Size,
    pub(super) holidays: Holidays,
    /// The birthdays and other days it has, and which of them it does not show.
    pub(super) own: Vec<OwnDay>,
    pub(super) hidden: BTreeSet<Uuid>,
    /// Whether the list of days says something else by now.
    pub(super) days_changed: bool,
    /// A code if the list cannot be read, so that nobody knows.
    pub(super) days_unread: Option<&'static str>,
    /// The cover, then twelve sheets.
    pub(super) pages: Vec<OpenPage>,
}

#[derive(Serialize)]
pub(super) struct Size {
    width: f32,
    height: f32,
}

/// In millimetres from the upper left corner of the page.
#[derive(Serialize)]
pub(super) struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl From<Rect> for Area {
    fn from(Rect { x, y, w, h }: Rect) -> Area {
        Area { x, y, w, h }
    }
}

#[derive(Serialize)]
pub(super) struct OpenPage {
    /// "Deckblatt" or "August 2028".
    pub(super) name: String,
    /// Another one whenever the page looks different.
    pub(super) key: String,
    /// Year and month; `None` for the cover.
    pub(super) month: Option<(i32, u8)>,
    /// Whether all is as it was made, but for the title. `None`: nobody knows that
    /// any more, and it cannot be put back.
    pub(super) as_proposed: Option<bool>,
    /// Whether there is another cut for as many photos, and another colour.
    pub(super) other_cut: bool,
    pub(super) other_colour: bool,
    pub(super) fields: Vec<Field>,
    /// What is entered on its days, also what is not in the strip.
    pub(super) entries: Vec<EntryOfDay>,
    /// The dpi of photos too coarse for print.
    pub(super) coarse: Vec<u32>,
    /// Entries that are not in the strip.
    pub(super) no_room: Vec<Missing>,
}

/// Where a photo is, in millimetres from the upper left corner of the page.
#[derive(Serialize)]
pub(super) struct Field {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    /// `None`: the field is empty.
    pub(super) photo: Option<Uuid>,
    /// `None` with an empty field.
    pub(super) shown: Option<ShownPhoto>,
    /// Year and month it was taken in, if that is not the month of the sheet.
    pub(super) from: Option<(i32, u8)>,
}

/// What is needed to choose the part of a photo.
#[derive(Serialize)]
pub(super) struct ShownPhoto {
    /// In pixels, of the copy in the calendar.
    pub(super) width: u32,
    pub(super) height: u32,
    /// The part shown.
    pub(super) crop: Crop,
    /// Whether the user chose it.
    pub(super) crop_edited: bool,
}

#[derive(Serialize)]
pub(super) struct EntryOfDay {
    pub(super) day: u8,
    pub(super) text: String,
    /// Its id in `own`; `None`: a holiday.
    pub(super) own: Option<Uuid>,
}

#[derive(Serialize)]
pub(super) struct Missing {
    #[serde(flatten)]
    pub(super) entry: EntryOfDay,
    /// `no_room`: there are too many, or it is too long; `no_letters`: the font does
    /// not have them.
    pub(super) why: &'static str,
}

impl From<DayEntry> for EntryOfDay {
    fn from(entry: DayEntry) -> EntryOfDay {
        EntryOfDay {
            day: entry.day,
            text: entry.text,
            own: entry.own,
        }
    }
}

/// `proposal`: the calendar as it was made. `list`: the days of the account as they are
/// now.
pub(super) fn made(
    calendar: Calendar,
    proposal: Option<&Calendar>,
    list: Result<Vec<OwnDay>, StoreError>,
) -> Made {
    let (title_cut_off, below_cut_off) = cut_off(&calendar);
    let [title_at, below_at] = title_places(&calendar).map(|place| place.map(Area::from));
    let pages = open_pages(&calendar, proposal);
    let days_changed = list
        .as_ref()
        .is_ok_and(|list| calendar.has_other_days(list));
    Made {
        title: calendar.title,
        below: calendar.below,
        title_cut_off,
        below_cut_off,
        title_at,
        below_at,
        size: PAGE,
        holidays: calendar.holidays,
        own: calendar.own,
        hidden: calendar.hidden,
        days_changed,
        days_unread: list.err().map(|error| CommandError::from(error).code),
        pages,
    }
}

fn open_pages(calendar: &Calendar, proposal: Option<&Calendar>) -> Vec<OpenPage> {
    let (coarse, no_room) = (coarse(calendar), no_room(calendar));
    let open = |page| {
        let sheet = match page {
            Page::Cover => None,
            Page::Month(index) => Some(index),
        };
        let coarse = coarse.iter().filter(|(of, _)| *of == page);
        let missing = no_room.iter().filter(|(of, ..)| Some(*of) == sheet);
        OpenPage {
            name: calendar.page_name(page),
            key: page_key(calendar, page),
            month: sheet.map(|index| calendar.month(index)),
            as_proposed: proposal.map(|proposal| is_as_proposed(calendar, proposal, page)),
            other_cut: sheet.is_some_and(|index| {
                let sheet = calendar.sheets.get(index);
                sheet.is_some_and(|sheet| Cut::of(sheet.cut.count()).len() > 1)
            }),
            other_colour: has_other_colour(calendar, page),
            fields: fields_of(calendar, page, sheet),
            entries: sheet.map_or_else(Vec::new, |index| {
                let entries = calendar.days(index).entries.into_iter();
                entries.map(Into::into).collect()
            }),
            coarse: coarse.map(|(_, dpi)| *dpi).collect(),
            no_room: missing
                .map(|(_, entry, why)| Missing {
                    entry: entry.clone().into(),
                    why: match why {
                        LeftOut::NoRoom => "no_room",
                        LeftOut::NoLetters => "no_letters",
                    },
                })
                .collect(),
        }
    };
    calendar.pages().map(open).collect()
}

fn has_other_colour(calendar: &Calendar, page: Page) -> bool {
    let now = match page {
        Page::Cover => Some(calendar.cover.colour),
        Page::Month(index) => calendar.sheets.get(index).map(|sheet| sheet.colour),
    };
    let colours = colours_of(calendar, page);
    colours.into_iter().any(|colour| Some(colour) != now)
}

/// The photo in a field, with the part of it that is shown there.
fn shown_in(calendar: &Calendar, place: Rect, id: Uuid) -> Option<ShownPhoto> {
    let photo = calendar.photos.get(&id)?;
    let reckoned = || frame(&photo.shot(id), place).crop;
    Some(ShownPhoto {
        width: photo.width,
        height: photo.height,
        crop: photo.crop.unwrap_or_else(reckoned),
        crop_edited: photo.crop.is_some(),
    })
}

fn fields_of(calendar: &Calendar, page: Page, sheet: Option<usize>) -> Vec<Field> {
    let from = sheet.and_then(|index| Some(&calendar.sheets.get(index)?.from));
    let fields = page_fields(calendar, page).into_iter().enumerate();
    let field = |(at, (place, photo)): (usize, (Rect, Option<Uuid>))| Field {
        x: place.x,
        y: place.y,
        w: place.w,
        h: place.h,
        photo,
        shown: photo.and_then(|photo| shown_in(calendar, place, photo)),
        from: from.and_then(|from| from.get(at).copied().flatten()),
    };
    fields.map(field).collect()
}
