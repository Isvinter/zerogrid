//! A wall calendar of twelve months, with its photos, holidays and birthdays.

mod days;
mod holidays;

pub use days::{Cell, DayEntry, OwnDay, OwnKind, Sheet, sheet};
pub use holidays::{Holidays, Land, Regional, easter, holidays};
