//! What stands behind the self-test of the photo folders and the area "Fotos"
//! (`OUTDOOR_SELFTEST_LIBRARY`, the page drives it, see docs/ENTWICKELN.md):
//! two folders with drawn photos beside the data folder, a tour, and the played
//! Ollama of `photo_selftest.rs`. What a person does in a folder is done here,
//! and between two such steps nothing in the folders may change.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use core_app::App;
use photo_library::print_of;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::DATA_DIR_ENV;
use crate::book_selftest::{lock, refuse_strange, refuse_used};
use crate::books::Books;
use crate::error::{CommandError, CommandResult};
use crate::photo_selftest::{MadeTour, PlayedPhotos, TourPlan, draw, make_tours, play};
use crate::selftest::{BUILD_DATA_ENV, check};
use crate::share::blocking;

/// Set to use invented photo folders on start, report and exit (see
/// docs/ENTWICKELN.md).
pub(crate) const SELFTEST_LIBRARY_ENV: &str = "OUTDOOR_SELFTEST_LIBRARY";
/// `restart` looks at the folders of a run before, after a new start.
const PART_ENV: &str = "OUTDOOR_SELFTEST_LIBRARY_PART";
/// What the first part leaves in the data folder for `restart`.
const KEPT: &str = "selftest-library.json";
/// Where the folders are, in `OUTDOOR_DATA`: Base takes none in its own data.
const PLACE: &str = "selftest-library";

/// The photo of the tour that also lies in the first folder is number 6.
const TOUR: [TourPlan; 1] = [("Seeweg", 15, 6..=6)];
const FAMILY: &str = "Familie Süd";
const GRANDPARENTS: &str = "Großeltern";
const ELSEWHERE: &str = "Umzug";
/// The photos of the first folder by their numbers, see `shown_on` there. The day
/// is in the name. `Blu\u{308}te`: as a Mac writes it.
const PHOTOS: [(u8, &str); 7] = [
    (1, "IMG-20240512-WA0001.jpg"),
    (2, "Ausflüge/IMG-20240513-WA0002.jpg"),
    (3, "PXL_20240220_143000123.jpg"),
    (4, "Ausflüge/2025-07-04 Brücke.jpg"),
    (5, "Ausflüge/2023-07-14 Blu\u{308}te.jpg"),
    (90, "Muschel ohne Datum.png"),
    // The same content twice.
    (1, "Kopien/IMG-20240512-WA0001 (1).jpg"),
];
const COPY_OF_TOUR: &str = "Kopien/See aus der Tour.jpg";
/// More photos than fit into the window, one a day from March 2022 on.
const WOOD: std::ops::RangeInclusive<u8> = 21..=80;
const BROKEN: &str = "Ausflüge/Kaputt – größer.jpg";
const MOVED: (&str, &str) = (PHOTOS[4].1, "Kopien/Blume, umbenannt.jpg");
const TAKEN_OUT: &str = PHOTOS[5].1;
/// The photos of the second folder; number 3 is in both.
const OTHERS: [(u8, &str); 2] = [
    (3, "PXL_20240220_143000123 Kopie.jpg"),
    (11, "2021-12-24 Zelt.jpg"),
];
/// Comes while Base is closed.
/// So long that nobody ever comes to its end; it takes no room on the disk.
const ENDLESS: (&str, u64) = ("Endlos.jpg", 1 << 40);
const LATE: (u8, &str) = (84, "Neu/IMG-20260110-WA0084.jpg");

/// Managed state; empty outside of this self-test.
#[derive(Default)]
pub struct MadeFolders {
    tour: Mutex<Option<MadeTour>>,
    /// What has to be in the folders.
    expected: Mutex<Vec<Entry>>,
}

/// A file, link or folder as it is; its path never leaves this module.
#[derive(PartialEq, Clone, Serialize, Deserialize)]
pub(crate) struct Entry {
    path: PathBuf,
    mode: u32,
    size: u64,
    /// Of its content and of anything else, in nanoseconds.
    changed: [i128; 2],
    /// Of a file that can be opened.
    print: Option<[u8; 32]>,
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestLibrary {
    /// The two folders, and one inside the first.
    folders: [PathBuf; 2],
    inside: PathBuf,
    /// The data folder of Base, which it must refuse.
    data: PathBuf,
    /// Numbers and full paths of the photos.
    photos: Vec<(u8, PathBuf)>,
    /// The folder with both in it, and where the first one is after `relocate`.
    parent: PathBuf,
    relocated: PathBuf,
    /// Relative to the first folder.
    broken: &'static str,
    /// Where number 5 is after `rename`.
    moved: PathBuf,
    tour: Option<MadeTour>,
    ollama: String,
    /// What the part before left; `null` in the first one.
    kept: Value,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum LibraryRequest {
    /// Fails if anything in the folders is not as it was left here.
    Unchanged,
    /// Takes the first folder away, as a disk that is pulled out; `empty`: an
    /// empty folder is left, as where a disk is mounted.
    Away {
        empty: bool,
    },
    Back,
    /// Nobody may open the broken file any more, or they may again.
    Lock {
        on: bool,
    },
    Rename,
    TakeOut,
    PutBack,
    /// Moves the first folder to another place, or home again.
    Relocate {
        away: bool,
    },
    /// Puts a photo into the first folder that is read until it is taken out
    /// again, however fast the computer is.
    Endless {
        on: bool,
    },
    /// Leaves something for the part `restart`, and a photo Base does not know.
    Keep {
        what: Value,
    },
}

#[derive(Serialize, Deserialize)]
struct Kept {
    page: Value,
    entries: Vec<Entry>,
}

pub(crate) fn is_on() -> bool {
    std::env::var_os(SELFTEST_LIBRARY_ENV).is_some()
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

/// Where the folders are; [`check`] saw to it that this is no real place.
fn place() -> PathBuf {
    let data = variable(BUILD_DATA_ENV);
    std::path::absolute(&data).unwrap_or(data).join(PLACE)
}

/// An error if the test must not run in its folders. Once, before anything is
/// opened: the test stores the address of its own Ollama there.
pub fn check_folder() -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    let (data, place) = (variable(DATA_DIR_ENV), place());
    if is_restart()? {
        return refuse_strange(&data, KEPT, "a fresh folder");
    }
    refuse_used(&data)?;
    refuse_place(&data, &place)
}

/// `place`: of the folders with photos, in `OUTDOOR_DATA`.
pub(crate) fn refuse_place(data: &Path, place: &Path) -> Result<(), String> {
    let data = std::path::absolute(data).map_err(|e| format!("{DATA_DIR_ENV}: {e}"))?;
    if place.starts_with(&data) {
        return Err(format!("{BUILD_DATA_ENV} must not be in {DATA_DIR_ENV}"));
    }
    match place.symlink_metadata() {
        Ok(_) => Err(format!(
            "{BUILD_DATA_ENV} has {} already",
            place.file_name().unwrap_or_default().display()
        )),
        Err(_) => Ok(()),
    }
}

/// Starts the played Ollama and makes the tour and the folders. Base must not go
/// on if this fails: it would ask the real one.
pub fn start(app: &App, books: &Books) -> Result<(PlayedPhotos, MadeFolders), String> {
    let made = MadeFolders::default();
    if !is_on() {
        return Ok((PlayedPhotos::default(), made));
    }
    let played = play(books)?;
    let place = place();
    if is_restart()? {
        *lock(&made.expected) = read_kept().map_err(|e| e.message)?.entries;
        return Ok((played, made));
    }
    let tour = make_tours(app, &TOUR, draw)?
        .pop()
        .ok_or("no tour was made")?;
    let photo = tour.photos.first().ok_or("the tour has no photo")?.1;
    let of_tour = app.photo_file(photo).ok_or("the tour has no photo")?;
    let failed = |e: io::Error| format!("the photo folders: {e}");
    make_folders(&place, &of_tour).map_err(failed)?;
    *lock(&made.expected) = entries(&place).map_err(failed)?;
    *lock(&made.tour) = Some(tour);
    Ok((played, made))
}

fn drawn(number: u8, file: &Path) -> io::Result<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    draw(number, file).map_err(io::Error::other)
}

fn wood() -> impl Iterator<Item = (u8, String)> {
    WOOD.map(|number| {
        let day = number - WOOD.start();
        let (month, day) = (3 + day / 31, 1 + day % 31);
        (number, format!("Wald/2022-{month:02}-{day:02} Wald.jpg"))
    })
}

/// `of_tour`: the photo of the tour, which lies in the first folder as well.
fn make_folders(place: &Path, of_tour: &Path) -> io::Result<()> {
    let [family, grandparents] = [FAMILY, GRANDPARENTS].map(|name| place.join(name));
    for (number, name) in PHOTOS {
        drawn(number, &family.join(name))?;
    }
    for (number, name) in wood() {
        drawn(number, &family.join(name))?;
    }
    for (number, name) in OTHERS {
        drawn(number, &grandparents.join(name))?;
    }
    fs::copy(of_tour, family.join(COPY_OF_TOUR))?;
    let whole = fs::read(family.join(PHOTOS[0].1))?;
    fs::write(family.join(BROKEN), &whole[..whole.len() / 2])?;
    // What Base leaves out and counts, and what it does not even count.
    fs::write(family.join("Film.mp4"), "no film")?;
    fs::write(family.join("DSC00001.ARW"), "no photo")?;
    fs::write(family.join("Notizen.txt"), "no photo")?;
    symlink(PHOTOS[0].1, family.join("Verweis.jpg"))
}

/// Everything below `place`, sorted by path.
pub(crate) fn entries(place: &Path) -> io::Result<Vec<Entry>> {
    let mut all = Vec::new();
    let mut open = vec![place.to_owned()];
    while let Some(path) = open.pop() {
        let meta = fs::symlink_metadata(&path)?;
        if meta.is_dir() {
            for entry in fs::read_dir(&path)? {
                open.push(entry?.path());
            }
        }
        let time = |seconds: i64, ns: i64| i128::from(seconds) * 1_000_000_000 + i128::from(ns);
        all.push(Entry {
            mode: meta.mode(),
            size: meta.len(),
            changed: [
                time(meta.mtime(), meta.mtime_nsec()),
                time(meta.ctime(), meta.ctime_nsec()),
            ],
            print: match meta.is_file() && meta.len() < ENDLESS.1 {
                true => print_of(&path).ok(),
                false => None,
            },
            path,
        });
    }
    all.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(all)
}

/// How many entries are others, came or went. Says nothing of which.
pub(crate) fn compare(expected: &[Entry], now: &[Entry]) -> Result<(), String> {
    let missing = |from: &[Entry], of: &[Entry]| of.iter().filter(|e| !from.contains(e)).count();
    match (missing(now, expected), missing(expected, now)) {
        (0, 0) => Ok(()),
        (gone, new) => Err(format!("the photo folders changed: {gone} gone, {new} new")),
    }
}

/// Does something below `place` as a person would, after a look whether Base changed
/// anything there since the last time.
pub(crate) fn change_in(
    place: &Path,
    expected: &Mutex<Vec<Entry>>,
    change: impl FnOnce() -> io::Result<()>,
) -> Result<(), String> {
    let failed = |e: io::Error| format!("the photo folders: {:?}", e.kind());
    let mut expected = lock(expected);
    compare(&expected, &entries(place).map_err(failed)?)?;
    change().map_err(failed)?;
    *expected = entries(place).map_err(failed)?;
    Ok(())
}

fn act(made: &MadeFolders, request: LibraryRequest) -> Result<(), String> {
    let place = place();
    let family = place.join(FAMILY);
    // Beside the folders, so also compared.
    let [pulled, taken] = ["abgezogen", "herausgenommen.png"].map(|name| place.join(name));
    let endless = family.join(ENDLESS.0);
    change_in(&place, &made.expected, || match request {
        LibraryRequest::Unchanged => Ok(()),
        LibraryRequest::Away { empty } => {
            fs::rename(&family, &pulled)?;
            match empty {
                true => fs::create_dir(&family),
                false => Ok(()),
            }
        }
        LibraryRequest::Back => {
            if family.exists() {
                // Fails if anything was written there.
                fs::remove_dir(&family)?;
            }
            fs::rename(&pulled, &family)
        }
        LibraryRequest::Lock { on } => {
            let mode = if on { 0o000 } else { 0o644 };
            fs::set_permissions(family.join(BROKEN), fs::Permissions::from_mode(mode))
        }
        LibraryRequest::Rename => fs::rename(family.join(MOVED.0), family.join(MOVED.1)),
        LibraryRequest::TakeOut => fs::rename(family.join(TAKEN_OUT), &taken),
        LibraryRequest::PutBack => fs::rename(&taken, family.join(TAKEN_OUT)),
        LibraryRequest::Relocate { away: true } => {
            fs::create_dir(place.join(ELSEWHERE))?;
            fs::rename(&family, place.join(ELSEWHERE).join(FAMILY))
        }
        LibraryRequest::Relocate { away: false } => {
            fs::rename(place.join(ELSEWHERE).join(FAMILY), &family)?;
            fs::remove_dir(place.join(ELSEWHERE))
        }
        LibraryRequest::Endless { on: true } => {
            let photo = fs::read(family.join(PHOTOS[0].1))?;
            fs::write(&endless, &photo[..photo.len() / 2])?;
            fs::File::options()
                .write(true)
                .open(&endless)?
                .set_len(ENDLESS.1)
        }
        LibraryRequest::Endless { on: false } => {
            // Whoever is reading it is at its end now.
            fs::File::options().write(true).open(&endless)?.set_len(0)?;
            fs::remove_file(&endless)
        }
        LibraryRequest::Keep { .. } => drawn(LATE.0, &family.join(LATE.1)),
    })
}

fn allowed() -> CommandResult<()> {
    if !is_on() {
        return Err(CommandError::task(&format!(
            "{SELFTEST_LIBRARY_ENV} is not set"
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
pub fn selftest_library(handle: AppHandle) -> CommandResult<Option<SelftestLibrary>> {
    if !is_on() {
        return Ok(None);
    }
    allowed()?;
    let kept = match is_restart().map_err(|reason| CommandError::task(&reason))? {
        true => read_kept()?.page,
        false => Value::Null,
    };
    let folders = [FAMILY, GRANDPARENTS].map(|name| place().join(name));
    let [family, grandparents] = &folders;
    let own = PHOTOS
        .iter()
        .map(|(number, name)| (*number, family.join(name)));
    let others = OTHERS
        .iter()
        .map(|(number, name)| (*number, grandparents.join(name)));
    let wood = wood().map(|(number, name)| (number, family.join(name)));
    let later = [(5, family.join(MOVED.1)), (LATE.0, family.join(LATE.1))];
    Ok(Some(SelftestLibrary {
        photos: own.chain(others).chain(wood).chain(later).collect(),
        inside: family.join("Ausflüge"),
        data: variable(DATA_DIR_ENV),
        broken: BROKEN,
        parent: place(),
        relocated: place().join(ELSEWHERE).join(FAMILY),
        moved: family.join(MOVED.1),
        tour: lock(&handle.state::<MadeFolders>().tour).clone(),
        ollama: handle.state::<PlayedPhotos>().address(),
        kept,
        folders,
    }))
}

#[tauri::command]
pub async fn selftest_library_do(handle: AppHandle, request: LibraryRequest) -> CommandResult<()> {
    allowed()?;
    blocking(handle, move |handle| {
        let made = handle.state::<MadeFolders>();
        let page = match &request {
            LibraryRequest::Keep { what } => Some(what.clone()),
            _ => None,
        };
        act(&made, request).map_err(|reason| CommandError::new("folders", reason))?;
        let Some(page) = page else {
            return Ok(());
        };
        let entries = lock(&made.expected).clone();
        let kept = json!(Kept { page, entries });
        fs::write(variable(DATA_DIR_ENV).join(KEPT), kept.to_string())
            .map_err(|e| CommandError::io(KEPT, &e))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn made() -> (tempfile::TempDir, PathBuf) {
        let own = tempfile::tempdir().unwrap();
        let of_tour = own.path().join("tour.jpg");
        draw(6, &of_tour).unwrap();
        let place = own.path().join(PLACE);
        make_folders(&place, &of_tour).unwrap();
        (own, place)
    }

    #[test]
    fn the_folders_are_as_the_page_expects() {
        let (own, place) = made();
        let family = place.join(FAMILY);
        let print = |file: &Path| print_of(file).unwrap();
        assert_eq!(
            print(&family.join(COPY_OF_TOUR)),
            print(&own.path().join("tour.jpg"))
        );
        assert_eq!(
            print(&family.join(PHOTOS[2].1)),
            print(&place.join(GRANDPARENTS).join(OTHERS[0].1))
        );
        assert_ne!(
            print(&family.join(PHOTOS[2].1)),
            print(&family.join(PHOTOS[3].1))
        );
        let days: Vec<String> = wood().map(|(_, name)| name).collect();
        assert!(days[0].contains("2022-03-01") && days[30].contains("2022-03-31"));
        assert!(days[31].contains("2022-04-01") && days[59].contains("2022-04-29"));
    }

    #[test]
    fn any_change_in_a_folder_is_seen() {
        let (_own, place) = made();
        let before = entries(&place).unwrap();
        assert_eq!(compare(&before, &entries(&place).unwrap()), Ok(()));
        let file = place.join(FAMILY).join(PHOTOS[0].1);
        // The same bytes and the same time: only the time of the change tells.
        let time = fs::metadata(&file).unwrap().modified().unwrap();
        fs::write(&file, fs::read(&file).unwrap()).unwrap();
        fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(time)
            .unwrap();
        assert!(compare(&before, &entries(&place).unwrap()).is_err());
        let before = entries(&place).unwrap();
        // A file that came and went again.
        let passing = place.join(FAMILY).join(".passing");
        fs::write(&passing, "").unwrap();
        fs::remove_file(&passing).unwrap();
        assert!(compare(&before, &entries(&place).unwrap()).is_err());
    }

    #[test]
    fn folders_that_are_there_or_in_the_data_of_base_are_refused() {
        let own = tempfile::tempdir().unwrap();
        let [data, other] = ["base", "data"].map(|name| own.path().join(name));
        assert!(refuse_place(&data, &data.join("data").join(PLACE)).is_err());
        assert_eq!(refuse_place(&data, &other.join(PLACE)), Ok(()));
        fs::create_dir_all(other.join(PLACE)).unwrap();
        assert!(refuse_place(&data, &other.join(PLACE)).is_err());
    }

    #[test]
    fn only_the_known_part_is_taken() {
        assert_eq!(restarted(None), Ok(false));
        assert_eq!(restarted(Some("restart".as_ref())), Ok(true));
        assert!(restarted(Some("Restart".as_ref())).is_err());
    }
}
