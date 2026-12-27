//! The errors and problems of core-book and ollama-model, in German.

use core_book::{BookError, Problem, QUOTE_CHARS};
use ollama_model::{Lack, OllamaError};

/// What the user types to see the models, and the help.
pub const MODELS: &str = "cargo run --release -p book-cli -- models";
pub const HELP: &str = "cargo run --release -p book-cli -- --help";

pub fn error(error: BookError) -> String {
    match error {
        BookError::Folder(why) => format!("Der Ordner lässt sich nicht lesen: {why}"),
        BookError::NoContent(problems) => {
            nothing(&problems.iter().map(problem).collect::<Vec<_>>())
        }
        BookError::Flight(name) if name.is_empty() => {
            "Das ist ein Flug. Ein Buch gibt es nur von Touren.".to_owned()
        }
        BookError::Flight(name) => {
            format!("„{name}“ ist ein Flug. Ein Buch gibt es nur von Touren.")
        }
        BookError::Tour(why) => format!("Eine Tour lässt sich nicht lesen: {why}"),
        BookError::Picture(why) => format!("Ein Foto lässt sich nicht vorbereiten: {why}"),
        BookError::Typeset(why) => format!("Die Seiten lassen sich nicht setzen: {why}"),
        BookError::Io(why) => format!("Lesen oder Schreiben ist gescheitert: {why}"),
    }
}

pub fn ollama(error: OllamaError) -> String {
    match error {
        OllamaError::NotHere(address) => format!(
            "„{address}“ geht nicht: Ollama muss auf diesem Rechner laufen, damit Fotos und \
             Notizen hier bleiben. Zum Beispiel: --ollama http://127.0.0.1:11434"
        ),
        OllamaError::Silent => "Ollama antwortet nicht. Meist startet es dieser Befehl: \
                                sudo systemctl start ollama"
            .to_owned(),
        OllamaError::TooOld(version) => format!(
            "Ollama {version} ist zu alt: Es sagt nicht, was seine Modelle können und ob \
             sie auf diesem Rechner laufen. Die neue Version installiert: curl -fsSL https://ollama.com/install.sh | sh"
        ),
        OllamaError::Unknown(model) => {
            format!("Das Modell „{model}“ gibt es in Ollama nicht. Welche da sind, zeigt: {MODELS}")
        }
        OllamaError::Elsewhere(model) => format!(
            "Das Modell „{model}“ läuft nicht auf diesem Rechner, sondern im Netz. Fotos und \
             Notizen bleiben aber hier. Welche Modelle gehen, zeigt: {MODELS}"
        ),
        OllamaError::Cannot { model, what } => {
            let what = match what {
                Lack::Anything => "kann bei einem Buch nicht helfen",
                Lack::Seeing => "kann keine Fotos sehen",
                Lack::Writing => "kann keine Texte schreiben",
                Lack::AlwaysThinks => "denkt immer nach und kann deshalb keine Fotos bewerten",
            };
            format!("Das Modell „{model}“ {what}.")
        }
        // The reason is English and helps nobody who cannot look into Ollama.
        OllamaError::Other(_) => "Ollama hat keine brauchbare Antwort gegeben. Was dort los war, \
                                  zeigt: journalctl -u ollama -n 50 --no-pager"
            .to_owned(),
    }
}

/// There is nothing for a book, perhaps because of `problems`, told in German.
pub fn nothing(problems: &[String]) -> String {
    let mut text = "Für ein Buch ist nichts da: kein Foto, kein Track, keine Notiz.".to_owned();
    for problem in problems {
        text.push_str("\n  ");
        text.push_str(problem);
    }
    text
}

/// What is not in the book, and how it gets there.
pub fn problem(problem: &Problem) -> String {
    let told = problem.german();
    match problem {
        Problem::OtherDays(1) => format!("{told}, mit --other-days kommt es mit"),
        Problem::OtherDays(_) => format!("{told}, mit --other-days kommen sie mit"),
        _ => told,
    }
}

/// Of a photo without a copy, with the name of its file first, as in "a.jpg: it
/// cannot be decoded".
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
pub fn notes_left_out(n: usize, smoothed: bool) -> Option<String> {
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

/// "1 Foto", "2 Fotos"
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use core_book::Problem;

    use super::{problem, unreadable};

    #[test]
    fn only_here_is_told_how_photos_of_other_days_come_along() {
        for (n, told) in [
            (
                1,
                "1 Foto ist von einem anderen Tag, mit --other-days kommt es mit",
            ),
            (
                2,
                "2 Fotos sind von anderen Tagen, mit --other-days kommen sie mit",
            ),
        ] {
            assert_eq!(problem(&Problem::OtherDays(n)), told);
        }
        let missing = Problem::MissingFiles(2);
        assert_eq!(problem(&missing), missing.german());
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
        ] {
            assert_eq!(unreadable(found), told);
        }
    }
}
