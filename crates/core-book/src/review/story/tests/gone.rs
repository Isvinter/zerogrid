use super::*;

/// Two chapters with these answers, with both ways to go on without a model.
fn both_ways(
    texts: &dyn Fn() -> Vec<Result<String, ModelError>>,
    proof: &dyn Fn(&str, &str) -> Result<Proof, ModelError>,
) -> (Outcome, ChapterTexts) {
    let subjects = [subject(1), subject(2)];
    let mut done = ChapterTexts::new();
    let halted = play(
        &subjects,
        &Models::new(texts(), proof),
        true,
        OnGone::Stop,
        &mut done,
    );
    assert!(matches!(halted, Err(Halt::Gone)));
    let models = Models::new(texts(), proof);
    let outcome = play(
        &subjects,
        &models,
        true,
        OnGone::Plain,
        &mut ChapterTexts::new(),
    )
    .unwrap();
    assert!(!outcome.problems.concat().contains("secret"));
    (outcome, done)
}

#[test]
fn a_writer_gone_from_the_start_leaves_plain_texts() {
    let (outcome, done) = both_ways(&|| vec![gone()], &no_rain);
    assert_eq!(outcome.texts, [PLAIN, PLAIN]);
    assert_eq!(
        outcome.problems,
        ["2 Kapiteltexte sind schlicht geblieben: Das Modell antwortet nicht mehr."]
    );
    assert!(outcome.done.is_empty() && done.is_empty());
}

#[test]
fn a_writer_gone_in_between_leaves_what_it_wrote() {
    let good = text(&[START, PEAK, END]);
    let (outcome, _) = both_ways(&|| vec![Ok(good.clone()), gone()], &no_rain);
    assert_eq!(outcome.texts, [good.as_str(), PLAIN]);
    assert_eq!(stages(&outcome.done), "f");
    assert_eq!(
        outcome.problems,
        ["1 Kapiteltext ist schlicht geblieben: Das Modell antwortet nicht mehr."]
    );
}

#[test]
fn a_writer_gone_when_sentences_come_back_leaves_what_stands() {
    let good = text(&[START, PEAK, END]);
    let answers = || vec![Ok(text(&[START, RAIN, END])), Ok(good.clone()), gone()];
    let (outcome, done) = both_ways(&answers, &no_rain);
    assert_eq!(outcome.texts, [text(&[START, END]), good]);
    // The shorter one may still become better another time.
    assert_eq!([stages(&outcome.done), stages(&done)], ["df", "df"]);
    assert_eq!(
        outcome.problems,
        ["1 Kapiteltext ist kürzer geblieben: Das Modell antwortet nicht mehr."]
    );
}

#[test]
fn what_nobody_could_read_is_not_printed() {
    let good = text(&[START, PEAK, END]);
    let answers = || vec![Ok(good.clone()), Ok(good.clone())];
    // From the start.
    let (outcome, done) = both_ways(&answers, &|_, _| gone());
    assert_eq!(outcome.texts, [PLAIN, PLAIN]);
    assert_eq!([stages(&outcome.done), stages(&done)], ["dd", "dd"]);
    // After one chapter and a sentence.
    let left = Cell::new(4);
    let proof = |_: &str, _: &str| {
        left.set(left.get() - 1);
        match left.get() {
            // It starts anew for the second way.
            0 => {
                left.set(5);
                gone()
            }
            _ => Ok(Proof::Stands),
        }
    };
    let (outcome, done) = both_ways(&answers, &proof);
    assert_eq!(outcome.texts, [good.clone(), START.into()]);
    assert_eq!([stages(&outcome.done), stages(&done)], ["fd", "fd"]);
}

#[test]
fn once_nobody_reads_nothing_is_written_again() {
    let bad = || Ok(text(&[START, RAIN, END]));
    let read = Cell::new(0);
    let proof = |facts: &str, sentence: &str| {
        read.set(read.get() + 1);
        match read.get() {
            0..=3 => no_rain(facts, sentence),
            _ => gone(),
        }
    };
    let models = Models::new(vec![bad(), bad()], &proof);
    let subjects = [subject(1), subject(2)];
    let mut done = ChapterTexts::new();
    let outcome = play(&subjects, &models, true, OnGone::Plain, &mut done).unwrap();
    assert_eq!(models.course(), "wwpppp");
    assert_eq!(outcome.texts, [text(&[START, END]), PLAIN.into()]);
    assert_eq!(outcome.problems.len(), 2);
    assert_eq!(stages(&done), "dd");
}

#[test]
fn what_is_left_of_a_text_outlives_its_writer() {
    let bad = || Ok(text(&[START, PEAK, &END.replace("300", "310")]));
    let models = Models::new(vec![bad(), gone()], &no_rain);
    let outcome = told(&models);
    assert_eq!(outcome.texts, [text(&[START, PEAK])]);
    assert!(outcome.problems.is_empty());
    // Also if the run stops for the next chapter.
    let models = Models::new(vec![bad(), gone()], &no_rain);
    let mut done = ChapterTexts::new();
    let subjects = [subject(1), subject(2)];
    let halted = play(&subjects, &models, true, OnGone::Stop, &mut done);
    assert!(matches!(halted, Err(Halt::Gone)));
    assert_eq!(stages(&done), "d");
}
