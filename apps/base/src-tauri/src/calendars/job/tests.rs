//! Whole runs, over photos of folders with the day in their names.

use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;

use core_book::Progress::{Finished, Unfinished};
use core_book::calendar::CalendarOrder;
use core_storage::Scope;
use ollama_model::server::sees;

use super::*;
use crate::account::tests::ALEX;
use crate::book_models::tests::{helpful, helpful_until, ollama, settings};
use crate::books::tests::{KIM, PASSWORD, code};
use crate::calendars::tests::{How, MUCH, PLAIN, Year, asked, birthday, needs_ffmpeg};
use crate::calendars::{Calendars, Started};
use crate::library::find::tests::people::face_of;

const MINE: Scope = Scope::Unowned;

fn begin(year: &Year) -> Started {
    let begun = year.calendars().begin(year.scope(), asked(), &MUCH);
    begun.unwrap()
}

fn begin_again(year: &Year, calendar: Uuid) -> Started {
    let begun = year.calendars().begin_again(year.scope(), calendar, &MUCH);
    begun.unwrap()
}

fn state(year: &Year, calendar: Uuid) -> (Progress, Vec<String>) {
    let state = year.calendars().store.state(calendar).unwrap();
    (state.stage, state.remarks)
}

/// The same of one that no model helped with, without the remark that tells so.
fn without_a_model(year: &Year, calendar: Uuid) -> (Progress, Vec<String>) {
    let (stage, mut remarks) = state(year, calendar);
    let all = remarks.len();
    remarks.retain(|remark| !remark.contains("hat niemand geprüft"));
    assert_eq!(remarks.len() + 1, all, "{remarks:?}");
    (stage, remarks)
}

#[test]
fn a_calendar_is_made_and_listed() {
    needs_ffmpeg!();
    let year = Year::new();
    year.s.is_on(year.photo(5), 1, "Emma");
    let list = [birthday("Emma", (8, 21))];
    year.set_days(&list);
    let server = ollama(vec![("m", sees())], helpful);
    let started = begin(&year);
    let seen = Mutex::new(Vec::new());
    year.run(
        &started,
        &How {
            models: Some(&settings(server.address())),
            tell: &|stage, _, _| {
                let mut seen = seen.lock().unwrap();
                if seen.last() != Some(&stage) {
                    seen.push(stage);
                }
            },
        },
    );
    let id = started.calendar;
    assert_eq!(state(&year, id), (Finished, vec![]));
    assert_eq!(seen.into_inner().unwrap(), ["photos", "judge", "pages"]);
    let calendar = year.calendars().calendar(MINE, id).unwrap();
    let days: Vec<&str> = calendar.own.iter().map(|day| &*day.text).collect();
    assert_eq!((days, calendar.id), (vec!["Emma"], id));
    assert!(
        calendar
            .sheets
            .iter()
            .all(|sheet| sheet.photos.iter().any(Option::is_some))
    );
    let known = calendar
        .photos
        .values()
        .filter(|photo| !photo.faces.is_empty());
    assert_eq!(known.count(), 1);
    let overview = year.calendars().overview(MINE);
    assert_eq!((overview.calendars.len(), overview.running), (1, None));
    assert_eq!(
        code(year.calendars().begin_again(MINE, id, &MUCH)),
        "calendar_finished"
    );
}

/// Right after the start it is not known yet: no photo is chosen without it.
#[test]
fn who_is_who_is_worked_out_first() {
    needs_ffmpeg!();
    let year = Year::new();
    year.s.is_on(year.photo(5), 1, "Emma");
    let faces = &year.s.place.photos.faces;
    faces.close();
    let known = Mutex::new(Vec::new());
    let started = begin(&year);
    let how = How {
        tell: &|_, _, total| {
            let is_known = faces.who(None).is_some();
            known.lock().unwrap().push((total > 0, is_known));
        },
        ..PLAIN
    };
    year.run(&started, &how);
    let known = known.into_inner().unwrap();
    assert_eq!(known[..2], [(false, false), (true, true)]);
}

/// The same calendar comes out, whatever happened on the way.
#[test]
fn stopped_as_when_base_quits_it_goes_on_from_there() {
    needs_ffmpeg!();
    let year = Year::new();
    let faces: Vec<_> = (0..6).map(|n| face_of(n, 1.0)).collect();
    for month in 1..=12 {
        year.s.faces(year.photo(month), &faces);
    }
    year.set_days(&[birthday("Emma", (8, 21))]);
    let server = ollama(vec![("m", sees())], helpful);
    let settings = settings(server.address());
    let helped = How {
        models: Some(&settings),
        ..PLAIN
    };
    let of = |id| Calendar {
        id: Uuid::nil(),
        ..year.calendars().store.calendar(id).unwrap()
    };
    let started = begin(&year);
    year.run(&started, &helped);
    let whole = of(started.calendar);
    let group = |calendar: &Calendar| calendar.photos.values().any(|photo| photo.faces.len() == 6);
    assert!(group(&whole));
    for (at, reached) in [("photos", 0), ("photos", 3), ("judge", 2)] {
        let started = begin(&year);
        let how = How {
            tell: &|stage, done, _| {
                if (stage, done) == (at, reached) {
                    year.s.place.books.making().stop();
                }
            },
            ..helped
        };
        year.run(&started, &how);
        let id = started.calendar;
        assert_eq!(state(&year, id), (Unfinished(Why::Stopped), vec![]));
        assert!(year.calendars().open(MINE, id).unwrap().made.is_none());
        let kept = crate::making::copied(&year.calendars().store.folder(id));
        assert_eq!(kept > 0, reached > 0, "{at} {reached}");

        // As after a new start, where nothing is in memory.
        year.s.place.photos.faces.close();
        year.s.place.photos.forget_found();
        let again = Calendars::new(&year.s.place.dir, Default::default());
        assert_eq!(again.overview(MINE).calendars[0].stage, Some("stopped"));
        let first = Mutex::new(None);
        let how = How {
            tell: &|stage, done, _| {
                first.lock().unwrap().get_or_insert((stage, done));
            },
            ..helped
        };
        year.run(&begin_again(&year, id), &how);
        assert_eq!(state(&year, id).0, Finished);
        assert_eq!(first.into_inner().unwrap(), Some(("photos", 0)));
        // Not `assert_eq`: it would print them.
        assert!(of(id) == whole, "another one after {at} {reached}");
    }
}

#[test]
fn a_model_that_goes_silent_leaves_it_for_later() {
    needs_ffmpeg!();
    let year = Year::new();
    let server = ollama(vec![("m", sees())], helpful_until(3));
    let settings = settings(server.address());
    let started = begin(&year);
    let how = How {
        models: Some(&settings),
        ..PLAIN
    };
    year.run(&started, &how);
    let (stage, remarks) = state(&year, started.calendar);
    assert_eq!((stage, remarks.len()), (Unfinished(Why::ModelGone), 1));
    // Without one from the start it does not begin with the photos.
    drop(server);
    year.run(&begin_again(&year, started.calendar), &how);
    let (stage, remarks) = state(&year, started.calendar);
    assert_eq!(stage, Unfinished(Why::ModelGone));
    assert_eq!(remarks, ["Ollama antwortet nicht."]);
    year.run(&begin_again(&year, started.calendar), &PLAIN);
    assert_eq!(without_a_model(&year, started.calendar), (Finished, vec![]));
}

#[test]
fn a_disk_that_goes_leaves_the_photos_of_the_others() {
    needs_ffmpeg!();
    let year = Year::new();
    let (other, path) = year.s.folder(
        "b",
        &[
            "IMG-20250305-1.jpg",
            "IMG-20250605-1.jpg",
            "IMG-20250905-1.jpg",
        ],
    );
    let away = path.with_extension("aside");
    let started = begin(&year);
    let how = How {
        tell: &|stage, done, _| {
            if (stage, done) == ("photos", 1) && path.exists() {
                fs::rename(&path, &away).unwrap();
            }
        },
        ..PLAIN
    };
    year.run(&started, &how);
    let (stage, remarks) = without_a_model(&year, started.calendar);
    assert_eq!(stage, Finished);
    // How many of them were copied before depends on the threads.
    assert_eq!(remarks.len(), 1);
    assert!(remarks[0].ends_with("nicht im Kalender."), "{remarks:?}");

    // Away from the begin, it is told that way.
    let started = begin(&year);
    year.run(&started, &PLAIN);
    let (stage, remarks) = without_a_model(&year, started.calendar);
    let told = ["Ein Fotoordner ist nicht angeschlossen. Seine Fotos fehlen."];
    assert_eq!(
        (stage, &remarks[..]),
        (Finished, &told.map(String::from)[..]),
        "{other}"
    );
}

#[test]
fn without_a_photo_there_is_no_calendar() {
    needs_ffmpeg!();
    let year = Year::new();
    let mut empty = asked();
    empty.period = core_book::calendar::Period::Years(1990, 1991);
    let begun = year.calendars().begin(MINE, empty, &MUCH).unwrap();
    year.run(&begun, &PLAIN);
    let expected = (Unfinished(Why::Failed), vec![NOTHING.to_owned()]);
    assert_eq!(state(&year, begun.calendar), expected);

    // Files that are no photos any more.
    for file in fs::read_dir(&year.folder).unwrap() {
        fs::write(file.unwrap().path(), b"no picture").unwrap();
    }
    let begun = begin(&year);
    year.run(&begun, &PLAIN);
    let (stage, remarks) = state(&year, begun.calendar);
    assert_eq!(stage, Unfinished(Why::Failed));
    assert!(remarks[0].starts_with("24 Fotos fehlen"), "{remarks:?}");
}

/// The program may end after the calendar was written and before that was noted.
#[test]
fn remarks_survive_an_end_while_it_is_stored() {
    needs_ffmpeg!();
    let year = Year::new();
    let gone = year.s.folder("b", &["IMG-20250316-1.jpg"]).1;
    fs::rename(&gone, gone.with_extension("aside")).unwrap();
    let started = begin(&year);
    let noted = Mutex::new(Vec::new());
    let id = started.calendar;
    let how = How {
        tell: &|stage, done, _| {
            if (stage, done) == ("pages", 0) {
                *noted.lock().unwrap() = state(&year, id).1;
            }
        },
        ..PLAIN
    };
    year.run(&started, &how);
    let (_, remarks) = state(&year, id);
    let noted = noted.into_inner().unwrap();
    assert_eq!((noted.len(), &noted), (2, &remarks));

    let store = &year.calendars().store;
    let calendar = store.calendar(id).unwrap();
    store
        .set_stage(id, Unfinished(Why::Stopped), noted)
        .unwrap();
    // Neither photos nor room are needed for the rest.
    fs::remove_dir_all(&year.folder).unwrap();
    let begun = year.calendars().begin_again(MINE, id, &|_| Ok(0)).unwrap();
    year.run(&begun, &PLAIN);
    assert_eq!(state(&year, id), (Finished, remarks));
    assert_eq!(store.calendar(id).unwrap(), calendar);
}

/// It could be written, but not that it is finished.
#[test]
fn what_fails_after_the_calendar_is_stored_keeps_the_remarks() {
    needs_ffmpeg!();
    let year = Year::new();
    let started = begin(&year);
    let id = started.calendar;
    let halt = |work: &Work| note_halt(work, Halted::failed(NOT_WRITTEN));
    year.with_work(&started, &PLAIN, halt);
    let failed = (Unfinished(Why::Failed), vec![NOT_WRITTEN.to_owned()]);
    assert_eq!(state(&year, id), failed);

    year.run(&begin_again(&year, id), &PLAIN);
    let (_, remarks) = state(&year, id);
    assert!(!remarks.is_empty());
    let store = &year.calendars().store;
    let stopped = Unfinished(Why::Stopped);
    store.set_stage(id, stopped, remarks.clone()).unwrap();
    let again = begin_again(&year, id);
    year.with_work(&again, &PLAIN, halt);
    assert_eq!(state(&year, id), (stopped, remarks.clone()));
    year.run(&begin_again(&year, id), &PLAIN);
    assert_eq!(state(&year, id), (Finished, remarks));
}

#[test]
fn a_list_of_birthdays_that_cannot_be_read_is_told() {
    needs_ffmpeg!();
    let year = Year::new();
    let started = begin(&year);
    let list = year.s.place.dir.join("calendars/preset.json");
    fs::write(&list, b"{").unwrap();
    year.run(&started, &PLAIN);
    assert_eq!(
        without_a_model(&year, started.calendar),
        (Finished, vec![NO_DAYS.to_owned()])
    );
    assert_eq!(fs::read(&list).unwrap(), b"{");
}

#[test]
fn another_account_stops_it_and_sees_nothing() {
    needs_ffmpeg!();
    let year = Year::signed_in("calendar-run");
    for (at, reached) in [("photos", 0), ("photos", 2)] {
        let started = begin(&year);
        let id = started.calendar;
        let how = How {
            tell: &|stage, done, _| {
                if (stage, done) == (at, reached) && year.scope() != Scope::Nobody {
                    year.s.switch(|app| app.lock());
                }
            },
            ..PLAIN
        };
        year.run(&started, &how);
        let calendars = year.calendars();
        assert_eq!(state(&year, id), (Unfinished(Why::Stopped), vec![]));
        assert_eq!(code(calendars.open(year.scope(), id)), "not_signed_in");
        assert!(calendars.overview(year.scope()).calendars.is_empty());
        assert_eq!(code(calendars.open(KIM, id)), "not_found");
        assert_eq!(code(calendars.begin_again(KIM, id, &MUCH)), "not_found");
        year.s.switch(|app| app.unlock(ALEX, PASSWORD));
        year.run(&begin_again(&year, id), &PLAIN);
        assert_eq!(state(&year, id).0, Finished);
    }
    fs::remove_dir_all(&year.s.place.dir).unwrap();
}

#[test]
fn what_is_running_is_only_told_to_its_account() {
    let year = Year::empty();
    let calendars = year.calendars();
    let started = begin(&year);
    let told = calendars.progress("photos", 3, 12).unwrap();
    assert_eq!(calendars.overview(MINE).running, Some(told));
    assert!(calendars.overview(KIM).running.is_none());
    // Neither does another one stop it, nor a book that is given up.
    calendars.cancel(KIM).unwrap();
    year.s
        .place
        .books
        .making()
        .cancel(crate::making::What::Book, None);
    assert!(!started.stop.load(Ordering::SeqCst));
    calendars.cancel(MINE).unwrap();
    assert!(started.stop.load(Ordering::SeqCst));
}

#[test]
fn a_book_and_a_calendar_are_never_made_at_once() {
    let year = Year::empty();
    let (place, calendars) = (&year.s.place, year.calendars());
    let begin = || calendars.begin(MINE, asked(), &MUCH);
    let book = place.begin(MINE).book;
    place.books.making().end();
    let calendar = begin().unwrap().calendar;
    assert!(place.books.is_busy());
    assert_eq!(code(begin()), "book_busy");
    assert_eq!(
        code(calendars.begin_again(MINE, calendar, &MUCH)),
        "book_busy"
    );
    assert_eq!(code(calendars.delete(MINE, calendar)), "book_busy");
    assert_eq!(code(calendars.take_days(MINE, calendar)), "book_busy");
    assert_eq!(code(place.books.begin_again(MINE, book)), "book_busy");
    calendars.end();
    assert!(!place.books.is_busy());

    place.books.begin_again(MINE, book).unwrap();
    assert_eq!(code(begin()), "book_busy");
    // Nothing is left of those that were refused.
    assert_eq!(calendars.overview(MINE).calendars.len(), 1);
    calendars.delete(MINE, calendar).unwrap();
    assert!(calendars.overview(MINE).calendars.is_empty());
    assert!(place.books.making().is_making(book));
}

#[test]
fn it_is_not_begun_without_room() {
    let year = Year::empty();
    let calendars = year.calendars();
    let asked_at = Mutex::new(PathBuf::new());
    let free = |bytes: u64| {
        let asked_at = &asked_at;
        move |at: &std::path::Path| {
            *asked_at.lock().unwrap() = at.to_owned();
            Ok(bytes)
        }
    };
    let little = calendars.begin(MINE, asked(), &free(1_499_999_999));
    assert_eq!(code(little), "calendar_no_space");
    assert_eq!(*asked_at.lock().unwrap(), year.s.place.dir);
    assert!(calendars.overview(MINE).calendars.is_empty());
    let id = calendars
        .begin(MINE, asked(), &free(1_500_000_000))
        .unwrap()
        .calendar;
    calendars.end();

    // What it has already needs no more room.
    let copy = calendars.store.folder(id).join("photos/a.jpg");
    fs::write(&copy, [0; 1000]).unwrap();
    let less = calendars.begin_again(MINE, id, &free(1_499_998_999));
    assert_eq!(code(less), "calendar_no_space");
    calendars
        .begin_again(MINE, id, &free(1_499_999_000))
        .unwrap();
    calendars.end();
    // A disk that does not say so is tried.
    let unknown = |_: &std::path::Path| Err(std::io::ErrorKind::Unsupported.into());
    calendars.begin_again(MINE, id, &unknown).unwrap();
}

#[test]
fn what_cannot_go_on_says_why() {
    let year = Year::empty();
    let calendars = year.calendars();
    let id = begin(&year).calendar;
    calendars.end();
    let again = || code(calendars.begin_again(MINE, id, &MUCH));
    let folder = calendars.store.folder(id);
    fs::write(folder.join("calendar.json"), b"{").unwrap();
    assert_eq!(again(), "calendar_damaged");
    fs::write(folder.join("calendar.json"), br#"{"version": 999}"#).unwrap();
    assert_eq!(again(), "calendar_newer");
    assert!(!year.s.place.books.is_busy());
    assert_eq!(
        code(calendars.begin_again(MINE, Uuid::nil(), &MUCH)),
        "not_found"
    );

    for (long, blank) in [("ä".repeat(81), ""), ("ä".repeat(80), "  ")] {
        for is_title in [true, false] {
            let mut asked = asked();
            let CalendarOrder { title, below, .. } = &mut asked.order;
            *(if is_title { title } else { below }) = format!("{blank}{long}{blank}");
            let begun = calendars.begin(MINE, asked, &MUCH);
            calendars.end();
            match blank {
                "" => {
                    let error = begun.unwrap_err();
                    assert_eq!((error.code, error.most), ("calendar_too_long", Some(80)));
                    assert!(!error.message.contains('ä'));
                }
                _ => assert!(begun.is_ok()),
            }
        }
    }
    for first in [(2028, 0), (2028, 13), (1, 1)] {
        let mut wrong = asked();
        wrong.order.first = first;
        assert_eq!(code(calendars.begin(MINE, wrong, &MUCH)), "invalid");
    }
}

#[test]
fn the_next_form_begins_as_this_one() {
    let year = Year::empty();
    year.set_days(&[birthday("Emma", (8, 21))]);
    let mut asked = asked();
    asked.order.title = "  2028 ".to_owned();
    asked.order.holidays.land = Some(core_book::calendar::Land::Bayern);
    let id = year
        .calendars()
        .begin(MINE, asked.clone(), &MUCH)
        .unwrap()
        .calendar;
    let preset = year.calendars().store.preset(None).unwrap();
    assert_eq!(
        (preset.holidays, preset.period),
        (Some(asked.order.holidays), asked.period)
    );
    assert_eq!(preset.own.len(), 1);
    assert_eq!(
        year.calendars().store.state(id).unwrap().asked.order.title,
        "2028"
    );
}
