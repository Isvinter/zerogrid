//! The time axis at the foot of the days.

use uuid::Uuid;

use super::pages::{FOLD, Item, TEXT_MARGIN, What, item, rect, text};
use crate::book::{Book, BookDay};
use crate::when::LocalTime;

/// The time axis: its height on the page, and what it is on a whole double
/// page, on the left and on the right half.
const AXIS_Y: f32 = 190.0;
pub(super) const AXIS: (f32, f32) = (15.0, 564.0);
pub(super) const LEFT_AXIS: (f32, f32) = (15.0, 267.0);
pub(super) const RIGHT_AXIS: (f32, f32) = (312.0, 267.0);
const AXIS_THICK: f32 = 0.5;
const DOT: f32 = 3.4;
/// Up to how many hours each one is named, on a whole double page and on half
/// of one, and up to how many every second one is.
const EACH_HOUR: i64 = 6;
const EACH_HOUR_ON_HALF: i64 = 4;
const SECOND_HOURS: i64 = 12;
/// The room for "10 Uhr" below the axis.
const HOUR_WIDTH: f32 = 14.0;

const HOUR_MS: i64 = 3_600_000;

/// The time axis of a day, in full hours since 1970.
pub(super) struct Axis {
    first: i64,
    last: i64,
    midnight: i64,
    x: f32,
    w: f32,
}

impl Axis {
    /// `None` for a day of which no time is known.
    pub(super) fn of(day: &BookDay, x: f32, w: f32) -> Option<Axis> {
        let (from, to) = day.from.zip(day.to)?;
        let first = from.0.div_euclid(HOUR_MS);
        let midnight = first.div_euclid(24) * 24;
        let after = to.0.div_euclid(HOUR_MS) + i64::from(to.0.rem_euclid(HOUR_MS) > 0);
        Some(Axis {
            first,
            last: after.min(midnight + 24).max(first + 1),
            midnight,
            x,
            w,
        })
    }

    pub(super) fn at(&self, time: LocalTime) -> f32 {
        let since = (time.0 as f64 / HOUR_MS as f64 - self.first as f64).max(0.0);
        let share = since / (self.last - self.first) as f64;
        self.x + self.w * share.min(1.0) as f32
    }

    /// The hours of the day that are named.
    pub(super) fn labels(&self) -> Vec<i64> {
        let each = if self.w < FOLD {
            EACH_HOUR_ON_HALF
        } else {
            EACH_HOUR
        };
        let step = match self.last - self.first {
            span if span <= each => 1,
            span if span <= SECOND_HOURS => 2,
            _ => 3,
        };
        (self.first..=self.last)
            .step_by(step)
            .map(|hour| hour - self.midnight)
            .collect()
    }

    pub(super) fn items(&self, book: &Book, photos: &[Uuid]) -> Vec<Item> {
        let line = rect(self.x, AXIS_Y - AXIS_THICK / 2.0, self.w, AXIS_THICK);
        let mut items = vec![item(line, What::Axis)];
        for hour in self.labels() {
            let middle = self.at(LocalTime((self.midnight + hour) * HOUR_MS));
            // One in the fold is left out: elsewhere it would name a wrong hour.
            if (middle - FOLD).abs() < TEXT_MARGIN + HOUR_WIDTH / 2.0 {
                continue;
            }
            let place = rect(middle - HOUR_WIDTH / 2.0, AXIS_Y + 4.0, HOUR_WIDTH, 4.0);
            items.push(text("hour", place, &format!("{hour} Uhr")));
        }
        let taken = photos.iter().filter_map(|id| book.photos.get(id)?.taken);
        items.extend(taken.map(|time| {
            let place = rect(self.at(time) - DOT / 2.0, AXIS_Y - DOT / 2.0, DOT, DOT);
            item(place, What::Dot)
        }));
        items
    }
}
