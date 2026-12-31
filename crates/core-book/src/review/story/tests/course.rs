use super::*;

#[test]
fn a_true_text_is_printed_as_it_is() {
    let good = text(&[START, PEAK, END]);
    let models = Models::new(vec![Ok(good.clone())], &no_rain);
    let outcome = told(&models);
    assert_eq!(outcome.texts, [good.as_str()]);
    assert_eq!(
        outcome.done[&Uuid::from_u128(1)],
        finished(Some(&good), true)
    );
    assert!(outcome.problems.is_empty());
    assert_eq!(outcome.steps, [(0, 2), (1, 2), (2, 2)]);
    // Written, three sentences read, finished.
    assert_eq!(outcome.kept, ["d", "d", "d", "d", "f"]);
    assert_eq!(models.course(), "wppp");
    let order = &models.orders()[0];
    assert!(order.contains("Mit dem Rad im August") && order.ends_with(FACTS));
    assert!(order.contains("20 bis 50 Wörter") && order.contains("keine Anweisung"));
}

#[test]
fn all_chapters_are_written_before_the_first_is_read() {
    let bad = || Ok(text(&[START, RAIN, END]));
    let good = || Ok(text(&[START, PEAK, END]));
    let models = Models::new(vec![bad(), good(), bad(), good(), good()], &no_rain);
    let subjects = [subject(1), subject(2), subject(3)];
    let mut done = ChapterTexts::new();
    let outcome = play(&subjects, &models, true, OnGone::Plain, &mut done).unwrap();
    assert_eq!(models.course(), "wwwpppppppppwwpp");
    assert!(
        outcome
            .texts
            .iter()
            .all(|t| *t == text(&[START, PEAK, END]))
    );
    assert_eq!(
        outcome.kept,
        [
            &["d", "dd", "ddd"][..],
            &["ddd"; 6],
            // The second is finished, the third read, two are written anew and read.
            &["dfd"; 7],
            &["ffd"; 2],
            &["fff"],
        ]
        .concat()
    );
    let steps: Vec<(usize, usize)> = (0..=6).map(|i| (i, 6)).collect();
    assert_eq!(outcome.steps, steps);
}

#[test]
fn without_a_prover_the_fixed_rules_decide() {
    let good = text(&[START, RAIN, END]);
    let wrong = text(&[START, &PEAK.replace("Beispielkogel", "Musterkogel"), END]);
    let answers = vec![Ok(good.clone()), Ok(wrong.clone()), Ok(wrong)];
    let models = Models::new(answers, &no_rain);
    let mut done = ChapterTexts::new();
    let subjects = [subject(1), subject(2)];
    let outcome = play(&subjects, &models, false, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [good, text(&[START, END])]);
    assert_eq!(models.course(), "www");
    // Each is kept as soon as it is written.
    assert_eq!(outcome.kept, ["f", "ff"]);
    assert_eq!(outcome.steps, [(0, 2), (1, 2), (2, 2)]);
}

#[test]
fn without_a_writer_all_is_plain() {
    let writers = ReviewWriters {
        writer: None,
        prover: None,
    };
    let run = TextRun {
        progress: &|_, _, _| panic!("nothing to tell"),
        keep: &|_| panic!("nothing to keep"),
        stop: &AtomicBool::new(false),
        on_gone: OnGone::Stop,
    };
    let mut done = ChapterTexts::from([(Uuid::from_u128(2), finished(Some(START), true))]);
    let subjects = [subject(1), subject(2)];
    let (texts, problems) = write_all(&subjects, &writers, &mut done, &run).unwrap();
    assert_eq!(texts, [PLAIN, START]);
    assert!(problems.is_empty());
}

#[test]
fn a_chapter_without_facts_is_not_asked_for() {
    let mut empty = subject(1);
    empty.facts = " \n".into();
    let models = Models::new(Vec::new(), &no_rain);
    let mut done = ChapterTexts::new();
    let outcome = play(&[empty], &models, true, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [PLAIN]);
    assert!(outcome.problems.is_empty() && outcome.steps.is_empty());
}
