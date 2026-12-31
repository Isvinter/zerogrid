//! What stands where on the pages of numbers and records, in millimetres. They are set
//! from above, and then all goes to the middle of the page.

use super::leaf::{CAPITAL, Leaf, Look, MARGIN};
use super::writing::in_line;
use super::{Best, BetweenBars, ClosingPage, NumbersPage};
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::calendar::lettering::clean;

/// The light ground, and what is written and drawn on it.
pub(super) const GROUND: [u8; 3] = [0xf6, 0xf4, 0xef];
pub(super) const BLUE: [u8; 3] = [0x1f, 0x35, 0x57];
pub(super) const DARK: [u8; 3] = [0x2b, 0x2e, 0x33];
pub(super) const GREY: [u8; 3] = [0x5d, 0x62, 0x69];
const RULE: [u8; 3] = [0xd8, 0xd4, 0xc9];
const RULE_HEIGHT: f32 = 0.25;

/// How a text looks that becomes smaller where it is too long.
#[derive(Clone, Copy)]
struct Style {
    /// The largest and the smallest size.
    sizes: (f32, f32),
    bold: bool,
    ink: [u8; 3],
}

const fn style(sizes: (f32, f32), bold: bool, ink: [u8; 3]) -> Style {
    Style { sizes, bold, ink }
}

const HEADING: Style = style((9.0, 6.0), true, BLUE);
const FIGURE: Style = style((15.0, 8.0), true, BLUE);
const RECORD: Style = style((5.2, 3.6), true, BLUE);
const PLAIN: Style = style((4.4, 3.2), false, DARK);
const STRONG: Style = style((4.4, 3.2), true, DARK);
const QUIET: Style = style((4.4, 3.2), false, GREY);
const SMALL: Style = style((3.6, 3.0), false, GREY);

/// Writes a text from a place on as large as it fits into `w` mm.
fn write(leaf: &mut Leaf, at: (f32, f32), w: f32, style: Style, text: &str) {
    put(leaf, (at, 0.0), w, style, text);
}

/// The same with its end at the place.
fn write_before(leaf: &mut Leaf, at: (f32, f32), w: f32, style: Style, text: &str) {
    put(leaf, (at, 1.0), w, style, text);
}

fn put(leaf: &mut Leaf, (at, anchor): ((f32, f32), f32), w: f32, style: Style, text: &str) {
    let Style { sizes, bold, ink } = style;
    let (text, size) = in_line(&clean(text), bold, sizes, w);
    leaf.write(at, anchor, &text, Look { size, bold, ink });
}

/// Of the first baseline, before all goes to the middle.
const FIRST_LINE: f32 = 40.0;
/// From there to the last baseline is no more than this, so that nothing leaves the page.
const MOST_ROOM: f32 = HEIGHT - 2.0 * (MARGIN + 6.0);

/// From one of so many rows to the next: `pitch`, or less if they would need more than
/// `room` mm.
fn closer(pitch: f32, room: f32, rows: usize) -> f32 {
    pitch.min(room / rows.saturating_sub(1).max(1) as f32)
}

// The year in numbers.
/// Where the text beside the photo begins, and how wide it is.
const NUMBERS: f32 = 134.0;
const NUMBERS_WIDTH: f32 = WIDTH - MARGIN - NUMBERS;
/// From the heading to the first figure, and from one row of them to the next.
const TO_FIGURES: f32 = 27.0;
const FIGURE_PITCH: f32 = 28.0;
/// From a figure to what it counts, and from there to the first row of the table.
const TO_LABEL: f32 = 6.8;
const TO_TABLE: f32 = 17.0;
const ROW_PITCH: f32 = 8.8;
/// From the last row to the sentence.
const TO_SENTENCE: f32 = 15.0;
/// Where the columns of the table end, from its left.
const COUNTS_END: f32 = 74.0;
const WAYS_END: f32 = 114.0;
/// Between two columns.
const APART: f32 = 4.0;

/// `photo` says where the photo ends; without one the numbers are in the middle.
pub(super) fn numbers_page(page: &NumbersPage, photo: f32) -> Leaf {
    let mut leaf = Leaf::of(GROUND);
    let w = NUMBERS_WIDTH;
    let x = match photo > 0.0 {
        true => NUMBERS,
        false => (WIDTH - w) / 2.0,
    };
    let mut y = FIRST_LINE;
    write(&mut leaf, (x, y), w, HEADING, "Das Jahr in Zahlen");
    y += TO_FIGURES;
    for (at, two) in page.figures.chunks(2).enumerate() {
        if at > 0 {
            y += FIGURE_PITCH;
        }
        for (x, (value, what)) in [x, x + w / 2.0].into_iter().zip(two) {
            let room = w / 2.0 - APART;
            write(&mut leaf, (x, y), room, FIGURE, value);
            write(&mut leaf, (x, y + TO_LABEL), room, QUIET, what);
        }
    }
    y += TO_LABEL + TO_TABLE;
    let room = FIRST_LINE + MOST_ROOM - TO_SENTENCE - y;
    let pitch = closer(ROW_PITCH, room, page.rows.len());
    for (at, row) in page.rows.iter().enumerate() {
        if at > 0 {
            y += pitch;
            // In the middle between two rows of capitals.
            let middle = y - (pitch + CAPITAL * PLAIN.sizes.0) / 2.0;
            leaf.area([x, middle, w, RULE_HEIGHT], RULE);
        }
        write(&mut leaf, (x, y), 40.0, STRONG, &row.name);
        let ends = [40.0, COUNTS_END, WAYS_END, w];
        for (column, text) in ends.windows(2).zip([&row.count, &row.far, &row.up]) {
            let at = (x + column[1], y);
            write_before(&mut leaf, at, column[1] - column[0] - APART, PLAIN, text);
        }
    }
    write(&mut leaf, (x, y + TO_SENTENCE), w, PLAIN, &page.unrecorded);
    leaf.centre();
    leaf
}

// The last page.
/// The left edge of both halves, and how wide each is.
const LEFT: f32 = 24.0;
const RIGHT: f32 = 161.0;
const HALF: f32 = 112.0;
/// The line below the headings.
const SECOND_LINE: f32 = FIRST_LINE + 10.5;
/// The middle of the first bar, and from one to the next.
const BARS: f32 = 65.0;
const BAR_PITCH: f32 = 10.2;
const BAR_HEIGHT: f32 = 4.0;
/// Where the bars begin, and how long the longest one is.
const BAR_START: f32 = 27.0;
const LONGEST: f32 = 62.0;
/// Between a bar and its value.
const BESIDE_BAR: f32 = 3.0;
/// Where the two columns of records begin, and how wide they are.
const FAR: f32 = 40.0;
const UP: f32 = 78.0;
const COLUMN: f32 = 34.0;
/// The first record, below the names of the columns or without them.
const RECORDS: f32 = 66.0;
const RECORDS_ALONE: f32 = 57.0;
const RECORD_PITCH: f32 = 17.0;
const TO_DATE: f32 = 5.4;
/// What is more between the sports and the other records.
const TO_OTHERS: f32 = 5.0;

pub(super) fn closing_page(page: &ClosingPage) -> Leaf {
    let mut leaf = Leaf::of(GROUND);
    let has_records = !(page.most.is_empty() && page.others.is_empty());
    let alone = (WIDTH - HALF) / 2.0;
    if let Some(between) = &page.between {
        bars(&mut leaf, if has_records { LEFT } else { alone }, between);
    }
    if has_records {
        let x = if page.between.is_some() { RIGHT } else { alone };
        records(&mut leaf, x, page);
    }
    leaf.centre();
    leaf
}

/// The months one below the other, each with its bar and value.
fn bars(leaf: &mut Leaf, x: f32, between: &BetweenBars) {
    write(leaf, (x, FIRST_LINE), HALF, HEADING, "Dazwischen");
    write(leaf, (x, SECOND_LINE), HALF, QUIET, &between.total);
    let room = FIRST_LINE + MOST_ROOM - BARS;
    let pitch = closer(BAR_PITCH, room, between.months.len());
    for (at, month) in between.months.iter().enumerate() {
        let middle = BARS + at as f32 * pitch;
        let y = middle + CAPITAL * PLAIN.sizes.0 / 2.0;
        write(leaf, (x, y), BAR_START - 2.0, PLAIN, &month.name);
        if month.value.is_empty() {
            continue;
        }
        // The shortest can still be seen.
        let long = (month.share.clamp(0.0, 1.0) * LONGEST).max(0.4);
        let start = x + BAR_START;
        leaf.area([start, middle - BAR_HEIGHT / 2.0, long, BAR_HEIGHT], BLUE);
        let room = HALF - BAR_START - LONGEST - BESIDE_BAR;
        write(
            leaf,
            (start + long + BESIDE_BAR, y),
            room,
            PLAIN,
            &month.value,
        );
    }
}

/// A row for each sport with its two records, then the others.
fn records(leaf: &mut Leaf, x: f32, page: &ClosingPage) {
    // Without one that is told of a sport, it may be all about flights.
    let heading = match page.most.is_empty() {
        true => "Das Meiste",
        false => "Das Meiste auf einer Tour",
    };
    write(leaf, (x, FIRST_LINE), HALF, HEADING, heading);
    let record = |leaf: &mut Leaf, (x, y): (f32, f32), w: f32, best: &Best| {
        write(leaf, (x, y), w, RECORD, &best.value);
        write(leaf, (x, y + TO_DATE), w, SMALL, &best.date);
    };
    let mut y = RECORDS_ALONE;
    if !page.most.is_empty() {
        y = RECORDS;
        let columns = [
            (
                FAR,
                "Weiteste Tour",
                page.most.iter().any(|m| m.far.is_some()),
            ),
            (
                UP,
                "Meiste Höhenmeter",
                page.most.iter().any(|m| m.up.is_some()),
            ),
        ];
        for (column, name, _) in columns.into_iter().filter(|(.., is_there)| *is_there) {
            write(leaf, (x + column, SECOND_LINE), COLUMN, SMALL, name);
        }
    }
    let room = FIRST_LINE + MOST_ROOM - TO_OTHERS - TO_DATE - y;
    let pitch = closer(RECORD_PITCH, room, page.most.len() + page.others.len());
    for line in &page.most {
        write(leaf, (x, y), FAR - 3.0, PLAIN, &line.name);
        for (column, best) in [(FAR, &line.far), (UP, &line.up)] {
            if let Some(best) = best {
                record(leaf, (x + column, y), COLUMN, best);
            }
        }
        y += pitch;
    }
    if !(page.most.is_empty() || page.others.is_empty()) {
        y += TO_OTHERS;
        // In the middle between a date and the next record.
        let above = (pitch + TO_OTHERS - TO_DATE + CAPITAL * RECORD.sizes.0) / 2.0;
        leaf.area([x, y - above, HALF, RULE_HEIGHT], RULE);
    }
    for (told, best) in &page.others {
        write(leaf, (x, y), FAR - 3.0, PLAIN, told);
        // With the name of a peak behind the date, over both columns.
        let w = HALF - FAR;
        let date = with_name(&best.date, w).to_owned();
        let value = best.value.clone();
        record(leaf, (x + FAR, y), w, &Best { value, date });
        y += pitch;
    }
}

/// "25. Februar, Hochspitz" as it is, but without the name if less than half of it has
/// room.
fn with_name(date: &str, w: f32) -> &str {
    let Some((day, name)) = date.split_once(", ") else {
        return date;
    };
    let whole = clean(date);
    let (written, _) = in_line(&whole, SMALL.bold, SMALL.sizes, w);
    let lost = whole.chars().count() - written.trim_end_matches('…').chars().count();
    match 2 * lost > name.chars().count() {
        true => day,
        false => date,
    }
}
