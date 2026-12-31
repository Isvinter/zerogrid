//! Makes the PDF of a photo book.

use std::collections::{BTreeMap, HashSet};
use std::io::ErrorKind;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, OnceLock, PoisonError};
use std::time::UNIX_EPOCH;

use core_book::{
    Amount, BookError, Done, Halt, Helpers, Kind, OnGone, PHOTOS, Photo, Produced, Purpose, Run,
    Source, Stage, days, notes_left_out, picked, produce, ranks, too_coarse, typeset, unchecked,
    words,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::cli::BookArgs;
use crate::german::{self, NoAnswer, count};
use crate::models::Models;
use crate::progress::Progress;
use crate::target::{Target, is_new, not_written, size_of};
use crate::work::{Folder, Judged};
use crate::{live, say, say_all, steps};

const PNG_DPI: f32 = 100.0;
/// In the folder to keep, until there is a book.
const STATE: &str = "book-work.json";

/// Where a book goes, checked before any work is done.
pub struct Place {
    target: Target,
    folder: Folder,
    state: State,
}

/// What a call that did not come to its end left in the folder to keep.
#[derive(Default, Serialize, Deserialize)]
struct State {
    judged: Judged,
    /// The files of the photos: a photo is known by the name of its file only.
    files: BTreeMap<Uuid, Seen>,
}

/// How large a file was, and when it was changed, in nanoseconds since 1970.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
struct Seen(u64, u64);

impl Seen {
    fn of(file: &Path) -> Option<Seen> {
        let about = file.metadata().ok()?;
        let changed = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        Some(Seen(about.len(), changed.as_nanos() as u64))
    }
}

impl State {
    /// Forgets what is known of the photos whose files are others now, and removes their
    /// copies: one from before does if a photo cannot be copied.
    fn renew(&mut self, photos: &[Photo], copies: &Path) -> Result<(), String> {
        for photo in photos {
            // Its disk may not be connected; then what there is still holds.
            let Some(now) = Seen::of(&photo.file) else {
                continue;
            };
            if self.files.get(&photo.id) != Some(&now) {
                let copy = copies.join(format!("{}.jpg", photo.id));
                match std::fs::remove_file(&copy) {
                    Err(e) if e.kind() != ErrorKind::NotFound => {
                        return Err(format!(
                            "„{}“ lässt sich nicht löschen: {e}",
                            copy.display()
                        ));
                    }
                    _ => {}
                }
                self.judged.forget(photo.id);
                self.files.insert(photo.id, now);
            }
        }
        Ok(())
    }
}

impl Place {
    pub fn check(book: &BookArgs) -> Result<Place, String> {
        let target = Target::check("buch", book.output.as_deref(), book.force, &[&book.png])?;
        if let Some(keep) = &book.keep {
            live::check_outside(keep)?;
            // One of a book that is finished is not for another one.
            if !is_new(keep) && !keep.join(STATE).is_file() {
                return Err(format!(
                    "„{}“ muss ein neuer oder leerer Ordner sein.",
                    keep.display()
                ));
            }
        }
        let (folder, state) = Folder::open(book.keep.as_deref(), "buch", STATE)?;
        Ok(Place {
            target,
            folder,
            state,
        })
    }
}

pub fn make_book(
    source: &Source,
    args: &BookArgs,
    models: &Models,
    place: Place,
) -> Result<(), String> {
    say(&format!(
        "Gefunden: {}, {}, {}",
        count(source.tours.len(), "Tour", "Touren"),
        count(source.photos.len(), "Foto", "Fotos"),
        count(source.notes.len(), "Notiz", "Notizen"),
    ));
    let Place {
        target,
        folder,
        mut state,
    } = place;
    folder.make(PHOTOS)?;
    state.renew(&source.photos, &folder.path.join(PHOTOS))?;
    // From now on it is one that can be gone on with.
    let written = folder.write(STATE, &state);
    written.map_err(|e| not_written(&folder.path.join(STATE), &e))?;
    let Produced {
        book,
        unreadable,
        kept_out,
        unchecked: nobody_saw,
        plain,
        quotes_written,
    } = arrange(source, args, models, &folder, &mut state)?;
    let mut problems: Vec<String> = source.problems.iter().map(german::problem).collect();
    problems.extend(unreadable.iter().map(|photo| words::unreadable(photo)));
    problems.extend(kept_out);
    problems.extend(words::notes_missing(
        notes_left_out(source, &book),
        quotes_written,
    ));
    if book.spreads.is_empty() {
        return Err(german::nothing(&problems));
    }
    // Before anything else can fail: the models took long.
    if let Some(dir) = &args.keep {
        keep_json(&dir.join("book.json"), &book)?;
    }

    say("Setze die Seiten …");
    let purpose = match args.print {
        true => Purpose::Print,
        false => Purpose::Screen,
    };
    let pages = typeset(&book, &folder.path, purpose).map_err(german::error)?;
    let pdf = pages.pdf().map_err(german::error)?;
    if let Some(dir) = &args.png {
        std::fs::create_dir_all(dir).map_err(|e| not_written(dir, &e))?;
        let digits = pages.pages().to_string().len().max(2);
        for page in 0..pages.pages() {
            let png = pages.png(page, PNG_DPI).map_err(german::error)?;
            let file = dir.join(format!("seite-{:0digits$}.png", page + 1));
            std::fs::write(&file, png).map_err(|e| not_written(&file, &e))?;
        }
    }
    target.write(&pdf)?;
    folder.forget(STATE);

    say(&format!(
        "Fertig: {} ({}, {})",
        target.pdf.display(),
        count(pages.pages(), "Seite", "Seiten"),
        size_of(&pdf),
    ));
    say_all("Nicht alles kam vom Modell, der Rest ist schlicht:", &plain);
    say_all("Nicht alles ist im Buch:", &problems);
    say_all(
        "Zu beachten:",
        &unchecked(nobody_saw).into_iter().collect::<Vec<_>>(),
    );
    let coarse = too_coarse(&book).into_iter();
    let coarse = coarse.map(|(day, dpi)| format!("{day}: {dpi} dpi"));
    say_all(
        "Zu grob für einen guten Druck (unter 150 dpi):",
        &coarse.collect::<Vec<_>>(),
    );
    for warning in pages.warnings() {
        say(&format!("Hinweis vom Satz: {warning}"));
    }
    Ok(())
}

fn keep_json(file: &Path, content: &impl Serialize) -> Result<(), String> {
    let json = serde_json::to_vec_pretty(content)
        .map_err(|e| format!("„{}“ lässt sich nicht schreiben: {e}", file.display()))?;
    std::fs::write(file, json).map_err(|e| not_written(file, &e))
}

/// What `judgements.json` says of a photo, to compare models by it.
#[derive(Serialize)]
struct JudgedPhoto {
    id: Uuid,
    /// Only the name: where the photos are is nobody's business.
    file: String,
    mark: Option<f32>,
    kind: Option<Kind>,
    /// The place of the mark among all of the book, from 0 to 1.
    rank: Option<f32>,
    chosen: bool,
}

/// Makes the book with its photos in `folder`. What a model judged is kept
/// before the writing starts, and each mark for a call that goes on.
fn arrange(
    source: &Source,
    args: &BookArgs,
    models: &Models,
    folder: &Folder,
    before: &mut State,
) -> Result<Produced, String> {
    let progress = Progress::of_this_terminal();
    let (judges, any) = (models.judge.is_some(), models.any());
    let keep_judged = |done: &Done| match &args.keep {
        Some(dir) if judges => {
            let judged = judged(source, args.amount.into(), done);
            keep_json(&dir.join("judgements.json"), &judged)
        }
        _ => Ok(()),
    };
    let loading = Once::new();
    let tell_loading = || {
        loading.call_once(|| {
            if any {
                steps::tell_loading();
            }
        });
    };
    // Who judges.
    let name = args
        .models
        .judge_model
        .as_ref()
        .or(args.models.model.as_ref());
    let name = name.map(String::as_str);
    let mut done = before.judged.done(name).of_photos();
    done.unreadable.clear();
    let before = Mutex::new(before);
    let so_far = Mutex::new(done.clone());
    let lock = || so_far.lock().unwrap_or_else(PoisonError::into_inner);
    let (stop, not_kept) = (AtomicBool::new(false), OnceLock::new());
    let made = produce(
        source,
        args.amount.into(),
        args.title.clone(),
        &folder.path.join(PHOTOS),
        &Helpers {
            judge: models.judge.as_deref(),
            writers: models.writers(),
        },
        &mut done,
        &Run {
            progress: &|stage, n, all| {
                if stage != Stage::Photos {
                    tell_loading();
                }
                if n == 0 && matches!(stage, Stage::Captions | Stage::Texts) {
                    // Writing takes long and would be lost if the end could not be kept either.
                    if let Err(why) = keep_judged(&lock()) {
                        let _ = not_kept.set(why);
                        stop.store(true, Ordering::Relaxed);
                    }
                }
                progress.show(steps::name_of(stage), n, all);
            },
            keep: &|done| {
                *lock() = done.clone();
                let mut before = before.lock().unwrap_or_else(PoisonError::into_inner);
                before.judged.keep(name, &done.of_photos());
                let written = folder.write(STATE, &**before);
                written.map_err(|e| BookError::Io(e.to_string()))
            },
            stop: &stop,
            on_gone: OnGone::Plain,
        },
    );
    progress.end();
    if let Some(why) = not_kept.into_inner() {
        return Err(why);
    }
    let mut produced = made.map_err(|halt| match halt {
        Halt::Failed(error) => german::error(error),
        Halt::Stopped => "Das Buch ist nicht fertig geworden.".to_owned(),
        Halt::Gone => german::no_answer(&NoAnswer {
            what: "das Buch",
            kept: args.keep.as_deref(),
            keep: "--keep",
            without: ", wenn du --model und --judge-model weglässt",
        }),
    })?;
    tell_loading();
    keep_judged(&done)?;
    let keep = args.keep.as_ref().map(|_| "--keep");
    let nothing = german::nothing_judged(produced.book.photos.len(), &done, keep);
    produced.kept_out.splice(0..0, nothing);
    Ok(produced)
}

/// Every photo that has a copy, with what the judge said of it.
fn judged(source: &Source, amount: Amount, done: &Done) -> Vec<JudgedPhoto> {
    let marks = done.judgements();
    let ranks = ranks(&marks);
    let picked = picked(source, amount, done);
    let chosen = picked.iter().flat_map(|day| &day.chosen);
    let chosen: HashSet<Uuid> = chosen.map(|rated| rated.photo.id).collect();
    let photos = days(source).into_iter().flat_map(|day| day.photos);
    photos
        .filter(|photo| done.measured.contains_key(&photo.id))
        .map(|photo| JudgedPhoto {
            id: photo.id,
            file: photo
                .file
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            mark: marks.get(&photo.id).map(|judgement| judgement.mark),
            kind: marks.get(&photo.id).map(|judgement| judgement.kind),
            rank: ranks.get(&photo.id).copied(),
            chosen: chosen.contains(&photo.id),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use core_book::Judgement;

    use super::*;

    #[test]
    fn a_copy_goes_only_if_its_photo_is_another_one_now() {
        let dir = tempfile::tempdir().unwrap();
        let photo = Photo {
            id: Uuid::from_u128(1),
            file: dir.path().join("a.jpg"),
            tour: None,
            taken: None,
            place: None,
        };
        let copy = dir.path().join(format!("{}.jpg", photo.id));
        let photos = [photo.clone()];
        let mut state = State::default();
        let mark = Judgement::new(5.0, Kind::Detail);
        let done = Done {
            marks: BTreeMap::from([(photo.id, Some(mark))]),
            ..Done::default()
        };
        std::fs::write(&photo.file, "first").unwrap();
        state.renew(&photos, dir.path()).unwrap();
        state.judged.keep(Some("m"), &done);
        std::fs::write(&copy, "copy").unwrap();
        let mut is_known = || {
            state.renew(&photos, dir.path()).unwrap();
            (state.judged.done(Some("m")).marks.len(), copy.exists())
        };
        assert_eq!(is_known(), (1, true));
        // Its disk is not connected, and then it is again.
        let away = dir.path().join("away.jpg");
        std::fs::rename(&photo.file, &away).unwrap();
        assert_eq!(is_known(), (1, true));
        std::fs::rename(&away, &photo.file).unwrap();
        assert_eq!(is_known(), (1, true));
        std::fs::write(&photo.file, "another one").unwrap();
        assert_eq!(is_known(), (0, false));
    }
}
