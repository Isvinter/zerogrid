//! A single sentence from further on is no text: it tells how something ended that nobody
//! has begun.

use super::*;

/// Against the fixed rules.
const WRONG: &str = "Am 9. August lag der Musterkogel am Weg.";
const USELESS: &str =
    "1 Kapiteltext ist schlicht geblieben: Das Modell schrieb nichts Brauchbares.";

/// Lets only this sentence stand.
fn only(good: &str) -> impl Fn(&str, &str) -> Result<Proof, ModelError> {
    move |_, sentence| match sentence == good {
        true => Ok(Proof::Stands),
        false => Ok(Proof::Fails(String::new())),
    }
}

fn answers(text: &str, times: usize) -> Vec<Result<String, ModelError>> {
    (0..times).map(|_| Ok(text.to_owned())).collect()
}

#[track_caller]
fn stays_plain(outcome: &Outcome) {
    assert_eq!(outcome.texts, [PLAIN]);
    assert_eq!(outcome.problems, [USELESS]);
    assert_eq!(outcome.done[&Uuid::from_u128(1)], finished(None, true));
}

/// What was kept, as the next run reads it.
fn read_back(done: &ChapterTexts) -> ChapterTexts {
    serde_json::from_str(&serde_json::to_string(done).unwrap()).unwrap()
}

/// Goes on with what is there; the writer has nothing better.
fn gone_on(done: &ChapterTexts, stands: &str, answers: Vec<Result<String, ModelError>>) -> Outcome {
    let proof = only(stands);
    let models = Models::new(answers, &proof);
    let mut done = read_back(done);
    play(&[subject(1)], &models, true, OnGone::Plain, &mut done).unwrap()
}

fn kept(text: ChapterText) -> ChapterTexts {
    ChapterTexts::from([(Uuid::from_u128(1), text)])
}

#[test]
fn a_last_sentence_alone_is_no_text() {
    let one = text(&[START, PEAK, END]);
    for last in [PEAK, END] {
        let proof = only(last);
        stays_plain(&told(&Models::new(answers(&one, 3), &proof)));
    }
    // The first one alone is a text.
    let proof = only(START);
    let outcome = told(&Models::new(answers(&one, 3), &proof));
    assert_eq!(outcome.texts, [START]);
    assert!(outcome.problems.is_empty());
}

#[test]
fn a_last_sentence_left_by_the_fixed_rules_is_no_text_either() {
    let one = text(&[WRONG, "Danach kamen 999 Kehren.", END]);
    let models = Models::new(answers(&one, 2), &no_rain);
    stays_plain(&told(&models));
    // Nobody has to read it.
    assert_eq!(models.course(), "ww");
}

#[test]
fn the_rules_may_take_the_beginning_and_the_prover_the_end() {
    let one = text(&[WRONG, PEAK, END]);
    for left in [PEAK, END] {
        let proof = only(left);
        stays_plain(&told(&Models::new(answers(&one, 6), &proof)));
    }
    // Two sentences are a text without it.
    let models = Models::new(answers(&one, 2), &no_rain);
    assert_eq!(told(&models).texts, [text(&[PEAK, END])]);
}

#[test]
fn a_stop_between_the_two_makes_no_difference() {
    let one = text(&[WRONG, PEAK, END]);
    let begins = |_: &str, sentence: &str| match sentence == PEAK {
        true => Ok(Proof::Stands),
        false => gone(),
    };
    let models = Models::new(answers(&one, 2), &begins);
    let mut done = ChapterTexts::new();
    let halted = play(&[subject(1)], &models, true, OnGone::Stop, &mut done);
    assert!(matches!(halted, Err(Halt::Gone)));
    assert_eq!(stages(&done), "d");
    stays_plain(&gone_on(&done, PEAK, answers(&one, 4)));

    // Or nobody was there to read it in the first run.
    let models = Models::new(answers(&one, 2), &no_rain);
    let mut done = ChapterTexts::new();
    let outcome = play(&[subject(1)], &models, false, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [text(&[PEAK, END])]);
    stays_plain(&gone_on(&done, PEAK, answers(&one, 4)));
}

#[test]
fn the_facts_of_today_may_take_the_beginning() {
    let one = text(&[WRONG, PEAK, END]);
    for old in [draft(&one), finished(Some(&one), false)] {
        stays_plain(&gone_on(&kept(old), PEAK, answers(&one, 4)));
    }
    // Then a single sentence is not even read, but the chapter written anew.
    let one = text(&[WRONG, END]);
    let good = text(&[START, PEAK, END]);
    let models = Models::new(answers(&good, 1), &no_rain);
    let mut done = kept(draft(&one));
    let outcome = play(&[subject(1)], &models, true, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [good]);
    assert_eq!(models.course(), "wppp");
}

#[test]
fn a_first_sentence_is_known_whatever_is_around_it() {
    let start = "Im August ging es früh mit dem Rad los, und bald kam der Gegenwind dazu.";
    let one = text(&[start, WRONG, "Danach kamen 999 Kehren."]);
    for written in [
        format!("„{one}“"),
        format!("\"{one}\""),
        format!("Text: {one}"),
        format!("**{one}**"),
        format!("**Text:** {one}"),
        format!("# {one}"),
        format!("_{one}_"),
        one.replace(' ', "  "),
        one.replace("mit dem", "mit\u{a0}dem"),
        one.replace("Gegenwind", "Gegen\u{ad}wind"),
        one.replace('ü', "u\u{308}"),
    ] {
        let models = Models::new(answers(&written, 2), &no_rain);
        assert_eq!(told(&models).texts, [start], "{written}");
    }
}

#[test]
fn each_turn_has_its_own_beginning() {
    let (whole, headless) = (text(&[START, PEAK, END]), text(&[WRONG, PEAK, END]));
    let proof = only(START);
    // What stood in the first turn is not lost by the second, nor is the second blamed for
    // the first.
    for order in [
        [&whole, &headless, &headless, &headless, &headless].to_vec(),
        [&headless, &headless, &whole, &headless, &headless].to_vec(),
        [&headless, &headless, &headless, &headless, &whole].to_vec(),
    ] {
        let answers = order.into_iter().map(|text| Ok(text.clone())).collect();
        let outcome = told(&Models::new(answers, &proof));
        assert_eq!(outcome.texts, [START]);
        assert!(outcome.problems.is_empty());
    }
}

#[test]
fn a_text_of_one_sentence_stays_one() {
    let one = "Im August ging es mit dem Rad an den Hafen, und dort gab es ein Eis.";
    let models = Models::new(answers(one, 1), &no_rain);
    assert_eq!(told(&models).texts, [one]);
    let outcome = gone_on(&kept(draft(one)), one, Vec::new());
    assert_eq!(outcome.texts, [one]);
}

#[test]
fn what_was_kept_before_has_its_beginning() {
    let one = text(&[START, END]);
    for old in [draft(&one), finished(Some(&one), false)] {
        let mut json = serde_json::to_value(kept(old)).unwrap();
        let chapter = &mut json[Uuid::from_u128(1).to_string()];
        let is_draft = chapter.get("Draft").is_some();
        let holds = match is_draft {
            true => &mut chapter["Draft"]["reading"],
            false => &mut chapter["Finished"],
        };
        assert!(holds.as_object_mut().unwrap().remove("headless").is_some());
        let old: ChapterTexts = serde_json::from_value(json).unwrap();
        let outcome = gone_on(&old, START, answers(&one, 2));
        assert_eq!(outcome.texts, [START]);
    }
}
