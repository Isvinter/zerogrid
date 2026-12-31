//! Makes a book from its source, so that it can be stopped at any time and go
//! on later from what is finished.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::BookError;
use crate::book::{Book, make};
use crate::calendar::same_time;
use crate::kept_out::KeptOut;
use crate::model::{Judge, Kind, judge_all};
use crate::picture::{Measured, copy_all, name_of};
use crate::select::{Amount, Judgement, Picked, pick, ranks};
use crate::source::{Photo, Source, days};
use crate::write::{DayTexts, Writers, write};

/// What is finished of a book. `None` in a map: tried, and there is nothing to
/// be had. What is in here is never asked for again.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Done {
    pub measured: BTreeMap<Uuid, Measured>,
    /// Photos that are not in the book, each with its file name and why.
    pub unreadable: BTreeMap<Uuid, String>,
    pub marks: BTreeMap<Uuid, Option<Judgement>>,
    /// Photos without a mark here that a model found fit nevertheless.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub checked: BTreeSet<Uuid>,
    pub captions: BTreeMap<Uuid, Option<String>>,
    /// By the place of the day in [`days`].
    pub days: BTreeMap<usize, DayTexts>,
    /// Whether a title was asked for.
    pub titled: bool,
    pub title: Option<String>,
}

impl Done {
    /// Whether a model found this photo unsuitable or gave no answer for it.
    pub fn is_out(&self, photo: Uuid) -> bool {
        let mark = self.marks.get(&photo);
        mark.is_some_and(|mark| mark.is_none_or(|mark| mark.kind == Kind::Unsuitable))
    }

    /// Whether a model was asked if this photo is one for a book, whatever it said.
    pub(crate) fn is_checked(&self, photo: Uuid) -> bool {
        let mark = self.marks.get(&photo);
        let is_marked = mark.is_some_and(|mark| mark.is_none_or(|mark| mark.is_current()));
        is_marked || self.checked.contains(&photo)
    }

    /// Without texts: those depend on more than the photos.
    pub fn of_photos(&self) -> Done {
        Done {
            measured: self.measured.clone(),
            unreadable: self.unreadable.clone(),
            marks: self.marks.clone(),
            checked: self.checked.clone(),
            ..Done::default()
        }
    }

    /// The marks of the photos that can be in the book.
    pub fn judgements(&self) -> HashMap<Uuid, Judgement> {
        let marks = self.marks.iter();
        marks
            .filter(|(id, _)| self.measured.contains_key(id))
            .filter_map(|(id, mark)| Some((*id, (*mark)?)))
            .collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Photos,
    Judge,
    Captions,
    Texts,
}

/// What to do once a model is gone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnGone {
    /// Finish it with plain texts. While photos are judged it halts all the same.
    Plain,
    /// Stop with [`Halt::Gone`], to go on later.
    Stop,
}

/// The models; what nobody does stays plain, but what is done already counts.
pub struct Helpers<'a> {
    pub judge: Option<&'a dyn Judge>,
    pub writers: Writers<'a>,
}

pub struct Run<'a> {
    /// Hears how many of all are done, those from before included.
    pub progress: &'a (dyn Fn(Stage, usize, usize) + Sync),
    /// Called after each photo, mark and text, never twice at a time but from
    /// several threads. If it fails, the work stops.
    pub keep: &'a (dyn Fn(&Done) -> Result<(), BookError> + Sync),
    /// Read before each photo and each request to a model.
    pub stop: &'a AtomicBool,
    pub on_gone: OnGone,
}

#[derive(Debug)]
pub struct Produced {
    pub book: Book,
    /// The photos that could not be read.
    pub unreadable: Vec<String>,
    /// How many photos are kept out as they are none for a book, in words for the user and
    /// without a full stop.
    pub kept_out: Vec<String>,
    /// How many photos in the book no model saw and no words tell of; [`crate::unchecked`]
    /// has the words for it.
    pub unchecked: usize,
    /// What a model should have done but did not, in words for the user.
    pub plain: Vec<String>,
    /// Whether a model wrote any quote.
    pub quotes_written: bool,
}

/// Why there is no book yet.
#[derive(Debug)]
pub enum Halt {
    Stopped,
    /// A model does not answer any more.
    Gone,
    Failed(BookError),
}

impl From<BookError> for Halt {
    fn from(error: BookError) -> Self {
        Halt::Failed(error)
    }
}

impl Run<'_> {
    /// An error if the user wants to stop.
    pub(crate) fn go_on(&self) -> Result<(), Halt> {
        go_on(self.stop)
    }

    /// An error if the work must not go on without the model.
    pub(crate) fn model_gone(&self) -> Result<(), Halt> {
        self.on_gone.model_gone()
    }
}

/// An error if the user wants to stop.
pub(crate) fn go_on(stop: &AtomicBool) -> Result<(), Halt> {
    match stop.load(Ordering::Relaxed) {
        true => Err(Halt::Stopped),
        false => Ok(()),
    }
}

impl OnGone {
    /// An error if the work must not go on without the model.
    pub(crate) fn model_gone(self) -> Result<(), Halt> {
        match self {
            OnGone::Plain => Ok(()),
            OnGone::Stop => Err(Halt::Gone),
        }
    }
}

#[cfg(test)]
impl Run<'static> {
    /// Tells and keeps nothing and never stops.
    pub(crate) fn to_the_end() -> Self {
        static NEVER: AtomicBool = AtomicBool::new(false);
        Run {
            progress: &|_, _, _| {},
            keep: &|_| Ok(()),
            stop: &NEVER,
            on_gone: OnGone::Plain,
        }
    }
}

/// Copies the photos into the folder `copies`, chooses among them, has the texts written
/// and lays out the book. What `done` has already is not done again, and all
/// that gets done is added to it, so that after a [`Halt`] the same call goes
/// on. `title` is that of the user.
pub fn produce(
    source: &Source,
    amount: Amount,
    title: Option<String>,
    copies: &Path,
    helpers: &Helpers,
    done: &mut Done,
    run: &Run,
) -> Result<Produced, Halt> {
    copy_all(&source.photos, copies, done, run)?;
    loop {
        let days = measured_days(source, done);
        let unreadable = judge_all(helpers.judge, &days, copies, done, run)?;
        if unreadable.is_empty() {
            break;
        }
        // Then another photo may stand for its burst.
        for photo in source.photos.iter().filter(|p| unreadable.contains(&p.id)) {
            done.measured.remove(&photo.id);
            let told = format!("{}: its copy cannot be read", name_of(photo));
            done.unreadable.insert(photo.id, told);
        }
    }
    let picked = picked(source, amount, done);
    let mut out = KeptOut::default();
    for photo in kept_out(source, done) {
        out.count(done.marks.get(&photo).copied());
    }
    let title = title.map(|title| title.trim().to_owned());
    let title = title.filter(|title| !title.is_empty());
    let (texts, plain) = write(
        source,
        &picked,
        copies,
        &helpers.writers,
        title.is_some(),
        done,
        run,
    )?;
    let mut book = make(source, &picked, amount, &texts);
    book.title.edited = title;
    let in_book: HashSet<Uuid> = book
        .days
        .iter()
        .flat_map(|day| day.photos.clone())
        .collect();
    let is_checked = |photo: &Uuid| done.is_checked(*photo) || source.checked.contains(photo);
    let unchecked = in_book.iter().filter(|photo| !is_checked(photo)).count();
    let unreadable = source.photos.iter();
    let unreadable = unreadable.filter_map(|photo| done.unreadable.get(&photo.id).cloned());
    Ok(Produced {
        book,
        unreadable: unreadable.collect(),
        kept_out: out.german(),
        unchecked,
        plain,
        quotes_written: texts.days.iter().any(|day| day.quote.is_some()),
    })
}

/// The photos of each day of `source` that have a copy.
fn measured_days(source: &Source, done: &Done) -> Vec<Vec<(Photo, Measured)>> {
    let measured = |photo: Photo| {
        let found = *done.measured.get(&photo.id)?;
        Some((photo, found))
    };
    days(source)
        .into_iter()
        .map(|day| day.photos.into_iter().filter_map(measured).collect())
        .collect()
}

/// The photos of `source` that are none for a book by the marks there are, with all that show
/// much the same: neither chosen nor to be put in by hand.
pub fn kept_out(source: &Source, done: &Done) -> HashSet<Uuid> {
    let picked = picked(source, Amount::Normal, done);
    let left = picked
        .iter()
        .flat_map(|day| day.chosen.iter().chain(&day.spare));
    let left: HashSet<Uuid> = left.map(|rated| rated.photo.id).collect();
    let photos = source.photos.iter().map(|photo| photo.id);
    let photos = photos.filter(|id| done.measured.contains_key(id) && !left.contains(id));
    photos.collect()
}

/// Whether two photos show much the same within the minutes of a series, as for a calendar:
/// what keeps the one out is most likely on the other as well.
fn same_shortly((a, seen): &(Photo, Measured), (b, other): &(Photo, Measured)) -> bool {
    let times = a.taken.zip(b.taken);
    let same = || times.is_some_and(|(a, b)| same_time(a, b)) && seen.alike(other);
    a.id == b.id || same()
}

/// The photos of each day of `source`, chosen by the marks there are.
pub fn picked(source: &Source, amount: Amount, done: &Done) -> Vec<Picked> {
    let marks = done.judgements();
    let ranks = ranks(&marks);
    let days = measured_days(source, done);
    // A model that gave no answer may have refused one as the photo is unsuitable.
    let all = days.iter().flatten();
    let out = all.clone().filter(|(photo, _)| done.is_out(photo.id));
    let out: Vec<&(Photo, Measured)> = out.collect();
    let goes_with = all.filter(|photo| out.iter().any(|out| same_shortly(photo, out)));
    let out: HashSet<Uuid> = goes_with.map(|(photo, _)| photo.id).collect();
    let ranked = |(photo, measured): (Photo, Measured)| {
        let ranked = match done.marks.get(&photo.id) {
            // It has no rank, but must be known as such.
            _ if out.contains(&photo.id) => Some((Kind::Unsuitable, 0.0)),
            Some(Some(judged)) => ranks.get(&photo.id).map(|rank| (judged.kind, *rank)),
            _ => None,
        };
        (photo, measured, ranked)
    };
    days.into_iter()
        .map(|day| pick(day.into_iter().map(ranked).collect(), amount))
        .collect()
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::PathBuf;
    use std::sync::Mutex;

    use image::RgbImage;

    use super::*;
    use crate::book::tests::{DAY, HOUR, note};
    use crate::model::{ModelError, Writer};
    use crate::picture::tests::needs_ffmpeg;
    use crate::when::LocalTime;

    const GOOD: &str = "Früh ging es los. Am Nachmittag war es geschafft.";
    /// By the photo; the second is refused as often as it is written.
    const CAPTIONS: [&str; 5] = [
        "Hütte am Hang",
        "Herrlich",
        "Kuh am Zaun",
        "Ein Brunnen",
        "Tor zum Wald",
    ];

    /// A source whose files are there: three photos on the first day, two on the
    /// second, and notes on both.
    struct Files {
        dir: tempfile::TempDir,
        source: Source,
    }

    impl Files {
        fn new() -> Files {
            let dir = tempfile::tempdir().unwrap();
            let photos = [(0, 8), (0, 9), (0, 10), (1, 8), (1, 9)];
            let photos = photos.iter().zip(1_u8..).map(|(&(day, hour), i)| {
                let file = dir.path().join(format!("{i}.png"));
                // Grey tells the model below which photo it sees.
                let grey = image::Rgb([i * 40; 3]);
                RgbImage::from_pixel(64, 48, grey).save(&file).unwrap();
                Photo {
                    id: Uuid::from_u128(u128::from(i)),
                    file,
                    tour: None,
                    taken: Some(LocalTime(day * DAY + hour * HOUR)),
                    place: None,
                }
            });
            let source = Source {
                photos: photos.collect(),
                notes: vec![
                    note(0, "ähm der Bus war voll"),
                    note(0, "Regen am Morgen"),
                    note(1, "ähm der Käse war gut"),
                ],
                ..Source::default()
            };
            Files { dir, source }
        }

        fn with_a_broken_photo() -> Files {
            let mut files = Files::new();
            let file = files.dir.path().join("broken.jpg");
            std::fs::write(&file, [0xFF, 0xD8, 0xFF, 0xE0, 1, 2, 3]).unwrap();
            files.source.photos.push(Photo {
                id: Uuid::from_u128(9),
                file,
                ..files.source.photos[0].clone()
            });
            files
        }

        /// More photos of one day than a book takes, in the order of their
        /// files: two and two of the same time, and some without any.
        fn with_equal_and_missing_times() -> Files {
            let mut files = Files::new();
            let hours = [8, 8, 9, 9, 10, 11].map(Some);
            let hours = hours.into_iter().chain([None; 6]);
            files.source.photos = hours
                .zip(1_u8..)
                .map(|(hour, i)| {
                    let file = files.dir.path().join(format!("{i:02}.png"));
                    // Not alike, else those of one time would be a burst.
                    RgbImage::from_fn(64, 48, |x, y| {
                        let bright = (x / 8 + y / 8 * 8 + 1) * u32::from(i) % 7 < 3;
                        image::Rgb([if bright { 220 } else { 40 }; 3])
                    })
                    .save(&file)
                    .unwrap();
                    Photo {
                        id: Uuid::from_u128(i.into()),
                        file,
                        tour: None,
                        taken: hour.map(|hour| LocalTime(hour * HOUR)),
                        place: None,
                    }
                })
                .collect();
            files.source.notes.clear();
            files
        }

        fn copies(&self, name: &str) -> PathBuf {
            let copies = self.dir.path().join(name);
            let _ = std::fs::create_dir_all(&copies);
            copies
        }

        /// As Base has it: read back, without paths, and the files are gone.
        fn lose_originals(&mut self) {
            for photo in &mut self.source.photos {
                std::fs::remove_file(&photo.file).unwrap();
                photo.file = PathBuf::new();
            }
        }
    }

    /// Answers the same to the same and writes no good text for the second day.
    #[derive(Default)]
    struct Model<'a> {
        asked: RefCell<Vec<String>>,
        /// The photos it says nothing about, by their places.
        refuses: Vec<usize>,
        /// Gone after so many answers.
        answers: Cell<Option<usize>>,
        /// Set while it is asked for something with these words.
        stop: Option<(&'a str, &'a AtomicBool)>,
    }

    impl Model<'_> {
        fn gone_after(answers: usize) -> Self {
            Model {
                answers: Cell::new(Some(answers)),
                ..Model::default()
            }
        }

        fn helpers(&self) -> Helpers<'_> {
            Helpers {
                judge: Some(self),
                writers: Writers {
                    captions: Some(self),
                    texts: Some(self),
                },
            }
        }

        fn ask(&self, what: String) -> Result<(), ModelError> {
            if let Some((words, stop)) = self.stop
                && what.contains(words)
            {
                stop.store(true, Ordering::Relaxed);
            }
            self.asked.borrow_mut().push(what);
            match self.answers.get() {
                Some(0) => Err(ModelError::Gone("secret words".into())),
                left => {
                    self.answers.set(left.map(|n| n - 1));
                    Ok(())
                }
            }
        }

        fn asked(self) -> Vec<String> {
            self.asked.into_inner()
        }
    }

    /// Which photo this is, from 0.
    fn seen(jpeg: &[u8]) -> usize {
        let grey = image::load_from_memory(jpeg).unwrap().into_luma8();
        (usize::from(grey.get_pixel(30, 20).0[0]) + 20) / 40 - 1
    }

    impl Judge for Model<'_> {
        fn judge(&self, jpeg: &[u8]) -> Result<Judgement, ModelError> {
            let photo = seen(jpeg);
            self.ask(format!("judge {photo}"))?;
            if self.refuses.contains(&photo) {
                return Err(ModelError::Answer("secret words".into()));
            }
            Ok(Judgement::new(3.3 + photo as f32, Kind::Landscape))
        }
    }

    impl Writer for Model<'_> {
        fn write(&self, order: &str, jpeg: Option<&[u8]>) -> Result<String, ModelError> {
            let photo = jpeg.map(seen);
            self.ask(format!("{photo:?} {order}"))?;
            let material = order.rsplit_once("Material:\n").map_or("", |(_, m)| m);
            let text = if let Some(photo) = photo {
                CAPTIONS[photo]
            } else if order.starts_with("Unten stehen Notizen") {
                "2, 1"
            } else if order.starts_with("Glätte") {
                let (_, note) = order.rsplit_once("<notiz>\n").unwrap();
                let quotes = ["Der Bus war voll.", "Regen am Morgen.", "Der Käse war gut."];
                let words = ["Bus", "Regen", "Käse"];
                let which = words.iter().position(|word| note.contains(word)).unwrap();
                quotes[which]
            } else if order.starts_with("Schreibe den Text zu einem Tag") {
                if material.contains("Käse") {
                    "Müde."
                } else {
                    GOOD
                }
            } else {
                "Am See"
            };
            Ok(text.into())
        }
    }

    const NOBODY: Helpers = Helpers {
        judge: None,
        writers: Writers {
            captions: None,
            texts: None,
        },
    };

    /// Goes on from `done`, which afterwards is what was kept last, as Base
    /// reads it back, and stops after so many units.
    fn go_on(
        files: &Files,
        copies: &str,
        helpers: &Helpers,
        done: &mut Done,
        units: usize,
        on_gone: OnGone,
    ) -> Result<Produced, Halt> {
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
            on_gone,
        };
        let copies = files.copies(copies);
        let made = produce(
            &files.source,
            Amount::Normal,
            None,
            &copies,
            helpers,
            done,
            &run,
        );
        let kept = kept.into_inner().unwrap().1;
        let read_back = serde_json::from_str(&kept).unwrap();
        // Nothing is finished that was not kept.
        assert_eq!(*done, read_back);
        *done = read_back;
        made
    }

    fn in_one_go(files: &Files) -> (Produced, Vec<String>, Done) {
        let (model, mut done) = (Model::default(), Done::default());
        let helpers = model.helpers();
        let made = go_on(files, "whole", &helpers, &mut done, 0, OnGone::Stop).unwrap();
        (made, model.asked(), done)
    }

    fn without_id(mut book: Book) -> Book {
        book.id = Uuid::nil();
        book
    }

    fn same(a: Produced, b: Produced) {
        assert_eq!(without_id(a.book), without_id(b.book));
        assert_eq!(a.unreadable, b.unreadable);
        assert_eq!(a.plain, b.plain);
        assert_eq!(a.kept_out, b.kept_out);
        assert_eq!(a.quotes_written, b.quotes_written);
    }

    #[test]
    fn in_one_go_everything_is_tried_once() {
        needs_ffmpeg!();
        let files = Files::with_a_broken_photo();
        let (made, asked, done) = in_one_go(&files);
        // Five marks; captions, one of them twice; choice, two quotes and a
        // text; a quote and a text twice; the title.
        assert_eq!(asked.len(), 5 + 6 + 4 + 3 + 1, "{asked:#?}");
        assert_eq!((done.measured.len(), done.unreadable.len()), (5, 1));
        assert_eq!((done.marks.len(), done.captions.len()), (5, 5));
        assert_eq!((done.days.len(), done.titled), (2, true));
        assert_eq!(done.captions[&Uuid::from_u128(2)], None);
        assert_eq!(made.book.title.shown(), "Am See");
        assert_eq!(made.unreadable, ["broken.jpg: it cannot be decoded"]);
        assert!(made.kept_out.is_empty());
        assert_eq!(
            made.plain,
            [
                "1 Foto ist ohne Unterschrift geblieben: Das Modell schrieb nichts Brauchbares.",
                "1 Tagestext ist schlicht geblieben: Das Modell schrieb nichts Brauchbares.",
            ]
        );
        assert!(made.quotes_written);
    }

    #[test]
    fn stopped_and_resumed_gives_the_same_book() {
        needs_ffmpeg!();
        let files = Files::with_a_broken_photo();
        let whole = without_id(in_one_go(&files).0.book);
        for units in 1.. {
            let copies = format!("copies{units}");
            let (model, mut done) = (Model::default(), Done::default());
            let helpers = model.helpers();
            let first = go_on(&files, &copies, &helpers, &mut done, units, OnGone::Stop);
            if first.is_ok() {
                // Six photos, five marks, five captions, two days and a title.
                assert_eq!(units, 19);
                break;
            }
            assert!(matches!(first, Err(Halt::Stopped)), "{units}: {first:?}");
            let resumed = go_on(&files, &copies, &helpers, &mut done, 0, OnGone::Stop).unwrap();
            assert_eq!(without_id(resumed.book), whole, "{units}");
        }
    }

    #[test]
    fn nothing_is_asked_twice() {
        needs_ffmpeg!();
        let files = Files::with_a_broken_photo();
        let (whole, asked_in_one_go, _) = in_one_go(&files);
        // Stopped after every single one.
        let mut done = Done::default();
        let mut asked = Vec::new();
        let resumed = loop {
            let model = Model::default();
            let made = go_on(
                &files,
                "copies",
                &model.helpers(),
                &mut done,
                1,
                OnGone::Stop,
            );
            asked.extend(model.asked());
            match made {
                Ok(made) => break made,
                Err(halt) => assert!(matches!(halt, Halt::Stopped), "{halt:?}"),
            }
        };
        // Word for word, so the captions there were are known again, too.
        assert_eq!(asked, asked_in_one_go);
        same(resumed, whole);
    }

    #[test]
    fn a_stop_is_heard_before_the_next_request() {
        needs_ffmpeg!();
        let files = Files::new();
        let (whole, ..) = in_one_go(&files);
        let stop = AtomicBool::new(false);
        // In the middle of the first day.
        let model = Model {
            stop: Some(("Glätte", &stop)),
            ..Model::default()
        };
        let run = Run {
            progress: &|_, _, _| {},
            keep: &|_| Ok(()),
            stop: &stop,
            on_gone: OnGone::Plain,
        };
        let copies = files.copies("copies");
        let mut done = Done::default();
        let mut go = |helpers: &Helpers| {
            let source = &files.source;
            let made = produce(
                source,
                Amount::Normal,
                None,
                &copies,
                helpers,
                &mut done,
                &run,
            );
            (made, done.clone())
        };
        let (made, done) = go(&model.helpers());
        assert!(matches!(made, Err(Halt::Stopped)));
        assert!(model.asked().last().unwrap().contains("Glätte"));
        assert_eq!((done.captions.len(), done.days.len()), (5, 0));
        // Stopped before it began, it asks nobody.
        let model = Model::default();
        assert!(matches!(go(&model.helpers()).0, Err(Halt::Stopped)));
        assert!(model.asked().is_empty());
        stop.store(false, Ordering::Relaxed);
        same(go(&Model::default().helpers()).0.unwrap(), whole);
    }

    #[test]
    fn resuming_works_without_the_originals() {
        needs_ffmpeg!();
        let mut files = Files::new();
        let (whole, ..) = in_one_go(&files);
        let model = Model::default();
        let mut done = Done::default();
        let helpers = model.helpers();
        // The photos and one mark.
        let first = go_on(&files, "copies", &helpers, &mut done, 6, OnGone::Stop);
        assert!(matches!(first, Err(Halt::Stopped)));
        // Base ended between a copy and the note of it.
        done.measured.remove(&Uuid::from_u128(4)).unwrap();
        files.lose_originals();
        let mut again = done.clone();
        let made = go_on(&files, "copies", &helpers, &mut done, 0, OnGone::Stop).unwrap();
        assert!(made.unreadable.is_empty());
        assert_eq!(made.book.photos.len(), whole.book.photos.len());

        let copy = files
            .copies("copies")
            .join(format!("{}.jpg", Uuid::from_u128(3)));
        std::fs::remove_file(copy).unwrap();
        let made = go_on(&files, "copies", &helpers, &mut again, 0, OnGone::Stop).unwrap();
        assert_eq!(made.unreadable.len(), 1);
        assert_eq!((made.book.photos.len(), again.measured.len()), (4, 4));

        // Without paths the order of the source settles what the times leave open.
        let mut files = Files::with_equal_and_missing_times();
        let mut done = Done::default();
        let whole = go_on(&files, "ties", &NOBODY, &mut done, 0, OnGone::Stop).unwrap();
        let chosen = |done: &Done, files: &Files| -> Vec<u128> {
            let picked = picked(&files.source, Amount::Normal, done);
            let chosen = picked.iter().flat_map(|day| &day.chosen);
            chosen.map(|rated| rated.photo.id.as_u128()).collect()
        };
        let before = chosen(&done, &files);
        assert_eq!(before.len(), Amount::Normal.per_day());
        assert!(before.is_sorted() && before.contains(&10), "{before:?}");
        files.lose_originals();
        assert_eq!(chosen(&done, &files), before);
        let made = go_on(&files, "ties", &NOBODY, &mut done, 0, OnGone::Stop).unwrap();
        same(made, whole);
    }

    #[test]
    fn a_lost_copy_is_made_again() {
        needs_ffmpeg!();
        let files = Files::new();
        let (whole, _, mut done) = in_one_go(&files);
        let copy = files
            .copies("whole")
            .join(format!("{}.jpg", Uuid::from_u128(3)));
        std::fs::remove_file(&copy).unwrap();
        let made = go_on(&files, "whole", &NOBODY, &mut done, 0, OnGone::Stop).unwrap();
        assert!(copy.is_file());
        same(made, whole);
    }

    #[test]
    fn when_the_model_goes_base_can_resume() {
        needs_ffmpeg!();
        let files = Files::new();
        let (whole, asked_in_one_go, _) = in_one_go(&files);
        // Five marks, then three captions, one of them asked for twice.
        let model = Model::gone_after(5 + 4);
        let mut done = Done::default();
        let made = go_on(
            &files,
            "copies",
            &model.helpers(),
            &mut done,
            0,
            OnGone::Stop,
        );
        let halt = made.unwrap_err();
        assert!(matches!(halt, Halt::Gone));
        assert_eq!(done.captions.len(), 3);
        let mut asked = model.asked();
        // Nobody answered this one.
        asked.pop();
        let model = Model::default();
        let made = go_on(
            &files,
            "copies",
            &model.helpers(),
            &mut done,
            0,
            OnGone::Stop,
        );
        same(made.unwrap(), whole);
        asked.extend(model.asked());
        assert_eq!(asked, asked_in_one_go);

        let model = Model::gone_after(2);
        let mut done = Done::default();
        let made = go_on(
            &files,
            "judged",
            &model.helpers(),
            &mut done,
            0,
            OnGone::Stop,
        );
        assert!(matches!(made, Err(Halt::Gone)));
        assert_eq!((done.marks.len(), model.asked().len()), (2, 3));
    }

    #[test]
    fn when_the_model_goes_the_command_line_goes_on() {
        needs_ffmpeg!();
        let files = Files::new();
        // In the middle of the first day, behind its choice and one quote.
        let model = Model::gone_after(5 + 6 + 2);
        let mut done = Done::default();
        let made = go_on(
            &files,
            "copies",
            &model.helpers(),
            &mut done,
            0,
            OnGone::Plain,
        );
        let produced = made.unwrap();
        assert_eq!(
            produced.plain[1..],
            [
                "2 Tagestexte sind schlicht geblieben: Das Modell antwortet nicht mehr.",
                "An einem Tag ist keine Notiz geglättet: Das Modell antwortet nicht mehr.",
                "Der Titel ist schlicht geblieben: Das Modell antwortet nicht mehr.",
            ]
        );
        // The quote is printed, but the day can still be finished.
        let quote = produced.book.days[0].quote.shown().as_deref();
        assert_eq!(quote, Some("Regen am Morgen."));
        assert!(done.days.is_empty() && !done.titled);
    }

    #[test]
    fn half_judged_it_can_be_finished_without_a_model() {
        needs_ffmpeg!();
        let files = Files::new();
        let model = Model::gone_after(3);
        let mut done = Done::default();
        let made = go_on(
            &files,
            "copies",
            &model.helpers(),
            &mut done,
            0,
            OnGone::Stop,
        );
        assert!(matches!(made, Err(Halt::Gone)));
        let made = go_on(&files, "copies", &NOBODY, &mut done, 0, OnGone::Stop).unwrap();
        assert!(!made.book.spreads.is_empty());
        assert!(made.plain.is_empty() && made.kept_out.is_empty());

        // What was written stays.
        let (whole, _, mut done) = in_one_go(&files);
        let made = go_on(&files, "whole", &NOBODY, &mut done, 0, OnGone::Stop).unwrap();
        same(made, whole);
    }

    /// It may well say nothing about just those that are none for a book.
    #[test]
    fn what_the_model_refuses_to_judge_is_in_no_book() {
        needs_ffmpeg!();
        let files = Files::new();
        let model = Model {
            refuses: vec![0, 3],
            ..Model::default()
        };
        let id = |photo: u128| Uuid::from_u128(photo);
        let mut done = Done::default();
        let helpers = model.helpers();
        let made = go_on(&files, "copies", &helpers, &mut done, 0, OnGone::Stop).unwrap();
        let there: Vec<Uuid> = made.book.photos.keys().copied().collect();
        assert_eq!(there, [id(2), id(3), id(5)]);
        assert!(made.book.cover.shown().is_some_and(|c| there.contains(&c)));
        let told = "2 Fotos konnte das Modell nicht beurteilen, sie bleiben draußen";
        assert_eq!(made.kept_out, [told]);
        let out = kept_out(&files.source, &done);
        assert_eq!(out, HashSet::from([id(1), id(4)]));
        // Nor afterwards, if nobody is asked any more.
        let again = go_on(&files, "copies", &NOBODY, &mut done, 0, OnGone::Stop).unwrap();
        assert_eq!(again.book.photos.len(), 3);
        assert_eq!(again.kept_out, [told]);
    }

    #[test]
    fn it_is_counted_how_many_photos_nobody_checked() {
        needs_ffmpeg!();
        let mut files = Files::new();
        let id = |photo: u128| Uuid::from_u128(photo);
        let count = |files: &Files, copies: &str, helpers: &Helpers, mut done: Done| {
            let made = go_on(files, copies, helpers, &mut done, 0, OnGone::Stop);
            (made.unwrap().unchecked, done)
        };
        let (all, done) = count(&files, "copies", &NOBODY, Done::default());
        assert_eq!(all, 5);
        // The words of one tell what is on it.
        files.source.checked = BTreeSet::from([id(2)]);
        assert_eq!(count(&files, "copies", &NOBODY, done.clone()).0, 4);
        // One is judged, one refused and one known to be fit.
        let mut some = done.clone();
        let mark = Judgement::new(6.0, Kind::Landscape);
        some.marks = BTreeMap::from([(id(1), Some(mark)), (id(3), None)]);
        some.checked = BTreeSet::from([id(4)]);
        assert_eq!(count(&files, "copies", &NOBODY, some).0, 1);
        // Of an older question, which had no unsuitable ones yet.
        let mut old = done.clone();
        let mark = Judgement { version: 0, ..mark };
        old.marks = BTreeMap::from([(id(1), Some(mark))]);
        assert_eq!(count(&files, "copies", &NOBODY, old).0, 4);
        let model = Model::default();
        assert_eq!(count(&files, "copies", &model.helpers(), done).0, 0);
    }

    #[test]
    fn what_shows_the_same_minutes_later_goes_with_an_unsuitable_photo() {
        const MINUTE: i64 = HOUR / 60;
        let at = [
            Some(-8 * MINUTE),
            Some(MINUTE),
            Some(10 * MINUTE),
            Some(13 * MINUTE),
            None,
            Some(5 * MINUTE),
        ];
        // The first is of the day before, and the last one shows something else.
        let photos = at.iter().zip(1_u128..).map(|(at, i)| Photo {
            id: Uuid::from_u128(i),
            file: format!("{i}.jpg").into(),
            tour: None,
            taken: at.map(|at| LocalTime(DAY + at)),
            place: None,
        });
        let source = Source {
            photos: photos.collect(),
            ..Source::default()
        };
        let mut done = Done::default();
        for photo in &source.photos {
            let print = u64::from(photo.id.as_u128() == 6) * u64::MAX;
            let measured = Measured {
                width: 4000,
                height: 3000,
                sharpness: 1.0,
                exposure: 1.0,
                print,
                middle: Default::default(),
            };
            done.measured.insert(photo.id, measured);
            let mark = Judgement::new(6.0, Kind::Landscape);
            done.marks.insert(photo.id, Some(mark));
        }
        assert!(kept_out(&source, &done).is_empty());
        for mark in [None, Some(Judgement::new(9.0, Kind::Unsuitable))] {
            done.marks.insert(Uuid::from_u128(2), mark);
            let out = kept_out(&source, &done);
            assert_eq!(out, HashSet::from([1, 2, 3].map(Uuid::from_u128)));
        }
    }

    #[test]
    fn a_copy_the_judge_cannot_be_shown_is_told_as_unreadable() {
        needs_ffmpeg!();
        let files = Files::new();
        let mut done = Done::default();
        let copied = go_on(&files, "copies", &NOBODY, &mut done, 0, OnGone::Stop);
        assert_eq!(copied.unwrap().book.photos.len(), 5);
        let copy = format!("{}.jpg", Uuid::from_u128(2));
        std::fs::write(files.copies("copies").join(copy), "half").unwrap();
        let model = Model::default();
        let helpers = model.helpers();
        let made = go_on(&files, "copies", &helpers, &mut done, 0, OnGone::Stop).unwrap();
        assert_eq!(made.unreadable, ["2.png: its copy cannot be read"]);
        assert_eq!((made.book.photos.len(), done.marks.len()), (4, 4));
    }

    #[test]
    fn if_nothing_can_be_kept_it_stops() {
        needs_ffmpeg!();
        let files = Files::new();
        // At the first photo and at the first mark.
        for good in [0, 5] {
            let model = Model::default();
            let calls = Mutex::new(0);
            let run = Run {
                progress: &|_, _, _| {},
                keep: &|_| {
                    let mut calls = calls.lock().unwrap();
                    *calls += 1;
                    let full = || BookError::Io("the disk is full".into());
                    if *calls > good { Err(full()) } else { Ok(()) }
                },
                stop: &AtomicBool::new(false),
                on_gone: OnGone::Plain,
            };
            let copies = files.copies(&format!("copies{good}"));
            let made = produce(
                &files.source,
                Amount::Normal,
                None,
                &copies,
                &model.helpers(),
                &mut Done::default(),
                &run,
            );
            let halt = made.unwrap_err();
            assert!(matches!(halt, Halt::Failed(_)));
            assert_eq!(*calls.lock().unwrap(), good + 1);
            assert_eq!(model.asked().len(), usize::from(good > 0));
        }
    }

    #[test]
    fn a_copy_that_cannot_be_written_stops_it() {
        needs_ffmpeg!();
        let files = Files::new();
        std::fs::write(files.dir.path().join("copies"), "no folder").unwrap();
        let mut done = Done::default();
        let made = go_on(&files, "copies", &NOBODY, &mut done, 0, OnGone::Stop);
        assert!(matches!(made, Err(Halt::Failed(BookError::Io(_)))));
        // The photo is not to blame, so it is tried again.
        assert_eq!(done, Done::default());
    }

    #[test]
    fn the_folder_of_a_deleted_book_is_not_made_again() {
        needs_ffmpeg!();
        let files = Files::new();
        let copies = files.dir.path().join("book/photos");
        let made = produce(
            &files.source,
            Amount::Normal,
            None,
            &copies,
            &NOBODY,
            &mut Done::default(),
            &Run::to_the_end(),
        );
        assert!(matches!(made, Err(Halt::Failed(BookError::Io(_)))));
        assert!(!files.dir.path().join("book").exists());
    }

    #[test]
    fn progress_counts_what_was_done_before() {
        needs_ffmpeg!();
        let files = Files::new();
        let model = Model::default();
        let mut done = Done::default();
        // All photos and two marks.
        let first = go_on(
            &files,
            "copies",
            &model.helpers(),
            &mut done,
            7,
            OnGone::Stop,
        );
        assert!(matches!(first, Err(Halt::Stopped)));
        let told = Mutex::new(Vec::new());
        let run = Run {
            progress: &|stage, n, all| told.lock().unwrap().push((stage, n, all)),
            keep: &|_| Ok(()),
            stop: &AtomicBool::new(false),
            on_gone: OnGone::Stop,
        };
        let copies = files.copies("copies");
        let title = Some(" Sommer ".to_owned());
        let source = &files.source;
        let helpers = model.helpers();
        let made = produce(
            source,
            Amount::Normal,
            title,
            &copies,
            &helpers,
            &mut done,
            &run,
        );
        let counted = |stage, from, all| (from..=all).map(move |n| (stage, n, all));
        let expected: Vec<_> = counted(Stage::Photos, 1, 5)
            .chain(counted(Stage::Judge, 0, 5))
            .chain(counted(Stage::Captions, 0, 5))
            // With a title of the user no model is asked for one.
            .chain(counted(Stage::Texts, 0, 2))
            .collect();
        assert_eq!(told.into_inner().unwrap(), expected);
        assert_eq!(made.unwrap().book.title.edited.as_deref(), Some("Sommer"));
        assert!(!done.titled);
    }

    #[test]
    fn the_marks_of_unsuitable_photos_do_not_count_for_the_others() {
        let files = Files::new();
        let mut done = Done::default();
        for photo in &files.source.photos {
            let measured = Measured {
                width: 4000,
                height: 3000,
                sharpness: 1.0,
                exposure: 1.0,
                print: (photo.id.as_u128() as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15),
                middle: 0.5,
            };
            done.measured.insert(photo.id, measured);
        }
        let id = Uuid::from_u128;
        let mut mark = |photo, mark, kind| {
            let judged = Judgement::new(mark, kind);
            done.marks.insert(id(photo), Some(judged));
        };
        mark(1, 5.0, Kind::Landscape);
        mark(2, 9.0, Kind::Unsuitable);
        mark(3, 6.0, Kind::Landscape);
        mark(4, 9.0, Kind::Unsuitable);
        mark(5, 9.0, Kind::Unsuitable);
        let picked = picked(&files.source, Amount::Many, &done);
        let scores = picked[0].chosen.iter();
        let scores: Vec<_> = scores.map(|r| (r.photo.id.as_u128(), r.score)).collect();
        assert_eq!(scores, [(1, 0.0), (3, 1.0)]);
        assert!(picked[1].chosen.is_empty() && picked[1].spare.is_empty());
    }
}
