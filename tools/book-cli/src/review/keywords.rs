//! What the user says of the chapters, from a file.

use std::path::Path;

use core_book::review::{ChapterKind, Outline};

/// A line of the file, counted from 1, with the number of a chapter.
pub struct Keywords {
    line: usize,
    chapter: usize,
    text: String,
}

/// The errors tell which line is wrong, but not what it says.
pub fn read(file: &Path) -> Result<Vec<Keywords>, String> {
    let shown = file.display();
    let content = std::fs::read_to_string(file)
        .map_err(|e| format!("„{shown}“ lässt sich nicht lesen: {e}"))?;
    let lines = (1..).zip(content.trim_start_matches('\u{feff}').lines());
    let lines = lines.filter(|(_, line)| !line.trim().is_empty());
    let keywords = lines.map(|(number, line)| {
        keywords(number, line).ok_or_else(|| {
            format!(
                "In „{shown}“ stimmt Zeile {number} nicht. Gemeint ist „Kapitelnummer: Text“, zum \
                 Beispiel „2: Gegenwind am zweiten Tag“."
            )
        })
    });
    keywords.collect()
}

fn keywords(line: usize, content: &str) -> Option<Keywords> {
    let (chapter, text) = content.split_once(':')?;
    let chapter = chapter.trim().parse().ok().filter(|number| *number > 0)?;
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(Keywords {
        line,
        chapter,
        text,
    })
}

/// Gives the chapters what is said of them; of several lines for one all count.
pub fn give(keywords: &[Keywords], outline: &mut Outline) -> Result<(), String> {
    for Keywords {
        line,
        chapter: number,
        text,
    } in keywords
    {
        let Some(chapter) = outline.chapters.get_mut(number - 1) else {
            return Err(format!(
                "Stichworte, Zeile {line}: Ein Kapitel {number} gibt es nicht. Die Nummern zeigt \
                 --liste."
            ));
        };
        if matches!(chapter.kind, ChapterKind::Month { .. }) {
            return Err(format!(
                "Stichworte, Zeile {line}: Kapitel {number} ist ein Monat und hat keinen Text."
            ));
        }
        if !chapter.keywords.is_empty() {
            chapter.keywords.push_str(". ");
        }
        chapter.keywords.push_str(text);
    }
    Ok(())
}
