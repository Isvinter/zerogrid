//! The fonts of a book, and what of a text they can print.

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

/// A text as it can be printed: letters and accents joined, blanks single. A
/// sign the fonts do not have, such as an emoji, becomes a blank, so that what
/// is around it does not join; what is not seen anyway becomes nothing. Letters
/// they do not have stay, so that one sees that something is missing.
pub(super) fn clean(text: &str, keep_lines: bool) -> String {
    let coverage = FONTS.fonts.first().map(|font| &font.info().coverage);
    let known = |c: char| coverage.is_some_and(|known| known.contains(c as u32));
    let printable = |c: char| {
        if c.is_whitespace() || c.is_alphanumeric() || !c.is_control() && known(c) {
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

pub(super) struct Fonts {
    /// The regular one first.
    pub(super) fonts: Vec<Font>,
    pub(super) book: LazyHash<FontBook>,
    pub(super) library: LazyHash<Library>,
}

pub(super) static FONT_FILES: [&[u8]; 3] = [
    include_bytes!("../../fonts/texgyreschola-regular.otf"),
    include_bytes!("../../fonts/texgyreschola-bold.otf"),
    include_bytes!("../../fonts/texgyreschola-italic.otf"),
];

pub(super) static FONTS: LazyLock<Fonts> = LazyLock::new(|| {
    let fonts: Vec<Font> = FONT_FILES
        .into_iter()
        .filter_map(|file| Font::new(Bytes::new(file), 0))
        .collect();
    Fonts {
        book: LazyHash::new(FontBook::from_fonts(&fonts)),
        fonts,
        library: LazyHash::new(Library::default()),
    }
});
