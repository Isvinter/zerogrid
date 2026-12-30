//! What stands behind the books self-test (`OUTDOOR_SELFTEST_BOOKS`, the page
//! drives it, see docs/ENTWICKELN.md): an Ollama played in this process, a
//! map region, a way in it and a stand-in for the speech model, all in the
//! data folder of the test.
//!
//! The address of the played Ollama is stored before there is a window, and
//! stays when it is stopped: at no time is the usual address asked, where the
//! real one may listen.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use core_app::App;
use ollama_model::server::{Reply, Request, Server, says, sees, status};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};
use uuid::Uuid;

use crate::DATA_DIR_ENV;
use crate::account::Accounts;
use crate::book_models::ModelSettings;
use crate::books::Books;
use crate::commands::copy_mini_region;
use crate::error::{CommandError, CommandResult};
use crate::selftest::{FIXTURES, check};
use crate::share::blocking;
use crate::whisper;

/// Set to a tour package (`fixtures/tours/zugspitze-mini.zip`) to go through
/// "Kreativ" on start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_BOOKS_ENV: &str = "OUTDOOR_SELFTEST_BOOKS";
/// Where the test saves its PDFs, instead of asking for a file.
const PDF_ENV: &str = "OUTDOOR_SELFTEST_BOOKS_PDF";
/// Which part of the test runs: `change` changes a book, `restart` looks at it
/// after a new start with the folder of `change`. Without it, the making.
const PART_ENV: &str = "OUTDOOR_SELFTEST_BOOKS_PART";
/// What `change` leaves in the data folder for `restart`.
const KEPT: &str = "selftest-books.json";
/// The way in the data folder that lies in the region of the test.
const WAY: &str = "selftest-way.gpx";
pub(crate) const MODEL: &str = "gespielt:1b";
/// The longest wait for a held answer, so that nothing hangs for good.
pub(crate) const LONGEST_HOLD: Duration = Duration::from_secs(60);
const CAPTIONS: [&str; 4] = [
    "Hütte am Hang",
    "Kuh am Zaun",
    "Ein Brunnen",
    "Zelt im Gras",
];
/// What the photos show, in turn: words that a search finds some photos by.
const SHOWN: [&str; 4] = ["Hütte", "Kuh", "Brunnen", "Zelt"];

/// The played Ollama; `None` once it is stopped, and outside of this self-test.
#[derive(Default)]
pub struct PlayedOllama {
    server: Mutex<Option<Server>>,
    hold: Arc<Hold>,
    says: Says,
}

/// What the model writes, whatever is asked for; `None`: something fitting.
type Says = Arc<Mutex<Option<String>>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum TestPart {
    Make,
    Change,
    Restart,
}

impl TestPart {
    fn read(name: Option<&OsStr>) -> Result<TestPart, String> {
        match name.map(OsStr::to_str) {
            None => Ok(TestPart::Make),
            Some(Some("change")) => Ok(TestPart::Change),
            Some(Some("restart")) => Ok(TestPart::Restart),
            Some(_) => Err(format!("{PART_ENV} must be change or restart")),
        }
    }
}

fn part() -> Result<TestPart, String> {
    TestPart::read(std::env::var_os(PART_ENV).as_deref())
}

/// While it is on, whoever asks the model waits.
#[derive(Default)]
struct Hold {
    on: Mutex<bool>,
    changed: Condvar,
}

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hold {
    fn set(&self, on: bool) {
        *lock(&self.on) = on;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let on = lock(&self.on);
        drop(
            self.changed
                .wait_timeout_while(on, LONGEST_HOLD, |on| *on)
                .unwrap_or_else(PoisonError::into_inner),
        );
    }
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestBooks {
    /// The tour package, and the way in the region.
    tours: [PathBuf; 2],
    pdf: PathBuf,
    /// Where the played Ollama is.
    ollama: String,
    part: TestPart,
    /// What the part before left for this one.
    kept: Value,
}

fn is_on() -> bool {
    std::env::var_os(SELFTEST_BOOKS_ENV).is_some()
}

/// An error if the test must not run in its data folder. Once, before anything
/// is opened: the test stores a stand-in for the speech model, and its own
/// settings and region, where a used folder has the real ones.
pub fn check_folder() -> Result<(), String> {
    match std::env::var_os(DATA_DIR_ENV) {
        Some(data) if is_on() => match part()? {
            TestPart::Restart => {
                refuse_strange(Path::new(&data), KEPT, &format!("{PART_ENV}=change"))
            }
            TestPart::Make | TestPart::Change => refuse_used(Path::new(&data)),
        },
        _ => Ok(()),
    }
}

pub(crate) fn refuse_used(data: &Path) -> Result<(), String> {
    // A link counts too, wherever it leads.
    let used = |name: &&&str| data.join(name).symlink_metadata().is_ok();
    match ["outdoor.sqlite", "books", "models", "regions"]
        .iter()
        .find(used)
    {
        Some(name) => Err(format!(
            "{DATA_DIR_ENV} has {name} already: this self-test needs a fresh folder"
        )),
        None => Ok(()),
    }
}

/// Only a folder that the part `before` was done with has the file `kept`.
pub(crate) fn refuse_strange(data: &Path, kept: &str, before: &str) -> Result<(), String> {
    match data.join(kept).is_file() {
        true => Ok(()),
        false => Err(format!(
            "{DATA_DIR_ENV} has no {kept}: first run this self-test with {before}"
        )),
    }
}

/// Before the core opens `data`: it reads the regions only then.
pub fn selftest_books_region(data: &Path) -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    check()?;
    copy_mini_region(Path::new(FIXTURES), data)?;
    widen_region(&data.join("regions/mini/manifest.json"))?;
    std::fs::write(data.join(WAY), way()).map_err(|e| format!("{WAY}: {e}"))
}

/// Starts the played Ollama and has `books` ask it. Base must not go on if
/// this fails: it would ask the real one.
pub fn start(app: &App, books: &mut Books) -> Result<PlayedOllama, String> {
    let played = PlayedOllama::default();
    if !is_on() {
        return Ok(played);
    }
    check()?;
    pdf_file()?;
    let speech = whisper::config(app).map_err(|e| e.message)?;
    if !whisper::is_replaced() || speech.program.is_none() {
        return Err("OUTDOOR_WHISPER must name a stand-in for whisper-cli".to_owned());
    }
    if let Some(folder) = speech.model.parent() {
        std::fs::create_dir_all(folder).map_err(|e| format!("models: {e}"))?;
    }
    std::fs::write(&speech.model, "stand-in").map_err(|e| format!("models: {e}"))?;

    let (hold, own) = (Arc::clone(&played.hold), Arc::clone(&played.says));
    let labelled = AtomicUsize::new(0);
    let server = Server::try_start(move |request| answer(request, &hold, &own, &labelled))
        .map_err(|e| format!("the played Ollama: {e}"))?;
    let settings = ModelSettings {
        address: Some(server.address()),
        ..ModelSettings::default()
    };
    books.set_settings(&settings).map_err(|e| e.message)?;
    if books.settings() != settings {
        return Err("the address of the played Ollama was not kept".to_owned());
    }
    // It writes many texts, and no graphics card has to change its models.
    books.rest_after_text(Duration::from_millis(500));
    *lock(&played.server) = Some(server);
    Ok(played)
}

/// Has the copied region name all that its tiles hold (west, south, east, north).
/// They end at zoom 13, those of regions that Base builds at 14: a way short
/// enough for the named area would be drawn closer and on an empty map.
fn widen_region(manifest: &Path) -> Result<(), String> {
    let failed = |e: std::io::Error| format!("mini: {e}");
    let json = std::fs::read(manifest).map_err(failed)?;
    let mut region: Value = serde_json::from_slice(&json).map_err(|e| failed(e.into()))?;
    region["bbox"] = json!([11.516, 47.549, 11.600, 47.604]);
    std::fs::write(manifest, region.to_string()).map_err(failed)
}

fn pdf_file() -> Result<PathBuf, String> {
    let file = std::env::var_os(PDF_ENV).map(PathBuf::from);
    file.filter(|file| file.is_absolute() && file.extension().is_some_and(|end| end == "pdf"))
        .ok_or_else(|| format!("{PDF_ENV} must be the full path of a .pdf"))
}

/// An invented way in the region `mini`, a day after the tour package.
fn way() -> String {
    let points: String = (0..12)
        .map(|i| {
            let part = f64::from(i) / 11.0;
            let (lat, lon) = (47.565 + 0.020 * part, 11.530 + 0.050 * part * part);
            format!(
                r#"<trkpt lat="{lat:.5}" lon="{lon:.5}"><ele>{}</ele><time>2027-01-16T09:{:02}:00Z</time></trkpt>"#,
                800 + 10 * i,
                5 * i
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0"?><gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Probeweg</name><type>hike</type><trkseg>{points}</trkseg></trk></gpx>"#
    )
}

/// As the model on Ollama would.
fn answer(request: &Request, hold: &Hold, own: &Says, labelled: &AtomicUsize) -> Reply {
    if let Some(reply) = about_the_model(request) {
        return reply;
    }
    hold.wait();
    if asks_for_label(&request.body) {
        let shown = SHOWN[labelled.fetch_add(1, Ordering::SeqCst) % SHOWN.len()];
        let label = json!({
            "art": "Landschaft",
            "personen": 0,
            "stichworte": [shown, "Hügel"],
            "satz": format!("{shown} vor grünen Hügeln."),
        });
        return says(&label.to_string()).into();
    }
    match lock(own).as_deref() {
        Some(words) if !judges(&request.body) => says(words).into(),
        _ => for_a_book(&request.body),
    }
}

/// The reply if nothing is asked of the model itself.
pub(crate) fn about_the_model(request: &Request) -> Option<Reply> {
    Some(match request.path.as_str() {
        "/v1/chat/completions" => return None,
        "/api/version" => json!({"version": "99.0.0"}).into(),
        "/api/tags" => {
            let model = json!({"name": MODEL, "size": 1, "capabilities": sees()["capabilities"]});
            json!({"models": [model]}).into()
        }
        "/api/show" => sees().into(),
        _ => status(404),
    })
}

/// Whether the model is to say what a photo shows, to find it by.
pub(crate) fn asks_for_label(body: &Value) -> bool {
    body["response_format"]["json_schema"]["schema"]["properties"]["stichworte"].is_object()
}

/// Whether it is to say if a photo is good enough for a book.
fn judges(body: &Value) -> bool {
    body["logprobs"] == true || body["response_format"].is_object()
}

/// A mark, a kind, or a text that passes the checks.
pub(crate) fn for_a_book(body: &Value) -> Reply {
    if body["logprobs"] == true {
        return says("7").into();
    }
    if body["response_format"].is_object() {
        return says(r#"{"art": "Landschaft"}"#).into();
    }
    let order = body["messages"].to_string();
    let asked_for = |words: &str| order.contains(words);
    says(if asked_for("Schreibe die Bildunterschrift") {
        // Each only once in a book: those there are stand in the order.
        let new = |caption: &&&str| !order.contains(&format!("- {caption}"));
        CAPTIONS.iter().find(new).unwrap_or(&CAPTIONS[0])
    } else if asked_for("Wähle die eine oder die zwei") {
        "2, 1"
    } else if asked_for("Glätte die gesprochene Notiz") {
        // What the stand-in for whisper-cli hears, or the typed note.
        match asked_for("Abzweig") {
            true => "Abzweig zur Hütte ist zu.",
            false => "Blick auf den Eibsee.",
        }
    } else if asked_for("Schreibe den Titel") {
        "Wege am See"
    } else {
        "Früh ging es los. Am Nachmittag war es geschafft."
    })
    .into()
}

fn allowed() -> CommandResult<()> {
    if !is_on() {
        return Err(CommandError::task(&format!(
            "{SELFTEST_BOOKS_ENV} is not set"
        )));
    }
    check().map_err(|reason| CommandError::task(&reason))
}

/// `None` outside of this self-test.
#[tauri::command]
pub fn selftest_books(handle: AppHandle) -> CommandResult<Option<SelftestBooks>> {
    let Some(package) = std::env::var_os(SELFTEST_BOOKS_ENV) else {
        return Ok(None);
    };
    allowed()?;
    let data = PathBuf::from(std::env::var_os(DATA_DIR_ENV).unwrap_or_default());
    let part = part().map_err(|reason| CommandError::task(&reason))?;
    let kept = match part {
        TestPart::Restart => {
            let json = std::fs::read(data.join(KEPT)).map_err(|e| CommandError::io(KEPT, &e))?;
            serde_json::from_slice(&json).map_err(|e| CommandError::task(&e))?
        }
        TestPart::Make | TestPart::Change => Value::Null,
    };
    let played = handle.state::<PlayedOllama>();
    let ollama = lock(&played.server).as_ref().map(Server::address);
    Ok(Some(SelftestBooks {
        tours: [PathBuf::from(package), data.join(WAY)],
        pdf: pdf_file().map_err(|reason| CommandError::task(&reason))?,
        ollama: ollama.unwrap_or_default(),
        part,
        kept,
    }))
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum BooksRequest {
    /// Lets who asks the model wait, or go on.
    Hold { on: bool },
    /// Stops the played Ollama for good; answers how often its model was asked.
    Stop,
    /// How often the model was asked for the mark of a photo.
    Marks,
    /// Whether these words are in what the model was asked last for a text.
    Asked { words: String },
    /// What is stored of a finished book.
    Stored { book: Uuid },
    /// How many books there are on the disk, whosever they are.
    Folders,
    /// The PDF saved last.
    Pdf,
    /// The words in the PDF saved last, as `pdftotext` (poppler-utils) reads them.
    PdfText,
    /// What the model writes from now on; without words, something fitting again.
    Say { words: Option<String> },
    /// Takes the right to write into the folder of a book, or gives it back.
    Refuse { book: Uuid, on: bool },
    /// Deletes the file of a photo of a tour, as if its disk had lost it.
    LosePhoto { photo: Uuid },
    /// Leaves something for the part `restart`.
    Keep { what: Value },
}

#[tauri::command]
pub async fn selftest_books_do(handle: AppHandle, request: BooksRequest) -> CommandResult<Value> {
    allowed()?;
    blocking(handle, move |handle| {
        let played = handle.state::<PlayedOllama>();
        let books = handle.state::<Books>();
        let io = |what: &str, e: std::io::Error| CommandError::io(what, &e);
        Ok(match request {
            BooksRequest::Hold { on } => {
                played.hold.set(on);
                Value::Null
            }
            BooksRequest::Stop => {
                played.hold.set(false);
                // Its end is waited for: nobody listens there any more.
                let server = lock(&played.server).take();
                let asked = |server: Server| server.sent("/v1/chat/completions").len();
                json!(server.map_or(0, asked))
            }
            BooksRequest::Marks => {
                let sent = |server: &Server| server.sent("/v1/chat/completions");
                let sent = lock(&played.server).as_ref().map(sent);
                let sent = sent.unwrap_or_default();
                json!(sent.iter().filter(|body| body["logprobs"] == true).count())
            }
            BooksRequest::Asked { words } => {
                let sent = |server: &Server| server.sent("/v1/chat/completions");
                let sent = lock(&played.server).as_ref().map(sent);
                let mut sent = sent.unwrap_or_default();
                sent.retain(|body| !judges(body));
                let last = sent.last().map(|body| body["messages"].to_string());
                json!(last.is_some_and(|order| order.contains(&words)))
            }
            BooksRequest::Stored { book: id } => {
                let book = books.book(handle.state::<Accounts>().scope(), id)?;
                let folder = books.store().folder(id);
                let size =
                    |map: &String| std::fs::metadata(folder.join(map)).map_or(0, |m| m.len());
                let maps: Vec<Value> = book
                    .routes
                    .iter()
                    .map(|r| {
                        json!({
                            "name": r.name,
                            "tried": r.map_tried,
                            "bytes": r.map.as_ref().map_or(0, size),
                            "credit": r.credit,
                        })
                    })
                    .collect();
                let captions: Vec<&String> =
                    book.photos.values().map(|p| p.caption.shown()).collect();
                json!({"maps": maps, "captions": captions, "all": book})
            }
            BooksRequest::Folders => {
                let folder = books.store().folder(Uuid::nil());
                let entries = folder.parent().map(std::fs::read_dir).transpose();
                let entries = entries.map_err(|e| io("books", e))?.into_iter().flatten();
                json!(entries.flatten().filter(|e| e.path().is_dir()).count())
            }
            BooksRequest::Pdf => {
                let file = pdf_file().map_err(|reason| CommandError::task(&reason))?;
                let bytes = std::fs::read(file).map_err(|e| io("the PDF", e))?;
                json!({"pdf": bytes.starts_with(b"%PDF-"), "pages": pages_of(&bytes)})
            }
            BooksRequest::PdfText => {
                let file = pdf_file().map_err(|reason| CommandError::task(&reason))?;
                let read = Command::new("pdftotext").arg(file).arg("-").output();
                let read = read.map_err(|e| io("pdftotext", e))?;
                if !read.status.success() {
                    return Err(CommandError::task(&"pdftotext cannot read the PDF"));
                }
                json!(String::from_utf8_lossy(&read.stdout))
            }
            BooksRequest::Say { words } => {
                *lock(&played.says) = words;
                Value::Null
            }
            BooksRequest::Refuse { book, on } => {
                refuse_writing(&books.store().folder(book), on).map_err(|e| io("book", e))?;
                Value::Null
            }
            BooksRequest::LosePhoto { photo } => {
                let file = handle.state::<App>().media_path(photo);
                let file = file.ok_or_else(|| CommandError::task(&"no such photo"))?;
                std::fs::remove_file(file).map_err(|e| io("photo", e))?;
                Value::Null
            }
            BooksRequest::Keep { what } => {
                let data = PathBuf::from(std::env::var_os(DATA_DIR_ENV).unwrap_or_default());
                std::fs::write(data.join(KEPT), what.to_string()).map_err(|e| io(KEPT, e))?;
                Value::Null
            }
        })
    })
    .await
}

#[cfg(unix)]
fn refuse_writing(folder: &Path, on: bool) -> std::io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let mode = if on { 0o500 } else { 0o700 };
    std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode))
}

#[cfg(not(unix))]
fn refuse_writing(_: &Path, _: bool) -> std::io::Result<()> {
    Err(std::io::ErrorKind::Unsupported.into())
}

/// The pages of a PDF whose page objects are not packed, as Typst writes it.
pub(crate) fn pages_of(pdf: &[u8]) -> usize {
    let page = b"/Type/Page";
    let after = |i: usize| pdf.get(i + page.len()).copied();
    let found = pdf.windows(page.len()).enumerate();
    found
        .filter(|(i, window)| window == page && after(*i) != Some(b's'))
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_are_counted_without_their_tree() {
        let pdf = b"<</Type/Pages/Count 2>> <</Type/Page/A 1>> <</Type/Page\n>>";
        assert_eq!(pages_of(pdf), 2);
    }

    #[test]
    fn a_used_folder_is_refused() {
        let own = tempfile::tempdir().unwrap();
        let data = own.path().join("data");
        assert_eq!(refuse_used(&data), Ok(()));
        std::fs::create_dir(&data).unwrap();
        assert_eq!(refuse_used(&data), Ok(()));
        for name in ["outdoor.sqlite", "books", "models", "regions"] {
            let entry = data.join(name);
            std::fs::create_dir(&entry).unwrap();
            assert!(refuse_used(&data).unwrap_err().contains(name));
            std::fs::remove_dir(&entry).unwrap();
            // Its target may be away, such as a disk that is not there.
            std::os::unix::fs::symlink("/nowhere/at/all", &entry).unwrap();
            assert!(refuse_used(&data).unwrap_err().contains(name));
            std::fs::remove_file(&entry).unwrap();
        }
        let link = own.path().join("link");
        std::os::unix::fs::symlink(&data, &link).unwrap();
        std::fs::write(data.join("outdoor.sqlite"), "").unwrap();
        assert!(refuse_used(&link).is_err());
    }

    #[test]
    fn only_the_known_parts_are_taken() {
        let read = |name: &str| TestPart::read(Some(name.as_ref()));
        assert_eq!(TestPart::read(None), Ok(TestPart::Make));
        assert_eq!(read("change"), Ok(TestPart::Change));
        assert_eq!(read("restart"), Ok(TestPart::Restart));
        assert!(read("").is_err() && read("Restart").is_err());
    }

    #[test]
    fn a_restart_needs_the_folder_of_a_change() {
        let data = tempfile::tempdir().unwrap();
        // As a real one looks.
        std::fs::write(data.path().join("outdoor.sqlite"), "").unwrap();
        std::fs::create_dir(data.path().join("books")).unwrap();
        let refuse = || refuse_strange(data.path(), KEPT, "the part before");
        assert!(refuse().unwrap_err().contains(KEPT));
        std::fs::write(data.path().join(KEPT), "null").unwrap();
        assert_eq!(refuse(), Ok(()));
    }

    #[test]
    fn a_held_answer_comes_once_it_is_let_go() {
        let hold = Arc::new(Hold::default());
        hold.set(true);
        let (told, heard) = std::sync::mpsc::channel();
        let waits = Arc::clone(&hold);
        let thread = std::thread::spawn(move || {
            waits.wait();
            told.send(()).unwrap();
        });
        assert!(heard.recv_timeout(Duration::from_millis(100)).is_err());
        hold.set(false);
        assert!(heard.recv_timeout(Duration::from_secs(5)).is_ok());
        thread.join().unwrap();
    }
}
