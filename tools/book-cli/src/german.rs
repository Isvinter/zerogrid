//! The errors and problems of core-book and ollama-model, in German.

use std::path::Path;

use core_book::{BookError, Done, Problem};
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

/// What did not come to its end, as the model that judges the photos is gone.
pub struct NoAnswer<'a> {
    /// Such as "das Buch".
    pub what: &'a str,
    /// The folder what is done was kept in, if the user named one.
    pub kept: Option<&'a Path>,
    /// How one is named.
    pub keep: &'a str,
    /// How to call the program for no model to be asked, such as " mit --plain".
    pub without: &'a str,
}

pub fn no_answer(told: &NoAnswer) -> String {
    let NoAnswer {
        what,
        kept,
        keep,
        without,
    } = told;
    let on = match kept {
        Some(folder) => format!(
            "Was fertig ist, bleibt in „{}“, und derselbe Aufruf macht damit weiter.",
            folder.display()
        ),
        None => format!(
            "Derselbe Aufruf fängt von vorn an; mit {keep} <ORDNER> bleibt beim nächsten Mal, was \
             fertig ist."
        ),
    };
    format!(
        "Das Modell antwortet nicht mehr, deshalb ist {what} noch nicht fertig. {on} Ohne ein \
         Modell geht es{without}."
    )
}

/// What to tell if there is no photo, as the model gave no answer for any; `None` else.
/// `keep`: how the folder is named that it is kept in, if there is one.
pub fn nothing_judged(photos: usize, done: &Done, keep: Option<&str>) -> Option<String> {
    let refused = done.marks.values().filter(|mark| mark.is_none()).count();
    if photos > 0 || refused == 0 {
        return None;
    }
    let mut told = match refused == done.marks.len() {
        true => "Das Modell hat zu keinem der Fotos eine brauchbare Antwort gegeben.",
        false => "Kein Foto ist übrig. Zu einigen hat das Modell keine brauchbare Antwort gegeben.",
    }
    .to_owned();
    if let Some(keep) = keep {
        told += &format!(" Mit einem neuen Ordner für {keep} beginnt alles von vorn.");
    }
    Some(told)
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

/// "1 Foto", "2 Fotos"
pub fn count(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

#[cfg(test)]
mod tests {
    use core_book::Problem;

    use super::problem;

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
}
