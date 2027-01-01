//! What the models are asked, until an answer is of use.

use super::super::orders::again_order;
use super::super::proof::Finding;
use super::{Desk, Draft, Written, length};
use crate::checks::{Left, worn};
use crate::model::{ModelError, Proof};
use crate::work::{Halt, go_on};

/// How often a chapter is written each time, until the text keeps the fixed rules.
const TRIES: usize = 2;
/// And if a text did, but for a worn phrase.
const TRIES_OF_DULL: usize = 3;
/// How often a sentence is read until the answer is one.
const READS: usize = 2;

impl Desk<'_> {
    /// Has a chapter written until it keeps the fixed rules and has no worn phrase. Else
    /// a text that has one, and only if there is none, what is left of the better one.
    /// Written again, it has to be another text, and to begin in another way counts as
    /// being without such a phrase.
    pub(super) fn text(&self, draft: &Draft) -> Result<Written, Halt> {
        let Some(writer) = self.writers.writer else {
            return Ok(Written::Gone);
        };
        let rules = draft.rules(&self.examples);
        let again = draft.subject.again.as_ref();
        let mut order = draft.order.clone();
        let (mut rest, mut dull) = (Left::default(), None);
        for tries in 0..TRIES_OF_DULL {
            if self.writer_gone.get() || tries >= TRIES && dull.is_none() {
                break;
            }
            go_on(self.run.stop)?;
            match writer.write(&order, None) {
                Ok(text) => {
                    let whole = rules.whole(&text);
                    let whole = whole.and_then(|sentences| draft.subject.if_new(sentences));
                    let wrong = whole.as_ref().err().cloned();
                    let alike = again.and_then(|again| again.begins_alike(&text));
                    let phrases: Vec<String> = worn(&text).into_iter().chain(alike).collect();
                    match whole {
                        Ok(sentences) if phrases.is_empty() => {
                            return Ok(Written::Sentences(Left::whole(sentences)));
                        }
                        Ok(sentences) => dull = Some(Left::whole(sentences)),
                        Err(_) => {
                            let mut left = rules.rest(&text).with_a_beginning();
                            left.sentences =
                                draft.subject.if_new(left.sentences).unwrap_or_default();
                            if length(&left.sentences) >= length(&rest.sentences) {
                                rest = left;
                            }
                        }
                    }
                    let reasons: Vec<String> = wrong.into_iter().chain(phrases).collect();
                    order = again_order(&draft.order, Some((&text, &reasons.join(" "))));
                }
                Err(ModelError::Answer(_)) => order = again_order(&draft.order, None),
                Err(ModelError::Gone(_)) => self.writer_gone.set(true),
            }
        }
        if self.writer_gone.get() && again.is_some() {
            // Somebody waits for this one text, and is to know why it does not come.
            self.run.on_gone.model_gone()?;
        }
        let there = dull.or(Some(rest).filter(|rest| !rest.sentences.is_empty()));
        if let Some(left) = there {
            return Ok(Written::Sentences(left));
        }
        if self.writer_gone.get() {
            self.run.on_gone.model_gone()?;
            return Ok(Written::Gone);
        }
        Ok(Written::Useless)
    }

    /// `None`: there is nobody to read it any more.
    pub(super) fn read(&self, facts: &str, sentence: &str) -> Result<Option<Finding>, Halt> {
        for _ in 0..READS {
            let prover = self.writers.prover.filter(|_| !self.prover_gone.get());
            let Some(prover) = prover else {
                return Ok(None);
            };
            go_on(self.run.stop)?;
            match prover.proves(facts, sentence) {
                Ok(Proof::Stands) => return Ok(Some(Finding::Stands)),
                Ok(Proof::Fails(reason)) => return Ok(Some(Finding::fails(&reason))),
                Err(ModelError::Answer(_)) => {}
                Err(ModelError::Gone(_)) => {
                    self.run.on_gone.model_gone()?;
                    self.prover_gone.set(true);
                }
            }
        }
        Ok((!self.prover_gone.get()).then_some(Finding::Unread))
    }
}
