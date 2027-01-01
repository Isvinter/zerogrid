//! A wall calendar of twelve months, with its photos, holidays and birthdays.

pub(crate) mod bleed;
mod book;
pub(crate) mod colour;
mod days;
mod edit;
pub(crate) mod fields;
pub(crate) mod frame;
mod holidays;
pub(crate) mod lettering;
mod make;
mod own_days;
pub(crate) mod pictures;
mod plan;
mod render;
mod shortlist;
mod store;
mod strip;

pub use book::{
    CALENDAR_VERSION, Calendar, CalendarPhoto, CoverSheet, MonthSheet, Page, coarse, page_fields,
    year_title,
};
pub use colour::{choose_colours, colours_of, tones};
pub use days::{Cell, DayEntry, OwnDay, OwnKind, Sheet, sheet};
pub(crate) use edit::choice;
pub use edit::{CalendarEdit, CalendarEditError, apply_calendar, is_as_proposed};
pub use fields::{Cut, cover_field, fields};
pub use frame::{Framed, Shot, arrange, frame};
pub use holidays::{Holidays, Land, Regional, easter, holidays};
pub use make::{COVER_CHARS, CalendarOrder, produce_calendar};
pub(crate) use make::{
    Copied, copy_listed, delete_others, forget_damaged, judge_known, keep_best, named_photos,
};
pub use own_days::{DAY_CHARS, DayError, MOST_DAYS, Preset};
pub use plan::shown_as_out;
pub use plan::{Known, Plan, PlannedPhoto, PlannedSheet, plan};
pub(crate) use plan::{
    Scale, close, cuts, has_people, is_view, kept_out, mirrored, printable, same_time,
};
pub use render::{calendar_page, calendar_pdf, cut_off, page_key, title_places};
pub use shortlist::{Offer, Wanted, shortlist, shows_people};
pub(crate) use shortlist::{has_clock, same_burst};
pub use store::{
    Again, Asked, CalendarEntry, CalendarState, Calendars, FoundPhoto, NewPhoto, Period, Sources,
};
pub(crate) use store::{Link, take_along};
pub use strip::{LeftOut, no_room};
