//! A run that stops, by the user or as a model is gone, and goes on later.

use super::*;

/// Goes on from `done`, which afterwards is what was kept last, as it is read back
/// from a file, and stops after so many units; 0: never.
fn go_on(
    files: &Files,
    folder: &str,
    model: &Model,
    done: &mut ReviewDone,
    units: usize,
) -> Produced {
    let stop = AtomicBool::new(false);
    let kept = Mutex::new((0, serde_json::to_string(done).unwrap()));
    let keep = |done: &ReviewDone| {
        let mut kept = kept.lock().unwrap();
        *kept = (kept.0 + 1, serde_json::to_string(done).unwrap());
        if kept.0 == units {
            stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    };
    let run = ReviewRun {
        progress: &|_, _, _| {},
        keep: &keep,
        stop: &stop,
        on_gone: OnGone::Stop,
    };
    let kind = ReviewKind::Outdoor;
    let outline = outlined(&files.input, kind);
    let made = files.make(folder, &order(kind), &outline, &model.all(), done, &run);
    *done = serde_json::from_str(&kept.into_inner().unwrap().1).unwrap();
    made
}

#[test]
fn stopped_anywhere_and_resumed_it_is_the_same_pdf() {
    needs_ffmpeg!();
    let files = Files::year(1);
    let model = Model::new();
    let (whole, _) = go_on(&files, "whole", &model, &mut ReviewDone::default(), 0).unwrap();
    let pdf = files.pdf("whole", &whole);
    let in_one_go = model.asked();
    assert_eq!(in_one_go, [13, 2, 4]);
    // 13 photos, 13 marks, two drafts, four sentences, two texts.
    let all = 34;
    for units in 1..all {
        let folder = format!("stopped-{units}");
        let (model, mut done) = (Model::new(), ReviewDone::default());
        let first = go_on(&files, &folder, &model, &mut done, units);
        assert!(matches!(first, Err(Halt::Stopped)), "{units}: {first:?}");
        let (resumed, _) = go_on(&files, &folder, &model, &mut done, 0).unwrap();
        assert_eq!(resumed, whole, "{units}");
        assert!(files.pdf(&folder, &resumed) == pdf, "{units}");
        // Nothing was asked twice.
        assert_eq!(model.asked(), in_one_go, "{units}");
    }
    let (model, mut done) = (Model::new(), ReviewDone::default());
    let last = go_on(&files, "last", &model, &mut done, all);
    assert!(matches!(last, Err(Halt::Stopped)), "{last:?}");
}

#[test]
fn the_same_input_and_work_give_the_same_pdf() {
    needs_ffmpeg!();
    let files = Files::year(2);
    let (model, mut done) = (Model::new(), ReviewDone::default());
    let (first, _) = go_on(&files, "one", &model, &mut done, 0).unwrap();
    let kept = done.clone();
    let (again, _) = go_on(&files, "one", &model, &mut done, 0).unwrap();
    assert_eq!(done, kept);
    assert_eq!(first, again);
    let (anew, _) = go_on(&files, "two", &model, &mut ReviewDone::default(), 0).unwrap();
    let pdf = files.pdf("one", &first);
    assert!(pdf == files.pdf("one", &again) && pdf == files.pdf("two", &anew));
}

#[test]
fn when_a_model_goes_it_stops_or_goes_on_without() {
    needs_ffmpeg!();
    let files = Files::year(1);
    // Among the marks, while writing, while reading.
    for answers in [2, 14, 16] {
        let mut done = ReviewDone::default();
        let model = Model::gone_after(answers);
        let halt = go_on(&files, "gone", &model, &mut done, 0).unwrap_err();
        assert!(matches!(halt, Halt::Gone), "{halt:?}");

        // Later it is there again.
        let made = go_on(&files, "gone", &Model::new(), &mut done, 0);
        assert_eq!(texts(&made.unwrap().0), [TOLD, TOLD]);

        // Whoever does not want to be asked is told, but nobody goes on without the marks.
        let model = Model::gone_after(answers);
        if answers == 2 {
            let kind = ReviewKind::Outdoor;
            let outline = outlined(&files.input, kind);
            let (mut done, run) = (ReviewDone::default(), to_the_end());
            let made = files.make(
                "plain",
                &order(kind),
                &outline,
                &model.all(),
                &mut done,
                &run,
            );
            assert!(matches!(made, Err(Halt::Gone)));
            continue;
        }
        let (review, remarks) = files.of_kind(ReviewKind::Outdoor, &model.all());
        assert!(texts(&review).iter().any(|text| *text != TOLD));
        assert!(
            remarks.iter().any(|r| r.contains("antwortet nicht mehr")),
            "{remarks:?}"
        );
        tells_nothing_private(&remarks);
    }
}

#[test]
fn the_user_hears_of_each_stage_in_turn() {
    needs_ffmpeg!();
    let files = Files::year(1);
    let told = Mutex::new(Vec::new());
    let run = ReviewRun {
        progress: &|stage, n, all| told.lock().unwrap().push((stage, n, all)),
        ..to_the_end()
    };
    let (kind, model) = (ReviewKind::Outdoor, Model::new());
    let outline = outlined(&files.input, kind);
    let mut done = ReviewDone::default();
    let made = files.make(
        "made",
        &order(kind),
        &outline,
        &model.all(),
        &mut done,
        &run,
    );
    made.unwrap();
    let photos = (1..=13).map(|n| (Stage::Photos, n, 13));
    let marks = (0..=13).map(|n| (Stage::Judge, n, 13));
    let texts = (0..=4).map(|n| (Stage::Texts, n, 4));
    let expected: Vec<_> = photos.chain(marks).chain(texts).collect();
    assert_eq!(told.into_inner().unwrap(), expected);
}
