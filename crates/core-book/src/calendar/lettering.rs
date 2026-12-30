//! The font of a calendar, how wide a text is in it, and lines of text.

use std::sync::LazyLock;

use serde::Serialize;
use typst::layout::Abs;
use typst::text::{FontInstance, FontVariant, FontVariations, is_default_ignorable};

use super::colour::hex;
use crate::render::Fonts;

pub(super) static LATO: LazyLock<Fonts> = LazyLock::new(|| {
    Fonts::of(&[
        include_bytes!("../../fonts/Lato-Regular.ttf"),
        include_bytes!("../../fonts/Lato-Bold.ttf"),
    ])
});

/// The two of [`LATO`], to ask for the widths of their letters.
static FACES: LazyLock<[Option<FontInstance>; 2]> = LazyLock::new(|| {
    [0, 1].map(|index| {
        let font = LATO.get(index)?.clone();
        let (variant, custom) = (FontVariant::default(), FontVariations::default());
        Some(font.instantiate(variant, Abs::pt(10.0), &custom))
    })
});

// Without `Debug`: the texts are private.

/// A line of text on a page, in millimetres.
#[derive(Serialize)]
pub(super) struct Line {
    pub(super) x: f32,
    /// Of the baseline.
    pub(super) y: f32,
    /// Which part of the line is at `x`: 0 its start, 0.5 its middle, 1 its
    /// end.
    pub(super) anchor: f32,
    pub(super) parts: Vec<Part>,
}

/// A piece of a line in one look.
#[derive(Serialize)]
pub(super) struct Part {
    pub(super) text: String,
    pub(super) size: f32,
    pub(super) bold: bool,
    /// As "#rrggbb".
    pub(super) ink: String,
    /// What is left free before it.
    pub(super) gap: f32,
}

impl Part {
    pub(super) fn new(text: impl Into<String>, size: f32, bold: bool, ink: [u8; 3]) -> Part {
        Part {
            text: text.into(),
            size,
            bold,
            ink: hex(ink),
            gap: 0.0,
        }
    }
}

/// How wide a text is, for a size of 1. Without what kerning takes away, so a
/// line on paper is a trifle narrower.
pub(super) fn width(text: &str, bold: bool) -> f32 {
    let Some(face) = &FACES[usize::from(bold)] else {
        return 0.0;
    };
    let advance = |c: char| {
        let glyph = face.ttf().glyph_index(c).unwrap_or_default();
        face.x_advance(glyph.0).map_or(0.0, |em| em.get())
    };
    text.chars().map(advance).sum::<f64>() as f32
}

/// A text as it can be printed, as [`Fonts::clean`] says.
pub(super) fn clean(text: &str) -> String {
    let text = LATO.clean(text, false);
    // Also those the font knows: a text of nothing else would look empty.
    text.replace(is_default_ignorable, "").trim().to_owned()
}

/// The same; `None` if nothing is left of it, or if it has a letter that is not
/// in the font.
pub(super) fn printable(text: &str) -> Option<String> {
    let text = clean(text);
    let known = text.chars().all(|c| LATO.know(c));
    (known && !text.is_empty()).then_some(text)
}

/// A text in lines of one size.
pub(super) struct Fitted {
    pub(super) size: f32,
    pub(super) lines: Vec<String>,
    /// Whether not all of it is there, so that it ends in "…".
    pub(super) cut_off: bool,
}

/// Breaks a text into lines for a room `w` x `h` mm, at the first of `sizes` at
/// which it fits. At the last one long words may be broken, and what is still
/// too much is cut short. A line takes `pitch` times its size.
pub(super) fn fitted(
    text: &str,
    bold: bool,
    sizes: &[f32],
    (w, h): (f32, f32),
    pitch: f32,
) -> Fitted {
    let most = |size: f32| ((h / (pitch * size)) as usize).max(1);
    for &size in sizes {
        let lines = broken(text, bold, w / size, false);
        if let Some(lines) = lines.filter(|lines| lines.len() <= most(size)) {
            return Fitted {
                size,
                lines,
                cut_off: false,
            };
        }
    }
    let size = sizes.last().copied().unwrap_or(1.0);
    let mut lines = broken(text, bold, w / size, true).unwrap_or_default();
    let cut_off = lines.len() > most(size);
    if cut_off {
        lines.truncate(most(size));
        if let Some(last) = lines.last_mut() {
            while width(last, bold) + width("…", bold) > w / size && last.pop().is_some() {}
            *last = format!("{}…", last.trim_end());
        }
    }
    Fitted {
        size,
        lines,
        cut_off,
    }
}

/// The words in lines at most `most` wide, for a size of 1. `None` if a word is
/// wider and may not be broken.
fn broken(text: &str, bold: bool, most: f32, within_words: bool) -> Option<Vec<String>> {
    let fits = |text: &str| width(text, bold) <= most;
    let mut lines: Vec<String> = Vec::new();
    for word in text.split_whitespace() {
        if let Some(line) = lines.last_mut() {
            let longer = format!("{line} {word}");
            if fits(&longer) {
                *line = longer;
                continue;
            }
        }
        if fits(word) {
            lines.push(word.to_owned());
            continue;
        }
        if !within_words {
            return None;
        }
        let mut line = String::new();
        for c in word.chars() {
            line.push(c);
            if !fits(&line) && line.chars().count() > 1 {
                line.pop();
                lines.push(std::mem::replace(&mut line, c.to_string()));
            }
        }
        lines.push(line);
    }
    Some(lines)
}

#[cfg(test)]
mod tests;
