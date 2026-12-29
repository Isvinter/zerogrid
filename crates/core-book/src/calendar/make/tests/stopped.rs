//! A run that stops, by the user or as the model is gone, and goes on later.

use super::*;

/// Goes on from `done`, which afterwards is what was kept last, as Base reads
/// it back, and stops after so many units.
fn go_on(files: &Files, folder: &str, judge: &Model, done: &mut Done, units: usize) -> Made {
    let stop = AtomicBool::new(false);
    let kept = Mutex::new((0, serde_json::to_string(done).unwrap()));
    let keep = |done: &Done| {
        let mut kept = kept.lock().unwrap();
        *kept = (kept.0 + 1, serde_json::to_string(done).unwrap());
        if kept.0 == units {
            stop.store(true, Ordering::Relaxed);
        }
        Ok(())
    };
    let run = Run {
        progress: &|_, _, _| {},
        keep: &keep,
        stop: &stop,
        on_gone: OnGone::Stop,
    };
    let made = files.make(folder, Some(judge), done, &run);
    *done = serde_json::from_str(&kept.into_inner().unwrap().1).unwrap();
    made
}

type Made = Result<(Calendar, Vec<String>), Halt>;

/// Six photos to begin with, one of them broken, so that the lists are made
/// twice: July then borrows from August.
fn with_a_broken_one() -> Files {
    let mut files = Files::with(&[(1, 2), (7, 1), (8, 3)]);
    let broken = files.of_month(7).next().unwrap();
    std::fs::write(&broken.file, [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]).unwrap();
    files.add((64, 48), at(2026, 1, 20, 700));
    files
}

#[test]
fn stopped_anywhere_and_resumed_it_is_the_same_calendar() {
    needs_ffmpeg!();
    let files = with_a_broken_one();
    let model = Model::default();
    let whole = go_on(&files, "whole", &model, &mut Done::default(), 0).unwrap();
    let in_one_go = model.asked();
    assert_eq!(in_one_go.len(), 6);
    for units in 1.. {
        let folder = format!("stopped-{units}");
        let (model, mut done) = (Model::default(), Done::default());
        let first = go_on(&files, &folder, &model, &mut done, units);
        if units == 13 {
            // Seven photos and six marks: stopped behind the last one, before
            // the photos are spread.
            assert!(matches!(first, Err(Halt::Stopped)));
        }
        if first.is_ok() {
            assert_eq!(units, 14);
            break;
        }
        assert!(matches!(first, Err(Halt::Stopped)), "{units}: {first:?}");
        let resumed = go_on(&files, &folder, &model, &mut done, 0).unwrap();
        assert_eq!(resumed, whole, "{units}");
        // Nothing was asked twice.
        assert_eq!(model.asked(), in_one_go, "{units}");
    }
}

#[test]
fn nothing_is_copied_twice() {
    needs_ffmpeg!();
    let files = with_a_broken_one();
    let mut done = Done::default();
    let mut runs = 0;
    let copies = files.folder("copies").join(PHOTOS);
    let mut written = BTreeMap::new();
    while go_on(&files, "copies", &Model::default(), &mut done, 1).is_err() {
        runs += 1;
        for copy in std::fs::read_dir(&copies).unwrap() {
            let copy = copy.unwrap();
            let changed = copy.metadata().unwrap().modified().unwrap();
            let before = written.entry(copy.path()).or_insert(changed);
            assert_eq!(*before, changed);
        }
    }
    assert!(runs >= 4, "{runs}");
    assert_eq!((written.len(), done.unreadable.len()), (6, 1));
}

#[test]
fn when_the_model_goes_it_stops_or_goes_on_without() {
    needs_ffmpeg!();
    let files = Files::with(&[(1, 3), (2, 3)]);
    let model = Model::gone_after(2);
    let mut done = Done::default();
    let halt = go_on(&files, "copies", &model, &mut done, 0).unwrap_err();
    assert!(matches!(halt, Halt::Gone), "{halt:?}");
    assert_eq!((done.marks.len(), model.asked().len()), (2, 2));

    // The user goes on without it: what is judged counts.
    let mut plain = done.clone();
    let made = files.make("copies", None, &mut plain, &Run::to_the_end());
    let (calendar, _) = made.unwrap();
    assert!(standing(&calendar).len() >= 3);
    assert_eq!(plain, done);

    // Whoever does not want to be asked is told.
    let (model, mut done) = (Model::gone_after(2), Done::default());
    let made = files.make("copies", Some(&model), &mut done, &Run::to_the_end());
    let (_, remarks) = made.unwrap();
    let told = "Das Modell antwortet nicht mehr. 4 Fotos sind ohne Bewertung geblieben.";
    assert!(remarks.contains(&told.to_owned()), "{remarks:?}");
}
