//! Lets a model tell the chapters, and prints only what rests on the facts.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use uuid::Uuid;

use super::chapter_text::{ChapterText, ChapterTexts, Reading};
use super::orders::{again_order, example_sentences, first_order, next_order};
use super::proof::{Finding, Findings, Proved, key_of};
use crate::BookError;
use crate::checks::ChapterRules;
use crate::model::{ModelError, Proof, Prover, Writer};
use crate::work::{Halt, OnGone, Stage, go_on};
use crate::write::{Missing, one_line, without_marks};

/// How often a chapter is written at most: once, and again for each time that
/// sentences are sent back.
const TURNS: usize = 3;
/// How often each time, until the text keeps the fixed rules.
const TRIES: usize = 2;
/// How often a sentence is read until the answer is one.
const READS: usize = 2;

/// Who writes and who checks. Without a writer all texts are plain but those of
/// a run before; without a prover only the fixed rules hold.
pub struct ReviewWriters<'a> {
    pub writer: Option<&'a dyn Writer>,
    pub prover: Option<&'a dyn Prover>,
}

pub struct TextRun<'a> {
    /// Hears how many steps of all are done: with a prover two for each
    /// chapter, written and checked, else one.
    pub progress: &'a dyn Fn(Stage, usize, usize),
    /// Called after each text that is written, each sentence that is read and each
    /// text that is finished. If it fails, the work stops.
    pub keep: &'a dyn Fn(&ChapterTexts) -> Result<(), BookError>,
    /// Read before each request to a model.
    pub stop: &'a AtomicBool,
    pub on_gone: OnGone,
}

/// A chapter as its writer gets to know it.
pub(super) struct Subject {
    pub id: Uuid,
    pub title: String,
    /// All that may be told, one line each; notes between marks.
    pub facts: String,
    /// What is printed if nobody writes.
    pub plain: String,
}

impl Subject {
    fn tells(&self) -> bool {
        !self.facts.trim().is_empty()
    }
}

/// The texts of the chapters, and what the user should know. It goes on from
/// what `done` has. All chapters are written before the first is checked, so
/// that Ollama seldom changes the model.
pub(super) fn write_all(
    subjects: &[Subject],
    writers: &ReviewWriters,
    done: &mut ChapterTexts,
    run: &TextRun,
) -> Result<(Vec<String>, Vec<String>), Halt> {
    let desk = Desk {
        writers,
        run,
        examples: example_sentences(),
        writer_gone: Cell::new(false),
        prover_gone: Cell::new(false),
    };
    let mut parts = desk.write(subjects, done)?;
    let proves = writers.prover.is_some();
    let (mut plain, mut short) = (Missing::default(), Missing::default());
    let texts = subjects.iter().map(|subject| {
        let kept = done.get(&subject.id);
        if let Some(kept) = kept.filter(|kept| kept.is_over(proves)) {
            plain.useless += usize::from(kept.text().is_none());
            return kept.text().unwrap_or(&subject.plain).to_owned();
        }
        // Else nobody was to write it.
        let missing = usize::from(writers.writer.is_some() && subject.tells());
        match parts.remove(&subject.id) {
            Some(part) => {
                short.unasked += missing;
                part
            }
            None => {
                plain.unasked += missing;
                subject.plain.clone()
            }
        }
    });
    let texts = texts.collect();
    let what = |how: &'static str| {
        move |n| match n {
            1 => format!("1 Kapiteltext ist {how} geblieben"),
            n => format!("{n} Kapiteltexte sind {how} geblieben"),
        }
    };
    let problems = plain
        .tell(what("schlicht"))
        .chain(short.tell(what("kürzer")));
    Ok((texts, problems.collect()))
}

/// The models at work, until they are gone.
struct Desk<'a> {
    writers: &'a ReviewWriters<'a>,
    run: &'a TextRun<'a>,
    /// Of the order.
    examples: Vec<String>,
    writer_gone: Cell<bool>,
    prover_gone: Cell<bool>,
}

/// A chapter that is not finished.
struct Draft<'a> {
    subject: &'a Subject,
    /// What its text may rest on, as both models see it.
    known: String,
    order: String,
    /// What was written of it in a run before, to be read now.
    begun: Option<Vec<String>>,
    /// Its turn is the one it is in, its best text the best so far.
    reading: Reading,
}

/// What came of one turn of the writer.
enum Written {
    Sentences(Vec<String>),
    Useless,
    Gone,
}

impl<'a> Draft<'a> {
    fn of(subject: &'a Subject) -> Self {
        let title = one_line(&without_marks(&subject.title));
        let known = format!("Titel des Kapitels: {title}\n{}", subject.facts);
        Draft {
            subject,
            order: first_order(&known),
            reading: Reading {
                known: key_of(&known),
                turn: 1,
                ..Reading::default()
            },
            known,
            begun: None,
        }
    }

    /// Takes over what a run before has of it.
    fn go_on_with(&mut self, kept: &ChapterText, examples: &[String]) {
        // The facts may be others by now.
        let rest = kept.text().map(|text| self.rules(examples).rest(text));
        self.begun = rest.filter(|rest| !rest.is_empty());
        if let ChapterText::Draft { reading, .. } = kept
            && self.begun.is_some()
            && reading.known == self.reading.known
        {
            self.reading = reading.clone();
        }
    }

    fn rules<'b>(&'b self, examples: &'b [String]) -> ChapterRules<'b> {
        ChapterRules {
            known: &self.known,
            examples,
        }
    }
}

/// What is there of all chapters, while they are written.
struct Course<'a> {
    done: &'a mut ChapterTexts,
    run: &'a TextRun<'a>,
    proves: bool,
    /// What stands of the chapters that could not be finished.
    parts: BTreeMap<Uuid, String>,
    seen: usize,
    all: usize,
}

impl Course<'_> {
    fn step(&mut self, steps: usize) {
        for _ in 0..steps {
            self.seen += 1;
            (self.run.progress)(Stage::Texts, self.seen, self.all);
        }
    }

    fn drafted(
        &mut self,
        subject: &Subject,
        sentences: &[String],
        reading: Reading,
    ) -> Result<(), BookError> {
        let text = sentences.join(" ");
        let text = ChapterText::Draft { text, reading };
        self.done.insert(subject.id, text);
        (self.run.keep)(self.done)
    }

    fn has_draft(&self, draft: &Draft) -> bool {
        let there = self.done.get(&draft.subject.id);
        matches!(there, Some(ChapterText::Draft { .. }))
    }

    /// Nothing better will come of it.
    fn finish(&mut self, draft: &Draft) -> Result<(), BookError> {
        let best = &draft.reading.best;
        let text = (!best.is_empty()).then(|| best.join(" "));
        let proved = self.proves;
        let text = ChapterText::Finished { text, proved };
        self.done.insert(draft.subject.id, text);
        (self.run.keep)(self.done)
    }

    /// Something better may come of it another time.
    fn leave(&mut self, draft: &Draft) {
        let best = &draft.reading.best;
        if !best.is_empty() {
            self.parts.insert(draft.subject.id, best.join(" "));
        }
    }
}

impl Desk<'_> {
    /// Goes on with `done` until every chapter is finished or a model is gone.
    /// Returns what stands of those that could not be finished.
    fn write(
        &self,
        subjects: &[Subject],
        done: &mut ChapterTexts,
    ) -> Result<BTreeMap<Uuid, String>, Halt> {
        let proves = self.writers.prover.is_some();
        let steps = 1 + usize::from(proves);
        let (mut drafts, mut finished) = (Vec::new(), 0);
        for subject in subjects.iter().filter(|subject| subject.tells()) {
            let kept = done.get(&subject.id);
            if kept.is_some_and(|kept| kept.is_over(proves)) {
                finished += 1;
                continue;
            }
            // Without a prover a draft is written anew: one may have refused it.
            let mut draft = Draft::of(subject);
            if let Some(kept) = kept.filter(|_| proves) {
                draft.go_on_with(kept, &self.examples);
            }
            if draft.begun.is_some() || self.writers.writer.is_some() {
                drafts.push(draft);
            }
        }
        let begun = drafts.iter().filter(|draft| draft.begun.is_some()).count();
        let mut course = Course {
            seen: finished * steps + begun * (steps - 1),
            all: (finished + drafts.len()) * steps,
            parts: BTreeMap::new(),
            done,
            run: self.run,
            proves,
        };
        if !drafts.is_empty() || self.writers.writer.is_some() && finished > 0 {
            (self.run.progress)(Stage::Texts, course.seen, course.all);
        }
        // One that a run before had begun may be some turns ahead of the others.
        while !drafts.is_empty() {
            let written = self.write_turn(drafts, &mut course)?;
            drafts = self.prove_turn(written, &mut course)?;
        }
        Ok(course.parts)
    }

    /// Has the drafts written; returns those to be read, each with its text.
    fn write_turn<'d>(
        &self,
        drafts: Vec<Draft<'d>>,
        course: &mut Course,
    ) -> Result<Vec<(Draft<'d>, Vec<String>)>, Halt> {
        let mut written = Vec::new();
        for mut draft in drafts {
            let begun = draft.begun.take();
            let first = begun.is_none() && draft.reading.turn == 1;
            let text = match begun {
                Some(sentences) => Written::Sentences(sentences),
                None => self.text(&draft)?,
            };
            match text {
                Written::Gone => {
                    course.leave(&draft);
                    continue;
                }
                Written::Sentences(sentences) if course.proves => {
                    // Also one finished without a prover: once this one has begun to
                    // read, it must not be printed as it is.
                    course.drafted(draft.subject, &sentences, draft.reading.clone())?;
                    course.step(usize::from(first));
                    written.push((draft, sentences));
                    continue;
                }
                Written::Sentences(sentences) => {
                    draft.reading.best = sentences;
                    course.finish(&draft)?;
                }
                // Somebody may read what is there another time.
                Written::Useless if !course.proves && course.has_draft(&draft) => {}
                Written::Useless => course.finish(&draft)?,
            }
            // All its steps at once, if it was never read.
            course.step(1 + usize::from(first && course.proves));
        }
        Ok(written)
    }

    /// Has the texts read; returns the drafts to be written anew.
    fn prove_turn<'d>(
        &self,
        written: Vec<(Draft<'d>, Vec<String>)>,
        course: &mut Course,
    ) -> Result<Vec<Draft<'d>>, Halt> {
        let mut again = Vec::new();
        for (mut draft, sentences) in written {
            let read = |facts: &str, sentence: &str| self.read(facts, sentence);
            let turn = draft.reading.turn;
            let before = Reading {
                findings: Findings::default(),
                ..draft.reading.clone()
            };
            let keep = |findings: &Findings| {
                let findings = findings.clone();
                let reading = Reading {
                    findings,
                    ..before.clone()
                };
                Ok(course.drafted(draft.subject, &sentences, reading)?)
            };
            let findings = &mut draft.reading.findings;
            let Proved { stand, failed } = findings.prove(&draft.known, &sentences, read, keep)?;
            let whole = stand.len() == sentences.len();
            if whole || length(&stand) >= length(&draft.reading.best) {
                draft.reading.best = stand;
            }
            if !whole && self.prover_gone.get() {
                course.leave(&draft);
            } else if whole || failed.is_empty() || turn >= TURNS {
                course.finish(&draft)?;
                course.step(1);
            } else {
                draft.order = next_order(&draft.known, &sentences, &failed);
                draft.reading.turn += 1;
                again.push(draft);
            }
        }
        if self.prover_gone.get() {
            // Nobody could read what would be written now.
            again.drain(..).for_each(|draft| course.leave(&draft));
        }
        Ok(again)
    }

    /// Has a chapter written until it keeps the fixed rules, else what of the
    /// better text does.
    fn text(&self, draft: &Draft) -> Result<Written, Halt> {
        let Some(writer) = self.writers.writer else {
            return Ok(Written::Gone);
        };
        let rules = draft.rules(&self.examples);
        let mut order = draft.order.clone();
        let mut rest = Vec::new();
        for _ in 0..TRIES {
            if self.writer_gone.get() {
                break;
            }
            go_on(self.run.stop)?;
            match writer.write(&order, None) {
                Ok(text) => match rules.whole(&text) {
                    Ok(sentences) => return Ok(Written::Sentences(sentences)),
                    Err(reason) => {
                        let left = rules.rest(&text);
                        if length(&left) >= length(&rest) {
                            rest = left;
                        }
                        order = again_order(&draft.order, Some((&text, &reason)));
                    }
                },
                Err(ModelError::Answer(_)) => order = again_order(&draft.order, None),
                Err(ModelError::Gone(_)) => self.writer_gone.set(true),
            }
        }
        if !rest.is_empty() {
            return Ok(Written::Sentences(rest));
        }
        if self.writer_gone.get() {
            self.run.on_gone.model_gone()?;
            return Ok(Written::Gone);
        }
        Ok(Written::Useless)
    }

    /// `None`: there is nobody to read it any more.
    fn read(&self, facts: &str, sentence: &str) -> Result<Option<Finding>, Halt> {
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

/// In letters.
fn length(sentences: &[String]) -> usize {
    sentences.iter().map(|s| s.chars().count()).sum()
}

#[cfg(test)]
mod tests;
