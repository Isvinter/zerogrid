//! What stands where on the pages with photos of a review. All is in millimetres from
//! the upper left corner of the page.

use serde::Serialize;

use super::book::PHOTOS_HEIGHT;
use super::render::on;
use super::tables::{closing_page, numbers_page};
use super::way::placed_way;
use super::writing::{balanced, in_line, in_lines, size_of_line, values_in_lines};
use super::{CoverPage, PhotoPage, Review, ReviewChapter, ReviewPage};
use crate::BookError;
use crate::calendar::colour::{hex, inks};
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::calendar::lettering::{Fitted, Line, Part, clean, width};
use crate::calendar::pictures::{Picture, UNKNOWN};

/// Nothing is written nearer to the edge of the page, but for the strips below it.
pub(super) const MARGIN: f32 = 12.0;
/// The height of a capital letter, times the size.
pub(super) const CAPITAL: f32 = 0.72;

/// A page as the template draws it: the photos, then areas, ways and lines.
#[derive(Default, Serialize)]
pub(super) struct Leaf {
    /// Of all that is no photo.
    colour: String,
    pub(super) photos: Vec<Picture>,
    areas: Vec<Area>,
    ways: Vec<Way>,
    lines: Vec<Line>,
}

/// A bar or a rule.
#[derive(Serialize)]
struct Area {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    ink: String,
}

/// A line through points.
#[derive(Serialize)]
struct Way {
    points: Vec<[f32; 2]>,
    thickness: f32,
    ink: String,
}

/// How a line of text looks.
#[derive(Clone, Copy)]
pub(super) struct Look {
    pub(super) size: f32,
    pub(super) bold: bool,
    pub(super) ink: [u8; 3],
}

impl Leaf {
    pub(super) fn of(colour: [u8; 3]) -> Leaf {
        Leaf {
            colour: hex(colour),
            ..Leaf::default()
        }
    }

    /// `anchor` says which part of the line is at `x`: 0 its start, 0.5 its middle, 1
    /// its end.
    pub(super) fn write(&mut self, (x, y): (f32, f32), anchor: f32, text: &str, look: Look) {
        if !text.is_empty() {
            let part = Part::new(text, look.size, look.bold, look.ink);
            self.lines.push(Line {
                x,
                y,
                anchor,
                parts: vec![part],
            });
        }
    }

    pub(super) fn area(&mut self, [x, y, w, h]: [f32; 4], ink: [u8; 3]) {
        let ink = hex(ink);
        self.areas.push(Area { x, y, w, h, ink });
    }

    /// Moves lines and areas up or down, so that above and below them is the same room.
    pub(super) fn centre(&mut self) {
        let of_line = |line: &Line| {
            let sizes = line.parts.iter().map(|part| part.size);
            (line.y - CAPITAL * sizes.fold(0.0, f32::max), line.y)
        };
        let lines = self.lines.iter().map(of_line);
        let spans = lines.chain(self.areas.iter().map(|area| (area.y, area.y + area.h)));
        let ends = spans.reduce(|all, one| (all.0.min(one.0), all.1.max(one.1)));
        let Some((top, bottom)) = ends else { return };
        let by = (HEIGHT - top - bottom) / 2.0;
        self.lines.iter_mut().for_each(|line| line.y += by);
        self.areas.iter_mut().for_each(|area| area.y += by);
    }
}

/// An empty page at the end of a print.
pub(super) fn blank(colour: [u8; 3]) -> Leaf {
    Leaf::of(colour)
}

/// All that makes the picture of a page, but for the copies.
pub(super) fn leaf(review: &Review, page: ReviewPage, bleed: f32) -> Result<Leaf, BookError> {
    if !review.pages().contains(&page) {
        return Err(BookError::Typeset(format!("there is no page {page:?}")));
    }
    let fields = review.fields_on(page);
    // Where the photo beside a text ends.
    let photo = fields.first().map_or(0.0, |(field, _)| field.x + field.w);
    let mut leaf = match page {
        ReviewPage::Cover => cover(&review.cover, photo),
        ReviewPage::Numbers => numbers_page(&review.numbers, photo),
        ReviewPage::Opener(chapter) => opener(&review.chapters[chapter], photo),
        ReviewPage::Photos(chapter, page) => {
            let chapter = &review.chapters[chapter];
            let title = (chapter.month && page == 0).then_some(&*chapter.title);
            strip(&chapter.pages[page], title, chapter.colour)
        }
        ReviewPage::Closing => closing_page(&review.closing),
    };
    for (field, id) in fields {
        // An empty one has the colour of the page.
        let Some(id) = id else { continue };
        let photo = review.photos.get(&id);
        let photo = photo.and_then(|photo| Picture::of(id, photo, field, bleed));
        let photo = photo.ok_or_else(|| on(review, page, UNKNOWN))?;
        leaf.photos.push(photo);
    }
    Ok(leaf)
}

// The cover.
/// Of the title in one line, and if it is too long for that in several.
const TITLE: (f32, f32) = (34.0, 10.0);
const TITLE_LINES: [f32; 12] = [
    16.0, 15.0, 14.0, 13.0, 12.0, 11.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0,
];
const TITLE_HEIGHT: f32 = 90.0;
const TITLE_PITCH: f32 = 1.15;
/// Of the line below it, which stays clearly smaller than the title.
const BELOW: (f32, f32) = (8.0, 4.5);
const BELOW_LINES: [f32; 3] = [4.5, 4.0, 3.6];
const BELOW_SHARE: f32 = 0.6;
const BELOW_HEIGHT: f32 = 24.0;
const BELOW_PITCH: f32 = 1.35;
/// Between both.
const BELOW_TITLE: f32 = 9.0;
/// The middle of both: a little above that of the page.
const MIDDLE: f32 = 100.0;

/// Title and the line below it, in the middle of the room right of the photo.
fn cover(cover: &CoverPage, photo: f32) -> Leaf {
    let ink = inks(cover.colour);
    let w = WIDTH - photo - 2.0 * MARGIN;
    let fit = |text: &str, bold, one: (f32, f32), lines: &[f32], h, pitch| {
        let text = clean(text);
        match size_of_line(&text, bold, one, w) {
            Some(size) => Fitted {
                size,
                lines: Vec::from_iter((!text.is_empty()).then_some(text)),
                cut_off: false,
            },
            None => balanced(&text, bold, w, in_lines(&text, bold, lines, (w, h), pitch)),
        }
    };
    let title = fit(
        &cover.title,
        true,
        TITLE,
        &TITLE_LINES,
        TITLE_HEIGHT,
        TITLE_PITCH,
    );
    let most = BELOW.0.min(BELOW_SHARE * title.size).max(BELOW.1);
    let sizes = (most, BELOW.1);
    let below = fit(
        &cover.below,
        false,
        sizes,
        &BELOW_LINES,
        BELOW_HEIGHT,
        BELOW_PITCH,
    );

    let (of_title, of_below) = (height(&title, TITLE_PITCH), height(&below, BELOW_PITCH));
    let gap = match of_title > 0.0 && of_below > 0.0 {
        true => BELOW_TITLE,
        false => 0.0,
    };
    let top = MIDDLE - (of_title + gap + of_below) / 2.0;
    let mut leaf = Leaf::of(cover.colour);
    let mut add = |text: &Fitted, pitch: f32, top: f32, bold: bool, ink: [u8; 3]| {
        let size = text.size;
        for (at, line) in text.lines.iter().enumerate() {
            let y = top + size * (CAPITAL + at as f32 * pitch);
            leaf.write(
                ((photo + WIDTH) / 2.0, y),
                0.5,
                line,
                Look { size, bold, ink },
            );
        }
    };
    add(&title, TITLE_PITCH, top, true, ink.white);
    add(&below, BELOW_PITCH, top + of_title + gap, false, ink.soft);
    leaf
}

/// From the top of the first line to the last baseline.
fn height(text: &Fitted, pitch: f32) -> f32 {
    match text.lines.len() {
        0 => 0.0,
        lines => text.size * (CAPITAL + (lines - 1) as f32 * pitch),
    }
}

// The beginning of a chapter.
/// Where the title begins, without a photo further down, and where all ends.
const TOP: f32 = 34.0;
const TOP_ALONE: f32 = 58.0;
const BOTTOM: f32 = HEIGHT - 20.0;
const CHAPTER: (f32, f32) = (9.0, 7.5);
const CHAPTER_LINES: [f32; 8] = [9.0, 8.5, 8.0, 7.5, 7.0, 6.5, 6.0, 5.0];
const CHAPTER_HEIGHT: f32 = 32.0;
const CHAPTER_PITCH: f32 = 1.15;
const WHEN: (f32, f32) = (4.8, 3.6);
const TEXT: [f32; 4] = [4.2, 4.0, 3.8, 3.6];
const TEXT_PITCH: f32 = 1.5;
const VALUES: (f32, f32) = (4.4, 4.0);
const VALUES_PITCH: f32 = 1.4;
/// Below the title, below the time, and around the values.
const BELOW_CHAPTER: f32 = 5.5;
const BELOW_WHEN: f32 = 9.0;
const BESIDE_VALUES: f32 = 9.0;
/// The most room for the way, and what it is drawn with.
const WAY: (f32, f32) = (60.0, 42.0);
const WAY_THICKNESS: f32 = 0.7;
/// It becomes smaller by this part of its height, down to one of them.
const WAY_STEPS: usize = 5;
/// The room of the text where there is no photo.
const ALONE: f32 = 150.0;

/// Title, time, text, values and way, right of the photo.
fn opener(chapter: &ReviewChapter, photo: f32) -> Leaf {
    let ink = inks(chapter.colour);
    let (x, w, top) = match photo > 0.0 {
        true => (photo + MARGIN, WIDTH - photo - 2.0 * MARGIN, TOP),
        false => ((WIDTH - ALONE) / 2.0, ALONE, TOP_ALONE),
    };
    let mut leaf = Leaf::of(chapter.colour);
    let look = |size, bold, ink| Look { size, bold, ink };

    let title = clean(&chapter.title);
    let title = match size_of_line(&title, true, CHAPTER, w) {
        Some(size) => in_lines(&title, true, &[size], (w, CHAPTER_HEIGHT), CHAPTER_PITCH),
        None => {
            let room = (w, CHAPTER_HEIGHT);
            let lines = in_lines(&title, true, &CHAPTER_LINES, room, CHAPTER_PITCH);
            balanced(&title, true, w, lines)
        }
    };
    for (at, line) in title.lines.iter().enumerate() {
        let y = top + title.size * (CAPITAL + at as f32 * CHAPTER_PITCH);
        leaf.write((x, y), 0.0, line, look(title.size, true, ink.white));
    }
    let mut y = top + height(&title, CHAPTER_PITCH);

    let (when, size) = in_line(&clean(&chapter.when), false, WHEN, w);
    if !when.is_empty() {
        y += BELOW_CHAPTER + CAPITAL * size;
        leaf.write((x, y), 0.0, &when, look(size, false, ink.soft));
    }

    let values = clean(&chapter.values);
    let (values, size) = match size_of_line(&values, true, VALUES, w) {
        _ if values.is_empty() => (Vec::new(), VALUES.0),
        Some(size) => (vec![values], size),
        None => (values_in_lines(&values, true, VALUES.1, w), VALUES.1),
    };
    let of_values = match values.len() {
        0 => 0.0,
        lines => size * (CAPITAL + (lines - 1) as f32 * VALUES_PITCH) + BESIDE_VALUES,
    };

    // The way stands at the bottom, and the text has what is left between. Before a
    // word is lost, the way becomes smaller.
    y += BELOW_WHEN;
    let text = clean(&chapter.text);
    let fit = |way_height: f32| {
        let (way, tall) = placed_way(&chapter.way, (WAY.0.min(w), way_height));
        let top = BOTTOM - tall;
        let end = if way.is_empty() {
            top
        } else {
            top - BESIDE_VALUES
        };
        let room = (w, end - of_values - y);
        (way, top, in_lines(&text, false, &TEXT, room, TEXT_PITCH))
    };
    let steps = (1..WAY_STEPS).map(|step| WAY.1 * (1.0 - step as f32 / WAY_STEPS as f32));
    let (way, top, text) = steps.fold(fit(WAY.1), |best, height| match best.2.cut_off {
        true => fit(height),
        false => best,
    });
    for line in way {
        let place = |[across, down]: &[f32; 2]| [x + across, top + down];
        leaf.ways.push(Way {
            points: line.iter().map(place).collect(),
            thickness: WAY_THICKNESS,
            ink: hex(ink.white),
        });
    }
    for (at, line) in text.lines.iter().enumerate() {
        let y = y + text.size * (CAPITAL + at as f32 * TEXT_PITCH);
        leaf.write((x, y), 0.0, line, look(text.size, false, ink.white));
    }
    if !text.lines.is_empty() {
        y += height(&text, TEXT_PITCH) + BESIDE_VALUES;
    }
    for (at, line) in values.iter().enumerate() {
        let y = y + size * (CAPITAL + at as f32 * VALUES_PITCH);
        leaf.write((x, y), 0.0, line, look(size, true, ink.white));
    }
    leaf
}

// The strip below photos.
const DATE: (f32, f32) = (5.6, 4.0);
const PLACE: (f32, f32) = (4.4, 3.4);
const STRIP_VALUES: (f32, f32) = (4.4, 3.4);
const MONTH: (f32, f32) = (9.0, 5.0);
/// The baselines of date and place, and of a line that is alone.
const DATE_LINE: f32 = PHOTOS_HEIGHT + 10.0;
const PLACE_LINE: f32 = PHOTOS_HEIGHT + 17.0;
const MIDDLE_OF_STRIP: f32 = PHOTOS_HEIGHT + 11.7;
/// Between what stands beside each other.
const APART: f32 = 8.0;
/// The most the values and the name of a month take of the strip.
const VALUES_SHARE: f32 = 0.4;
const MONTH_SHARE: f32 = 0.3;

/// Date and place on the left, on the first page of a month behind its name, and the
/// values on the right.
fn strip(page: &PhotoPage, month: Option<&str>, colour: [u8; 3]) -> Leaf {
    let ink = inks(colour);
    let mut leaf = Leaf::of(colour);
    let alone = |size: f32| MIDDLE_OF_STRIP + CAPITAL * size / 2.0;
    let whole = WIDTH - 2.0 * MARGIN;
    let (mut left, mut right) = (MARGIN, WIDTH - MARGIN);

    let values = clean(&page.values);
    let (values, size) = in_line(&values, false, STRIP_VALUES, VALUES_SHARE * whole);
    if !values.is_empty() {
        let look = Look {
            size,
            bold: false,
            ink: ink.soft,
        };
        leaf.write((right, alone(size)), 1.0, &values, look);
        right -= width(&values, false) * size + APART;
    }
    let month = clean(month.unwrap_or_default());
    let (month, size) = in_line(&month, true, MONTH, MONTH_SHARE * whole);
    if !month.is_empty() {
        let look = Look {
            size,
            bold: true,
            ink: ink.white,
        };
        leaf.write((left, alone(size)), 0.0, &month, look);
        left += width(&month, true) * size + APART;
    }
    let [date, place] = [&page.date, &page.place].map(|text| clean(text));
    let (date, date_size) = in_line(&date, true, DATE, right - left);
    let (place, place_size) = in_line(&place, false, PLACE, right - left);
    let (date_line, place_line) = match date.is_empty() || place.is_empty() {
        true => (alone(date_size), alone(place_size)),
        false => (DATE_LINE, PLACE_LINE),
    };
    let look = |size, bold, ink| Look { size, bold, ink };
    leaf.write(
        (left, date_line),
        0.0,
        &date,
        look(date_size, true, ink.white),
    );
    leaf.write(
        (left, place_line),
        0.0,
        &place,
        look(place_size, false, ink.soft),
    );
    leaf
}
