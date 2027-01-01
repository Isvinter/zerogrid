//! Played models, and a chapter for them.

use std::cell::RefCell;
use std::collections::VecDeque;

use crate::model::{ModelError, Proof, Prover, Writer};

pub const FACTS: &str = "\
Zeit: 3. bis 8. August
Art: Radtour
Kehren: 300
4. August: Beispielkogel
Stichworte: Gegenwind, Eis am Hafen";
pub const PLAIN: &str = "Sechs Tage mit dem Rad.";

pub const START: &str = "Im August ging es mit dem Rad los, und bald kam auch der Gegenwind dazu.";
pub const RAIN: &str = "Am Morgen fiel leiser Regen auf das Zelt und auf den Weg zum See.";
pub const THERE: &str = "Dort war Rast.";
pub const PEAK: &str = "Einmal lag sogar der Beispielkogel am Weg, und wieder ging es weiter.";
pub const END: &str = "Am Hafen gab es Eis, und 300 Kehren waren geschafft.";

pub fn text(sentences: &[&str]) -> String {
    sentences.join(" ")
}

/// What was asked, by all models in their order: `w`rite and `p`rove.
pub type Log = RefCell<Vec<(char, String)>>;

pub struct Models<'a> {
    log: Log,
    texts: RefCell<VecDeque<Result<String, ModelError>>>,
    /// Says what is wrong with a sentence.
    proof: &'a dyn Fn(&str, &str) -> Result<Proof, ModelError>,
}

pub struct Pen<'a>(pub &'a Models<'a>);
pub struct Eye<'a>(pub &'a Models<'a>);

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
    pub fn new(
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
    pub fn course(&self) -> String {
        self.log.borrow().iter().map(|(who, _)| who).collect()
    }

    pub fn orders(&self) -> Vec<String> {
        self.of('w')
    }

    pub fn read(&self) -> Vec<String> {
        self.of('p')
    }

    fn of(&self, wanted: char) -> Vec<String> {
        let log = self.log.borrow();
        let of = log.iter().filter(|(who, _)| *who == wanted);
        of.map(|(_, what)| what.clone()).collect()
    }
}

pub fn gone<T>() -> Result<T, ModelError> {
    Err(ModelError::Gone("secret words".into()))
}

pub fn broken<T>() -> Result<T, ModelError> {
    Err(ModelError::Answer("secret words".into()))
}

/// Finds the rain, and what is said of the place alone.
pub fn no_rain(_: &str, sentence: &str) -> Result<Proof, ModelError> {
    Ok(match sentence.contains("Regen") {
        true => Proof::Fails("Der Regen steht <b>nicht</b> da.".into()),
        false => Proof::Stands,
    })
}
