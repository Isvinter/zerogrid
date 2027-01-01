//! The work of making a book, from the voice notes to the stored book. It knows
//! nothing of the window: whoever runs it is told how far it is, and the store
//! what became of it.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};

use core_app::{App, MediaKind};
use core_book::{
    Book, BookError, Done, Helpers, OnGone, PHOTOS, Problem, Produced, Progress, Run, Source,
    Store, StoreError, Why, from_tours, notes_left_out, produce, unchecked, words,
};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use uuid::Uuid;

use crate::book_models::{ModelSettings, Models};
use crate::error::CommandResult;
use crate::making::{
    Halted, NOT_WRITTEN, NOTHING_FOR_BOOK, PAGES, PHOTOS as PHOTOS_STAGE, STOPPED, name_of,
};

pub const SPEECH: &str = "speech";

const NO_SPEECH: &str = "Die Spracherkennung ist nicht eingerichtet";
const SPEECH_FAILED: &str = "Die Umwandlung in Text ist gescheitert";

/// One run for a book that is not finished.
pub struct Work<'a> {
    pub app: &'a App,
    pub store: &'a Store,
    pub book: Uuid,
    pub stop: &'a AtomicBool,
    /// Stores the text of a voice note with it.
    pub transcribe: &'a dyn Fn(Uuid, Uuid) -> CommandResult<()>,
    /// `None`: without models; what they did before stays.
    pub models: Option<&'a ModelSettings>,
    /// Hears the stage and how many of all are done; of 0 it is not known yet.
    pub tell: &'a (dyn Fn(&'static str, usize, usize) + Sync),
}

impl From<StoreError> for Halted {
    fn from(error: StoreError) -> Self {
        Halted::failed(match error {
            StoreError::Damaged => "Das Buch ist beschädigt.",
            StoreError::Newer => "Das Buch ist von einer neueren Version von Base.",
            // Nobody reads it: there is no book any more.
            StoreError::Gone => "Das Buch ist gelöscht.",
            StoreError::Finished => "Das Buch ist schon fertig.",
            // This book is not edited while it is made, and the rest is of calendars and
            // reviews.
            StoreError::Edit(_)
            | StoreError::CalendarEdit(_)
            | StoreError::ReviewEdit(_)
            | StoreError::NotTold
            | StoreError::NoSpace
            | StoreError::DaysDamaged
            | StoreError::DaysNewer
            | StoreError::Days(_) => NOT_WRITTEN,
            StoreError::Book(error) => return error.into(),
            StoreError::Io(why) => {
                eprintln!("error: a book cannot be stored: {why}");
                NOT_WRITTEN
            }
        })
    }
}

/// Goes on with the book until it is finished or something halts it, and
/// stores which of the two.
pub fn run(work: &Work) {
    if let Err(halted) = make(work) {
        note_halt(work, halted);
    }
}

fn note_halt(work: &Work, halted: Halted) {
    if work.store.book(work.book).is_ok() {
        // It only needs to be noted as finished, with the remarks that are there.
        return;
    }
    let (stage, remarks) = halted.told(work.is_stopped());
    match work.store.set_stage(work.book, stage, remarks) {
        // Deleted meanwhile.
        Ok(()) | Err(StoreError::Gone) => {}
        Err(e) => eprintln!("error: cannot store why a book is not finished: {e}"),
    }
}

impl Work<'_> {
    fn is_stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    fn go_on(&self) -> Result<(), Halted> {
        match self.is_stopped() {
            true => Err(STOPPED),
            false => Ok(()),
        }
    }

    fn original(&self, photo: Uuid) -> Option<PathBuf> {
        self.app.media_path(photo).filter(|file| file.is_file())
    }
}

fn make(work: &Work) -> Result<(), Halted> {
    let Work {
        store, book: id, ..
    } = *work;
    let state = store.state(id)?;
    match store.book(id) {
        // The program ended just before it could note that.
        Ok(book) => return finish(work, &book, state.remarks),
        Err(StoreError::Gone) => {}
        Err(error) => return Err(error.into()),
    }
    // What an earlier run said does not count any more.
    store.set_stage(id, Progress::Unfinished(Why::Stopped), Vec::new())?;
    let order = state.order;
    let mut source = store.source(id, &|photo| work.original(photo))?;
    if source.tours.is_empty() {
        source = read(work, &order.tours, order.other_days)?;
        store.set_source(id, &source)?;
    }
    // Another account may have been opened while the files were looked for.
    work.go_on()?;

    let models = work.models.map(Models::open).transpose();
    let models = models.map_err(Halted::gone)?.unwrap_or_default();
    let mut done = store.done(id)?;
    let produced = produce(
        &source,
        order.amount,
        order.title,
        &store.folder(id).join(PHOTOS),
        &Helpers {
            judge: models.judge.as_deref(),
            writers: models.writers(),
        },
        &mut done,
        &Run {
            progress: &|stage, n, all| (work.tell)(name_of(stage), n, all),
            keep: &|done: &Done| {
                store
                    .keep(id, done)
                    .map_err(|e| BookError::Io(e.to_string()))
            },
            stop: work.stop,
            on_gone: OnGone::Stop,
        },
    )?;
    let mut remarks = lacks(&source, &produced);
    remarks.extend(unchecked(produced.unchecked).map(|told| format!("{told}.")));
    if produced.book.spreads.is_empty() {
        remarks.insert(0, NOTHING_FOR_BOOK.to_owned());
        return Err(Halted {
            why: Why::Failed,
            remarks,
        });
    }
    remarks.extend(models.remarks);
    remarks.extend(produced.plain);
    // The program may end after the book was written and before that was noted.
    store.set_stage(id, Progress::Unfinished(Why::Stopped), remarks.clone())?;
    (work.tell)(PAGES, 0, 1);
    finish(work, &produced.book, remarks)?;
    (work.tell)(PAGES, 1, 1);
    Ok(())
}

/// One that is finished already is what was wanted.
fn finish(work: &Work, book: &Book, remarks: Vec<String>) -> Result<(), Halted> {
    match work.store.finish(work.book, book, remarks) {
        Ok(()) | Err(StoreError::Finished) => Ok(()),
        Err(error) => Err(error.into()),
    }
}

/// The source of the tours, after their voice notes became texts.
fn read(work: &Work, tours: &[Uuid], other_days: bool) -> Result<Source, Halted> {
    let lost = transcribe_missing(work, tours)?;
    (work.tell)(PHOTOS_STAGE, 0, 0);
    let source = from_tours(work.app, tours, other_days, &offset_min);
    // With another account open, its tours are not found, or not all of them.
    work.go_on()?;
    let mut source = source?;
    if let Some(reason) = lost {
        for problem in &mut source.problems {
            if matches!(problem, Problem::NoTranscript(_)) {
                *problem = Problem::Other(format!("{}: {reason}", problem.german()));
            }
        }
    }
    Ok(source)
}

/// Turns the voice notes without a text into text. Returns why some have none
/// still; the book is made without them.
fn transcribe_missing(work: &Work, tours: &[Uuid]) -> Result<Option<&'static str>, Halted> {
    let mut notes = Vec::new();
    for &tour in tours {
        // Why a tour cannot be read is told when it is read for the book.
        let media = work.app.track_detail(tour).map(|detail| detail.media);
        for medium in media.unwrap_or_default() {
            let record = medium.record;
            let text = record.text.as_deref().unwrap_or_default();
            let missing = record.kind == MediaKind::Voice && text.trim().is_empty();
            if missing && !notes.contains(&(tour, record.id)) {
                notes.push((tour, record.id));
            }
        }
    }
    let mut lost = None;
    for (i, &(tour, note)) in notes.iter().enumerate() {
        work.go_on()?;
        (work.tell)(SPEECH, i, notes.len());
        match (work.transcribe)(tour, note).map_err(|e| e.code) {
            Ok(()) => {}
            Err("whisper_missing" | "whisper_model_missing") => return Ok(Some(NO_SPEECH)),
            Err(_) => lost = Some(SPEECH_FAILED),
        }
    }
    work.go_on()?;
    Ok(lost)
}

/// What is not in the book although it is in the tours.
fn lacks(source: &Source, produced: &Produced) -> Vec<String> {
    let problems = source.problems.iter().map(|problem| match problem {
        Problem::OtherDays(_) => format!("{} und nicht im Buch", problem.german()),
        _ => problem.german(),
    });
    let unreadable = produced
        .unreadable
        .iter()
        .map(|p| words::unreadable_plain(p));
    let notes = notes_left_out(source, &produced.book);
    let notes = words::notes_missing(notes, produced.quotes_written);
    let kept_out = produced.kept_out.iter().cloned();
    let all = problems.chain(unreadable).chain(kept_out).chain(notes);
    all.map(|line| format!("{line}.")).collect()
}

/// How far the clocks of this computer are ahead of UTC at a time, in minutes;
/// not at all if its zone is not known.
pub fn offset_min(ms: i64) -> i32 {
    let zone = TimeZone::try_system().unwrap_or(TimeZone::UTC);
    Timestamp::from_millisecond(ms).map_or(0, |time| zone.to_offset(time).seconds() / 60)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Mutex;
    use std::sync::atomic::AtomicUsize;

    use core_book::Progress::{Finished, Unfinished};
    use core_storage::Scope;
    use ollama_model::server::{says, sees};

    use super::*;
    use crate::book_models::tests::{helpful, helpful_until, ollama, settings};
    use crate::books::tests::{How, PLAIN, Place};
    use crate::media::ffmpeg_available;

    const MINE: Scope = Scope::Unowned;

    fn whisper() -> Option<PathBuf> {
        Some(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-whisper.sh"))
    }

    /// The remarks of a book that no model helped with, but for the one that tells so.
    fn others(place: &Place, book: Uuid) -> Vec<String> {
        let mut remarks = place.remarks(book);
        let all = remarks.len();
        remarks.retain(|remark| !remark.contains("hat niemand geprüft"));
        assert_eq!(remarks.len() + 1, all, "{remarks:?}");
        remarks
    }

    fn texts(place: &Place) -> Vec<Option<String>> {
        let media = place.app.track_detail(place.tour).unwrap().media;
        let voices = media.into_iter().map(|m| m.record);
        let voices = voices.filter(|r| r.kind == MediaKind::Voice);
        voices.map(|r| r.text).collect()
    }

    #[test]
    fn a_book_of_a_tour_is_made_and_listed() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let server = ollama(vec![("m", sees())], helpful);
        let started = place.begin(MINE);
        let seen = Mutex::new(Vec::new());
        place.run(
            &started,
            &How {
                models: Some(&settings(server.address())),
                tell: &|_, stage, _, _| {
                    let mut seen = seen.lock().unwrap();
                    if seen.last() != Some(&stage) {
                        seen.push(stage);
                    }
                },
                ..PLAIN
            },
        );
        assert_eq!(place.stage(started.book), Finished);
        let books = place.books.store().list(None);
        assert_eq!((books.len(), books[0].id), (1, started.book));
        assert_eq!(books[0].pages % 2, 0);
        assert!(books[0].pages > 2);
        assert_eq!(
            seen.into_inner().unwrap(),
            ["photos", "judge", "captions", "texts", "pages"]
        );
        let book = place.books.store().book(started.book).unwrap();
        let captions: Vec<&str> = book.photos.values().map(|p| &**p.caption.shown()).collect();
        assert!(captions.contains(&"Rast am Bach"), "{captions:?}");
    }

    #[test]
    fn cancelled_it_can_be_resumed() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        // While the tour is read, while photos are copied and between the two
        // photos of the judge.
        for (at, reached) in [("photos", 0), ("photos", 1), ("judge", 1)] {
            let server = ollama(vec![("m", sees())], helpful);
            let settings = settings(server.address());
            let started = place.begin(MINE);
            let how = How {
                models: Some(&settings),
                tell: &|_, stage, done, _| {
                    if (stage, done) == (at, reached) {
                        started.stop.store(true, Ordering::SeqCst);
                    }
                },
                ..PLAIN
            };
            place.run(&started, &how);
            assert_eq!(place.stage(started.book), Unfinished(Why::Stopped));
            assert!(place.remarks(started.book).is_empty());
            let source = place.books.store().source(started.book, &|_| None);
            let is_read = !source.unwrap().tours.is_empty();
            assert_eq!(is_read, reached > 0, "{at} {reached}");

            let again = place.books.begin_again(MINE, started.book).unwrap();
            let how = How { ..PLAIN };
            place.run(&again, &how);
            assert_eq!(place.stage(started.book), Finished);
            let done = place.books.store().done(started.book).unwrap();
            assert_eq!(done.marks.len(), usize::from(at == "judge"));
            let refused = place.books.begin_again(MINE, started.book);
            assert_eq!(refused.unwrap_err().code, "book_finished");
        }
    }

    #[test]
    fn when_ollama_goes_the_book_waits() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        // A mark takes two requests.
        let server = ollama(vec![("m", sees())], helpful_until(2));
        let started = place.begin(MINE);
        let run = |started: &_, address| {
            let settings = settings(address);
            let how = How {
                models: Some(&settings),
                ..PLAIN
            };
            place.run(started, &how);
            place.stage(started.book)
        };
        assert_eq!(run(&started, server.address()), Unfinished(Why::ModelGone));
        assert_eq!(place.remarks(started.book).len(), 1);
        let marks = place.books.store().done(started.book).unwrap().marks;
        assert_eq!(marks.len(), 1);
        // Nobody is there at all.
        let address = server.address();
        drop(server);
        let again = place.books.begin_again(MINE, started.book).unwrap();
        assert_eq!(run(&again, address), Unfinished(Why::ModelGone));
        assert_eq!(place.remarks(started.book), ["Ollama antwortet nicht."]);
        // The user may do without; the mark still counts.
        let again = place.books.begin_again(MINE, started.book).unwrap();
        place.run(&again, &PLAIN);
        assert_eq!(place.stage(started.book), Finished);
        let done = place.books.store().done(started.book).unwrap();
        assert_eq!(done.marks, marks);
    }

    #[test]
    fn it_is_told_how_many_photos_nobody_checked() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let server = ollama(vec![("m", sees())], helpful_until(2));
        let started = place.begin(MINE);
        let how = How {
            models: Some(&settings(server.address())),
            ..PLAIN
        };
        place.run(&started, &how);
        assert_eq!(place.stage(started.book), Unfinished(Why::ModelGone));
        // The user does without: one of the two was seen before.
        let again = place.books.begin_again(MINE, started.book).unwrap();
        place.run(&again, &PLAIN);
        assert_eq!(place.stage(started.book), Finished);
        let told = "1 Foto hat niemand geprüft: Sieh nach, ob etwas dabei ist, das nicht \
                    hineingehört.";
        assert_eq!(place.remarks(started.book), [told]);
    }

    #[test]
    fn a_photo_the_model_refuses_is_not_in_the_book_and_told() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let refusals = AtomicUsize::new(0);
        let server = ollama(vec![("m", sees())], move |request| {
            let of_kind = request.body["response_format"].is_object();
            match of_kind && refusals.fetch_add(1, Ordering::SeqCst) == 0 {
                true => says("Dabei helfe ich nicht.").into(),
                false => helpful(request),
            }
        });
        let started = place.begin(MINE);
        let how = How {
            models: Some(&settings(server.address())),
            ..PLAIN
        };
        place.run(&started, &how);
        assert_eq!(place.stage(started.book), Finished);
        let store = place.books.store();
        let marks = store.done(started.book).unwrap().marks;
        let refused: Vec<_> = marks.iter().filter(|(_, mark)| mark.is_none()).collect();
        assert_eq!((refused.len(), marks.len()), (1, 2));
        let photos = store.book(started.book).unwrap().photos;
        assert!(photos.len() == 1 && !photos.contains_key(refused[0].0));
        let told = "1 Foto konnte das Modell nicht beurteilen, es bleibt draußen.";
        let remarks = place.remarks(started.book);
        assert!(remarks.iter().any(|remark| remark == told), "{remarks:?}");
    }

    #[test]
    fn missing_voice_notes_become_text_first() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        place.add_voice();
        let started = place.begin(MINE);
        let seen = Mutex::new(Vec::new());
        place.run(
            &started,
            &How {
                speech: whisper(),
                tell: &|_, stage, _, _| seen.lock().unwrap().push(stage),
                ..PLAIN
            },
        );
        assert_eq!(texts(&place), [Some("Abzweig zur Hütte ist zu.".into())]);
        let source = place.books.store().source(started.book, &|_| None).unwrap();
        assert_eq!(source.notes.len(), 1);
        assert_eq!(seen.lock().unwrap()[..2], ["speech", "photos"]);
        assert_eq!(place.stage(started.book), Finished);
        assert!(others(&place, started.book).is_empty());
    }

    /// The texts of the notes in the source of a finished book.
    fn in_book(place: &Place, book: Uuid) -> Vec<String> {
        assert_eq!(place.stage(book), Finished);
        let source = place.books.store().source(book, &|_| None).unwrap();
        source.notes.into_iter().map(|note| note.text).collect()
    }

    #[test]
    fn a_text_written_before_its_turn_stays() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        place.add_voice();
        let second = place.add_voice();
        let started = place.begin(MINE);
        place.run(
            &started,
            &How {
                speech: whisper(),
                tell: &|place, stage, done, _| {
                    if (stage, done) == (SPEECH, 0) {
                        place.app.set_media_text(second, "Von mir").unwrap();
                    }
                },
                ..PLAIN
            },
        );
        let heard = "Abzweig zur Hütte ist zu.".to_owned();
        let mine = "Von mir".to_owned();
        let texts: Vec<String> = texts(&place).into_iter().flatten().collect();
        assert_eq!(texts, [heard.clone(), mine.clone()]);
        assert_eq!(in_book(&place, started.book), [heard, mine]);
    }

    #[test]
    fn a_text_written_while_its_note_is_heard_stays() {
        use std::os::unix::fs::PermissionsExt;
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let note = place.add_voice();
        // Says when it listens, and goes on when told.
        let program = place.dir.join("slow-whisper.sh");
        let file = |end: &str| place.dir.join(format!("slow-whisper.sh.{end}"));
        let script = "#!/bin/sh\n: > \"$0.listens\"\n\
             n=0; while [ ! -e \"$0.go\" ] && [ $n -lt 200 ]; do sleep 0.05; n=$((n+1)); done\n\
             echo Gehört\n";
        std::fs::write(&program, script).unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = place.begin(MINE);
        std::thread::scope(|scope| {
            let run = scope.spawn(|| {
                let how = How {
                    speech: Some(program.clone()),
                    ..PLAIN
                };
                place.run(&started, &how);
            });
            while !file("listens").exists() && !run.is_finished() {
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            place.app.set_media_text(note, "Von mir").unwrap();
            std::fs::write(file("go"), "").unwrap();
        });
        assert_eq!(texts(&place), [Some("Von mir".into())]);
        assert_eq!(in_book(&place, started.book), ["Von mir"]);
    }

    #[test]
    fn a_book_finished_meanwhile_stays_finished() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(MINE);
        let late = crate::books::Started {
            book: id,
            owner: None,
            stop: Default::default(),
        };
        place.run(&late, &PLAIN);
        assert_eq!(place.stage(id), Finished);
        assert!(others(&place, id).is_empty());
    }

    #[test]
    fn without_speech_recognition_it_goes_on() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        place.add_voice();
        place.add_voice();
        // It is not there, and it fails.
        for (speech, why) in [
            (None, NO_SPEECH),
            (Some("/bin/false".into()), SPEECH_FAILED),
        ] {
            let started = place.begin(MINE);
            place.run(&started, &How { speech, ..PLAIN });
            assert_eq!(place.stage(started.book), Finished);
            let told = format!("2 Sprachnotizen haben noch keinen Text und fehlen im Buch: {why}.");
            assert_eq!(others(&place, started.book), [told]);
        }
        assert_eq!(texts(&place), [None, None]);
    }

    #[test]
    fn a_book_that_was_only_not_noted_is_kept() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let id = place.made(MINE);
        let store = place.books.store();
        store
            .change(id, |book| {
                book.title.edited = Some("Meins".into());
                Ok(())
            })
            .unwrap();
        // As if the program had ended between the two files.
        store
            .set_stage(id, Unfinished(Why::Stopped), Vec::new())
            .unwrap();
        let again = place.books.begin_again(MINE, id).unwrap();
        place.run(&again, &PLAIN);
        assert_eq!(place.stage(id), Finished);
        assert_eq!(store.book(id).unwrap().title.shown(), "Meins");
    }

    /// What a run says at its end is stored before the book is, and what fails after that
    /// does not take its place.
    #[test]
    fn what_fails_after_the_book_is_stored_keeps_the_remarks() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let started = place.begin(MINE);
        let id = started.book;
        let store = place.books.store();
        let noted = Mutex::new(Vec::new());
        let how = How {
            tell: &|place, stage, done, _| {
                if (stage, done) == (PAGES, 0) {
                    assert!(place.books.store().book(id).is_err());
                    *noted.lock().unwrap() = place.remarks(id);
                }
            },
            ..PLAIN
        };
        place.run(&started, &how);
        let remarks = place.remarks(id);
        assert!(!remarks.is_empty());
        assert_eq!(noted.into_inner().unwrap(), remarks);

        let stopped = Unfinished(Why::Stopped);
        store.set_stage(id, stopped, remarks.clone()).unwrap();
        let again = place.books.begin_again(MINE, id).unwrap();
        place.with_work(&again, &PLAIN, |work| {
            note_halt(work, Halted::failed(NOT_WRITTEN));
        });
        assert_eq!(
            (place.stage(id), place.remarks(id)),
            (stopped, remarks.clone())
        );
        let again = place.books.begin_again(MINE, id).unwrap();
        place.run(&again, &PLAIN);
        assert_eq!((place.stage(id), place.remarks(id)), (Finished, remarks));
    }

    #[test]
    fn a_tour_that_is_gone_is_told() {
        let place = Place::new();
        let started = place.begin(MINE);
        place.app.delete_track(place.tour).unwrap();
        place.run(&started, &PLAIN);
        assert_eq!(place.stage(started.book), Unfinished(Why::Failed));
        assert_eq!(place.remarks(started.book).len(), 1);
    }

    #[test]
    fn a_photo_that_cannot_be_read_is_named_in_german() {
        if !ffmpeg_available() {
            return;
        }
        let place = Place::new();
        let media = place.app.track_detail(place.tour).unwrap().media;
        let file = place.app.media_path(media[0].record.id).unwrap();
        std::fs::write(&file, "no picture").unwrap();
        let started = place.begin(MINE);
        place.run(&started, &PLAIN);
        assert_eq!(place.stage(started.book), Finished);
        let remarks = others(&place, started.book);
        assert_eq!(remarks.len(), 1);
        let told = "Dieses Foto lässt sich nicht lesen.";
        assert!(remarks[0].ends_with(told), "{remarks:?}");
    }
}
