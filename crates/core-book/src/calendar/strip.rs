//! The strip below the photos: the month, its days and what is entered there.
//! In millimetres on the page; nothing comes nearer to its edge than 8 mm.

use time::Weekday;

use super::colour::{Inks, inks};
use super::fields::{PHOTOS, WIDTH};
use super::lettering::{Line, Part, printable, width};
use super::{Calendar, DayEntry, Sheet};

/// Beside the strip, on the left and on the right.
const MARGIN: f32 = 10.0;
const ROOM: f32 = WIDTH - 2.0 * MARGIN;

const MONTH_SIZE: f32 = 9.5;
const WEEKDAY_SIZE: f32 = 3.7;
const NUMBER_SIZE: f32 = 6.7;
/// Of the entries in one line.
const ENTRY_SIZE: f32 = 4.6;
/// Of the entries in two lines.
const SMALLER: [f32; 5] = [4.2, 4.0, 3.8, 3.6, 3.4];

// The baselines, and the middle of the dots.
const MONTH_LINE: f32 = PHOTOS + 13.0;
const WEEKDAY_LINE: f32 = PHOTOS + 22.6;
const NUMBER_LINE: f32 = PHOTOS + 29.8;
const DOT_LINE: f32 = PHOTOS + 32.9;

/// Between the month and its year.
const BEFORE_YEAR: f32 = 2.5;
/// At least so much is free between the year and the entries.
const BESIDE_YEAR: f32 = 8.0;
/// Between two entries, times their size.
const BETWEEN: f32 = 1.1;
/// From one of two lines to the next, times their size.
const PITCH: f32 = 1.35;

/// What is drawn on a strip.
pub(super) struct Strip {
    pub(super) lines: Vec<Line>,
    /// The middles of the dots below marked days.
    pub(super) dots: Vec<[f32; 2]>,
}

pub(super) fn strip(calendar: &Calendar, index: usize) -> Strip {
    let colour = calendar.sheets.get(index).map_or([0; 3], |s| s.colour);
    let Inks { white, soft, warm } = inks(colour);
    let sheet = calendar.days(index);
    let (month, year) = calendar.month_and_year(index);
    let mut lines = vec![Line {
        x: MARGIN,
        y: MONTH_LINE,
        anchor: 0.0,
        parts: vec![
            Part::new(month, MONTH_SIZE, true, white),
            Part {
                gap: BEFORE_YEAR,
                ..Part::new(year.to_string(), MONTH_SIZE, false, soft)
            },
        ],
    }];

    let placed = placed(&sheet, beside_month(month, year));
    let last = placed.lines.len().saturating_sub(1) as f32;
    for (at, entries) in placed.lines.iter().enumerate() {
        let mut parts = Vec::new();
        for entry in entries {
            let gap = if parts.is_empty() { 0.0 } else { BETWEEN };
            let ink = if entry.holiday { warm } else { white };
            parts.push(Part {
                gap: gap * placed.size,
                ..Part::new(entry.number(), placed.size, true, ink)
            });
            parts.push(Part {
                gap: BLANK * placed.size,
                ..Part::new(&entry.text, placed.size, false, soft)
            });
        }
        lines.push(Line {
            x: WIDTH - MARGIN,
            // The last one is in line with the month.
            y: MONTH_LINE - (last - at as f32) * PITCH * placed.size,
            anchor: 1.0,
            parts,
        });
    }

    let mut dots = Vec::new();
    for (at, cell) in sheet.days.iter().enumerate() {
        // Always as wide as for 31 days, so that they are the same all year.
        let x = MARGIN + (at as f32 + 0.5) * ROOM / 31.0;
        let mut add = |y, part| {
            lines.push(Line {
                x,
                y,
                anchor: 0.5,
                parts: vec![part],
            });
        };
        let (name, ink) = (
            short_name(cell.weekday),
            if cell.free { warm } else { soft },
        );
        add(WEEKDAY_LINE, Part::new(name, WEEKDAY_SIZE, false, ink));
        let bold = cell.free || cell.marked || cell.weekday == Weekday::Saturday;
        let ink = if cell.free { warm } else { white };
        let number = cell.day.to_string();
        add(NUMBER_LINE, Part::new(number, NUMBER_SIZE, bold, ink));
        if cell.marked {
            dots.push([x, DOT_LINE]);
        }
    }
    Strip { lines, dots }
}

/// Why an entry is not in the strip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LeftOut {
    /// There are too many, or it is too long.
    NoRoom,
    /// The font does not have its letters, or it is nothing but signs like
    /// emojis.
    NoLetters,
}

/// Entries that are not in the strip of their sheet, and why.
pub fn no_room(calendar: &Calendar) -> Vec<(usize, DayEntry, LeftOut)> {
    let of_sheet = |index| {
        let (month, year) = calendar.month_and_year(index);
        let placed = placed(&calendar.days(index), beside_month(month, year));
        let told = placed.no_room.into_iter();
        told.map(move |(entry, why)| (index, entry, why))
    };
    (0..calendar.sheets.len()).flat_map(of_sheet).collect()
}

/// How wide a line of entries may be.
fn beside_month(month: &str, year: i32) -> f32 {
    let title = width(month, true) + width(&year.to_string(), false);
    ROOM - title * MONTH_SIZE - BEFORE_YEAR - BESIDE_YEAR
}

fn short_name(weekday: Weekday) -> &'static str {
    match weekday {
        Weekday::Monday => "Mo",
        Weekday::Tuesday => "Di",
        Weekday::Wednesday => "Mi",
        Weekday::Thursday => "Do",
        Weekday::Friday => "Fr",
        Weekday::Saturday => "Sa",
        Weekday::Sunday => "So",
    }
}

/// Between the number and the text of an entry, times its size.
const BLANK: f32 = 0.25;

/// An entry as it is written.
#[derive(Clone)]
struct Entry {
    day: u8,
    text: String,
    holiday: bool,
    /// For a size of 1.
    width: f32,
}

impl Entry {
    /// `None` if the font cannot write it.
    fn of(entry: &DayEntry) -> Option<Entry> {
        let mut made = Entry {
            day: entry.day,
            text: printable(&entry.text)?,
            holiday: entry.own.is_none(),
            width: 0.0,
        };
        made.width = width(&made.number(), true) + BLANK + width(&made.text, false);
        Some(made)
    }

    fn number(&self) -> String {
        format!("{}.", self.day)
    }
}

/// The entries of a sheet as they stand beside the month.
struct Placed {
    size: f32,
    /// At most two, from top to bottom.
    lines: Vec<Vec<Entry>>,
    no_room: Vec<(DayEntry, LeftOut)>,
}

/// Puts the entries into lines at most `room` wide: all into one, or into two
/// smaller ones. If they do not fit even then, those that find no room are left
/// out.
///
/// Both what is drawn and what is told to be missing comes from here.
fn placed(sheet: &Sheet, room: f32) -> Placed {
    let written: Vec<Option<Entry>> = sheet.entries.iter().map(Entry::of).collect();
    let all: Vec<Entry> = written.iter().flatten().cloned().collect();
    let whole = |size, lines| {
        let both = sheet.entries.iter().zip(&written);
        let unwritten = both.filter(|(_, written)| written.is_none());
        Placed {
            size,
            lines,
            no_room: unwritten
                .map(|(entry, _)| (entry.clone(), LeftOut::NoLetters))
                .collect(),
        }
    };
    if all.is_empty() {
        return whole(ENTRY_SIZE, Vec::new());
    }
    if line_width(&all) * ENTRY_SIZE <= room {
        return whole(ENTRY_SIZE, vec![all]);
    }
    for size in SMALLER {
        if let Some(lines) = in_two(&all, room / size) {
            return whole(size, lines);
        }
    }

    let smallest = SMALLER[SMALLER.len() - 1];
    let mut placed = Placed {
        size: smallest,
        lines: Vec::new(),
        no_room: Vec::new(),
    };
    let mut kept = Vec::new();
    for (entry, written) in sheet.entries.iter().zip(written) {
        let Some(written) = written else {
            placed.no_room.push((entry.clone(), LeftOut::NoLetters));
            continue;
        };
        kept.push(written);
        match in_two(&kept, room / smallest) {
            Some(lines) => placed.lines = lines,
            None => {
                kept.pop();
                placed.no_room.push((entry.clone(), LeftOut::NoRoom));
            }
        }
    }
    placed
}

/// The entries in two lines of about the same length, or in one if there is
/// only one entry. `None` if they are wider than `most`.
fn in_two(entries: &[Entry], most: f32) -> Option<Vec<Vec<Entry>>> {
    let longer = |at: usize| {
        let (first, second) = entries.split_at(at);
        line_width(first).max(line_width(second))
    };
    let at = (0..entries.len()).min_by(|&a, &b| longer(a).total_cmp(&longer(b)))?;
    let (first, second) = entries.split_at(at);
    let lines = [first, second].into_iter().filter(|line| !line.is_empty());
    (longer(at) <= most).then(|| lines.map(<[Entry]>::to_vec).collect())
}

/// For a size of 1.
fn line_width(entries: &[Entry]) -> f32 {
    let gaps = entries.len().saturating_sub(1) as f32 * BETWEEN;
    entries.iter().map(|entry| entry.width).sum::<f32>() + gaps
}

#[cfg(test)]
mod tests;
