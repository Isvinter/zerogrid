//! What stands behind the self-test of the photo calendars
//! (`OUTDOOR_SELFTEST_CALENDAR`, the page drives it, see docs/ENTWICKELN.md): a
//! folder and a tour with drawn photos of a whole year, on which coloured fields are
//! the faces. The finder of `people_selftest.rs` reads them, and the Ollama of
//! `photo_selftest.rs` judges the photos: neither the real model nor the real Ollama
//! is ever asked.
//!
//! Without the variable nothing here does anything, and with it Base only starts
//! with a data folder of the test's own.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::thread;

use core_app::App;
use image::{ImageResult, Rgb};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::DATA_DIR_ENV;
use crate::book_selftest::{lock, pages_of, refuse_strange, refuse_used};
use crate::books::Books;
use crate::error::{CommandError, CommandResult};
use crate::library_selftest::{Entry, compare, entries, refuse_place};
use crate::people_selftest::{Drawn, EMMA, OMA, paint};
use crate::photo_selftest::{MadeTour, PlayedPhotos, TourPlan, make_tours, play};
use crate::selftest::{BUILD_DATA_ENV, check};
use crate::share::blocking;

/// Set to make, change and copy a calendar on start, report and exit (see
/// docs/ENTWICKELN.md).
pub(crate) const SELFTEST_CALENDAR_ENV: &str = "OUTDOOR_SELFTEST_CALENDAR";
/// `restart` looks at the calendars of a run before, after a new start.
const PART_ENV: &str = "OUTDOOR_SELFTEST_CALENDAR_PART";
/// What the first part leaves in the data folder for `restart`.
const KEPT: &str = "selftest-calendar.json";
/// Where the photos are, in `OUTDOOR_DATA`: Base takes none in its own data.
const PLACE: &str = "selftest-calendar";
const FOLDER: &str = "Familie";
/// Beside them, where Base saves the calendar.
const PDF: &str = "selftest-calendar.pdf";

/// The photos are of this year, and those of the tour of August 2026.
const YEAR: u16 = 2024;
/// How many photos the folder has of each month. In August there are only those of
/// the tour, and in October none at all.
const IN_MONTH: [u8; 12] = [6, 5, 2, 5, 5, 5, 5, 0, 4, 0, 4, 5];
const TOUR: [TourPlan; 1] = [("Seeweg", 15, 101..=104)];
/// Too coarse for a good print, if it has a sheet to itself.
const COARSE: u8 = 12;
/// What is behind the faces: nothing the finder takes for one, but colours for the
/// strips.
const TINTS: [[u8; 3]; 5] = [
    [40, 70, 130],
    [130, 50, 70],
    [50, 110, 80],
    [90, 50, 120],
    [30, 100, 110],
];

/// Two of four show Emma and two Oma, one of them both; on the last is nobody.
fn faces_on(number: u8) -> Vec<Drawn> {
    // Up to there they are much alike.
    let which = number % 7;
    match number % 4 {
        0 => vec![(EMMA, which)],
        1 => vec![(EMMA, which), (OMA, which)],
        2 => vec![(OMA, which)],
        _ => Vec::new(),
    }
}

/// The photos of the folder with their names there, which tell the day.
fn in_folder() -> impl Iterator<Item = (u8, String)> {
    let days = (1..).zip(IN_MONTH).flat_map(|(month, count)| {
        // No two of one day: those might be one moment.
        (0..count).map(move |i| (month, 2 + 4 * i))
    });
    let name = |(number, (month, day)): (u8, (u8, u8))| {
        let name = format!("IMG-{YEAR}{month:02}{day:02}-WA{number:04}.jpg");
        (number, name)
    };
    (1..).zip(days).map(name)
}

/// Managed state; empty outside of this self-test.
#[derive(Default)]
pub struct MadeCalendar {
    tour: Mutex<Option<MadeTour>>,
    expected: Mutex<Option<Expected>>,
}

/// What Base must leave as it is.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Expected {
    /// The folder with the photos, and the files of the tours.
    photos: Vec<Entry>,
    /// The book beside the calendars.
    book: Vec<Entry>,
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestCalendar {
    folder: PathBuf,
    /// How many photos are in it.
    photos: usize,
    /// How many of all photos show Emma, and how many Oma.
    with: [usize; 2],
    /// `null` after a restart, as is `kept` before it.
    tour: Option<MadeTour>,
    pdf: PathBuf,
    ollama: String,
    kept: Value,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CalendarRequest {
    /// From now on the photos and this book must stay as they are.
    Remember { book: Uuid },
    /// Fails if they are not.
    Unchanged { book: Uuid },
    /// How many calendars there are on the disk, whosever they are.
    Folders,
    /// The PDF saved last: its pages, how large they are in millimetres, and its words
    /// as `pdftotext` (poppler-utils) reads them.
    Pdf,
    /// Leaves something for the part `restart`.
    Keep { what: Value },
}

#[derive(Serialize, Deserialize)]
struct Kept {
    page: Value,
    expected: Expected,
}

pub(crate) fn is_on() -> bool {
    std::env::var_os(SELFTEST_CALENDAR_ENV).is_some()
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

fn variable(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_default())
}

/// A file or folder in `OUTDOOR_DATA`; [`check`] saw to it that this is no real place.
fn beside(name: &str) -> PathBuf {
    let data = variable(BUILD_DATA_ENV);
    std::path::absolute(&data).unwrap_or(data).join(name)
}

/// An error if the test must not run in its folders. Once, before anything is
/// opened.
pub fn check_folder() -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    let data = variable(DATA_DIR_ENV);
    if is_restart()? {
        return refuse_strange(&data, KEPT, "a fresh folder");
    }
    refuse_used(&data)?;
    refuse_place(&data, &beside(PLACE))
}

/// Starts the played Ollama and makes the tour and the folder. Base must not go on
/// if this fails: it would ask the real one.
pub fn start(app: &App, books: &Books) -> Result<(PlayedPhotos, MadeCalendar), String> {
    let made = MadeCalendar::default();
    if !is_on() {
        return Ok((PlayedPhotos::default(), made));
    }
    let played = play(books)?;
    if is_restart()? {
        *lock(&made.expected) = Some(read_kept().map_err(|e| e.message)?.expected);
        return Ok((played, made));
    }
    *lock(&made.tour) = make_tours(app, &TOUR, draw)?.pop();
    make_folder(&beside(PLACE).join(FOLDER)).map_err(|e| format!("the photos: {e}"))?;
    Ok((played, made))
}

fn make_folder(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    // They are large, and slow to draw in a debug build.
    thread::scope(|scope| {
        let draws: Vec<_> = in_folder()
            .map(|(number, name)| scope.spawn(move || draw(number, &folder.join(name))))
            .collect();
        for one in draws {
            let drawn = one.join().map_err(|_| io::Error::other("not drawn"))?;
            drawn.map_err(io::Error::other)?;
        }
        Ok(())
    })
}

/// Large enough for a whole sheet, some of them upright.
fn size_of(number: u8) -> (u32, u32) {
    match number {
        COARSE => (480, 320),
        n if n % 5 == 2 => (1200, 1800),
        _ => (1800, 1200),
    }
}

fn draw(number: u8, file: &Path) -> ImageResult<()> {
    let (width, height) = size_of(number);
    let side = width.min(height) / 5;
    let places = (0..).map(|at| [side * (1 + 2 * at), side, side * 4 / 5, side]);
    let faces: Vec<_> = faces_on(number).into_iter().zip(places).collect();
    let tint = TINTS[usize::from(number) % TINTS.len()];
    paint(number, (width, height), Rgb(tint), &faces).save(file)
}

// --- the page ---

/// The photos and the book as they are now.
fn now(app: &App, books: &Books, book: Uuid) -> io::Result<Expected> {
    let mut photos = entries(&beside(PLACE))?;
    photos.extend(entries(&app.media_dir())?);
    Ok(Expected {
        photos,
        book: entries(&books.store().folder(book))?,
    })
}

fn unchanged(expected: Option<&Expected>, now: &Expected) -> Result<(), String> {
    let expected = expected.ok_or("nothing was remembered")?;
    compare(&expected.photos, &now.photos)?;
    compare(&expected.book, &now.book).map_err(|_| "the book changed".to_owned())
}

/// Width and height of the first page in millimetres, as Typst writes it.
fn size_of_pages(pdf: &[u8]) -> Option<[f64; 2]> {
    const BOX: &[u8] = b"/MediaBox";
    let from = pdf.windows(BOX.len()).position(|part| part == BOX)? + BOX.len();
    let numbers = pdf.get(from..)?.split(|byte| b"[]".contains(byte)).nth(1)?;
    let numbers = std::str::from_utf8(numbers).ok()?.split_whitespace();
    let numbers: Vec<f64> = numbers.filter_map(|number| number.parse().ok()).collect();
    let [left, top, right, bottom] = numbers[..] else {
        return None;
    };
    Some([right - left, bottom - top].map(|points| (points * 25.4 / 72.0 * 10.0).round() / 10.0))
}

/// Its pages, their size in millimetres, and its words.
pub(crate) fn read_pdf(file: &Path) -> Result<Value, String> {
    let bytes = fs::read(file).map_err(|e| format!("the PDF: {:?}", e.kind()))?;
    let read = Command::new("pdftotext").arg(file).arg("-").output();
    let read = read.map_err(|e| format!("pdftotext: {:?}", e.kind()))?;
    if !bytes.starts_with(b"%PDF-") || !read.status.success() {
        return Err("this is no PDF".to_owned());
    }
    Ok(json!({
        "pages": pages_of(&bytes),
        "size": size_of_pages(&bytes),
        "words": String::from_utf8_lossy(&read.stdout),
    }))
}

fn act(handle: &AppHandle, request: CalendarRequest) -> Result<Value, String> {
    let failed = |e: io::Error| format!("the self-test: {:?}", e.kind());
    let (app, books) = (handle.state::<App>(), handle.state::<Books>());
    let made = handle.state::<MadeCalendar>();
    let now = |book| now(&app, &books, book).map_err(failed);
    let data = variable(DATA_DIR_ENV);
    match request {
        CalendarRequest::Remember { book } => *lock(&made.expected) = Some(now(book)?),
        CalendarRequest::Unchanged { book } => {
            unchanged(lock(&made.expected).as_ref(), &now(book)?)?;
        }
        CalendarRequest::Folders => {
            let entries = fs::read_dir(data.join("calendars")).map_err(failed)?;
            return Ok(json!(
                entries.flatten().filter(|e| e.path().is_dir()).count()
            ));
        }
        CalendarRequest::Pdf => return read_pdf(&beside(PDF)),
        CalendarRequest::Keep { what } => {
            let expected = lock(&made.expected).clone();
            let kept = json!(Kept {
                page: what,
                expected: expected.ok_or("nothing was remembered")?,
            });
            fs::write(data.join(KEPT), kept.to_string()).map_err(failed)?;
        }
    }
    Ok(Value::Null)
}

fn allowed() -> CommandResult<()> {
    if !is_on() {
        return Err(CommandError::task(&format!(
            "{SELFTEST_CALENDAR_ENV} is not set"
        )));
    }
    check().map_err(|reason| CommandError::task(&reason))
}

fn read_kept() -> CommandResult<Kept> {
    let json = fs::read(variable(DATA_DIR_ENV).join(KEPT));
    let json = json.map_err(|e| CommandError::io(KEPT, &e))?;
    serde_json::from_slice(&json).map_err(|e| CommandError::task(&e))
}

/// `None` outside of this self-test.
#[tauri::command]
pub fn selftest_calendar(handle: AppHandle) -> CommandResult<Option<SelftestCalendar>> {
    if !is_on() {
        return Ok(None);
    }
    allowed()?;
    let kept = match is_restart().map_err(|reason| CommandError::task(&reason))? {
        true => read_kept()?.page,
        false => Value::Null,
    };
    let of_tours = TOUR.into_iter().flat_map(|(_, _, numbers)| numbers);
    let all: Vec<u8> = in_folder().map(|(n, _)| n).chain(of_tours).collect();
    let shows = |who| {
        let has = |n: &&u8| faces_on(**n).iter().any(|face| face.0 == who);
        all.iter().filter(has).count()
    };
    Ok(Some(SelftestCalendar {
        folder: beside(PLACE).join(FOLDER),
        photos: in_folder().count(),
        with: [EMMA, OMA].map(shows),
        tour: lock(&handle.state::<MadeCalendar>().tour).clone(),
        pdf: beside(PDF),
        ollama: handle.state::<PlayedPhotos>().address(),
        kept,
    }))
}

#[tauri::command]
pub async fn selftest_calendar_do(
    handle: AppHandle,
    request: CalendarRequest,
) -> CommandResult<Value> {
    allowed()?;
    blocking(handle, move |handle| {
        act(handle, request).map_err(|reason| CommandError::new("calendar", reason))
    })
    .await
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_photo_has_a_day_and_a_number_of_its_own() {
        let photos: Vec<(u8, String)> = in_folder().collect();
        let count: u8 = IN_MONTH.iter().sum();
        assert_eq!(photos.len(), usize::from(count));
        let days: HashSet<&str> = photos.iter().map(|(_, name)| &name[4..12]).collect();
        assert_eq!(days.len(), photos.len());
        let (_, _, of_tour) = &TOUR[0];
        assert!(photos.iter().all(|(number, _)| !of_tour.contains(number)));
        // The page finds it by its day.
        let coarse = photos.iter().find(|(number, _)| *number == COARSE);
        assert!(coarse.unwrap().1.starts_with("IMG-20240302-"));
    }

    #[test]
    fn the_size_of_a_page_is_read_in_millimetres() {
        let pdf = b"<</Type/Page/MediaBox[0 0 841.8898 595.2756]/A 1>>";
        assert_eq!(size_of_pages(pdf), Some([297.0, 210.0]));
        assert_eq!(size_of_pages(b"<</Type/Page/MediaBox[0 0 1]>>"), None);
        assert_eq!(size_of_pages(b"<</Type/Page>>"), None);
    }

    #[test]
    fn only_the_known_part_is_taken() {
        assert_eq!(restarted(None), Ok(false));
        assert_eq!(restarted(Some("restart".as_ref())), Ok(true));
        assert!(restarted(Some("".as_ref())).is_err());
    }

    #[test]
    fn a_change_of_the_photos_or_the_book_is_seen() {
        let dir = tempfile::tempdir().unwrap();
        let [photo, book] = ["photo", "book"].map(|name| dir.path().join(name));
        fs::write(&photo, "a").unwrap();
        fs::write(&book, "b").unwrap();
        let look = || Expected {
            photos: entries(&photo).unwrap(),
            book: entries(&book).unwrap(),
        };
        let before = look();
        assert_eq!(unchanged(Some(&before), &look()), Ok(()));
        assert!(unchanged(None, &look()).is_err());
        fs::write(&book, "bb").unwrap();
        assert!(unchanged(Some(&before), &look()).is_err());
        fs::write(&photo, "aa").unwrap();
        assert!(unchanged(Some(&before), &look()).is_err());
    }
}
