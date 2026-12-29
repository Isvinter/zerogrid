//! The fonts pages are set with, and what of a text they can print.

use std::sync::LazyLock;

use typst::foundations::Bytes;
use typst::text::{Font, FontBook, is_default_ignorable};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt};
use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

/// Whether anything of `text` is left on paper.
pub(crate) fn is_printable(text: &str) -> bool {
    !clean(text, false).is_empty()
}

/// A text of a book as [`Fonts::clean`] leaves it.
pub(super) fn clean(text: &str, keep_lines: bool) -> String {
    FONTS.clean(text, keep_lines)
}

pub(crate) struct Fonts {
    /// The regular one first.
    pub(super) fonts: Vec<Font>,
    pub(super) book: LazyHash<FontBook>,
    pub(super) library: LazyHash<Library>,
    /// Whether all files could be read.
    pub(super) complete: bool,
}

impl Fonts {
    /// The regular one first: it says what can be printed.
    pub(crate) fn of(files: &[&'static [u8]]) -> Fonts {
        let read = |file: &&'static [u8]| Font::new(Bytes::new(*file), 0);
        let fonts: Vec<Font> = files.iter().filter_map(read).collect();
        Fonts {
            complete: fonts.len() == files.len(),
            book: LazyHash::new(FontBook::from_fonts(&fonts)),
            fonts,
            library: LazyHash::new(Library::default()),
        }
    }

    pub(crate) fn get(&self, index: usize) -> Option<&Font> {
        self.fonts.get(index)
    }

    /// Whether there is a glyph for `c`.
    pub(crate) fn know(&self, c: char) -> bool {
        let regular = self.fonts.first();
        regular.is_some_and(|font| font.info().coverage.contains(c as u32))
    }

    /// A text as it can be printed: letters and accents joined, blanks single.
    /// A sign the fonts do not have, such as an emoji, becomes a blank, so that
    /// what is around it does not join; what is not seen anyway becomes
    /// nothing. Letters they do not have stay, so that one sees that something
    /// is missing.
    pub(crate) fn clean(&self, text: &str, keep_lines: bool) -> String {
        let printable = |c: char| {
            if c.is_whitespace() || c.is_alphanumeric() || !c.is_control() && self.know(c) {
                Some(c)
            } else if is_default_ignorable(c) || is_combining_mark(c) {
                None
            } else {
                Some(' ')
            }
        };
        let text: String = text.nfc().filter_map(printable).collect();
        let joined = |line: &str| line.split_whitespace().collect::<Vec<_>>().join(" ");
        if keep_lines {
            let lines: Vec<String> = text.trim().lines().map(joined).collect();
            lines.join("\n")
        } else {
            joined(&text)
        }
    }
}

/// Those of a book.
pub(super) static FONTS: LazyLock<Fonts> = LazyLock::new(|| {
    Fonts::of(&[
        include_bytes!("../../fonts/texgyreschola-regular.otf"),
        include_bytes!("../../fonts/texgyreschola-bold.otf"),
        include_bytes!("../../fonts/texgyreschola-italic.otf"),
    ])
});
