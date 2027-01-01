use std::cell::RefCell;
use std::sync::atomic::Ordering;

use super::testing::*;
use super::*;
use crate::checks::Unsaid;
use crate::model::{ModelError, Proof};

mod beginning;
mod course;
mod going_on;
mod gone;
mod proving;
mod stopped;
mod writing;

fn subject(id: u128) -> Subject {
    Subject {
        id: Uuid::from_u128(id),
        title: "Mit dem Rad im August".into(),
        facts: FACTS.into(),
        plain: PLAIN.into(),
        unsaid: Unsaid::nothing(),
        again: None,
    }
}

struct Outcome {
    texts: Vec<String>,
    problems: Vec<String>,
    done: ChapterTexts,
    /// What was there each time it was kept: `d`rafts and `f`inished texts.
    kept: Vec<String>,
    steps: Vec<(usize, usize)>,
}

/// By chapter, whether there is a `d`raft or a `f`inished text.
fn stages(done: &ChapterTexts) -> String {
    let stage = |text: &ChapterText| match text {
        ChapterText::Draft { .. } => 'd',
        ChapterText::Finished { .. } => 'f',
    };
    done.values().map(stage).collect()
}

/// One nobody has begun to read.
fn draft(text: &str) -> ChapterText {
    ChapterText::Draft {
        text: text.to_owned(),
        reading: Reading::default(),
    }
}

fn finished(text: Option<&str>, proved: bool) -> ChapterText {
    ChapterText::Finished {
        text: text.map(str::to_owned),
        proved,
        headless: false,
    }
}

fn play(
    subjects: &[Subject],
    models: &Models,
    proves: bool,
    on_gone: OnGone,
    done: &mut ChapterTexts,
) -> Result<Outcome, Halt> {
    let (pen, eye) = (Pen(models), Eye(models));
    let writers = ReviewWriters {
        writer: Some(&pen),
        prover: proves.then_some(&eye as &dyn Prover),
    };
    let kept = RefCell::new(Vec::new());
    let steps = RefCell::new(Vec::new());
    let run = TextRun {
        progress: &|stage, i, all| {
            assert_eq!(stage, Stage::Texts);
            steps.borrow_mut().push((i, all));
        },
        keep: &|done| {
            kept.borrow_mut().push(stages(done));
            Ok(())
        },
        stop: &AtomicBool::new(false),
        on_gone,
    };
    let (texts, problems) = write_all(subjects, &writers, done, &run)?;
    Ok(Outcome {
        texts,
        problems,
        done: done.clone(),
        kept: kept.into_inner(),
        steps: steps.into_inner(),
    })
}

/// One chapter with these answers of the writer.
fn told(models: &Models) -> Outcome {
    let mut done = ChapterTexts::new();
    play(&[subject(1)], models, true, OnGone::Plain, &mut done).unwrap()
}
