//! Reads the text of a chapter against its facts, sentence by sentence.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::checks::{refers_back, without};
use crate::write::{cut, one_line, without_marks};

/// So much of a reason goes back to the writer.
const REASON_CHARS: usize = 200;

/// What a model found of a sentence.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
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
/// a text written anew keeps many of them. By a key of the sentence and the facts.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Findings(BTreeMap<Uuid, Finding>);

/// Of the keys of what is read, and of what a chapter may tell.
const READ_NAMESPACE: Uuid = Uuid::from_u128(0x71b4_0c9e_2f6a_4d18_8e35_c0a7_49d2_6b1f);

pub(super) fn key_of(text: &str) -> Uuid {
    Uuid::new_v5(&READ_NAMESPACE, text.as_bytes())
}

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
    /// what was not read does not stand. `keep` hears of each that was read.
    pub fn prove<E>(
        &mut self,
        facts: &str,
        sentences: &[String],
        read: impl Fn(&str, &str) -> Result<Option<Finding>, E>,
        mut keep: impl FnMut(&Findings) -> Result<(), E>,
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
            let key = key_of(&format!("{facts}\n{sentence}"));
            let found = match self.0.get(&key) {
                Some(found) => found.clone(),
                None => match read(&facts, sentence) {
                    Ok(Some(found)) => {
                        self.0.insert(key, found.clone());
                        if let Err(e) = keep(self) {
                            halt = Some(e);
                            return false;
                        }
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
