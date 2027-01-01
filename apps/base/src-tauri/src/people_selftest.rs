//! What stands behind the self-test of the persons (`OUTDOOR_SELFTEST_PEOPLE`, the
//! page drives it, see docs/ENTWICKELN.md): a folder and a tour with drawn photos,
//! on which coloured fields are the faces, and a finder in place of the model that
//! turns the colours into invented prints. The real model is neither opened nor
//! loaded, and the real Ollama is never asked: the one of `photo_selftest.rs` is
//! played here too.
//!
//! Without the variable nothing here does anything, and with it Base only starts
//! with a data folder of the test's own.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, PoisonError};

use core_app::App;
use face_prints::{Area, DIM, Face, FaceFinder, ModelError, Print};
use image::codecs::jpeg::JpegEncoder;
use image::{ImageEncoder, ImageResult, Rgb, RgbImage, imageops};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::{AppHandle, Manager};

use crate::DATA_DIR_ENV;
use crate::book_selftest::{LONGEST_HOLD, lock, refuse_strange, refuse_used};
use crate::books::Books;
use crate::calendar_selftest;
use crate::error::{CommandError, CommandResult};
use crate::faces::Faces;
use crate::library::Photos;
use crate::library_selftest::{Entry, compare, entries, refuse_place};
use crate::photo_selftest::{MadeTour, PlayedPhotos, STRIPES, TourPlan, make_tours, play};
use crate::review_selftest;
use crate::selftest::{BUILD_DATA_ENV, check};
use crate::share::blocking;

/// Set to name invented persons on start, report and exit (see
/// docs/ENTWICKELN.md).
pub(crate) const SELFTEST_PEOPLE_ENV: &str = "OUTDOOR_SELFTEST_PEOPLE";
/// `restart` looks at the persons of a run before, after a new start.
const PART_ENV: &str = "OUTDOOR_SELFTEST_PEOPLE_PART";
/// What the first part leaves in the data folder for `restart`.
const KEPT: &str = "selftest-people.json";
/// Where the photos are, in `OUTDOOR_DATA`: Base takes none in its own data.
const PLACE: &str = "selftest-people";
const FOLDER: &str = "Familie";
/// The photo that is in no folder of Base.
const OUTSIDE: (u8, &str) = (90, "Vom Stick/Feier.jpg");
const TOUR: [TourPlan; 1] = [("Seeweg", 15, 6..=7)];
/// The photos of the folder; on the last one is nobody.
const PHOTOS: [u8; 17] = [
    1, 2, 3, 4, 5, 11, 12, 13, 14, 21, 22, 23, 24, 25, TURNED, 27, 28,
];
/// Upright, but stored lying on its side, as by a phone.
const TURNED: u8 = 26;

/// Which face it is: who, and which one of theirs. Up to `CLEAR` they are much alike,
/// `ALIKE` looks like them but is somebody else, and beyond it nobody can be sure.
pub(crate) type Drawn = (u8, u8);
const CLEAR: u8 = 6;
const ALIKE: u8 = 7;
pub(crate) const EMMA: u8 = 0;
pub(crate) const OMA: u8 = 1;
const STRANGER: u8 = 2;
const OPA: u8 = 3;
const AUNT: u8 = 4;
const OTHER: u8 = 5;

/// The faces on a photo, from left to right.
fn faces_on(number: u8) -> &'static [Drawn] {
    match number {
        1 => &[(EMMA, 0)],
        2 => &[(EMMA, 1), (OMA, 0)],
        3 => &[(EMMA, 2)],
        4 => &[(OMA, 1), (EMMA, 3)],
        5 => &[(EMMA, ALIKE)],
        6 => &[(EMMA, 6)],
        7 => &[(OPA, 1)],
        11 => &[(OMA, 2)],
        12 => &[(OMA, 3)],
        13 => &[(STRANGER, 0)],
        14 => &[(STRANGER, 1)],
        21 => &[(STRANGER, 2), (EMMA, 4)],
        22 => &[(EMMA, 8)],
        23 => &[(EMMA, 9)],
        24 => &[(EMMA, 10)],
        25 => &[(EMMA, 11)],
        TURNED => &[(AUNT, 0), (EMMA, 5)],
        27 => &[(OPA, 0)],
        90 => &[(OTHER, 0), (OPA, 2)],
        _ => &[],
    }
}

/// The photos of the folder with their names there, which tell the day.
fn in_folder() -> impl Iterator<Item = (u8, String)> {
    let name = |number| format!("IMG-202405{number:02}-WA{number:04}.jpg");
    PHOTOS.into_iter().map(move |number| (number, name(number)))
}

/// Managed state; empty outside of this self-test.
#[derive(Default)]
pub struct MadePeople {
    tour: Mutex<Option<MadeTour>>,
    /// What has to be in the folders.
    expected: Mutex<Vec<Entry>>,
    play: Arc<Play>,
}

/// How the finder answers, and what it was asked.
#[derive(Default)]
struct Play {
    now: Mutex<Now>,
    changed: Condvar,
}

#[derive(Default)]
struct Now {
    /// So many photos are still searched, then whoever asks waits; `None`: all.
    left: Option<usize>,
    searched: usize,
}

#[derive(Serialize)]
struct MadePhoto {
    number: u8,
    /// `null`: it is in the tour.
    path: Option<PathBuf>,
    faces: Vec<MadeFace>,
}

#[derive(Serialize)]
struct MadeFace {
    who: u8,
    which: u8,
    /// Left, top, width and height as they were drawn: fractions of the upright photo.
    area: [f32; 4],
}

/// What the page needs to know.
#[derive(Serialize)]
pub struct SelftestPeople {
    folder: PathBuf,
    outside: MadePhoto,
    photos: Vec<MadePhoto>,
    tour: Option<MadeTour>,
    ollama: String,
    /// What the part before left; `null` in the first one.
    kept: Value,
}

#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PeopleRequest {
    /// From now on so many photos are searched, then the finder waits; `null`: all.
    Search { left: Option<usize> },
    /// How many photos were searched so far.
    Searched,
    /// Fails if Base changed anything in the folder or at the chosen photo, or has a
    /// model.
    Unchanged,
    /// Fails if a picture of a face or one of these names is left in the data folder.
    Forgotten { names: Vec<String> },
    /// The photo of this number is taken out of the folder.
    Away { number: u8 },
    /// It is there again.
    Back { number: u8 },
    /// Leaves something for the part `restart`.
    Keep { what: Value },
}

#[derive(Serialize, Deserialize)]
struct Kept {
    page: Value,
    entries: Vec<Entry>,
}

pub(crate) fn is_on() -> bool {
    std::env::var_os(SELFTEST_PEOPLE_ENV).is_some()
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

/// Where the photos are; [`check`] saw to it that this is no real place.
fn place() -> PathBuf {
    let data = variable(BUILD_DATA_ENV);
    std::path::absolute(&data).unwrap_or(data).join(PLACE)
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
    refuse_place(&data, &place())
}

/// The photos with their faces: with the played finder in this self-test and those of
/// the calendars and the reviews, else as always.
pub fn open_photos(data_dir: &Path, made: &MadePeople) -> Photos {
    if !is_on() && !calendar_selftest::is_on() && !review_selftest::is_on() {
        return Photos::open(data_dir);
    }
    let play = Arc::clone(&made.play);
    let finder = move || Box::new(Played(Arc::clone(&play))) as Box<dyn FaceFinder>;
    Photos::open_with(data_dir, Faces::played(data_dir, Box::new(finder)))
}

/// Starts the played Ollama and makes the tour and the folder. Base must not go on
/// if this fails: it would ask the real one.
pub fn start(app: &App, books: &Books) -> Result<(PlayedPhotos, MadePeople), String> {
    let made = MadePeople::default();
    if !is_on() {
        return Ok((PlayedPhotos::default(), made));
    }
    let played = play(books)?;
    if is_restart()? {
        *lock(&made.expected) = read_kept().map_err(|e| e.message)?.entries;
        return Ok((played, made));
    }
    let tour = make_tours(app, &TOUR, draw)?;
    let failed = |e: io::Error| format!("the photos: {e}");
    let place = place();
    make_folder(&place).map_err(failed)?;
    *lock(&made.expected) = entries(&place).map_err(failed)?;
    *lock(&made.tour) = tour.into_iter().next();
    Ok((played, made))
}

fn make_folder(place: &Path) -> io::Result<()> {
    let outside = [(OUTSIDE.0, place.join(OUTSIDE.1))];
    let own = in_folder().map(|(number, name)| (number, place.join(FOLDER).join(name)));
    for (number, file) in own.chain(outside) {
        fs::create_dir_all(file.parent().unwrap_or(place))?;
        draw(number, &file).map_err(io::Error::other)?;
    }
    Ok(())
}

// --- the photos ---

/// The size of a photo as it is seen.
fn size_of(number: u8) -> (u32, u32) {
    match number {
        TURNED => (600, 800),
        _ => (800, 600),
    }
}

/// Where the face is that comes `at` from the left: x, y, width and height.
fn place_of(number: u8, at: usize) -> [u32; 4] {
    let shift = u32::from(number);
    let x = 40 + 230 * at as u32 + 10 * (shift % 5);
    [x, 30 + 15 * (shift % 4), 120, 150]
}

/// The first two numbers of the colour say which face it is; no other colour on a
/// photo is one.
fn colour_of((who, which): Drawn) -> Rgb<u8> {
    Rgb([90 + 20 * who, 90 + 15 * which, 0])
}

fn drawn(number: u8) -> RgbImage {
    let faces = faces_on(number).iter().enumerate();
    let faces: Vec<_> = faces
        .map(|(at, face)| (*face, place_of(number, at)))
        .collect();
    paint(number, size_of(number), Rgb([40; 3]), &faces)
}

/// Of the colour `tint`, with the faces where they are said to be and across the middle
/// the stripes that tell the played Ollama its number.
pub(crate) fn paint(
    number: u8,
    (width, height): (u32, u32),
    tint: Rgb<u8>,
    faces: &[(Drawn, [u32; 4])],
) -> RgbImage {
    let mut photo = RgbImage::from_pixel(width, height, tint);
    for y in height * 9 / 20..height * 11 / 20 {
        for x in 0..width {
            let is_white = number >> (x * STRIPES / width) & 1 == 1;
            photo.put_pixel(x, y, Rgb([if is_white { 255 } else { 0 }; 3]));
        }
    }
    for &(face, [left, top, w, h]) in faces {
        for (x, y) in (left..left + w).flat_map(|x| (top..top + h).map(move |y| (x, y))) {
            photo.put_pixel(x, y, colour_of(face));
        }
    }
    photo
}

fn draw(number: u8, file: &Path) -> ImageResult<()> {
    /// Only the orientation: to be turned clockwise when it is shown.
    const TURN: &[u8] = b"MM\0*\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0\x06\0\0\0\0\0\0";
    let photo = drawn(number);
    let mut encoder = JpegEncoder::new_with_quality(fs::File::create(file)?, 92);
    if number != TURNED {
        return encoder.encode_image(&photo);
    }
    // A JPEG can have it.
    let _ = encoder.set_exif_metadata(TURN.to_vec());
    encoder.encode_image(&imageops::rotate270(&photo))
}

fn made_photo(number: u8, path: Option<PathBuf>) -> MadePhoto {
    let (width, height) = size_of(number);
    let faces = faces_on(number).iter().enumerate().map(|(at, face)| {
        let [x, y, w, h] = place_of(number, at).map(|n| n as f32);
        let (width, height) = (width as f32, height as f32);
        MadeFace {
            who: face.0,
            which: face.1,
            area: [x / width, y / height, w / width, h / height],
        }
    });
    MadePhoto {
        number,
        path,
        faces: faces.collect(),
    }
}

// --- the finder ---

struct Played(Arc<Play>);

impl FaceFinder for Played {
    fn faces(&self, photo: &RgbImage) -> Result<Vec<Face>, ModelError> {
        self.0.wait();
        faces_in(photo).ok_or(ModelError::Failed)
    }
}

impl Play {
    fn change(&self, left: Option<usize>) {
        lock(&self.now).left = left;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let now = lock(&self.now);
        let waited = self
            .changed
            .wait_timeout_while(now, LONGEST_HOLD, |now| now.left == Some(0));
        let (mut now, _) = waited.unwrap_or_else(PoisonError::into_inner);
        now.left = now.left.map(|left| left.saturating_sub(1));
        now.searched += 1;
    }
}

/// Each field of colour is a face; no two are above each other.
fn faces_in(photo: &RgbImage) -> Option<Vec<Face>> {
    let (width, height) = photo.dimensions();
    let is_face = |x: u32, y: u32| {
        let [r, g, b] = photo.get_pixel(x, y).0;
        r.min(g).saturating_sub(b) > 45
    };
    let mut faces = Vec::new();
    let mut from = None;
    for x in 0..=width {
        let has_face = x < width && (0..height).any(|y| is_face(x, y));
        match (from, has_face) {
            (None, true) => from = Some(x),
            (Some(left), false) => {
                from = None;
                let middle = (left + x) / 2;
                let rows: Vec<u32> = (0..height).filter(|y| is_face(middle, *y)).collect();
                let (top, bottom) = (*rows.first()?, *rows.last()? + 1);
                let [r, g, _] = photo.get_pixel(middle, (top + bottom) / 2).0;
                let nearest = |value: u8, step: u8| (value.saturating_sub(90) + step / 2) / step;
                faces.push(Face {
                    area: Area {
                        x: left as f32 / width as f32,
                        y: top as f32 / height as f32,
                        w: (x - left) as f32 / width as f32,
                        h: (bottom - top) as f32 / height as f32,
                    },
                    width_px: x - left,
                    score: 0.9,
                    print: print_of((nearest(r, 20), nearest(g, 15)))?,
                });
            }
            _ => {}
        }
    }
    Some(faces)
}

/// How alike two faces are is the product of what each has in common with all of
/// their person; the rest of a print is its own.
fn print_of((who, which): Drawn) -> Option<Print> {
    let common: f64 = match which {
        0..=CLEAR => 0.9,
        ALIKE => 0.6,
        // With a clear one 0.26: Base has to ask.
        _ => 0.29,
    };
    let own = 8 + 16 * usize::from(who) + usize::from(which);
    let mut numbers = [0_i16; DIM];
    numbers[usize::from(who)] = (common * 32767.0) as i16;
    *numbers.get_mut(own)? = ((1.0 - common * common).sqrt() * 32767.0) as i16;
    Print::from_bytes(&numbers.map(i16::to_le_bytes).concat())
}

// --- the page ---

/// Moves a photo of the folder out of it or back. What was there before has to be as it
/// was: else a change by Base would not be seen any more.
fn move_photo(made: &MadePeople, number: u8, away: bool) -> io::Result<()> {
    let name = in_folder().find(|(own, _)| *own == number);
    let (_, name) = name.ok_or(io::ErrorKind::NotFound)?;
    let place = place();
    let inside = place.join(FOLDER).join(name);
    let outside = place.with_file_name(format!("{PLACE}-away.jpg"));
    let (from, to) = if away {
        (inside, outside)
    } else {
        (outside, inside)
    };
    let mut expected = lock(&made.expected);
    compare(&expected, &entries(&place)?).map_err(io::Error::other)?;
    fs::rename(from, to)?;
    *expected = entries(&place)?;
    Ok(())
}

/// Whether anything is left of the persons in the data folder of Base.
fn left_of(data: &Path, names: &[String]) -> io::Result<Result<(), String>> {
    let pictures = match fs::read_dir(data.join("photo-faces")) {
        Ok(files) => files.count(),
        Err(e) if e.kind() == io::ErrorKind::NotFound => 0,
        Err(e) => return Err(e),
    };
    let mut found = 0;
    for name in ["photos.sqlite", "photos.sqlite-wal"] {
        let bytes = match fs::read(data.join(name)) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            bytes => bytes?,
        };
        let has = |name: &&String| {
            bytes
                .windows(name.len())
                .any(|part| part == name.as_bytes())
        };
        found += names.iter().filter(has).count();
    }
    Ok(match (pictures, found) {
        (0, 0) => Ok(()),
        _ => Err(format!("left: {pictures} pictures, {found} names")),
    })
}

fn act(made: &MadePeople, request: PeopleRequest) -> Result<Value, String> {
    let failed = |e: io::Error| format!("the photos: {:?}", e.kind());
    let data = variable(DATA_DIR_ENV);
    let unchanged = || {
        if data.join("models").exists() {
            return Err("there is a model".to_owned());
        }
        compare(&lock(&made.expected), &entries(&place()).map_err(failed)?)
    };
    match request {
        PeopleRequest::Search { left } => made.play.change(left),
        PeopleRequest::Searched => return Ok(json!(lock(&made.play.now).searched)),
        PeopleRequest::Unchanged => unchanged()?,
        PeopleRequest::Forgotten { names } => left_of(&data, &names).map_err(failed)??,
        PeopleRequest::Away { number } => move_photo(made, number, true).map_err(failed)?,
        PeopleRequest::Back { number } => move_photo(made, number, false).map_err(failed)?,
        PeopleRequest::Keep { what } => {
            unchanged()?;
            let entries = lock(&made.expected).clone();
            let kept = json!(Kept {
                page: what,
                entries
            });
            fs::write(data.join(KEPT), kept.to_string()).map_err(failed)?;
        }
    }
    Ok(Value::Null)
}

fn allowed() -> CommandResult<()> {
    if !is_on() {
        return Err(CommandError::task(&format!(
            "{SELFTEST_PEOPLE_ENV} is not set"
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
pub fn selftest_people(handle: AppHandle) -> CommandResult<Option<SelftestPeople>> {
    if !is_on() {
        return Ok(None);
    }
    allowed()?;
    let kept = match is_restart().map_err(|reason| CommandError::task(&reason))? {
        true => read_kept()?.page,
        false => Value::Null,
    };
    let folder = place().join(FOLDER);
    let own = in_folder().map(|(number, name)| made_photo(number, Some(folder.join(name))));
    let of_tour = TOUR.into_iter().flat_map(|(_, _, numbers)| numbers);
    Ok(Some(SelftestPeople {
        photos: own.chain(of_tour.map(|n| made_photo(n, None))).collect(),
        outside: made_photo(OUTSIDE.0, Some(place().join(OUTSIDE.1))),
        tour: lock(&handle.state::<MadePeople>().tour).clone(),
        ollama: handle.state::<PlayedPhotos>().address(),
        kept,
        folder,
    }))
}

#[tauri::command]
pub async fn selftest_people_do(handle: AppHandle, request: PeopleRequest) -> CommandResult<Value> {
    allowed()?;
    blocking(handle, move |handle| {
        act(&handle.state::<MadePeople>(), request)
            .map_err(|reason| CommandError::new("people", reason))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::faces::picture;
    use crate::media::ffmpeg_available;
    use crate::photo_selftest::number_on;

    fn numbers() -> Vec<u8> {
        PHOTOS.into_iter().chain([6, 7, OUTSIDE.0]).collect()
    }

    #[test]
    fn the_faces_are_found_where_they_were_drawn() {
        if !ffmpeg_available() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("photo.jpg");
        for number in numbers() {
            draw(number, &file).unwrap();
            // As the search reads it, also the one that lies on its side.
            let photo = picture::read(&file, &|| true).unwrap();
            assert_eq!(photo.dimensions(), size_of(number));
            let made = made_photo(number, None).faces;
            let found = faces_in(&photo).unwrap();
            assert_eq!(found.len(), made.len(), "{number}");
            for (found, made) in found.iter().zip(made) {
                let area = found.area;
                let sides = [area.x, area.y, area.w, area.h];
                assert!(
                    sides
                        .iter()
                        .zip(made.area)
                        .all(|(a, b)| (a - b).abs() < 0.01)
                );
                let print = print_of((made.who, made.which)).unwrap();
                assert!(found.print.likeness(&print) > 0.999, "{number}");
            }
        }
    }

    #[test]
    fn the_played_model_reads_the_number() {
        for number in numbers() {
            let mut jpeg = Vec::new();
            let encoder = JpegEncoder::new_with_quality(&mut jpeg, 80);
            encoder
                .write_image(
                    &drawn(number),
                    size_of(number).0,
                    size_of(number).1,
                    image::ExtendedColorType::Rgb8,
                )
                .unwrap();
            assert_eq!(number_on(&jpeg), Some(number));
        }
    }

    #[test]
    fn who_is_like_whom_is_known() {
        let like = |a: Drawn, b: Drawn| print_of(a).unwrap().likeness(&print_of(b).unwrap());
        for which in 1..=CLEAR {
            assert!((0.45..0.97).contains(&like((EMMA, 0), (EMMA, which))));
        }
        assert!(like((EMMA, 0), (EMMA, ALIKE)) > 0.45);
        for which in ALIKE + 1..=11 {
            assert!((0.22..0.30).contains(&like((EMMA, 0), (EMMA, which))));
        }
        for other in [OMA, STRANGER, OPA, AUNT, OTHER] {
            assert!(like((EMMA, 0), (other, 0)) < 0.01);
        }
    }

    #[test]
    fn only_the_known_part_is_taken() {
        assert_eq!(restarted(None), Ok(false));
        assert_eq!(restarted(Some("restart".as_ref())), Ok(true));
        assert!(restarted(Some("".as_ref())).is_err());
    }

    #[test]
    fn a_name_or_a_picture_that_is_left_is_seen() {
        let data = tempfile::tempdir().unwrap();
        let names = ["Emma".to_owned()];
        let left = || left_of(data.path(), &names).unwrap();
        assert_eq!(left(), Ok(()));
        fs::write(data.path().join("photos.sqlite-wal"), b"\0\x01Emma\0").unwrap();
        assert!(left().is_err());
        fs::remove_file(data.path().join("photos.sqlite-wal")).unwrap();
        fs::create_dir(data.path().join("photo-faces")).unwrap();
        assert_eq!(left(), Ok(()));
        fs::write(data.path().join("photo-faces/x.jpg"), "").unwrap();
        assert!(left().is_err());
    }
}
