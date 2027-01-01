//! What stands behind the photos self-test (`OUTDOOR_SELFTEST_PHOTOS`, the page
//! drives it, see docs/ENTWICKELN.md): invented tours with drawn photos, and an
//! Ollama played in this process that knows each photo by the number drawn on
//! it. As in `book_selftest.rs`, the real one is never asked. The self-test of
//! the photo folders uses the same, see `library_selftest.rs`, and those of the
//! persons, the calendars, the reviews and the folder photos of a tour, see
//! `people_selftest.rs`, `calendar_selftest.rs`, `review_selftest.rs` and
//! `tour_photos_selftest.rs`.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Duration;

use core_app::{App, MediaInput};
use core_storage::{MediaKind, MediaSource};
use image::{GrayImage, Luma};
use ollama_model::server::{Reply, Request, Server, picture_in, says};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::DATA_DIR_ENV;
use crate::book_models::ModelSettings;
use crate::book_selftest::{
    LONGEST_HOLD, about_the_model, asks_for_label, for_a_book, lock, refuse_strange, refuse_used,
};
use crate::books::Books;
use crate::calendar_selftest;
use crate::error::{CommandError, CommandResult};
use crate::library_selftest;
use crate::people_selftest;
use crate::review_selftest;
use crate::selftest::check;
use crate::share::blocking;
use crate::tour_photos_selftest;

/// Set to label and find invented photos on start, report and exit (see
/// docs/ENTWICKELN.md).
pub(crate) const SELFTEST_PHOTOS_ENV: &str = "OUTDOOR_SELFTEST_PHOTOS";
/// `restart` looks at the folder of a run before, after a new start.
const PART_ENV: &str = "OUTDOOR_SELFTEST_PHOTOS_PART";
/// What the first part leaves in the data folder for `restart`.
const KEPT: &str = "selftest-photos.json";
/// A photo in no tour yet.
const EXTRA: &str = "selftest-photo.jpg";
const EXTRA_NUMBER: u8 = 90;

/// A tour to make: name, day in August 2026, numbers of the photos.
pub(crate) type TourPlan = (&'static str, u8, std::ops::RangeInclusive<u8>);

/// More photos than the hits of all tours show at once.
const TOURS: [TourPlan; 3] = [
    ("Seeweg", 15, 1..=6),
    ("Hüttenweg", 16, 11..=14),
    ("Waldweg", 17, 21..=84),
];
const START_MS: i64 = 1_786_780_800_000; // 2026-08-15, 08:00 UTC
const DAY_MS: i64 = 86_400_000;
/// The number of a photo is drawn as black and white stripes, one for each bit.
pub(crate) const STRIPES: u32 = 8;
const SIZE: (u32, u32) = (160, 120);

/// The played Ollama; `None` once it is stopped, and outside of this self-test.
#[derive(Default)]
pub struct PlayedPhotos {
    server: Mutex<Option<Server>>,
    play: Arc<Play>,
    tours: Mutex<Vec<MadeTour>>,
}

/// How the model answers, and what it was asked.
#[derive(Default)]
struct Play {
    now: Mutex<Now>,
    changed: Condvar,
}

#[derive(Default, Clone, Serialize)]
struct Now {
    /// So many photos are still labelled, then whoever asks waits; `None`: all.
    #[serde(skip)]
    left: Option<usize>,
    /// How long a label takes.
    #[serde(skip)]
    pace: Duration,
    #[serde(skip)]
    books_held: bool,
    /// How often a label was asked for, and how often one was given.
    asked: usize,
    answered: usize,
    /// Somebody waits for an answer for a book.
    book_waits: bool,
}

#[derive(Clone, Serialize)]
pub(crate) struct MadeTour {
    id: Uuid,
    name: &'static str,
    /// The photos with their numbers, in order.
    pub(crate) photos: Vec<(u8, Uuid)>,
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestPhotos {
    /// Empty after a restart.
    tours: Vec<MadeTour>,
    extra: PathBuf,
    /// Where the played Ollama is.
    ollama: String,
    /// What the part before left; `null` in the first one.
    kept: Value,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PhotosRequest {
    /// From now on so many photos are labelled (`null`: all), each in `pace_ms`.
    Labels { left: Option<usize>, pace_ms: u64 },
    /// Lets a book wait for the model, or go on.
    HoldBooks { on: bool },
    /// What the model was asked so far.
    Told,
    /// Stops the played Ollama for good.
    Stop,
    /// Leaves something for the part `restart`.
    Keep { what: Value },
}

impl Play {
    fn change(&self, change: impl FnOnce(&mut Now)) {
        change(&mut lock(&self.now));
        self.changed.notify_all();
    }

    fn wait_for_label(&self) {
        let mut now = lock(&self.now);
        now.asked += 1;
        let waited = self
            .changed
            .wait_timeout_while(now, LONGEST_HOLD, |now| now.left == Some(0));
        let (mut now, _) = waited.unwrap_or_else(PoisonError::into_inner);
        now.left = now.left.map(|left| left.saturating_sub(1));
        now.answered += 1;
        let pace = now.pace;
        drop(now);
        std::thread::sleep(pace);
    }

    fn wait_for_book(&self) {
        let mut now = lock(&self.now);
        now.book_waits = now.books_held;
        let waited = self
            .changed
            .wait_timeout_while(now, LONGEST_HOLD, |now| now.books_held);
        let (mut now, _) = waited.unwrap_or_else(PoisonError::into_inner);
        now.book_waits = false;
    }
}

fn is_on() -> bool {
    std::env::var_os(SELFTEST_PHOTOS_ENV).is_some()
}

/// Whether this is the part after a restart.
fn restarted(part: Option<&OsStr>) -> Result<bool, String> {
    match part.map(OsStr::to_str) {
        None => Ok(false),
        Some(Some("restart")) => Ok(true),
        Some(_) => Err(format!("{PART_ENV} must be restart")),
    }
}

fn is_restart() -> Result<bool, String> {
    restarted(std::env::var_os(PART_ENV).as_deref())
}

/// An error if the test must not run in its data folder. Once, before anything
/// is opened: the test stores the address of its own Ollama there.
pub fn check_folder() -> Result<(), String> {
    match std::env::var_os(DATA_DIR_ENV) {
        Some(data) if is_on() => match is_restart()? {
            true => refuse_strange(Path::new(&data), KEPT, "a fresh folder"),
            false => refuse_used(Path::new(&data)),
        },
        _ => Ok(()),
    }
}

/// Starts the played Ollama and makes the tours. Base must not go on if this
/// fails: it would ask the real one.
pub fn start(app: &App, books: &Books) -> Result<PlayedPhotos, String> {
    if !is_on() {
        return Ok(PlayedPhotos::default());
    }
    let played = play(books)?;
    if !is_restart()? {
        *lock(&played.tours) = make_tours(app, &TOURS, draw)?;
        draw(EXTRA_NUMBER, &data_file(EXTRA)).map_err(|e| format!("{EXTRA}: {e}"))?;
    }
    Ok(played)
}

/// Starts the played Ollama and has `books` ask it.
pub(crate) fn play(books: &Books) -> Result<PlayedPhotos, String> {
    check()?;
    let played = PlayedPhotos::default();
    let play = Arc::clone(&played.play);
    let server = Server::try_start(move |request| answer(request, &play))
        .map_err(|e| format!("the played Ollama: {e}"))?;
    let settings = ModelSettings {
        address: Some(server.address()),
        ..ModelSettings::default()
    };
    books.set_settings(&settings).map_err(|e| e.message)?;
    if books.settings() != settings {
        return Err("the address of the played Ollama was not kept".to_owned());
    }
    *lock(&played.server) = Some(server);
    Ok(played)
}

impl PlayedPhotos {
    /// Where the played Ollama is; empty once it is stopped.
    pub(crate) fn address(&self) -> String {
        let server = lock(&self.server);
        server.as_ref().map(Server::address).unwrap_or_default()
    }
}

fn data_file(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(DATA_DIR_ENV).unwrap_or_default()).join(name)
}

pub(crate) fn make_tours(
    app: &App,
    plans: &[TourPlan],
    draw: impl Fn(u8, &Path) -> image::ImageResult<()>,
) -> Result<Vec<MadeTour>, String> {
    let failed = |e: core_app::AppError| format!("the tours: {e}");
    let mut made = Vec::new();
    for (name, day, numbers) in plans.iter().cloned() {
        let tours = app.import_gpx(&gpx(name, day), None).map_err(failed)?;
        let tour = tours.first().ok_or("the tours: none was imported")?.id;
        let mut photos = Vec::new();
        for (i, number) in numbers.enumerate() {
            let time_ms = begin_ms(day) + i as i64 * 30_000;
            let photo = add_photo(app, tour, number, time_ms, &draw)?;
            photos.push((number, photo));
        }
        made.push(MadeTour {
            id: tour,
            name,
            photos,
        });
    }
    Ok(made)
}

/// Gives a tour the photo `number`, as if it had been taken then.
pub(crate) fn add_photo(
    app: &App,
    tour: Uuid,
    number: u8,
    time_ms: i64,
    draw: impl Fn(u8, &Path) -> image::ImageResult<()>,
) -> Result<Uuid, String> {
    let file = format!("{}.jpg", Uuid::now_v7());
    std::fs::create_dir_all(app.media_dir()).map_err(|e| format!("media: {e}"))?;
    draw(number, &app.media_dir().join(&file)).map_err(|e| format!("a photo: {e}"))?;
    let photo = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        file: Some(format!("media/{file}")),
        text: None,
        time_ms: Some(time_ms),
        lat: None,
        lon: None,
    };
    let photo = app.add_track_media(tour, Some(0), photo);
    Ok(photo.map_err(|e| format!("the tours: {e}"))?.record.id)
}

/// When the tour of this day in August 2026 begins.
pub(crate) fn begin_ms(day: u8) -> i64 {
    START_MS + (i64::from(day) - 15) * DAY_MS
}

/// An hour in a corner of the Alps where nobody was.
pub(crate) fn gpx(name: &str, day: u8) -> String {
    let points: String = (0..12)
        .map(|i| {
            let (lat, minute) = (47.42 + 0.001 * f64::from(i), 5 * i);
            format!(
                r#"<trkpt lat="{lat:.4}" lon="10.98"><time>2026-08-{day}T08:{minute:02}:00Z</time></trkpt>"#
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>{name}</name><type>hike</type><trkseg>{points}</trkseg></trk></gpx>"#
    )
}

pub(crate) fn drawn(number: u8) -> GrayImage {
    let (width, height) = SIZE;
    let stripe = |x: u32| x * STRIPES / width;
    GrayImage::from_fn(width, height, |x, _| {
        Luma([if number >> stripe(x) & 1 == 1 { 255 } else { 0 }])
    })
}

pub(crate) fn draw(number: u8, file: &Path) -> image::ImageResult<()> {
    drawn(number).save(file)
}

/// The number drawn on a photo, whatever size it has by now.
pub(crate) fn number_on(jpeg: &[u8]) -> Option<u8> {
    let picture = image::load_from_memory(jpeg).ok()?.to_luma8();
    let (width, height) = picture.dimensions();
    let bit = |i: u32| {
        let x = (2 * i + 1) * width / (2 * STRIPES);
        u8::from(picture.get_pixel(x, height / 2).0[0] > 127) << i
    };
    Some((0..STRIPES).map(bit).sum())
}

/// Kind, people, words and sentence of a photo.
pub(crate) type Shown = (&'static str, u32, &'static [&'static str], &'static str);

fn shown_on(number: u8) -> Shown {
    match number {
        1 => (
            "Landschaft",
            0,
            &["Gipfelkreuz", "Eisberg"],
            "Ein Gipfelkreuz vor hellem Himmel.",
        ),
        2 => (
            "Menschen",
            2,
            &["Wanderer", "Rucksack"],
            "Zwei Wanderer mit Rucksack.",
        ),
        3 => (
            "Unterkunft",
            0,
            &["Hütte", "Bank", "Dach"],
            "Eine Hütte mit einer Bank.",
        ),
        4 => (
            "Bauwerk",
            1,
            &["Brücke", "Wanderer"],
            "Ein Wanderer auf einer Brücke.",
        ),
        5 => ("Detail", 0, &["Blume", "Wiese"], "Eine Blume in der Wiese."),
        6 => (
            "Landschaft",
            0,
            &["See", "Ufer"],
            "Ein See mit flachem Ufer.",
        ),
        11 => (
            "Unterkunft",
            0,
            &["Zelt", "Lampe"],
            "Ein Zelt mit einer Lampe.",
        ),
        12..=14 => (
            "Landschaft",
            0,
            &["Tal", "Wolke"],
            "Ein Tal unter einer Wolke.",
        ),
        21..=84 => ("Landschaft", 0, &["Wald", "Moos"], "Ein Wald voller Moos."),
        _ => review_selftest::shown_on(number).unwrap_or((
            "Detail",
            0,
            &["Muschel", "Sand"],
            "Eine Muschel auf dem Sand.",
        )),
    }
}

/// As the model on Ollama would.
fn answer(request: &Request, play: &Play) -> Reply {
    if let Some(reply) = about_the_model(request) {
        return reply;
    }
    if !asks_for_label(&request.body) {
        play.wait_for_book();
        let of_review = review_selftest::for_a_review(&request.body);
        return of_review.unwrap_or_else(|| for_a_book(&request.body));
    }
    play.wait_for_label();
    let number = picture_in(&request.body).and_then(|jpeg| number_on(&jpeg));
    let Some((kind, people, words, sentence)) = number.map(shown_on) else {
        return says("Ich sehe kein Foto.").into();
    };
    let label = json!({"art": kind, "personen": people, "stichworte": words, "satz": sentence});
    says(&label.to_string()).into()
}

fn allowed() -> CommandResult<()> {
    let others = [
        library_selftest::is_on,
        people_selftest::is_on,
        calendar_selftest::is_on,
        review_selftest::is_on,
        tour_photos_selftest::is_on,
    ];
    if !is_on() && !others.iter().any(|is_on| is_on()) {
        return Err(CommandError::task(&format!(
            "{SELFTEST_PHOTOS_ENV} is not set"
        )));
    }
    check().map_err(|reason| CommandError::task(&reason))
}

/// `None` outside of this self-test.
#[tauri::command]
pub fn selftest_photos(handle: AppHandle) -> CommandResult<Option<SelftestPhotos>> {
    if !is_on() {
        return Ok(None);
    }
    allowed()?;
    let kept = match is_restart().map_err(|reason| CommandError::task(&reason))? {
        true => {
            let json = std::fs::read(data_file(KEPT)).map_err(|e| CommandError::io(KEPT, &e))?;
            serde_json::from_slice(&json).map_err(|e| CommandError::task(&e))?
        }
        false => Value::Null,
    };
    let played = handle.state::<PlayedPhotos>();
    Ok(Some(SelftestPhotos {
        tours: lock(&played.tours).clone(),
        extra: data_file(EXTRA),
        ollama: played.address(),
        kept,
    }))
}

#[tauri::command]
pub async fn selftest_photos_do(handle: AppHandle, request: PhotosRequest) -> CommandResult<Value> {
    allowed()?;
    blocking(handle, move |handle| {
        let played = handle.state::<PlayedPhotos>();
        match request {
            PhotosRequest::Labels { left, pace_ms } => played.play.change(|now| {
                now.left = left;
                now.pace = Duration::from_millis(pace_ms);
            }),
            PhotosRequest::HoldBooks { on } => played.play.change(|now| now.books_held = on),
            PhotosRequest::Told => return Ok(json!(lock(&played.play.now).clone())),
            PhotosRequest::Stop => {
                played.play.change(|now| {
                    now.left = None;
                    now.books_held = false;
                });
                // Its end is waited for: nobody listens there any more.
                drop(lock(&played.server).take());
            }
            PhotosRequest::Keep { what } => {
                std::fs::write(data_file(KEPT), what.to_string())
                    .map_err(|e| CommandError::io(KEPT, &e))?;
            }
        }
        Ok(Value::Null)
    })
    .await
}

#[cfg(test)]
mod tests {
    use core_book::{copy_for_book, for_model};

    use super::*;
    use crate::media::ffmpeg_available;

    #[test]
    fn a_photo_is_known_by_its_number_as_the_model_gets_it() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let folder = tempfile::tempdir().unwrap();
        let [photo, copy] = ["photo.jpg", "copy.jpg"].map(|name| folder.path().join(name));
        let numbers = TOURS.into_iter().flat_map(|(_, _, numbers)| numbers);
        for number in numbers.chain([EXTRA_NUMBER]) {
            draw(number, &photo).unwrap();
            copy_for_book(&photo, &copy).unwrap();
            assert_eq!(number_on(&for_model(&copy).unwrap()), Some(number));
        }
    }

    #[test]
    fn only_the_known_part_is_taken() {
        assert_eq!(restarted(None), Ok(false));
        assert_eq!(restarted(Some("restart".as_ref())), Ok(true));
        assert!(restarted(Some("".as_ref())).is_err());
    }

    #[test]
    fn so_many_labels_are_given_and_the_next_waits() {
        let play = Arc::new(Play::default());
        play.change(|now| now.left = Some(1));
        play.wait_for_label();
        let (told, heard) = std::sync::mpsc::channel();
        let waits = Arc::clone(&play);
        let thread = std::thread::spawn(move || {
            waits.wait_for_label();
            told.send(()).unwrap();
        });
        assert!(heard.recv_timeout(Duration::from_millis(100)).is_err());
        assert_eq!(lock(&play.now).answered, 1);
        play.change(|now| now.left = None);
        assert!(heard.recv_timeout(Duration::from_secs(5)).is_ok());
        thread.join().unwrap();
    }
}
