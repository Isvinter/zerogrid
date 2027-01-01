//! What stands behind the self-test of the reviews of a year (`OUTDOOR_SELFTEST_REVIEW`,
//! the page drives it, see docs/ENTWICKELN.md): an invented year of tours and of two
//! folders with drawn photos, whose words tell on which days somebody was outdoors, see
//! `year.rs`. The Ollama of `photo_selftest.rs` labels and judges them and writes the
//! texts, and the finder of `people_selftest.rs` finds the faces: neither the real model
//! nor the real Ollama is ever asked.
//!
//! Without the variable nothing here does anything, and with it Base only starts with a
//! data folder of the test's own.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::sync::Mutex;

use core_app::App;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::DATA_DIR_ENV;
use crate::book_selftest::{lock, refuse_strange, refuse_used};
use crate::books::Books;
use crate::calendar_selftest::read_pdf;
use crate::error::{CommandError, CommandResult};
use crate::library_selftest::{Entry, compare, entries, refuse_place};
use crate::photo_selftest::{PlayedPhotos, play};
use crate::selftest::{BUILD_DATA_ENV, check};
use crate::share::blocking;

mod year;

pub(crate) use year::{for_a_review, shown_on};

/// Set to make and change a review on start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_REVIEW_ENV: &str = "OUTDOOR_SELFTEST_REVIEW";
/// `restart` looks at the reviews of a run before, after a new start.
const PART_ENV: &str = "OUTDOOR_SELFTEST_REVIEW_PART";
/// What the first part leaves in the data folder for `restart`.
const KEPT: &str = "selftest-review.json";
/// Where the photos are, in `OUTDOOR_DATA`: Base takes none in its own data.
const PLACE: &str = "selftest-review";
/// Beside them, where Base saves the review.
const PDF: &str = "selftest-review.pdf";

/// Managed state; empty outside of this self-test.
#[derive(Default)]
pub struct MadeYear {
    tours: Mutex<Vec<YearTour>>,
    /// The folders with photos and the files of the tours, as Base must leave them.
    expected: Mutex<Option<Vec<Entry>>>,
}

#[derive(Clone, Serialize)]
struct YearTour {
    id: Uuid,
    name: &'static str,
    photos: usize,
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestReview {
    folders: [PathBuf; 2],
    /// How many photos are in them.
    photos: usize,
    /// How many photos show Emma, and how many Oma.
    with: [usize; 2],
    /// Empty after a restart, and `kept` is `null` before it.
    tours: Vec<YearTour>,
    year: i32,
    texts: [(&'static str, &'static str); 2],
    pdf: PathBuf,
    ollama: String,
    kept: Value,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ReviewRequest {
    /// From now on the photos must stay as they are.
    Remember,
    /// Fails if they are not.
    Unchanged,
    /// How many reviews there are on the disk, whosever they are.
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
    expected: Vec<Entry>,
}

pub(crate) fn is_on() -> bool {
    std::env::var_os(SELFTEST_REVIEW_ENV).is_some()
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

/// An error if the test must not run in its folders. Once, before anything is opened.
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

/// Starts the played Ollama and makes the tours and the folders. Base must not go on if
/// this fails: it would ask the real one.
pub fn start(app: &App, books: &Books) -> Result<(PlayedPhotos, MadeYear), String> {
    let made = MadeYear::default();
    if !is_on() {
        return Ok((PlayedPhotos::default(), made));
    }
    let played = play(books)?;
    if is_restart()? {
        *lock(&made.expected) = Some(read_kept().map_err(|e| e.message)?.expected);
        return Ok((played, made));
    }
    *lock(&made.tours) = year::make_tours(app)?;
    year::make_folders(&beside(PLACE)).map_err(|e| format!("the photos: {e}"))?;
    Ok((played, made))
}

// --- the page ---

/// The photos as they are now.
fn now(app: &App) -> io::Result<Vec<Entry>> {
    let mut photos = entries(&beside(PLACE))?;
    photos.extend(entries(&app.media_dir())?);
    Ok(photos)
}

fn act(handle: &AppHandle, request: ReviewRequest) -> Result<Value, String> {
    let failed = |e: io::Error| format!("the self-test: {:?}", e.kind());
    let app = handle.state::<App>();
    let made = handle.state::<MadeYear>();
    let data = variable(DATA_DIR_ENV);
    match request {
        ReviewRequest::Remember => *lock(&made.expected) = Some(now(&app).map_err(failed)?),
        ReviewRequest::Unchanged => {
            let expected = lock(&made.expected);
            let expected = expected.as_ref().ok_or("nothing was remembered")?;
            compare(expected, &now(&app).map_err(failed)?)?;
        }
        ReviewRequest::Folders => {
            let entries = fs::read_dir(data.join("reviews")).map_err(failed)?;
            let folders = entries.flatten().filter(|e| e.path().is_dir());
            return Ok(json!(folders.count()));
        }
        ReviewRequest::Pdf => return read_pdf(&beside(PDF)),
        ReviewRequest::Keep { what } => {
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
            "{SELFTEST_REVIEW_ENV} is not set"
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
pub fn selftest_review(handle: AppHandle) -> CommandResult<Option<SelftestReview>> {
    if !is_on() {
        return Ok(None);
    }
    allowed()?;
    let kept = match is_restart().map_err(|reason| CommandError::task(&reason))? {
        true => read_kept()?.page,
        false => Value::Null,
    };
    Ok(Some(SelftestReview {
        folders: year::FOLDERS.map(|folder| beside(PLACE).join(folder)),
        photos: year::photos(),
        with: year::with_emma_and_oma(),
        tours: lock(&handle.state::<MadeYear>().tours).clone(),
        year: year::YEAR,
        texts: year::TEXTS,
        pdf: beside(PDF),
        ollama: handle.state::<PlayedPhotos>().address(),
        kept,
    }))
}

#[tauri::command]
pub async fn selftest_review_do(handle: AppHandle, request: ReviewRequest) -> CommandResult<Value> {
    allowed()?;
    blocking(handle, move |handle| {
        act(handle, request).map_err(|reason| CommandError::new("review", reason))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_known_part_is_taken() {
        assert_eq!(restarted(None), Ok(false));
        assert_eq!(restarted(Some("restart".as_ref())), Ok(true));
        assert!(restarted(Some("".as_ref())).is_err());
    }
}
