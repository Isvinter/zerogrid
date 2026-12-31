//! What stands where at the beginning of a chapter, in millimetres.

use super::ReviewChapter;
use super::leaf::{CAPITAL, Leaf, Look, MARGIN, height};
use super::title::{Sizes, title};
use super::way::placed_way;
use super::writing::{in_line, in_lines, size_of_line, values_in_lines};
use crate::calendar::colour::inks;
use crate::calendar::fields::{HEIGHT, WIDTH};
use crate::calendar::lettering::clean;

/// Where the title begins, without a photo further down, and where all ends.
const TOP: f32 = 34.0;
const TOP_ALONE: f32 = 58.0;
const BOTTOM: f32 = HEIGHT - 20.0;
const CHAPTER: Sizes = Sizes {
    one: (9.0, 7.5),
    lines: &[9.0, 8.5, 8.0, 7.5, 7.0, 6.5, 6.0, 5.0],
    whole: 6.5,
    pitch: 1.15,
};
const CHAPTER_HEIGHT: f32 = 32.0;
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
pub(super) const WAY: (f32, f32) = (60.0, 42.0);
/// It becomes smaller by this part of its height, down to one of them.
const WAY_STEPS: usize = 5;
/// The room of the text where there is no photo.
const ALONE: f32 = 150.0;

/// Title, time, text, values and way, right of the photo.
pub(super) fn opener(chapter: &ReviewChapter, photo: f32) -> Leaf {
    let ink = inks(chapter.colour);
    let (x, w, top) = match photo > 0.0 {
        true => (photo + MARGIN, WIDTH - photo - 2.0 * MARGIN, TOP),
        false => ((WIDTH - ALONE) / 2.0, ALONE, TOP_ALONE),
    };
    let mut leaf = Leaf::of(chapter.colour);
    let look = |size, bold, ink| Look { size, bold, ink };

    let texts = [
        &chapter.title,
        &chapter.when,
        &chapter.text,
        &chapter.values,
    ];
    let [title_text, when, text, values] = texts.map(|text| clean(text));
    // Little on an empty page is in its middle.
    let is_bare = photo <= 0.0 && text.is_empty() && values.is_empty();
    let (at, anchor) = if is_bare {
        (WIDTH / 2.0, 0.5)
    } else {
        (x, 0.0)
    };

    let title = title(&title_text, &CHAPTER, (w, CHAPTER_HEIGHT));
    for (number, line) in title.lines.iter().enumerate() {
        let y = top + title.size * (CAPITAL + number as f32 * CHAPTER.pitch);
        leaf.write((at, y), anchor, line, look(title.size, true, ink.white));
    }
    let mut y = top + height(&title, CHAPTER.pitch);

    let (when, size) = in_line(&when, false, WHEN, w);
    if !when.is_empty() {
        y += BELOW_CHAPTER + CAPITAL * size;
        leaf.write((at, y), anchor, &when, look(size, false, ink.soft));
    }

    if is_bare {
        let (way, _) = placed_way(&chapter.way, WAY);
        let wide = way.iter().flatten().map(|[x, _]| *x).fold(0.0, f32::max);
        leaf.way(((WIDTH - wide) / 2.0, y + BELOW_WHEN), &way, ink.white);
        leaf.centre();
        return leaf;
    }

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
    leaf.way((x, top), &way, ink.white);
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
