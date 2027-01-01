//! What stands where on the pages with photos of a review. All is in millimetres from
//! the upper left corner of the page.

use serde::Serialize;

use super::book::PHOTOS_HEIGHT;
use super::opener::opener;
use super::relief::LEVEL;
use super::render::{CutOff, on};
use super::sheets::{Sheet, sheets};
use super::tables::{closing_page, numbers_page};
use super::title::{Sizes, title};
use super::writing::{balanced, in_line, in_lines, size_of_line};
use super::{CoverPage, PhotoPage, Review, ReviewPage};
use crate::BookError;
use crate::calendar::colour::{hex, inks};
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::calendar::lettering::{Fitted, Line, Part, clean, width};
use crate::calendar::pictures::{Picture, UNKNOWN};

/// Nothing is written nearer to the edge of the page, but for the strips below it.
pub(super) const MARGIN: f32 = 12.0;
/// The height of a capital letter, times the size.
pub(super) const CAPITAL: f32 = 0.72;
const WAY_THICKNESS: f32 = 0.7;

/// A page as the template draws it: the photos, then areas, ways and lines.
#[derive(Default, Serialize)]
pub(super) struct Leaf {
    /// Of all that is no photo.
    colour: String,
    pub(super) photos: Vec<Picture>,
    areas: Vec<Area>,
    ways: Vec<Way>,
    lines: Vec<Line>,
    /// The maps of the year, one on the other.
    pub(super) maps: Vec<Sheet>,
    /// For the user, not for the template: the lines tell the same.
    #[serde(skip)]
    pub(super) cut_off: CutOff,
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

    /// Lines from a corner on.
    pub(super) fn way(&mut self, (x, y): (f32, f32), lines: &[Vec<[f32; 2]>], ink: [u8; 3]) {
        for line in lines {
            let place = |[across, down]: &[f32; 2]| [x + across, y + down];
            self.ways.push(Way {
                points: line.iter().map(place).collect(),
                thickness: WAY_THICKNESS,
                ink: hex(ink),
            });
        }
    }

    /// Moves all but the photos up or down, so that above and below is the same room.
    pub(super) fn centre(&mut self) {
        let of_line = |line: &Line| {
            let sizes = line.parts.iter().map(|part| part.size);
            (line.y - CAPITAL * sizes.fold(0.0, f32::max), line.y)
        };
        let lines = self.lines.iter().map(of_line);
        let points = self.ways.iter().flat_map(|way| &way.points);
        let spans = lines
            .chain(self.areas.iter().map(|area| (area.y, area.y + area.h)))
            .chain(points.map(|[_, y]| (*y, *y)));
        let ends = spans.reduce(|all, one| (all.0.min(one.0), all.1.max(one.1)));
        let Some((top, bottom)) = ends else { return };
        let by = (HEIGHT - top - bottom) / 2.0;
        self.lines.iter_mut().for_each(|line| line.y += by);
        self.areas.iter_mut().for_each(|area| area.y += by);
        let points = self.ways.iter_mut().flat_map(|way| &mut way.points);
        points.for_each(|[_, y]| *y += by);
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
            // If none is printed, the first one shows it.
            let is_first = chapter.first_with_photo().unwrap_or(0) == page;
            let title = (chapter.month && is_first).then_some(chapter.shown_title());
            strip(&chapter.pages[page], title, chapter.colour)
        }
        ReviewPage::Map => Leaf {
            maps: review.map.as_ref().map(sheets).unwrap_or_default(),
            ..Leaf::of(LEVEL)
        },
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
const TITLE: Sizes = Sizes {
    one: (34.0, 10.0),
    lines: &[
        16.0, 15.0, 14.0, 13.0, 12.0, 11.0, 10.0, 9.0, 8.0, 7.0, 6.0, 5.0,
    ],
    whole: 10.0,
    pitch: 1.15,
};
const TITLE_HEIGHT: f32 = 90.0;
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
    let title = title(&clean(&cover.title), &TITLE, (w, TITLE_HEIGHT));
    let most = BELOW.0.min(BELOW_SHARE * title.size).max(BELOW.1);
    let below = clean(&cover.below);
    let below = match size_of_line(&below, false, (most, BELOW.1), w) {
        Some(size) => Fitted {
            size,
            lines: Vec::from_iter((!below.is_empty()).then_some(below)),
            cut_off: false,
        },
        None => {
            let room = (w, BELOW_HEIGHT);
            let lines = in_lines(&below, false, &BELOW_LINES, room, BELOW_PITCH);
            balanced(&below, false, w, lines)
        }
    };

    let (of_title, of_below) = (height(&title, TITLE.pitch), height(&below, BELOW_PITCH));
    let gap = match of_title > 0.0 && of_below > 0.0 {
        true => BELOW_TITLE,
        false => 0.0,
    };
    let top = MIDDLE - (of_title + gap + of_below) / 2.0;
    let mut leaf = Leaf::of(cover.colour);
    leaf.cut_off = CutOff {
        title: title.cut_off,
        below: below.cut_off,
        ..CutOff::default()
    };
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
    add(&title, TITLE.pitch, top, true, ink.white);
    add(&below, BELOW_PITCH, top + of_title + gap, false, ink.soft);
    leaf
}

/// From the top of the first line to the last baseline.
pub(super) fn height(text: &Fitted, pitch: f32) -> f32 {
    match text.lines.len() {
        0 => 0.0,
        lines => text.size * (CAPITAL + (lines - 1) as f32 * pitch),
    }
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
    let name = clean(month.unwrap_or_default());
    let (month, size) = in_line(&name, true, MONTH, MONTH_SHARE * whole);
    leaf.cut_off.title = month != name;
    if !month.is_empty() {
        let look = Look {
            size,
            bold: true,
            ink: ink.white,
        };
        leaf.write((left, alone(size)), 0.0, &month, look);
        left += width(&month, true) * size + APART;
    }
    let [date, whole_place] = [&page.date, page.shown_place()].map(clean);
    let (date, date_size) = in_line(&date, true, DATE, right - left);
    let (place, place_size) = in_line(&whole_place, false, PLACE, right - left);
    leaf.cut_off.place = place != whole_place;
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
