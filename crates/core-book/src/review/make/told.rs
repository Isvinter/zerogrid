//! The texts of the chapters: each written anew once its facts are others.

use std::collections::BTreeMap;

use uuid::Uuid;

use super::super::facts::chapter_facts;
use super::super::telling::{Telling, Things};
use super::super::texts::unsaid;
use super::super::{
    Chapter, ChapterKind, ChapterSource, ChapterText, ChapterTexts, ReviewWriters, TextRun,
    write_review,
};
use super::{ReviewDone, ReviewRun, Source};
use crate::work::Halt;

/// Of the keys of facts.
const FACTS_NAMESPACE: Uuid = Uuid::from_u128(0x2c0d_71e8_5b0f_4c36_a9d4_7be1_60f3_52ca);

impl Source<'_> {
    /// For each chapter of the outline its text, and what the user should know.
    pub fn texts(
        &self,
        writers: &ReviewWriters,
        done: &mut ReviewDone,
        run: &ReviewRun,
    ) -> Result<(Vec<String>, Vec<String>), Halt> {
        let facts = self.facts();
        if writers.prover.is_none() || writers.writer.is_none() {
            return self.without_a_model(&facts, done, run);
        }
        let ReviewDone {
            photos,
            texts,
            facts: told_from,
        } = done;
        for chapter in self.chapters().filter(|chapter| is_told(chapter)) {
            let key = facts.get(&chapter.id).copied();
            let before = match key {
                Some(key) => told_from.insert(chapter.id, key),
                None => told_from.remove(&chapter.id),
            };
            // One that has nothing to tell any more stays plain.
            if key.is_none() || key != before {
                texts.remove(&chapter.id);
            }
        }
        let keep = |texts: &ChapterTexts| {
            (run.keep)(&ReviewDone {
                photos: photos.clone(),
                texts: texts.clone(),
                facts: told_from.clone(),
            })
        };
        let run = TextRun {
            progress: run.progress,
            keep: &keep,
            stop: run.stop,
            on_gone: run.on_gone,
        };
        self.write(writers, texts, &run)
    }

    /// What was read against the same facts before counts; all others are plain, and
    /// what is there of them waits for somebody to read it.
    fn without_a_model(
        &self,
        facts: &BTreeMap<Uuid, Uuid>,
        done: &ReviewDone,
        run: &ReviewRun,
    ) -> Result<(Vec<String>, Vec<String>), Halt> {
        let proved = |id: &Uuid, text: &ChapterText| {
            let same = facts.contains_key(id) && done.facts.get(id) == facts.get(id);
            same && matches!(text, ChapterText::Finished { proved: true, .. })
        };
        let mut texts = done.texts.clone();
        texts.retain(|id, text| proved(id, text));
        let missing = facts.keys().filter(|id| !texts.contains_key(id)).count();
        let nobody = ReviewWriters {
            writer: None,
            prover: None,
        };
        let run = TextRun {
            progress: run.progress,
            keep: &|_| Ok(()),
            stop: run.stop,
            on_gone: run.on_gone,
        };
        let (told, mut problems) = self.write(&nobody, &mut texts, &run)?;
        problems.extend(chapters_plain(missing));
        Ok((told, problems))
    }

    /// The only call of [`write_review`].
    fn write(
        &self,
        writers: &ReviewWriters,
        texts: &mut ChapterTexts,
        run: &TextRun,
    ) -> Result<(Vec<String>, Vec<String>), Halt> {
        let titles: Vec<String> = self.chapters().map(|c| c.title.clone()).collect();
        let source = ChapterSource {
            kind: self.order.kind,
            outline: self.outline,
            input: self.input,
            named: self.named,
            titles: &titles,
        };
        write_review(&source, writers, texts, run)
    }

    /// A key of all that is told to the writer of each chapter that has something to
    /// tell, as [`write_review`] does it.
    fn facts(&self) -> BTreeMap<Uuid, Uuid> {
        let things = Things::of(self.input, self.order.kind);
        let mut places = &self.named.days[..];
        let mut keys = BTreeMap::new();
        for chapter in self.chapters() {
            let (these, rest) = places.split_at(chapter.days.len().min(places.len()));
            places = rest;
            if !is_told(chapter) {
                continue;
            }
            let facts = chapter_facts(&Telling::of(chapter, these, &things));
            if !facts.trim().is_empty() {
                // A text from before these were known may say them.
                let unsaid = unsaid(self.named, chapter, these);
                let mut told = format!("{}\n{facts}", chapter.title);
                for name in unsaid.all_in(&facts) {
                    told.push_str(&format!("\nohne {name}"));
                }
                keys.insert(chapter.id, Uuid::new_v5(&FACTS_NAMESPACE, told.as_bytes()));
            }
        }
        keys
    }

    fn chapters(&self) -> impl Iterator<Item = &Chapter> {
        self.outline.chapters.iter()
    }
}

/// Whether it is in the review and has a text.
fn is_told(chapter: &Chapter) -> bool {
    chapter.ticked && !matches!(chapter.kind, ChapterKind::Month { .. })
}

fn chapters_plain(count: usize) -> Option<String> {
    let nobody = "Kein Modell hat";
    match count {
        0 => None,
        1 => Some(format!(
            "1 Kapiteltext ist schlicht geblieben: {nobody} ihn geschrieben und geprüft."
        )),
        n => Some(format!(
            "{n} Kapiteltexte sind schlicht geblieben: {nobody} sie geschrieben und geprüft."
        )),
    }
}
