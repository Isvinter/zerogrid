//! Has the text of a chapter of a finished review written again, to see what comes of it.
//! The review stays as it is.

use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

use core_book::review::{
    Attempt, Review, ReviewTold, ReviewWriters, Rewriting, rewrite_chapter_in_steps,
};
use core_book::{Halt, WISH_CHARS};
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::work::{REVIEW, STATE, TOLD};
use crate::cli::ReviewTextArgs;
use crate::steps::tell_loading;
use crate::target::not_written;
use crate::work::Folder;
use crate::{german, models, say};

/// In the work folder.
const TEXTS: &str = "neue-texte";

/// Writes the text of now, the new one, the facts and all that was tried into a file of the
/// work folder, for they are private. Nobody tells here which places are near home, so a text
/// may name one that only a note has.
pub fn rewrite(args: &ReviewTextArgs) -> Result<(), String> {
    let wish = args.wunsch.as_deref().map(wish_in).transpose()?;
    let (folder, _): (Folder, Value) = Folder::open(Some(&args.work), "rueckblick", STATE)?;
    let review: Review = kept(&folder, REVIEW)?;
    let told: ReviewTold = kept(&folder, TOLD)?;
    let number = args.kapitel;
    let mut chapters = 0..review.chapters.len();
    let at = chapters.find(|at| review.number_of(*at) == number);
    let chapter = at.and_then(|at| Some((&review.chapters[at], told.chapters.get(at)?)));
    let Some((chapter, told)) = chapter else {
        return Err(format!(
            "Ein Kapitel {number} gibt es in diesem Rückblick nicht."
        ));
    };
    if told.plain.is_empty() {
        return Err(format!(
            "Kapitel {number} ist ein Monat und hat keinen Text."
        ));
    }

    let (writer, prover) = models::of_review_text(&args.modelle)?;
    tell_loading();
    let since = Instant::now();
    let of = Rewriting {
        told,
        title: chapter.shown_title(),
        now: chapter.shown_text(),
        own: chapter.own_text.is_some(),
        wish: wish.as_deref(),
        near_home: &[],
    };
    let writers = ReviewWriters {
        writer: Some(&*writer),
        prover: Some(&*prover),
    };
    let made = rewrite_chapter_in_steps(&of, &writers, &AtomicBool::new(false));
    let (new, attempts) = made.map_err(|halt| match halt {
        Halt::Failed(error) => german::error(error),
        Halt::Gone | Halt::Stopped => {
            "Das Modell antwortet nicht mehr, deshalb gibt es keinen neuen Text.".to_owned()
        }
    })?;
    if new.is_none() {
        say("Das Modell hat keinen Text geschrieben, der besteht.");
    }

    let of_wish = args.wunsch.as_deref().and_then(Path::file_stem);
    let of_wish = of_wish.map(|name| format!("-{}", name.to_string_lossy()));
    let name = format!(
        "{TEXTS}/kapitel-{number}{}.txt",
        of_wish.unwrap_or_default()
    );
    // With words of the user the plain text counts as well, if that is all there is.
    let facts = match told.facts.is_empty() {
        true => &told.plain,
        false => &told.facts,
    };
    let content = format!(
        "Jetzt:\n{}\n\nVorschlag:\n{}\n\nFakten:\n{}\n\nVerlauf:\n{}",
        chapter.shown_text(),
        new.as_deref().unwrap_or("(keiner)"),
        facts,
        course_of(&attempts),
    );
    let file = folder.path.join(&name);
    folder.make(TEXTS)?;
    let written = folder.write_bytes(&name, content.as_bytes());
    written.map_err(|e| not_written(&file, &e))?;
    let seconds = since.elapsed().as_secs();
    say(&format!("Nach {seconds} s fertig: {}", file.display()));
    Ok(())
}

/// Each answer of the writer, and below it what the fixed rules and the prover said.
fn course_of(attempts: &[Attempt]) -> String {
    let mut answers = 0;
    let steps = attempts.iter().map(|attempt| {
        let what = match attempt.read {
            true => "   Gelesen".to_owned(),
            false => {
                answers += 1;
                format!("{answers}. Antwort")
            }
        };
        let mut step = format!("{what}: {}\n", attempt.text.trim().replace('\n', " "));
        for against in &attempt.against {
            step.push_str(&format!("   - {against}\n"));
        }
        if attempt.against.is_empty() {
            step.push_str("   - nichts dagegen\n");
        }
        step
    });
    steps.collect()
}

fn wish_in(file: &Path) -> Result<String, String> {
    let shown = file.display();
    let wish = std::fs::read_to_string(file)
        .map_err(|e| format!("„{shown}“ lässt sich nicht lesen: {e}"))?;
    let wish = wish.trim_start_matches('\u{feff}').trim();
    match wish.chars().count() {
        0 => Err(format!("In „{shown}“ steht kein Wunsch.")),
        1..=WISH_CHARS => Ok(wish.to_owned()),
        _ => Err(format!(
            "Der Wunsch in „{shown}“ ist zu lang: höchstens {WISH_CHARS} Zeichen."
        )),
    }
}

fn kept<T: DeserializeOwned>(folder: &Folder, name: &str) -> Result<T, String> {
    let file = folder.path.join(name);
    let again = "Der Aufruf von „rueckblick“, mit dem der Ordner entstand, macht die Datei neu; \
                 was sonst fertig ist, bleibt.";
    let json = std::fs::read(&file)
        .map_err(|_| format!("In „{}“ fehlt {name}. {again}", folder.path.display()))?;
    serde_json::from_slice(&json)
        .map_err(|_| format!("„{}“ ist beschädigt. {again}", file.display()))
}
