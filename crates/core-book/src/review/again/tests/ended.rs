//! When nobody is asked any more.

use super::*;

/// Three rounds: the writer invents rain each time.
fn rounds() -> Vec<Result<String, ModelError>> {
    let other = RAIN.replace("leiser", "starker");
    vec![
        Ok(text(&[START, RAIN, END])),
        Ok(text(&[START, &other, END])),
        Ok(text(&[START, &other, PEAK])),
    ]
}

#[test]
fn it_ends_after_three_rounds() {
    let told = told();
    let models = Models::new(rounds(), &no_rain);
    let made = run(&of(&told, PLAIN, None), &models).unwrap();
    assert_eq!(made, Some(text(&[START, PEAK])));
    assert_eq!(models.course(), "wpppwpwp");
    let back = &models.orders()[1];
    let rule = "Was nicht in den Fakten steht, lass weg, und erfinde nichts anderes dafür.";
    assert!(back.contains(rule), "{back}");
}

#[test]
fn a_model_that_is_gone_ends_it() {
    let told = told();
    let wrong = END.replace("300", "310");
    for answers in [
        vec![gone()],
        vec![broken(), gone()],
        // Also if something is left of what it wrote.
        vec![Ok(text(&[START, &wrong])), gone()],
        vec![rounds().remove(0), gone()],
    ] {
        let models = Models::new(answers, &no_rain);
        let halted = run(&of(&told, PLAIN, Some(WISH)), &models);
        assert!(matches!(halted, Err(Halt::Gone)), "{halted:?}");
    }
    let read = Cell::new(0);
    let proof = |facts: &str, sentence: &str| {
        read.set(read.get() + 1);
        match read.get() {
            1 => no_rain(facts, sentence),
            _ => gone(),
        }
    };
    let models = Models::new(rounds(), &proof);
    let halted = run(&of(&told, PLAIN, None), &models);
    assert!(matches!(halted, Err(Halt::Gone)), "{halted:?}");
    assert_eq!(models.course(), "wpp");
}

/// Stops the work with the answer number `last`.
struct Stopping<'a> {
    models: Models<'a>,
    stop: AtomicBool,
    last: usize,
}

impl Stopping<'_> {
    fn answered<T>(&self, answer: T) -> T {
        let is_last = self.models.course().len() == self.last;
        self.stop.store(is_last, Ordering::Relaxed);
        answer
    }
}

impl Writer for Stopping<'_> {
    fn write(&self, order: &str, jpeg: Option<&[u8]>) -> Result<String, ModelError> {
        self.answered(Pen(&self.models).write(order, jpeg))
    }
}

impl Prover for Stopping<'_> {
    fn proves(&self, facts: &str, sentence: &str) -> Result<Proof, ModelError> {
        self.answered(Eye(&self.models).proves(facts, sentence))
    }
}

#[test]
fn stopped_at_any_answer_it_asks_no_more() {
    let told = told();
    let stopped = |last: usize| {
        let models = Stopping {
            models: Models::new(rounds(), &no_rain),
            stop: AtomicBool::new(last == 0),
            last,
        };
        let writers = ReviewWriters {
            writer: Some(&models),
            prover: Some(&models),
        };
        let made = rewrite_chapter(&of(&told, PLAIN, None), &writers, &models.stop);
        (made, models.models.course().len())
    };
    for last in 0..8 {
        let (halted, asked) = stopped(last);
        assert!(matches!(halted, Err(Halt::Stopped)), "{last}: {halted:?}");
        assert_eq!(asked, last);
    }
    // With the last answer it is done.
    assert!(stopped(8).0.unwrap().is_some());
}

#[test]
fn without_one_of_the_models_nobody_is_asked() {
    let told = told();
    let models = Models::new(vec![], &no_rain);
    let (pen, eye) = (Pen(&models), Eye(&models));
    for (writer, prover) in [
        (Some(&pen as &dyn Writer), None),
        (None, Some(&eye as &dyn Prover)),
        (None, None),
    ] {
        let writers = ReviewWriters { writer, prover };
        let stop = AtomicBool::new(false);
        let made = rewrite_chapter(&of(&told, PLAIN, Some(WISH)), &writers, &stop);
        assert_eq!(made.unwrap(), None);
    }
    assert_eq!(models.course(), "");
}

#[test]
fn if_nothing_passes_there_is_no_proposal() {
    let told = told();
    let bad = text(&[START, END]);
    let answer = again(&of(&told, PLAIN, None), &[&*bad; 3], |_, _| false);
    // Not the plain text either.
    assert_eq!(answer.text, None);
}
