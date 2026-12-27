//! What the user is told of a book that lacks something, in German.

use crate::checks::QUOTE_CHARS;

/// Of a photo without a copy, as [`crate::Produced::unreadable`] has it: the
/// name of its file first, as in "a.jpg: it cannot be decoded".
pub fn unreadable(text: &str) -> String {
    for reason in [
        "it cannot be decoded",
        "it cannot be read or is no picture of a known format",
    ] {
        if let Some(file) = text.strip_suffix(reason) {
            return format!("{file}Dieses Foto lässt sich nicht lesen");
        }
    }
    let lower = text.to_ascii_lowercase();
    let kinds = [
        ".jpg: ", ".jpeg: ", ".png: ", ".webp: ", ".heic: ", ".heif: ",
    ];
    for ending in kinds {
        if let Some(at) = lower.find(ending) {
            let (file, reason) = text.split_at(at + ending.len());
            return format!("{file}Dieses Foto ist nicht im Buch ({reason})");
        }
    }
    text.to_owned()
}

/// Tells of `n` notes that are not in the book, and why. `smoothed`: a model
/// wrote quotes.
pub fn notes_missing(n: usize, smoothed: bool) -> Option<String> {
    let start = match n {
        0 => return None,
        1 => "1 Notiz steht".to_owned(),
        n => format!("{n} Notizen stehen"),
    };
    let why = if smoothed {
        "Je Tag kommen höchstens zwei als Zitat hinein, wenn auf der Seite Platz ist".to_owned()
    } else {
        format!(
            "Je Tag kommt höchstens eine kurze (bis {QUOTE_CHARS} Zeichen) als Zitat hinein, \
             wenn auf der Seite Platz ist"
        )
    };
    Some(format!("{start} nicht im Buch: {why}"))
}

#[cfg(test)]
mod tests {
    use super::unreadable;

    #[test]
    fn a_photo_that_cannot_be_read_keeps_its_name() {
        for (found, told) in [
            (
                "a: b.jpg: it cannot be decoded",
                "a: b.jpg: Dieses Foto lässt sich nicht lesen",
            ),
            (
                "Übung.JPG: ffmpeg was stopped",
                "Übung.JPG: Dieses Foto ist nicht im Buch (ffmpeg was stopped)",
            ),
            (
                "Foto: it cannot be decoded",
                "Foto: Dieses Foto lässt sich nicht lesen",
            ),
        ] {
            assert_eq!(unreadable(found), told);
        }
    }
}
