//! Whom to name for the maps, along the lower edge of their page. Nothing of it is ever cut.

use super::leaf::CAPITAL;
use super::map::PAGE;
use super::tables::GREY;
use super::writing::BETWEEN;
use crate::calendar::lettering::{Line, Part, broken, clean, width};
use crate::templates::Rect;

/// 5.5, 5 and 4.5 pt.
const SIZES: [f32; 3] = [1.94, 1.765, 1.588];
const PITCH: f32 = 1.2;
const X: f32 = 8.0;
/// Windows end 8 mm above the edge of the page. Below them its letters stand from here to
/// here; what has more lines goes on above, and windows make way.
const TOP: f32 = 203.0;
const BOTTOM: f32 = 207.6;

/// On the page, seen from its corner.
pub(super) fn lines(text: &str) -> Vec<Line> {
    let text = clean(text);
    let [large, .., small] = SIZES;
    let fits = |lines: &[String], size: f32| height(lines.len(), size) <= BOTTOM - TOP;
    let set = SIZES.map(|size| (in_lines(&text, (PAGE.w - 2.0 * X) / size), size));
    let mut set = set.into_iter();
    let first = set.find(|(lines, size)| fits(lines, *size) || *size == small);
    let (lines, size) = first.unwrap_or((Vec::new(), large));
    let free = (BOTTOM - TOP - height(lines.len(), size)).max(0.0);
    let last = lines.len().saturating_sub(1);
    let line = |(at, text): (usize, String)| Line {
        x: X,
        y: BOTTOM - free / 2.0 - (last - at) as f32 * PITCH * size,
        anchor: 0.0,
        parts: vec![Part::new(text, size, false, GREY)],
    };
    lines.into_iter().enumerate().map(line).collect()
}

/// From the top of the first line to the baseline of the last.
fn height(lines: usize, size: f32) -> f32 {
    size * (CAPITAL + lines.saturating_sub(1) as f32 * PITCH)
}

/// Broken between two sources if possible, for a size of 1.
fn in_lines(text: &str, most: f32) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for source in text.split(BETWEEN) {
        if let Some(line) = lines.last_mut() {
            let longer = format!("{line}{BETWEEN}{source}");
            if width(&longer, false) <= most {
                *line = longer;
                continue;
            }
        }
        lines.extend(broken(source, false, most, true).unwrap_or_default());
    }
    lines
}

/// The room of its lines on the page, over the whole width.
pub(super) fn room_of(lines: &[Line]) -> Option<Rect> {
    let (first, last) = (lines.first()?, lines.last()?);
    let size = first.parts.first()?.size;
    let top = first.y - CAPITAL * size;
    Some(Rect {
        x: X,
        y: top,
        w: PAGE.w - 2.0 * X,
        // What goes below the line.
        h: last.y - top + 0.25 * size,
    })
}

/// How much higher than usual windows must end to be above it.
pub(super) fn lift(lines: &[Line]) -> f32 {
    room_of(lines).map_or(0.0, |room| (TOP - room.y).max(0.0))
}

#[cfg(test)]
mod tests;
