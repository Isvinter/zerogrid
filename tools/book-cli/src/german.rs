//! The errors and problems of core-book and ollama-model, in German.

use core_book::{BookError, QUOTE_CHARS};
use ollama_model::{Lack, OllamaError};

/// What the user types to see the models, and the help.
pub const MODELS: &str = "cargo run --release -p book-cli -- models";
pub const HELP: &str = "cargo run --release -p book-cli -- --help";

pub fn error(error: BookError) -> String {
    match error {
        BookError::Folder(why) => format!("Der Ordner lässt sich nicht lesen: {why}"),
        BookError::NoContent(problems) => nothing(&problems),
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

/// There is nothing for a book, perhaps because of `problems`.
pub fn nothing(problems: &[String]) -> String {
    let mut text = "Für ein Buch ist nichts da: kein Foto, kein Track, keine Notiz.".to_owned();
    for one in problems {
        text.push_str("\n  ");
        text.push_str(&problem(one));
    }
    text
}

/// A problem names the file first, as in "a.jpg: it cannot be decoded". Those
/// of stored tours are German already.
pub fn problem(text: &str) -> String {
    for reason in [
        "it cannot be decoded",
        "it cannot be read or is no picture of a known format",
    ] {
        if let Some(file) = text.strip_suffix(reason) {
            return format!("{file}Dieses Foto lässt sich nicht lesen");
        }
    }
    if let Some(file) = text.strip_suffix("no track in it") {
        return format!("{file}In dieser GPX-Datei ist kein Track");
    }
    let lower = text.to_ascii_lowercase();
    let kinds = [
        (".gpx: ", "Diese GPX-Datei lässt sich nicht lesen"),
        (".txt: ", "Diese Notiz lässt sich nicht lesen"),
        (".jpg: ", "Dieses Foto ist nicht im Buch"),
        (".jpeg: ", "Dieses Foto ist nicht im Buch"),
        (".png: ", "Dieses Foto ist nicht im Buch"),
        (".webp: ", "Dieses Foto ist nicht im Buch"),
        (".heic: ", "Dieses Foto ist nicht im Buch"),
        (".heif: ", "Dieses Foto ist nicht im Buch"),
    ];
    for (ending, what) in kinds {
        if let Some(at) = lower.find(ending) {
            let (file, reason) = text.split_at(at + ending.len());
            return format!("{file}{what} ({reason})");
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
    use super::problem;

    #[test]
    fn a_problem_keeps_the_name_of_its_file() {
        for (found, told) in [
            (
                "a: b.jpg: it cannot be decoded",
                "a: b.jpg: Dieses Foto lässt sich nicht lesen",
            ),
            (
                "Points.GPX: no track in it",
                "Points.GPX: In dieser GPX-Datei ist kein Track",
            ),
            (
                "Übung.txt: not UTF-8",
                "Übung.txt: Diese Notiz lässt sich nicht lesen (not UTF-8)",
            ),
            ("1 Foto fehlt", "1 Foto fehlt"),
        ] {
            assert_eq!(problem(found), told);
        }
    }
}
