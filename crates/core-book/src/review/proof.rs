//! Reads the text of a chapter against its facts, sentence by sentence.

use std::collections::BTreeMap;

use crate::checks::{refers_back, without};
use crate::write::{cut, one_line, without_marks};

/// So much of a reason goes back to the writer.
const REASON_CHARS: usize = 200;

/// What a model found of a sentence.
#[derive(Clone, PartialEq, Eq)]
pub(super) enum Finding {
    Stands,
    /// Why not, for the writer.
    Fails(String),
    /// Its answers could not be read, so nobody knows.
    Unread,
}

impl Finding {
    /// `reason` is that of a model, which may repeat a note.
    pub fn fails(reason: &str) -> Finding {
        let reason = cut(&one_line(&without_marks(reason)), REASON_CHARS);
        Finding::Fails(match reason.is_empty() {
            true => "Das steht nicht in den Fakten.".into(),
            false => reason,
        })
    }
}

/// What was found of the sentences of a chapter, so that none is read twice:
/// a text written anew keeps many of them.
#[derive(Default)]
pub(super) struct Findings(BTreeMap<String, Finding>);

/// What was found of one text.
pub(super) struct Proved {
    /// Those that rest on the facts, without any that refers to another.
    pub stand: Vec<String>,
    /// Each sentence that fails, and why.
    pub failed: Vec<(String, String)>,
}

impl Findings {
    /// Lets `read` read the sentences against the facts, one after the other. A
    /// sentence that refers to the one before is read with it, and not at all if
    /// that one goes. `None` from `read`: there is nobody to read any more, and
    /// what was not read does not stand.
    pub fn prove<E>(
        &mut self,
        facts: &str,
        sentences: &[String],
        read: impl Fn(&str, &str) -> Result<Option<Finding>, E>,
    ) -> Result<Proved, E> {
        let mut failed = Vec::new();
        let mut halt = None;
        let stand = without(sentences, |i, sentence| {
            if halt.is_some() {
                return false;
            }
            let before = i.checked_sub(1).filter(|_| refers_back(sentence));
            let facts = match before {
                // It stands, else this one would be gone already.
                Some(before) => format!(
                    "{facts}\nDavor steht im Buch, und es stimmt: {}",
                    sentences[before]
                ),
                None => facts.to_owned(),
            };
            let key = format!("{facts}\n{sentence}");
            let found = match self.0.get(&key) {
                Some(found) => found.clone(),
                None => match read(&facts, sentence) {
                    Ok(Some(found)) => {
                        self.0.insert(key, found.clone());
                        found
                    }
                    Ok(None) => Finding::Unread,
                    Err(e) => {
                        halt = Some(e);
                        return false;
                    }
                },
            };
            if let Finding::Fails(reason) = &found {
                failed.push((sentence.to_owned(), reason.clone()));
            }
            found == Finding::Stands
        });
        match halt {
            Some(e) => Err(e),
            None => Ok(Proved { stand, failed }),
        }
    }
}
