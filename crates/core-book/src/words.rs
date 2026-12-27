//! What the user is told of a book that lacks something, in German.

use crate::checks::QUOTE_CHARS;

const UNREADABLE: &str = "Dieses Foto lässt sich nicht lesen";

/// The reasons that say no more than [`UNREADABLE`].
const KNOWN: [&str; 2] = [
    "it cannot be decoded",
    "it cannot be read or is no picture of a known format",
];

/// Of a photo without a copy, as [`crate::Produced::unreadable`] has it: the
/// name of its file first, as in "a.jpg: it cannot be decoded". Other reasons
/// are technical and stay in English, in brackets.
pub fn unreadable(text: &str) -> String {
    match split(text) {
        Some((file, reason)) if KNOWN.contains(&reason) => format!("{file}{UNREADABLE}"),
        Some((file, reason)) => format!("{file}Dieses Foto ist nicht im Buch ({reason})"),
        None => text.to_owned(),
    }
}

/// As [`unreadable`], but without the technical reason.
pub fn unreadable_plain(text: &str) -> String {
    let (file, reason) = split(text).unwrap_or(("Foto: ", text));
    let told = match reason.contains("it took longer than") {
        true => "Dieses Foto zu lesen dauert zu lange",
        false => UNREADABLE,
    };
    format!("{file}{told}")
}

/// The name of the file with its colon, and the reason.
fn split(text: &str) -> Option<(&str, &str)> {
    let known = KNOWN.iter().find_map(|reason| text.strip_suffix(reason));
    let lower = text.to_ascii_lowercase();
    let end = known.map(str::len).or_else(|| {
        // The name of a photo whose file is not known.
        let unnamed = text.starts_with("Foto: ").then_some("Foto: ".len());
        let kinds = [
            ".jpg: ", ".jpeg: ", ".png: ", ".webp: ", ".heic: ", ".heif: ",
        ];
        let ends = kinds.iter().filter_map(|k| Some(lower.find(k)? + k.len()));
        unnamed.or(ends.min())
    })?;
    Some(text.split_at(end))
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
    use super::{unreadable, unreadable_plain};

    #[test]
    fn the_window_hears_no_technical_reason() {
        for (found, told) in [
            (
                "a.jpg: it cannot be decoded",
                "a.jpg: Dieses Foto lässt sich nicht lesen",
            ),
            (
                "Übung.JPG: ffmpeg was stopped: it took longer than 60 s",
                "Übung.JPG: Dieses Foto zu lesen dauert zu lange",
            ),
            (
                "Foto: ffmpeg failed: b.jpg: Invalid data",
                "Foto: Dieses Foto lässt sich nicht lesen",
            ),
            (
                "scan.tif: ffmpeg crashed",
                "Foto: Dieses Foto lässt sich nicht lesen",
            ),
        ] {
            assert_eq!(unreadable_plain(found), told);
        }
    }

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
