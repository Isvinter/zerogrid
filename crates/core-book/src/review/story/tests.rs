use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;

use super::*;
use crate::model::{ModelError, Proof};

mod beginning;
mod course;
mod going_on;
mod gone;
mod proving;
mod stopped;
mod writing;

const FACTS: &str = "\
Zeit: 3. bis 8. August
Art: Radtour
Kehren: 300
4. August: Beispielkogel
Stichworte: Gegenwind, Eis am Hafen";
const PLAIN: &str = "Sechs Tage mit dem Rad.";

const START: &str = "Im August ging es mit dem Rad los, und bald kam auch der Gegenwind dazu.";
const RAIN: &str = "Am Morgen fiel leiser Regen auf das Zelt und auf den Weg zum See.";
const THERE: &str = "Dort war Rast.";
const PEAK: &str = "Einmal lag sogar der Beispielkogel am Weg, und wieder ging es weiter.";
const END: &str = "Am Hafen gab es Eis, und 300 Kehren waren geschafft.";

fn text(sentences: &[&str]) -> String {
    sentences.join(" ")
}

/// What was asked, by all models in their order: `w`rite and `p`rove.
type Log = RefCell<Vec<(char, String)>>;

struct Models<'a> {
    log: Log,
    texts: RefCell<VecDeque<Result<String, ModelError>>>,
    /// Says what is wrong with a sentence.
    proof: &'a dyn Fn(&str, &str) -> Result<Proof, ModelError>,
}

struct Pen<'a>(&'a Models<'a>);
struct Eye<'a>(&'a Models<'a>);

impl Writer for Pen<'_> {
    fn write(&self, order: &str, jpeg: Option<&[u8]>) -> Result<String, ModelError> {
        assert!(jpeg.is_none());
        self.0.log.borrow_mut().push(('w', order.to_owned()));
        let answer = self.0.texts.borrow_mut().pop_front();
        answer.expect("the writer is asked too often")
    }
}

impl Prover for Eye<'_> {
    fn proves(&self, facts: &str, sentence: &str) -> Result<Proof, ModelError> {
        self.0.log.borrow_mut().push(('p', sentence.to_owned()));
        (self.0.proof)(facts, sentence)
    }
}

impl<'a> Models<'a> {
    fn new(
        texts: Vec<Result<String, ModelError>>,
        proof: &'a dyn Fn(&str, &str) -> Result<Proof, ModelError>,
    ) -> Self {
        Models {
            log: Log::default(),
            texts: RefCell::new(texts.into()),
            proof,
        }
    }

    /// Who was asked, in order.
    fn course(&self) -> String {
        self.log.borrow().iter().map(|(who, _)| who).collect()
    }

    fn orders(&self) -> Vec<String> {
        self.of('w')
    }

    fn read(&self) -> Vec<String> {
        self.of('p')
    }

    fn of(&self, wanted: char) -> Vec<String> {
        let log = self.log.borrow();
        let of = log.iter().filter(|(who, _)| *who == wanted);
        of.map(|(_, what)| what.clone()).collect()
    }
}

fn gone<T>() -> Result<T, ModelError> {
    Err(ModelError::Gone("secret words".into()))
}

fn broken<T>() -> Result<T, ModelError> {
    Err(ModelError::Answer("secret words".into()))
}

/// Finds the rain, and what is said of the place alone.
fn no_rain(_: &str, sentence: &str) -> Result<Proof, ModelError> {
    Ok(match sentence.contains("Regen") {
        true => Proof::Fails("Der Regen steht <b>nicht</b> da.".into()),
        false => Proof::Stands,
    })
}

fn subject(id: u128) -> Subject {
    Subject {
        id: Uuid::from_u128(id),
        title: "Mit dem Rad im August".into(),
        facts: FACTS.into(),
        plain: PLAIN.into(),
        unsaid: Unsaid::nothing(),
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
