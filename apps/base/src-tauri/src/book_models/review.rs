//! The models of a review, whose texts another one reads against the facts.

use core_book::{Judge, Prover, Writer};
use ollama_model::{Ollama, OllamaError};

use super::{ModelSettings, ModelState, instead_of, judge_of, problem_of, words_for, writer_of};

/// Writes the chapters of a review, if it is there and nothing is chosen.
const REVIEW_WRITER: &str = "gemma4:31b";

/// The models of a review.
pub struct ReviewModels {
    pub judge: Box<dyn Judge>,
    /// Who writes the chapters and who reads them against the facts; `None` if there is
    /// none for one of the two.
    pub texts: Option<(Box<dyn Writer>, Box<dyn Prover>)>,
    /// What the user should know of the choice.
    pub remarks: Vec<String>,
}

/// The one that judges the photos also reads the texts of the other. Fails with words for
/// the user, as [`Models::open`].
pub fn of_review(settings: &ModelSettings) -> Result<ReviewModels, String> {
    let old = "Ollama ist zu alt für die Rückblicke.";
    let failed = |e: OllamaError| words_for(problem_of(&e), old);
    let ollama = Ollama::at(settings.address()).map_err(failed)?;
    let state = ModelState::ask(Ok(&ollama), settings);
    let name = judge_of(&state, old)?;
    let writer = review_writer(&state);
    let prover = match ollama.prover(&name) {
        // It only decides.
        Err(OllamaError::Cannot { .. }) => None,
        prover => Some(prover.map_err(failed)?),
    };
    let mut remarks: Vec<String> = instead_of(state.chosen.judge.clone(), &name)
        .into_iter()
        .collect();
    let mut texts = None;
    if let Some((writer, prover)) = writer.zip(prover) {
        remarks.extend(instead_of(state.chosen.writer.clone(), &writer));
        remarks.dedup();
        let writer = writer_of(&ollama, &writer, false).map_err(failed)?;
        texts = Some((writer, prover));
    }
    Ok(ReviewModels {
        judge: ollama.judge(&name).map_err(failed)?,
        texts,
        remarks,
    })
}

/// If nothing is chosen, not the one of the books: this one keeps to the facts of a
/// chapter better.
fn review_writer(state: &ModelState) -> Option<String> {
    let mut there = state.choices.writer.iter();
    let is_there = there.any(|model| model.name == REVIEW_WRITER);
    match state.chosen.writer.is_none() && is_there {
        true => Some(REVIEW_WRITER.to_owned()),
        false => state.used.writer.clone(),
    }
}

#[cfg(test)]
mod tests {
    use ollama_model::server::sees;
    use serde_json::json;

    use super::super::tests::{helpful, ollama, settings, thinks};
    use super::*;

    #[test]
    fn a_review_has_its_own_writer_and_the_judge_reads_it() {
        let named = |settings: &ModelSettings| {
            let state = ModelState::now(settings);
            review_writer(&state)
        };
        let models = || {
            vec![
                ("muse-glimmer-1.5", thinks()),
                ("gemma4:31b", sees()),
                ("other", sees()),
            ]
        };
        let server = ollama(models(), helpful);
        let mut settings = settings(server.address());
        assert_eq!(named(&settings).as_deref(), Some("gemma4:31b"));
        // Of the books it is still another.
        let of_books = ModelState::now(&settings).used.writer;
        assert_eq!(of_books.as_deref(), Some("muse-glimmer-1.5"));
        let opened = of_review(&settings).unwrap();
        assert!(opened.texts.is_some() && opened.remarks.is_empty());

        settings.writer = Some("other".into());
        assert_eq!(named(&settings).as_deref(), Some("other"));
        settings.writer = Some("removed".into());
        assert_eq!(named(&settings).as_deref(), Some("muse-glimmer-1.5"));
        assert_eq!(of_review(&settings).unwrap().remarks.len(), 1);
        // Told once, though it was to do both.
        settings.judge = Some("removed".into());
        settings.writer = Some("removed".into());
        assert_eq!(of_review(&settings).unwrap().remarks.len(), 2);

        // Not there: as for the books.
        let server = ollama(vec![("muse-glimmer-1.5", thinks()), ("o", sees())], helpful);
        let settings = super::super::tests::settings(server.address());
        assert_eq!(named(&settings).as_deref(), Some("muse-glimmer-1.5"));
    }

    #[test]
    fn a_review_goes_on_without_texts_but_not_without_a_judge() {
        // It only decides, so nobody can read the texts.
        let decides = json!({"capabilities": ["decision", "vision"]});
        let models = vec![
            ("clef-flash", decides),
            ("blind", json!({"capabilities": ["completion"]})),
        ];
        let server = ollama(models, helpful);
        let mut chosen = settings(server.address());
        chosen.judge = Some("clef-flash".into());
        assert!(of_review(&chosen).unwrap().texts.is_none());

        let blind = json!({"capabilities": ["completion"]});
        let server = ollama(vec![("blind", blind)], helpful);
        let told = of_review(&settings(server.address())).err().unwrap();
        assert!(told.contains("kein Modell"), "{told}");
        let address = server.address();
        drop(server);
        let told = of_review(&settings(address)).err().unwrap();
        assert_eq!(told, "Ollama antwortet nicht.");
    }
}
