//! What the models have a part in.

use super::*;

const UNREAD: &str = "3 Kapiteltexte sind schlicht geblieben: Kein Modell hat sie geschrieben \
    und geprüft.";

#[test]
fn a_model_judges_all_photos_of_the_lists_and_tells_the_chapters() {
    needs_ffmpeg!();
    let files = Files::year(3);
    let model = Model::new();
    let (review, remarks) = files.of_kind(ReviewKind::Mixed, &model.all());
    assert_eq!(texts(&review), [TOLD; 3]);
    // Ski 9, bike 12, family 6 and 4; three texts of two sentences.
    assert_eq!(model.asked(), [31, 3, 6]);
    assert_eq!(remarks, Vec::<String>::new());
}

#[test]
fn without_a_prover_no_text_of_a_model_is_printed() {
    needs_ffmpeg!();
    let files = Files::year(1);
    let model = Model::new();
    let (kind, run) = (ReviewKind::Mixed, to_the_end());
    let outline = outlined(&files.input, kind);
    let writes = || ReviewHelpers {
        judge: None,
        writers: ReviewWriters {
            writer: Some(&model),
            prover: None,
        },
    };
    let make = |helpers: &ReviewHelpers, done: &mut ReviewDone| {
        let made = files.make("made", &order(kind), &outline, helpers, done, &run);
        made.unwrap()
    };
    let mut done = ReviewDone::default();
    let (review, remarks) = make(&writes(), &mut done);
    assert!(texts(&review).contains(&PLAIN_BIKE));
    assert!(!texts(&review).contains(&TOLD));
    assert!(remarks.contains(&UNREAD.to_owned()), "{remarks:?}");
    let unjudged = "Kein Modell hat die Fotos bewertet: Schärfe und Licht haben entschieden.";
    assert!(remarks.contains(&unjudged.to_owned()), "{remarks:?}");
    assert_eq!(model.asked(), [0; 3]);

    // Neither what a run before left.
    let (mut whole, _) = (ReviewDone::default(), make(&model.all(), &mut done));
    whole.clone_from(&done);
    let unproved = |text: ChapterText| {
        let mut done = whole.clone();
        done.texts
            .values_mut()
            .for_each(|kept| *kept = text.clone());
        done
    };
    let draft = ChapterText::Draft {
        text: TOLD.into(),
        reading: Reading::default(),
    };
    let finished = ChapterText::Finished {
        text: Some(TOLD.into()),
        proved: false,
        headless: false,
    };
    for text in [draft, finished] {
        let mut done = unproved(text);
        let before = done.clone();
        let (review, remarks) = make(&NOBODY, &mut done);
        assert!(!texts(&review).contains(&TOLD));
        assert!(remarks.contains(&UNREAD.to_owned()), "{remarks:?}");
        // Somebody may still read it.
        assert_eq!(done, before);
    }
    // But what was read counts.
    let (review, remarks) = make(&NOBODY, &mut whole);
    assert_eq!(texts(&review), [TOLD; 3]);
    assert_eq!(remarks, Vec::<String>::new());
}

#[test]
fn a_chapter_whose_facts_changed_is_told_anew() {
    needs_ffmpeg!();
    let files = Files::year(1);
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&files.input, kind);
    let mut done = ReviewDone::default();
    let mut asked = |outline: &Outline| {
        let (model, run) = (Model::new(), to_the_end());
        let made = files.make("made", &order(kind), outline, &model.all(), &mut done, &run);
        assert_eq!(texts(&made.unwrap().0), [TOLD; 3]);
        model.asked()
    };
    assert_eq!(asked(&outline), [23, 3, 6]);
    assert_eq!(asked(&outline), [0; 3]);
    // By one the user wrote, by a day less, by another title.
    outline.chapters[2].keywords = "Regen und Kuchen".into();
    assert_eq!(asked(&outline), [0, 1, 2]);
    outline.chapters[2].days[3].ticked = false;
    assert_eq!(asked(&outline), [0, 1, 2]);
    outline.chapters[0].title = "Schnee".into();
    outline.chapters[0].own_title = true;
    assert_eq!(asked(&outline), [0, 1, 2]);
    // A chapter that is left out for a while keeps its text.
    outline.chapters[0].ticked = false;
    let (model, run) = (Model::new(), to_the_end());
    let made = files.make(
        "made",
        &order(kind),
        &outline,
        &model.all(),
        &mut done,
        &run,
    );
    assert_eq!(texts(&made.unwrap().0), [TOLD; 2]);
    outline.chapters[0].ticked = true;
    let made = files.make(
        "made",
        &order(kind),
        &outline,
        &model.all(),
        &mut done,
        &run,
    );
    assert_eq!(texts(&made.unwrap().0), [TOLD; 3]);
    assert_eq!(model.asked(), [0; 3]);
}

#[test]
fn a_chapter_with_nothing_left_to_tell_is_plain_again() {
    needs_ffmpeg!();
    let mut files = Files::year(1);
    // On ski nothing was seen but that.
    for photo in &mut files.input.photos {
        if photo.words.iter().any(|word| word == "Skitour") {
            photo.words.truncate(1);
        }
    }
    let kind = ReviewKind::Mixed;
    let mut outline = outlined(&files.input, kind);
    let (model, mut done) = (Model::new(), ReviewDone::default());
    let mut make = |outline: &Outline| {
        let run = to_the_end();
        let made = files.make("made", &order(kind), outline, &model.all(), &mut done, &run);
        made.unwrap()
    };
    let first = make(&outline);
    assert_eq!(texts(&first.0)[1..], [TOLD; 2]);
    assert_ne!(texts(&first.0)[0], TOLD);
    outline.chapters[0].keywords = "Emmas erste Skitage".into();
    assert_eq!(texts(&make(&outline).0), [TOLD; 3]);
    outline.chapters[0].keywords.clear();
    assert!(make(&outline) == first);
    // Nothing of it waits for another time.
    let id = outline.chapters[0].id;
    assert!(!done.texts.contains_key(&id) && !done.facts.contains_key(&id));
}

/// One settlement near home, and nothing else.
struct Heimdorf;

impl Ground for Heimdorf {
    fn places(&self, at: [f64; 2], within_m: f64) -> Vec<Place> {
        let town = Place {
            name: "Heimdorf".into(),
            kind: crate::review::PlaceKind::Town,
            at: km(1.0),
            ele: None,
        };
        let away = crate::review::home::metres(at, town.at);
        (away <= within_m).then_some(town).into_iter().collect()
    }

    fn heights(&self, _: u8, _: u32, _: u32) -> Option<Heights> {
        None
    }
}

/// It may say the name that a note of its chapter has.
#[test]
fn a_text_from_before_the_maps_were_there_is_told_anew() {
    needs_ffmpeg!();
    let mut files = Files::year(1);
    files.input.tours[0].notes = vec!["Mit dem Zug nach Heimdorf".into()];
    let kind = ReviewKind::Mixed;
    let outline = outlined(&files.input, kind);
    let mut done = ReviewDone::default();
    let mut asked = |files: &Files| {
        let (model, run) = (Model::new(), to_the_end());
        let made = files.make(
            "made",
            &order(kind),
            &outline,
            &model.all(),
            &mut done,
            &run,
        );
        made.unwrap();
        model.asked()
    };
    assert_eq!(asked(&files), [23, 3, 6]);
    files.ground = Box::new(Heimdorf);
    // Only the chapter with that note.
    assert_eq!(asked(&files), [0, 1, 2]);
    assert_eq!(asked(&files), [0; 3]);
}
