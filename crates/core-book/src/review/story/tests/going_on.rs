use super::*;

#[test]
fn what_is_done_is_not_asked_for_again() {
    let first = text(&[START, END]);
    let mut done = ChapterTexts::from([
        (Uuid::from_u128(1), finished(Some(&first), true)),
        (Uuid::from_u128(2), finished(None, true)),
    ]);
    let good = text(&[START, PEAK, END]);
    let models = Models::new(vec![Ok(good.clone())], &no_rain);
    let subjects = [subject(1), subject(2), subject(3)];
    let outcome = play(&subjects, &models, true, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [first, PLAIN.into(), good]);
    assert_eq!(outcome.problems.len(), 1);
    assert_eq!(outcome.steps[0], (4, 6));
    assert_eq!(models.course(), "wppp");
    let models = Models::new(Vec::new(), &no_rain);
    let again = play(&subjects, &models, true, OnGone::Stop, &mut done).unwrap();
    assert_eq!(again.texts, outcome.texts);
    assert_eq!(models.course(), "");
}

#[test]
fn it_stops_before_the_next_request_and_keeps_what_is_finished() {
    let stop = AtomicBool::new(false);
    let proof = |_: &str, sentence: &str| {
        // The last sentence of the first chapter.
        stop.store(sentence == END, Ordering::Relaxed);
        Ok(Proof::Stands)
    };
    let good = text(&[START, PEAK, END]);
    let models = Models::new(vec![Ok(good.clone()), Ok(good)], &proof);
    let (pen, eye) = (Pen(&models), Eye(&models));
    let writers = ReviewWriters {
        writer: Some(&pen),
        prover: Some(&eye),
    };
    let subjects = [subject(1), subject(2)];
    let mut done = ChapterTexts::new();
    let run = TextRun {
        progress: &|_, _, _| {},
        keep: &|_| Ok(()),
        stop: &stop,
        on_gone: OnGone::Plain,
    };
    let halted = write_all(&subjects, &writers, &mut done, &run);
    assert!(matches!(halted, Err(Halt::Stopped)));
    assert_eq!(
        (models.course().as_str(), stages(&done)),
        ("wwppp", "fd".into())
    );

    stop.store(false, Ordering::Relaxed);
    let failing = TextRun {
        keep: &|_| Err(BookError::Io("the disk is full".into())),
        ..run
    };
    let failed = write_all(&subjects, &writers, &mut done, &failing);
    assert!(matches!(failed, Err(Halt::Failed(BookError::Io(_)))));
}

fn begun(text: &ChapterText) -> ChapterTexts {
    ChapterTexts::from([(Uuid::from_u128(1), text.clone())])
}

#[test]
fn a_draft_is_read_and_not_written_again() {
    let good = text(&[START, PEAK, END]);
    // A text that nobody has read is one, too.
    for kept in [
        ChapterText::Draft(good.clone()),
        finished(Some(&good), false),
    ] {
        let models = Models::new(Vec::new(), &no_rain);
        let mut done = begun(&kept);
        let outcome = play(&[subject(1)], &models, true, OnGone::Stop, &mut done).unwrap();
        assert_eq!(outcome.texts, [good.as_str()]);
        assert_eq!(models.course(), "ppp");
        assert_eq!(done, begun(&finished(Some(&good), true)));
        assert_eq!(outcome.steps, [(1, 2), (2, 2)]);
    }
}

#[test]
fn a_draft_that_fails_goes_back_to_the_writer() {
    let good = text(&[START, PEAK, END]);
    let models = Models::new(vec![Ok(good.clone())], &no_rain);
    let mut done = begun(&finished(Some(&text(&[START, RAIN, END])), false));
    let outcome = play(&[subject(1)], &models, true, OnGone::Stop, &mut done).unwrap();
    assert_eq!(outcome.texts, [good]);
    assert_eq!(models.course(), "pppwp");
}

#[test]
fn a_draft_keeps_the_rules_of_the_facts_of_today() {
    let models = Models::new(Vec::new(), &no_rain);
    let old = text(&[START, &END.replace("300", "310")]);
    let mut done = begun(&ChapterText::Draft(old));
    let outcome = play(&[subject(1)], &models, true, OnGone::Stop, &mut done).unwrap();
    assert_eq!(outcome.texts, [START]);
}

#[test]
fn an_unread_text_is_not_printed_once_somebody_should_read() {
    let good = text(&[START, PEAK, END]);
    let mut done = begun(&finished(Some(&good), false));
    let nobody = |_: &str, _: &str| gone();
    let models = Models::new(Vec::new(), &nobody);
    let outcome = play(&[subject(1)], &models, true, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [PLAIN]);
    assert_eq!(outcome.problems.len(), 1);
    // Without a prover it is as good as any.
    let outcome = play(&[subject(1)], &models, false, OnGone::Plain, &mut done).unwrap();
    assert_eq!(outcome.texts, [good]);
}

#[test]
fn a_draft_needs_no_writer() {
    let draft = text(&[START, RAIN, END]);
    let run = TextRun {
        progress: &|_, _, _| {},
        keep: &|_| Ok(()),
        stop: &AtomicBool::new(false),
        on_gone: OnGone::Stop,
    };
    let models = Models::new(Vec::new(), &no_rain);
    let eye = Eye(&models);
    for (prover, told, stage) in [
        (None, draft.clone(), "f"),
        (Some(&eye as &dyn Prover), text(&[START, END]), "d"),
    ] {
        let writers = ReviewWriters {
            writer: None,
            prover,
        };
        let mut done = begun(&ChapterText::Draft(draft.clone()));
        let (texts, problems) = write_all(&[subject(1)], &writers, &mut done, &run).unwrap();
        assert_eq!(texts, [told]);
        assert!(problems.is_empty());
        assert_eq!(stages(&done), stage);
    }
}

#[test]
fn what_is_kept_is_read_back_and_tells_nothing() {
    let done = ChapterTexts::from([
        (Uuid::from_u128(1), ChapterText::Draft("secret".into())),
        (Uuid::from_u128(2), finished(Some("secret"), true)),
        (Uuid::from_u128(3), finished(None, false)),
    ]);
    let json = serde_json::to_string(&done).unwrap();
    assert_eq!(serde_json::from_str::<ChapterTexts>(&json).unwrap(), done);
    let told = format!("{done:?}");
    assert!(!told.contains("secret") && told.contains("proved: true"));
}
