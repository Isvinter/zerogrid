//! What the models are asked, until an answer is of use.

use super::super::orders::again_order;
use super::super::proof::Finding;
use super::{Desk, Draft, Written};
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
    /// Written again, it has to be another text, and that it does not fall short of what was
    /// asked for counts as being without such a phrase. `order`: the first one, and then the
    /// one that a further try would get.
    pub(super) fn text(&self, draft: &Draft, order: &mut String) -> Result<Written, Halt> {
        let Some(writer) = self.writers.writer else {
            return Ok(Written::Gone);
        };
        let rules = draft.rules(&self.examples);
        let again = draft.subject.again.as_ref();
        let (mut rest, mut dull) = (Left::default(), None);
        // How far the dull one is from what was asked for, the lost wish first.
        let mut least = (true, usize::MAX, usize::MAX);
        let tried = |text: &str, against: &[String]| {
            if let Some(again) = again {
                again.tried(false, text, against.to_vec());
            }
        };
        for tries in 0..TRIES_OF_DULL {
            // What is left of a text may have lost the wish.
            let lacks = !draft.subject.has_wished(&rest.sentences);
            if self.writer_gone.get() || tries >= TRIES && dull.is_none() && !lacks {
                break;
            }
            go_on(self.run.stop)?;
            match writer.write(order, None) {
                Ok(text) => {
                    let whole = rules.whole(&text);
                    let whole = whole.and_then(|all| draft.subject.if_new(all, false));
                    let wrong = whole.as_ref().err().cloned();
                    // Without what a model puts around it.
                    let bare = whole.as_ref().map_or(text.clone(), |all| all.join(" "));
                    let short = again.map_or(Vec::new(), |again| again.falls_short(&bare));
                    let phrases: Vec<String> = worn(&text).into_iter().chain(short).collect();
                    let lacks = again.is_some_and(|again| !again.has_wished(&bare));
                    let shares = again.map_or(0, |again| again.shares(&bare));
                    let far = (lacks, phrases.len(), shares);
                    let reasons: Vec<String> = wrong.into_iter().chain(phrases).collect();
                    tried(&text, &reasons);
                    match whole {
                        Ok(sentences) if reasons.is_empty() => {
                            return Ok(Written::Sentences(Left::whole(sentences)));
                        }
                        Ok(sentences) => {
                            if far <= least {
                                (least, dull) = (far, Some(Left::whole(sentences)));
                            }
                        }
                        Err(_) => {
                            let mut left = rules.rest(&text).with_a_beginning();
                            let fell = left.sentences.len() < left.of.len();
                            let new = draft.subject.if_new(left.sentences, fell);
                            left.sentences = new.unwrap_or_default();
                            let worth =
                                |left: &Left| draft.subject.worth(&left.sentences, left.holes());
                            if worth(&left) >= worth(&rest) {
                                rest = left;
                            }
                        }
                    }
                    *order = again_order(&draft.order, Some((&text, &reasons.join(" "))));
                }
                Err(ModelError::Answer(_)) => {
                    tried("", &["Die Antwort war nicht zu lesen.".to_owned()]);
                    *order = again_order(&draft.order, None);
                }
                Err(ModelError::Gone(_)) => self.writer_gone.set(true),
            }
        }
        if self.writer_gone.get() && again.is_some() {
            // Somebody waits for this one text, and is to know why it does not come.
            self.run.on_gone.model_gone()?;
        }
        let rest = Some(rest).filter(|rest| !rest.sentences.is_empty());
        let has_wished = |left: &Left| draft.subject.has_wished(&left.sentences);
        let there = match (dull, rest) {
            (Some(dull), Some(rest)) if !has_wished(&dull) && has_wished(&rest) => Some(rest),
            (dull, rest) => dull.or(rest),
        };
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
