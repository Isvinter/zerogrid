//! Where a German word may break, as Typst knows it.

use std::collections::HashMap;
use std::sync::LazyLock;

use typst::layout::{Frame, FrameItem};
use typst::syntax::Source;

use super::fonts::Fonts;
use super::world::{compile_with, named_source};

/// A column so narrow that a word breaks wherever it can.
const NARROW: &str = r#"
#set page(width: 1mm, height: auto, margin: 0mm)
#set text(font: "Lato", fallback: false, lang: "de", hyphenate: true, size: 10pt)
#set par(linebreaks: "simple")
#json("word.json")
"#;
static SOURCE: LazyLock<Option<Source>> = LazyLock::new(|| named_source("silben.typ", NARROW).ok());

/// The parts of a word between its breaks, in `fonts` with Lato. One part if there is
/// none, or if it cannot be told.
pub(crate) fn syllables(fonts: &'static Fonts, word: &str) -> Vec<String> {
    let parts = parts(fonts, word).filter(|parts| parts.concat() == word);
    parts.unwrap_or_else(|| vec![word.to_owned()])
}

fn parts(fonts: &'static Fonts, word: &str) -> Option<Vec<String>> {
    let data = serde_json::to_vec(word).ok()?;
    let files = HashMap::from([("word.json".to_owned(), data)]);
    let set = compile_with(fonts, SOURCE.clone()?, files).ok()?;
    let mut lines = Vec::new();
    for page in set.document.pages() {
        read(&page.frame, &mut lines);
    }
    let count = lines.len();
    let without_mark = |(at, line): (usize, String)| match line.strip_suffix(['-', '\u{ad}']) {
        Some(part) if at + 1 < count => part.to_owned(),
        _ => line,
    };
    let parts = lines.into_iter().enumerate().map(without_mark);
    // The mark may be a text of its own.
    Some(parts.filter(|part| !part.is_empty()).collect())
}

fn read(frame: &Frame, lines: &mut Vec<String>) {
    for (_, item) in frame.items() {
        match item {
            FrameItem::Text(text) => lines.push(text.text.to_string()),
            FrameItem::Group(group) => read(&group.frame, lines),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calendar::lettering::LATO;

    #[test]
    fn a_word_breaks_as_in_german() {
        let told = |word| syllables(&LATO, word).join("|");
        assert_eq!(told("Familienabenteuer"), "Fa|mi|li|en|aben|teu|er");
        assert_eq!(told("Hüttenwanderungen"), "Hüt|ten|wan|de|run|gen");
        assert_eq!(told("Rad"), "Rad");
        assert_eq!(told(""), "");
        // Not to be taken for a mark.
        assert_eq!(told("Rad-"), "Rad-");
    }
}
