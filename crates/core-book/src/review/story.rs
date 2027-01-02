//! Lets a model tell the chapters, and prints only what rests on the facts.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::atomic::AtomicBool;

use uuid::Uuid;

use super::chapter_text::{ChapterText, ChapterTexts, Reading};
use super::orders::{A_HOLE, LACKS_THE_WISH, example_sentences, next_order};
use super::proof::{Findings, Proved};
use crate::BookError;
use crate::checks::{Left, holes};
use crate::model::{Prover, Writer};
use crate::work::{Halt, OnGone, Stage};
use crate::write::Missing;

mod asking;
mod draft;

use draft::Draft;
pub(super) use draft::Subject;

/// How often a chapter is written at most: once, and again for each time that
/// sentences are sent back.
const TURNS: usize = 3;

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

/// What came of one turn of the writer.
enum Written {
    Sentences(Left),
    Useless,
    Gone,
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
        let text = ChapterText::Finished {
            text,
            proved: self.proves,
            // Only of use to somebody who reads it later.
            headless: !self.proves && draft.reading.headless,
        };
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
                Some(left) => Written::Sentences(left),
                None => self.text_of_a_round(&mut draft)?,
            };
            if let Written::Sentences(left) = &text {
                draft.reading.headless = left.headless;
                draft.answer = left.of.clone();
            }
            match text {
                Written::Gone => {
                    course.leave(&draft);
                    continue;
                }
                Written::Sentences(Left { sentences, .. }) if course.proves => {
                    // Also one finished without a prover: once this one has begun to
                    // read, it must not be printed as it is.
                    course.drafted(draft.subject, &sentences, draft.reading.clone())?;
                    course.step(usize::from(first));
                    written.push((draft, sentences));
                    continue;
                }
                Written::Sentences(Left { sentences, .. }) => {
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

    /// Has a chapter written. Who waits for a better text than the one of the round before gets
    /// all rounds, also if the answers of one are of no use.
    fn text_of_a_round(&self, draft: &mut Draft) -> Result<Written, Halt> {
        // It goes on with what was wrong with the last one.
        let mut order = draft.order.clone();
        loop {
            let text = self.text(draft, &mut order)?;
            let goes_on = draft.subject.again.is_some() && (2..TURNS).contains(&draft.reading.turn);
            if !goes_on || !matches!(text, Written::Useless) {
                return Ok(text);
            }
            draft.reading.turn += 1;
        }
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
            let Proved { mut stand, failed } =
                findings.prove(&draft.known_to_all, &sentences, read, keep)?;
            let whole = stand.sentences.len() == sentences.len();
            if let Some(again) = &draft.subject.again {
                let against = failed.iter().map(|(what, why)| format!("„{what}“ {why}"));
                again.tried(true, &sentences.join(" "), against.collect());
            }
            let is_again = draft.subject.again.is_some();
            let none_refused = failed.is_empty();
            let (answer, failed) = match is_again {
                true => {
                    let fallen = draft.fallen(&stand.sentences, &failed, &self.examples);
                    (draft.answer.clone(), fallen)
                }
                false => (sentences.clone(), failed),
            };
            stand.headless |= draft.reading.headless;
            let stand = draft.subject.if_new(stand.with_a_beginning().sentences);
            let mut stand = stand.unwrap_or_default();
            let subject = draft.subject;
            let written_again = subject.again.as_ref();
            if written_again.is_some_and(|again| again.is_remnant(&stand, &answer)) {
                stand.clear();
            }
            let holes = holes(&answer, &stand);
            let has_wished = subject.has_wished(&stand);
            let best = subject.worth(&draft.reading.best, draft.holes);
            if whole && !is_again || subject.worth(&stand, holes) >= best {
                (draft.reading.best, draft.holes) = (stand, holes);
            }
            let good = match is_again {
                // What the prover refused is written again, also at the end of the text. And a
                // wish that got lost is what the user waits for: one round more for it.
                true => {
                    let best = &draft.reading.best;
                    let whole = !best.is_empty() && draft.holes == 0;
                    none_refused && whole && (subject.has_wished(best) || turn > 1)
                }
                false => whole || none_refused,
            };
            if !whole && self.prover_gone.get() {
                course.leave(&draft);
            } else if good || turn >= TURNS {
                course.finish(&draft)?;
                course.step(1);
            } else {
                let of_user = [subject.own(), subject.wish()];
                let lacks = (!has_wished).then_some(LACKS_THE_WISH);
                let hole = (is_again && holes > 0).then_some(A_HOLE);
                let is_said: Vec<&str> = lacks.into_iter().chain(hole).collect();
                draft.order = next_order(&draft.first, of_user, &answer, &failed, &is_said);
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
}

/// In letters.
fn length(sentences: &[String]) -> usize {
    sentences.iter().map(|s| s.chars().count()).sum()
}

#[cfg(test)]
pub(super) mod testing;
#[cfg(test)]
mod tests;
