//! What stands behind the self-test of the photos of a tour
//! (`OUTDOOR_SELFTEST_TOUR_PHOTOS`, the page drives it, see docs/ENTWICKELN.md): GPX
//! files of invented tours, a flight, and a folder with drawn photos that say when and
//! where they were taken. The page imports the files as a person would. Whether Base
//! changed anything there is looked at as in `library_selftest.rs`, and the Ollama of
//! `photo_selftest.rs` is played: the real one is never asked.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use image::ImageEncoder;
use image::codecs::jpeg::JpegEncoder;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use photo_library::print_of;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::DATA_DIR_ENV;
use crate::book_selftest::{lock, refuse_used};
use crate::books::Books;
use crate::error::{CommandError, CommandResult};
use crate::library::Photos;
use crate::library_selftest::{Entry, change_in, compare, entries, refuse_place};
use crate::photo_selftest::{PlayedPhotos, begin_ms, drawn, gpx, play};
use crate::selftest::{BUILD_DATA_ENV, FIXTURES, check};
use crate::share::blocking;

/// Set to import invented tours, show the photos of a folder in them, report and exit
/// (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_TOUR_PHOTOS_ENV: &str = "OUTDOOR_SELFTEST_TOUR_PHOTOS";
/// Where everything lies, in `OUTDOOR_DATA`: Base takes no folder in its own data.
const PLACE: &str = "selftest-tour-photos";
const FOLDER: &str = "Fotos";
/// While the folder is away.
const PULLED: &str = "abgezogen";
const FILES: &str = "Dateien";

/// The recordings: name and day in August 2026. The first three have photos.
const TOURS: [(&str, u8); 11] = [
    ("Seeweg", 15),
    ("Hüttenweg", 16),
    ("Waldweg", 17),
    ("Moorweg", 10),
    ("Talweg", 11),
    ("Kammweg", 12),
    ("Bachweg", 13),
    ("Wiesenweg", 14),
    ("Dorfweg", 18),
    ("Uferweg", 19),
    ("Birkenweg", 20),
];
/// The recording of the first one again, under another name.
const TWICE: &str = "Seeweg noch einmal";
/// Its file names no sport.
const UNTYPED: &str = "Moorweg";
/// Not among those that are imported at first.
const LATE: (&str, u8) = ("Späterweg", 21);

/// `gaggle.igc` among the flights of the fixtures begins on 2026-11-14 at 13:00 UTC, and
/// goes on for 13 minutes to the east.
const FLIGHT: &str = "flights/gaggle.igc";
const FLIGHT_BEGIN_MS: i64 = 1_794_661_200_000;
const FLIGHT_BEGIN: [f64; 2] = [45.5, -20.0];

/// A photo taken so many minutes after the begin of a tour; those take 55.
struct Shot {
    number: u8,
    day: u8,
    minute: i64,
    /// How far to the east of the tour, in metres; `None`: it does not say where.
    beside: Option<f64>,
}

const fn shot(number: u8, day: u8, minute: i64, beside: Option<f64>) -> Shot {
    Shot {
        number,
        day,
        minute,
        beside,
    }
}

/// Just within and just beyond the limits of docs/BASE.md. The page knows which of them
/// belong to the tours.
const SHOTS: [Shot; 14] = [
    shot(1, 15, 5, Some(0.0)),
    shot(2, 15, 20, None),
    shot(3, 15, 30, Some(500.0)),
    shot(4, 15, -80, Some(0.0)),
    shot(5, 15, 55 + 10, None),
    shot(8, 15, 55 + 85, Some(500.0)),
    // At home meanwhile.
    shot(6, 15, 30, Some(30_000.0)),
    shot(7, 15, 55 + 40, None),
    shot(9, 15, 55 + 100, Some(0.0)),
    shot(10, 15, 32, Some(1500.0)),
    shot(12, 15, -40, None),
    shot(21, 16, 10, Some(0.0)),
    shot(22, 16, 30, None),
    shot(31, 17, 15, Some(0.0)),
];
/// Only the name tells its day.
const DAY_ONLY: (u8, &str) = (11, "IMG-20260815-WA0011.jpg");
/// Photos of the flight: number, minute, and whether it says where.
const OF_FLIGHT: [(u8, i64, bool); 2] = [(41, 3, false), (42, 8, true)];
/// Of the first tour, but not in the folder.
const OWN: Shot = shot(13, 15, 10, None);

/// Managed state; empty outside of this self-test.
#[derive(Default)]
pub struct MadeTourPhotos {
    /// What has to be in `PLACE`.
    expected: Mutex<Vec<Entry>>,
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestTourPhotos {
    /// The last one has the recording of the first.
    gpx: Vec<PathBuf>,
    late: PathBuf,
    flight: PathBuf,
    folder: PathBuf,
    /// Numbers and paths of the photos in the folder.
    photos: Vec<(u8, PathBuf)>,
    own: PathBuf,
    /// The played Ollama.
    ollama: String,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TourPhotosRequest {
    /// Fails if any file is not as it was made.
    Unchanged,
    /// Takes the folder away, as a disk that is pulled out.
    Away,
    Back,
    /// Base has no small picture of this photo any more, as after a full disk.
    LosePicture {
        number: u8,
    },
}

pub(crate) fn is_on() -> bool {
    std::env::var_os(SELFTEST_TOUR_PHOTOS_ENV).is_some()
}

fn variable(name: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(name).unwrap_or_default())
}

/// Where everything lies; [`check`] saw to it that this is no real place.
fn place() -> PathBuf {
    let data = variable(BUILD_DATA_ENV);
    std::path::absolute(&data).unwrap_or(data).join(PLACE)
}

/// An error if the test must not run in its folders. Once, before anything is opened.
pub fn check_folder() -> Result<(), String> {
    if !is_on() {
        return Ok(());
    }
    let data = variable(DATA_DIR_ENV);
    refuse_used(&data)?;
    refuse_place(&data, &place())
}

/// Starts the played Ollama and makes the files. Base must not go on if this fails: it
/// would ask the real one.
pub fn start(books: &Books) -> Result<(PlayedPhotos, MadeTourPhotos), String> {
    let made = MadeTourPhotos::default();
    if !is_on() {
        return Ok((PlayedPhotos::default(), made));
    }
    let played = play(books)?;
    let failed = |e: io::Error| format!("the tours and photos: {e}");
    make_files(&place()).map_err(failed)?;
    *lock(&made.expected) = entries(&place()).map_err(failed)?;
    Ok((played, made))
}

// --- the files ---

/// Each tour is some kilometres from the next.
fn lon_of(day: u8) -> f64 {
    10.0 + 0.05 * f64::from(day)
}

/// The tours of `photo_selftest.rs` go to the north, 0.001 degrees in 5 minutes.
fn place_of(shot: &Shot) -> Option<[f64; 2]> {
    let lat = 47.42 + 0.0002 * shot.minute.clamp(0, 55) as f64;
    let degree = 111_195.0 * lat.to_radians().cos();
    Some([lat, lon_of(shot.day) + shot.beside? / degree])
}

fn recording(name: &str, day: u8) -> String {
    gpx(name, day).replace(r#"lon="10.98""#, &format!(r#"lon="{:.2}""#, lon_of(day)))
}

fn gpx_file(place: &Path, name: &str) -> PathBuf {
    place.join(FILES).join(format!("{name}.gpx"))
}

/// Those with a time have a name that says nothing of it.
fn photo_name(number: u8) -> String {
    match number {
        n if n == DAY_ONLY.0 => DAY_ONLY.1.to_owned(),
        // Folders in the folder count as well.
        n if n % 2 == 0 => format!("Ausflüge/DSC{n:05}.jpg"),
        n => format!("DSC{n:05}.jpg"),
    }
}

fn numbers() -> impl Iterator<Item = u8> {
    let of_tours = SHOTS.iter().map(|shot| shot.number);
    let of_flight = OF_FLIGHT.iter().map(|(number, ..)| *number);
    of_tours.chain(of_flight).chain([DAY_ONLY.0])
}

fn own_photo(place: &Path) -> PathBuf {
    place.join(FILES).join("Kamera.jpg")
}

fn flight_file(place: &Path) -> PathBuf {
    place.join(FILES).join("Flug.igc")
}

fn make_files(place: &Path) -> io::Result<()> {
    let folder = place.join(FOLDER);
    fs::create_dir_all(place.join(FILES))?;
    fs::create_dir_all(folder.join("Ausflüge"))?;
    for (name, day) in TOURS.into_iter().chain([LATE]) {
        let mut gpx = recording(name, day);
        if name == UNTYPED {
            gpx = gpx.replace("<type>hike</type>", "");
        }
        fs::write(gpx_file(place, name), gpx)?;
    }
    fs::write(gpx_file(place, TWICE), recording(TWICE, TOURS[0].1))?;
    fs::write(
        flight_file(place),
        fs::read(Path::new(FIXTURES).join(FLIGHT))?,
    )?;
    let zone = TimeZone::system();
    let of_tour = |shot: &Shot, file: &Path| {
        let time = begin_ms(shot.day) + shot.minute * 60_000;
        photo(shot.number, Some((time, &zone)), place_of(shot), file)
    };
    for shot in &SHOTS {
        of_tour(shot, &folder.join(photo_name(shot.number)))?;
    }
    of_tour(&OWN, &own_photo(place))?;
    for (number, minute, placed) in OF_FLIGHT {
        let time = FLIGHT_BEGIN_MS + minute * 60_000;
        let at = placed.then_some(FLIGHT_BEGIN);
        let file = folder.join(photo_name(number));
        photo(number, Some((time, &zone)), at, &file)?;
    }
    photo(DAY_ONLY.0, None, None, &folder.join(DAY_ONLY.1))
}

/// A drawn photo. `taken` is told as a camera with a clock of that zone does.
pub(crate) fn photo(
    number: u8,
    taken: Option<(i64, &TimeZone)>,
    place: Option<[f64; 2]>,
    file: &Path,
) -> io::Result<()> {
    let mut encoder = JpegEncoder::new_with_quality(fs::File::create_new(file)?, 92);
    if let Some((time_ms, zone)) = taken {
        let time = Timestamp::from_millisecond(time_ms).map_err(io::Error::other)?;
        let clock = time.to_zoned(zone.clone());
        let clock = clock.strftime("%Y:%m:%d %H:%M:%S").to_string();
        // A JPEG can have it.
        let _ = encoder.set_exif_metadata(exif(&clock, place));
    }
    encoder
        .encode_image(&drawn(number))
        .map_err(io::Error::other)
}

/// An entry of EXIF data: tag, type, count, and its value.
type Field = (u16, u16, u32, Vec<u8>);

/// A directory of EXIF data that lies at `at`, with the values that do not fit into it
/// behind it.
fn directory(at: u32, fields: &[Field]) -> Vec<u8> {
    let mut head = (fields.len() as u16).to_be_bytes().to_vec();
    let behind = at + 2 + 12 * fields.len() as u32 + 4;
    let mut values = Vec::new();
    for (tag, kind, count, value) in fields {
        head.extend([tag.to_be_bytes(), kind.to_be_bytes()].concat());
        head.extend(count.to_be_bytes());
        match value.len() {
            0..=4 => {
                let mut value = value.clone();
                value.resize(4, 0);
                head.extend(value);
            }
            _ => {
                head.extend((behind + values.len() as u32).to_be_bytes());
                values.extend(value);
            }
        }
    }
    // No other directory follows.
    head.extend([0; 4]);
    [head, values].concat()
}

/// EXIF data with the time `clock` shows, as latitude and longitude the place.
fn exif(clock: &str, place: Option<[f64; 2]>) -> Vec<u8> {
    const ASCII: u16 = 2;
    const LONG: u16 = 4;
    const RATIONAL: u16 = 5;
    const HEAD: &[u8] = b"MM\0*\0\0\0\x08";
    let text = |tag, text: &str| {
        let text = format!("{text}\0").into_bytes();
        (tag, ASCII, text.len() as u32, text)
    };
    // As degrees alone, to the tenth of a metre.
    let degrees = |tag, value: f64| {
        let parts = [(value.abs() * 1e6).round() as u32, 1_000_000, 0, 1, 0, 1];
        (tag, RATIONAL, 3, parts.map(u32::to_be_bytes).concat())
    };
    let pointer = |tag, at: u32| (tag, LONG, 1, at.to_be_bytes().to_vec());
    let pointers = if place.is_some() { 2 } else { 1 };
    let time_at = HEAD.len() as u32 + 2 + 12 * pointers + 4;
    let time = directory(time_at, &[text(0x9003, clock)]);
    let mut first = vec![pointer(0x8769, time_at)];
    let mut gps = Vec::new();
    if let Some([lat, lon]) = place {
        let at = time_at + time.len() as u32;
        first.push(pointer(0x8825, at));
        gps = directory(
            at,
            &[
                text(1, if lat < 0.0 { "S" } else { "N" }),
                degrees(2, lat),
                text(3, if lon < 0.0 { "W" } else { "E" }),
                degrees(4, lon),
            ],
        );
    }
    let first = directory(HEAD.len() as u32, &first);
    [HEAD.to_vec(), first, time, gps].concat()
}

// --- the page ---

fn act(made: &MadeTourPhotos, photos: &Photos, request: &TourPhotosRequest) -> Result<(), String> {
    let place = place();
    let [folder, pulled] = [FOLDER, PULLED].map(|name| place.join(name));
    let change = |change: &dyn Fn() -> io::Result<()>| change_in(&place, &made.expected, change);
    match request {
        TourPhotosRequest::Unchanged => {
            let now = entries(&place).map_err(|e| format!("the photo folders: {:?}", e.kind()))?;
            compare(&lock(&made.expected), &now)
        }
        TourPhotosRequest::Away => change(&|| fs::rename(&folder, &pulled)),
        TourPhotosRequest::Back => change(&|| fs::rename(&pulled, &folder)),
        TourPhotosRequest::LosePicture { number } => {
            let library = photos.library().map_err(|e| e.message)?;
            let print = print_of(&folder.join(photo_name(*number)));
            let lost = print.and_then(|print| fs::remove_file(library.preview(&print)));
            lost.map_err(|e| format!("the small picture: {:?}", e.kind()))
        }
    }
}

fn allowed() -> CommandResult<()> {
    if !is_on() {
        return Err(CommandError::task(&format!(
            "{SELFTEST_TOUR_PHOTOS_ENV} is not set"
        )));
    }
    check().map_err(|reason| CommandError::task(&reason))
}

/// `None` outside of this self-test.
#[tauri::command]
pub fn selftest_tour_photos(handle: AppHandle) -> CommandResult<Option<SelftestTourPhotos>> {
    if !is_on() {
        return Ok(None);
    }
    allowed()?;
    let place = place();
    let folder = place.join(FOLDER);
    let names = TOURS.iter().map(|(name, _)| *name).chain([TWICE]);
    Ok(Some(SelftestTourPhotos {
        gpx: names.map(|name| gpx_file(&place, name)).collect(),
        late: gpx_file(&place, LATE.0),
        flight: flight_file(&place),
        photos: numbers()
            .map(|number| (number, folder.join(photo_name(number))))
            .collect(),
        own: own_photo(&place),
        ollama: handle.state::<PlayedPhotos>().address(),
        folder,
    }))
}

#[tauri::command]
pub async fn selftest_tour_photos_do(
    handle: AppHandle,
    request: TourPhotosRequest,
) -> CommandResult<()> {
    allowed()?;
    blocking(handle, move |handle| {
        let (made, photos) = (handle.state::<MadeTourPhotos>(), handle.state::<Photos>());
        act(&made, &photos, &request).map_err(|reason| CommandError::new("folders", reason))
    })
    .await
}

#[cfg(test)]
mod tests {
    use picture_tools::metadata::read_exif;

    use super::*;

    #[test]
    fn only_the_last_file_has_a_recording_twice() {
        let first = recording(TOURS[0].0, TOURS[0].1);
        assert_eq!(recording(TWICE, 15), first.replace(TOURS[0].0, TWICE));
        let mut days: Vec<_> = TOURS.iter().chain([&LATE]).map(|(_, day)| day).collect();
        days.sort();
        days.dedup();
        assert_eq!(days.len(), TOURS.len() + 1);
        assert!(first.contains(r#"lat="47.4200" lon="10.75""#));
    }

    #[test]
    fn a_photo_says_when_and_where_it_was_taken() {
        let folder = tempfile::tempdir().unwrap();
        let berlin = TimeZone::get("Europe/Berlin").unwrap();
        let read = |number, taken, place| {
            let file = folder.path().join(format!("{number}.jpg"));
            photo(number, taken, place, &file).unwrap();
            read_exif(&file)
        };
        let west = read(1, Some((FLIGHT_BEGIN_MS, &berlin)), Some(FLIGHT_BEGIN));
        assert_eq!(west.taken.unwrap().to_string(), "2026-11-14 14:00:00.0");
        assert_eq!(west.place, Some((45.5, -20.0)));
        let no_place = read(2, Some((begin_ms(15), &berlin)), None);
        assert_eq!(no_place.taken.unwrap().to_string(), "2026-08-15 10:00:00.0");
        assert_eq!((no_place.place, no_place.offset_min), (None, None));
        assert_eq!(read(3, None, None), Default::default());
    }

    #[test]
    fn the_files_are_as_the_page_expects() {
        let own = tempfile::tempdir().unwrap();
        make_files(own.path()).unwrap();
        let folder = own.path().join(FOLDER);
        let mut prints: Vec<_> = numbers()
            .map(|number| print_of(&folder.join(photo_name(number))).unwrap())
            .collect();
        let count = prints.len();
        prints.sort_unstable();
        prints.dedup();
        assert_eq!((prints.len(), count), (17, 17));
        let igc = fs::read_to_string(flight_file(own.path())).unwrap();
        assert!(igc.contains("HFDTEDATE:141126") && igc.contains("\nB1300004530000N02000000W"));
    }
}
