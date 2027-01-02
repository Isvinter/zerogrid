//! Whole runs, over the made-up year.

use std::fs;
use std::sync::Mutex;
use std::sync::atomic::AtomicUsize;

use core_book::Progress::{Finished, Unfinished};
use core_book::review::{At, OutlineEdit};
use core_track::Activity;
use ollama_model::server::{Reply, Request, says, sees, status};

use super::*;
use crate::account::tests::ALEX;
use crate::book_models::tests::{helpful, ollama, settings};
use crate::books::tests::{PASSWORD, code, json_of};
use crate::calendars::tests::begin_calendar;
use crate::making::copied;
use crate::reviews::tests::{How, MUCH, PLAIN, Year, date, needs_ffmpeg};

mod changed;
mod refused;

const STOPPED_ONE: ReviewStage = ReviewStage::Book(Unfinished(Why::Stopped));
const FAILED: ReviewStage = ReviewStage::Book(Unfinished(Why::Failed));
const GONE: ReviewStage = ReviewStage::Book(Unfinished(Why::ModelGone));
const WRITTEN: &str = "Im September ging es zu Fuß los, und am Weg standen bald auch die Pilze.";
const DONE: ReviewStage = ReviewStage::Book(Finished);

/// Judges, writes, and finds nothing wrong with what is written.
fn writes(request: &Request) -> Reply {
    let format = request.body["response_format"].to_string();
    if format.contains("steht_da") {
        return says(r#"{"fehler":"","fehlt":"","steht_da":true}"#).into();
    }
    match format == "null" && request.body["logprobs"] != true {
        true => says(WRITTEN).into(),
        false => helpful(request),
    }
}

/// Stops when it hears of this step.
fn stopping<'a>(
    year: &'a Year,
    at: &'static str,
    reached: usize,
) -> impl Fn(&'static str, usize, usize) + Sync + 'a {
    move |stage, done, _| {
        if (stage, done) == (at, reached) {
            year.s.place.books.making().stop();
        }
    }
}

/// With something to tell in the chapter of the hikes.
fn with_a_word(year: &Year) -> Uuid {
    let id = year.composed();
    let words = OutlineEdit::Keywords {
        chapter: year.list(id).chapters[1].id,
        keywords: "Pilze gesucht".to_owned(),
    };
    year.edit(id, words).unwrap();
    id
}

fn first_of(year: &Year, id: Uuid) -> (Uuid, usize) {
    let list = year.list(id);
    (list.chapters[0].id, list.chapters.len())
}

#[test]
fn a_book_is_made_with_models_and_told_step_by_step() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = with_a_word(&year);
    let server = ollama(vec![("m", sees())], writes);
    let seen = Mutex::new(Vec::new());
    let started = year.begin(id);
    assert!(year.open(id).list.is_none());
    year.run(
        &started,
        &How {
            models: Some(&settings(server.address())),
            tell: &|stage, _, _| {
                let mut seen = seen.lock().unwrap();
                if seen.last() != Some(&stage) {
                    seen.push(stage);
                    let overview = json_of(year.reviews().overview(year.scope()));
                    assert_eq!(overview["running"]["review"], serde_json::json!(id));
                    assert_eq!(overview["running"]["stage"], stage);
                }
            },
        },
    );
    let (stage, remarks) = year.state(id);
    assert_eq!((stage, remarks), (DONE, vec![]));
    assert_eq!(
        seen.into_inner().unwrap(),
        ["photos", "judge", "texts", "pages"]
    );
    let review = year.reviews().review(year.scope(), id).unwrap();
    assert_eq!((review.id, review.chapters.len()), (id, 3));
    assert_eq!(review.chapters[1].text, WRITTEN);
    // With what it takes to change it.
    let told = year.reviews().store.told(id).unwrap().unwrap();
    assert_eq!(told.chapters.len(), 3);
    let overview = year.reviews().overview(year.scope());
    assert_eq!(overview.reviews[0].stage, Some("finished"));
    assert!(overview.running.is_none());
    let begun = year.reviews().begin(year.scope(), id, &MUCH);
    assert_eq!(code(begun), "review_finished");
    let refused = year.edit(id, OutlineEdit::TickBetween(false));
    assert_eq!(refused.err().unwrap().code, "review_finished");
    let refused = year.reviews().renew(&year.sources(), id);
    assert_eq!(code(refused), "review_finished");
}

/// The same book comes out, whatever happened on the way.
#[test]
fn stopped_anywhere_it_goes_on_from_there() {
    needs_ffmpeg!();
    let year = Year::new();
    let server = ollama(vec![("m", sees())], writes);
    let settings = settings(server.address());
    let helped = How {
        models: Some(&settings),
        ..PLAIN
    };
    let of = |id| {
        let review = year.reviews().store.review(id).unwrap();
        Review {
            id: Uuid::nil(),
            ..review
        }
    };
    let whole = with_a_word(&year);
    year.run(&year.begin(whole), &helped);
    for (at, reached) in [("photos", 0), ("photos", 3), ("judge", 2), ("texts", 1)] {
        let id = with_a_word(&year);
        let tell = stopping(&year, at, reached);
        year.run(
            &year.begin(id),
            &How {
                tell: &tell,
                ..helped
            },
        );
        assert_eq!(year.state(id), (STOPPED_ONE, vec![]), "{at} {reached}");
        let kept = copied(&year.reviews().store.folder(id));
        assert_eq!(kept > 0, (at, reached) != ("photos", 0), "{at} {reached}");

        // As after a new start, where nothing is in memory.
        let again = Reviews::new(&year.s.place.dir, Default::default());
        let entry = &again.overview(year.scope()).reviews[0];
        assert_eq!((entry.id, entry.stage), (id, Some("stopped")));
        year.s.place.reviews.forget_gathered();
        year.run(&year.begin(id), &helped);
        assert_eq!(year.state(id).0, DONE);
        // Not `assert_eq`: it would print them.
        assert!(of(id) == of(whole), "another one after {at} {reached}");
    }
}

/// Until it is finished the list can be changed.
#[test]
fn a_stopped_one_can_be_changed_and_goes_on() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let (february, _) = first_of(&year, id);
    let tell = stopping(&year, "photos", 3);
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    let off = OutlineEdit::TickChapter {
        chapter: february,
        on: false,
    };
    assert!(!year.edit(id, off).unwrap().chapters[0].ticked);
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(year.state(id).0, DONE);
    let review = year.reviews().store.review(id).unwrap();
    assert_eq!(review.chapters.len(), 2);
}

#[test]
fn a_model_that_goes_silent_leaves_it_for_later() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = with_a_word(&year);
    let asked = AtomicUsize::new(0);
    let server = ollama(vec![("m", sees())], move |request| {
        match asked.fetch_add(1, Ordering::SeqCst) {
            0..3 => writes(request),
            _ => status(404),
        }
    });
    let settings = settings(server.address());
    let how = How {
        models: Some(&settings),
        ..PLAIN
    };
    year.run(&year.begin(id), &how);
    let (stage, remarks) = year.state(id);
    assert_eq!((stage, remarks.len()), (GONE, 1));
    // Its list is there still.
    assert!(year.open(id).list.is_some());
    drop(server);
    year.run(&year.begin(id), &how);
    assert_eq!(
        year.state(id),
        (GONE, vec!["Ollama antwortet nicht.".to_owned()])
    );
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!(stage, DONE);
    let has = |words: &str| remarks.iter().any(|remark| remark.contains(words));
    assert!(
        has("schlicht geblieben") && has("Kein Modell hat die Fotos bewertet"),
        "{remarks:?}"
    );
}

/// The program ended while it stored that the book is finished.
#[test]
fn what_was_only_not_noted_is_finished_with_its_remarks() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.made();
    let (_, remarks) = year.state(id);
    assert!(!remarks.is_empty());
    let store = &year.reviews().store;
    let book = store.review(id).unwrap();
    store.set_stage(id, STOPPED_ONE, remarks.clone()).unwrap();
    // There is a book, so nothing else than its pages.
    let open = year.open(id);
    assert!(open.list.is_none() && open.made.is_some());
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(year.state(id), (DONE, remarks));
    assert!(store.review(id).unwrap() == book);
}

/// What a run says at its end is stored before the book is.
#[test]
fn remarks_are_noted_before_the_book_is_there() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let noted = Mutex::new(None);
    let tell = |stage: &'static str, done: usize, _: usize| {
        if (stage, done) == (PAGES, 0) {
            let is_there = year.reviews().store.review(id).is_ok();
            *noted.lock().unwrap() = Some((year.state(id), is_there));
        }
    };
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    let ((stage, remarks), is_there) = noted.into_inner().unwrap().unwrap();
    assert_eq!((stage, is_there), (STOPPED_ONE, false));
    assert!(!remarks.is_empty());
    assert_eq!(year.state(id), (DONE, remarks));
}

#[test]
fn an_account_that_goes_stops_its_run_and_loses_nothing() {
    needs_ffmpeg!();
    let year = Year::signed_in("reviews-run");
    let id = year.composed();
    let tell = |stage: &'static str, done: usize, _: usize| {
        if (stage, done) == (PHOTOS, 3) {
            year.s.switch(|app| app.lock());
        }
    };
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    assert_eq!(year.state(id), (STOPPED_ONE, vec![]));
    assert!(year.reviews().overview(year.scope()).reviews.is_empty());
    year.s.switch(|app| app.unlock(ALEX, PASSWORD));
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(year.state(id).0, DONE);
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

#[test]
fn the_list_of_a_finished_one_is_changed_in_a_draft() {
    needs_ffmpeg!();
    let year = Year::new();
    let judged = std::sync::Arc::new(AtomicUsize::new(0));
    let counted = judged.clone();
    let server = ollama(vec![("m", sees())], move |request| {
        if request.body["logprobs"] == true {
            counted.fetch_add(1, Ordering::SeqCst);
        }
        writes(request)
    });
    let settings = settings(server.address());
    let helped = How {
        models: Some(&settings),
        ..PLAIN
    };
    let id = year.composed();
    let first = At::Day {
        chapter: year.list(id).chapters[1].id,
        date: date(9, 12),
    };
    let of_first = year.reviews().day_photos(&year.sources(), id, first);
    let photo = of_first.unwrap()[0].hit.id;
    let edit = OutlineEdit::Photo {
        at: first,
        photo,
        on: false,
    };
    year.edit(id, edit).unwrap();
    year.run(&year.begin(id), &helped);
    let reviews = year.reviews();
    let book = reviews.store.review(id).unwrap();
    assert!(!book.photos.contains_key(&photo));
    let draft = reviews.change_list(year.scope(), id, &MUCH).unwrap();
    assert_eq!(year.state(draft), (ReviewStage::Draft, vec![]));
    let (_, chapters) = first_of(&year, draft);
    assert_eq!(chapters, 3);
    // What was taken out is so in the new one, too.
    let list = year.list(draft);
    assert_eq!(list.chapters[1].days[1].photos_without, [photo]);
    let day = At::Day {
        chapter: year.list(draft).chapters[1].id,
        date: date(9, 5),
    };
    year.edit(draft, OutlineEdit::LeaveOut(day)).unwrap();
    // No photo is judged again.
    let before = judged.load(Ordering::SeqCst);
    assert!(before > 0);
    year.run(&year.begin(draft), &helped);
    assert_eq!(year.state(draft).0, DONE);
    assert_eq!(judged.load(Ordering::SeqCst), before);
    let made = reviews.store.review(draft).unwrap();
    assert!(made.chapters[1].values.starts_with("3 Touren"));
    assert!(reviews.store.review(id).unwrap() == book);

    // The marks of this one are lost.
    fs::write(reviews.store.folder(id).join("done.json"), b"{").unwrap();
    let draft = reviews.change_list(year.scope(), id, &MUCH).unwrap();
    let (stage, remarks) = year.state(draft);
    assert_eq!((stage, remarks.len()), (ReviewStage::Draft, 1));
    assert!(remarks[0].starts_with("Die Bewertungen der Fotos ließen sich nicht lesen"));
    assert_eq!(
        code(reviews.change_list(year.scope(), draft, &MUCH)),
        "not_found"
    );
}

/// The disk was full, or Base ended, before the book was stored.
#[test]
fn that_the_list_is_another_is_told_also_if_the_book_was_not_stored() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let before = year.reviews().store.outline(id).unwrap();
    year.s.place.app.delete_track(year.hikes[0]).unwrap();
    // In place of a file.
    let in_the_way = year.reviews().store.folder(id).join("proposal.json");
    let tell = |stage: &'static str, done: usize, _: usize| {
        if (stage, done) == (PAGES, 0) {
            fs::create_dir_all(in_the_way.join("x")).unwrap();
        }
    };
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    assert_eq!(year.state(id).0, FAILED);
    assert!(year.reviews().store.outline(id).unwrap() == before);
    fs::remove_dir_all(&in_the_way).unwrap();
    year.run(&year.begin(id), &PLAIN);
    let (stage, remarks) = year.state(id);
    assert_eq!((stage, &*remarks[0]), (DONE, RENEWED));
    let list = year.reviews().store.outline(id).unwrap();
    assert!(list.made_from != before.made_from);
}

/// The book is there, but its list could not be stored: what the run said stays for the
/// next one, which only finishes it.
#[test]
fn what_fails_after_the_book_is_stored_keeps_the_remarks() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    year.s.place.app.delete_track(year.hikes[0]).unwrap();
    let list = year.reviews().store.folder(id).join("outline.json");
    let aside = list.with_extension("aside");
    let noted = Mutex::new(Vec::new());
    let tell = |stage: &'static str, done: usize, _: usize| {
        if (stage, done) == (PAGES, 0) {
            *noted.lock().unwrap() = year.state(id).1;
            fs::rename(&list, &aside).unwrap();
            // In place of a file.
            fs::create_dir_all(list.join("x")).unwrap();
        }
    };
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    let noted = noted.into_inner().unwrap();
    assert_eq!(noted[0], RENEWED);
    let book = year.reviews().store.review(id).unwrap();
    assert_eq!(year.state(id), (STOPPED_ONE, noted.clone()));
    fs::remove_dir_all(&list).unwrap();
    fs::rename(&aside, &list).unwrap();
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(year.state(id), (DONE, noted));
    assert!(year.reviews().store.review(id).unwrap() == book);
}

/// In place of the file the state is written to first.
fn block_state(year: &Year, id: Uuid) -> std::path::PathBuf {
    let part = format!("state.{}.part", std::process::id());
    let part = year.reviews().store.folder(id).join(part);
    fs::create_dir_all(part.join("x")).unwrap();
    part
}

/// What the page is told of it: in the list, and as the reason.
fn told(year: &Year, id: Uuid) -> (Option<&'static str>, Vec<String>) {
    let overview = year.reviews().overview(year.scope());
    let entry = overview.reviews.iter().find(|entry| entry.id == id);
    let open = year.open(id);
    assert_eq!(open.entry.stage, entry.unwrap().stage);
    let remarks = year.reviews().remarks(year.scope(), id).unwrap();
    assert_eq!(open.remarks, remarks);
    (open.entry.stage, remarks)
}

/// The folder can be read but not written: nothing of the run is stored, and the user is
/// told nevertheless.
#[test]
fn a_run_that_can_store_nothing_says_why_until_the_next_one() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let part = block_state(&year, id);
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(year.state(id), (ReviewStage::Draft, vec![]));
    assert_eq!(told(&year, id), (Some("failed"), vec![NOT_WRITTEN.into()]));
    assert!(year.open(id).list.is_some());

    // Who stops it knows why it ended.
    let started = year.begin(id);
    started.stop.store(true, Ordering::SeqCst);
    year.run(&started, &PLAIN);
    assert_eq!(told(&year, id), (Some("draft"), vec![]));

    fs::remove_dir_all(part).unwrap();
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(told(&year, id).0, Some("finished"));
}

/// The same once the book is there: what the run said stays stored for the next one.
#[test]
fn a_book_that_cannot_be_noted_as_finished_is_told() {
    needs_ffmpeg!();
    let year = Year::new();
    let id = year.composed();
    let tell = |stage: &'static str, done: usize, _: usize| {
        if (stage, done) == (PAGES, 0) {
            block_state(&year, id);
        }
    };
    year.run(
        &year.begin(id),
        &How {
            tell: &tell,
            ..PLAIN
        },
    );
    let (stage, noted) = year.state(id);
    assert!(stage == STOPPED_ONE && !noted.is_empty());
    assert!(year.open(id).made.is_some());
    assert_eq!(told(&year, id), (Some("failed"), vec![NOT_WRITTEN.into()]));
    fs::remove_dir_all(block_state(&year, id)).unwrap();
    year.run(&year.begin(id), &PLAIN);
    assert_eq!(told(&year, id), (Some("finished"), noted));
}
