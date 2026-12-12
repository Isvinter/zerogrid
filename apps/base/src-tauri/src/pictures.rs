//! Pictures on their way into a message: made smaller and upright, without
//! what the camera wrote into them, or measured if they go as they are.
//!
//! The files come from the user or from somebody else, so `ffmpeg` gets them
//! by a format that is told from their first bytes, never guessed by it, and
//! as a file whatever their name says ([`input`]).

use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use core_app::{App, AppError, picture_ext};
use uuid::Uuid;

use crate::heif;
use crate::media::{TOOLS, Tools};

/// The folder of the pictures being prepared, beside that of the media.
const WORK_DIR: &str = "picture-work";
/// At most 2048 px on the longer side, never larger than it is.
const SMALLER: &str =
    r"scale=w=min(2048\,iw):h=min(2048\,ih):force_original_aspect_ratio=decrease,setsar=1";
/// The picture over a white one of its size.
const ON_WHITE: &str = "format=rgba,split[picture][copy];\
     [copy]lutrgb=r=255:g=255:b=255:a=255[white];[white][picture]overlay=format=auto";

/// A picture format, as the first bytes of a file tell it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Jpeg,
    Png,
    Webp,
    Heif,
}

impl Format {
    /// `None` if the file is no picture of these formats or cannot be read.
    pub fn of(path: &Path) -> Option<Format> {
        Format::from_head(&head(path)?)
    }

    pub fn from_head(head: &[u8]) -> Option<Format> {
        if head.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpeg)
        } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if head.starts_with(b"RIFF") && head.get(8..12) == Some(b"WEBP") {
            Some(Format::Webp)
        } else if brands(head)?.any(|brand| HEIF_BRANDS.contains(&brand)) {
            Some(Format::Heif)
        } else {
            None
        }
    }

    /// The name ffmpeg has for the reader of the format.
    fn reader(self) -> &'static str {
        match self {
            Format::Jpeg => "jpeg_pipe",
            Format::Png => "png_pipe",
            Format::Webp => "webp_pipe",
            Format::Heif => "mov",
        }
    }
}

/// The kinds of ISO media files that are pictures.
const HEIF_BRANDS: [&[u8]; 10] = [
    b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1", b"avif", b"avis",
];

/// The first bytes of a file; `None` if it cannot be read.
pub fn head(path: &Path) -> Option<Vec<u8>> {
    let mut head = Vec::with_capacity(64);
    let file = File::open(path).ok()?;
    file.take(64).read_to_end(&mut head).ok()?;
    Some(head)
}

/// What an ISO media file says it is, the main one first; `None` for others.
pub fn brands(head: &[u8]) -> Option<impl Iterator<Item = &[u8]>> {
    let size = u32::from_be_bytes(head.get(..4)?.try_into().ok()?);
    if head.get(4..8)? != b"ftyp" {
        return None;
    }
    let end = usize::try_from(size).ok()?.min(head.len());
    // Behind the main brand comes a version.
    let (others, _) = head.get(16..end).unwrap_or_default().as_chunks::<4>();
    let others = others.iter().map(<[u8; 4]>::as_slice);
    Some(std::iter::once(head.get(8..12)?).chain(others))
}

/// A picture ready to be sent.
#[derive(Debug, PartialEq, Eq)]
pub struct Prepared {
    pub path: PathBuf,
    /// As it is shown, upright.
    pub width: u32,
    pub height: u32,
}

/// A folder for one picture being prepared; it goes with this.
pub struct Work(PathBuf);

impl Work {
    pub fn new(app: &App) -> Work {
        Work::beside(&app.media_dir())
    }

    fn beside(media: &Path) -> Work {
        let data = media.parent().unwrap_or(media);
        Work(data.join(WORK_DIR).join(Uuid::now_v7().to_string()))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        // Never made if nothing was converted.
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Removes what a crash left of pictures being prepared; `data` is the
/// folder of the app's data. Only before any is prepared.
pub fn clear_work(data: &Path) {
    let _ = std::fs::remove_dir_all(data.join(WORK_DIR));
}

/// `path` as ffmpeg and ffprobe take a file: with `file:` before it, it is
/// neither an option nor an address, whatever it looks like.
fn input(path: &Path) -> OsString {
    let mut input = OsString::from("file:");
    input.push(path);
    input
}

/// Lets `command`, ffmpeg or ffprobe, read `source` as a picture of `format`
/// and nothing else, no file or address it may name either.
pub fn read_from(command: &mut Command, source: &Path, format: Format) {
    command.args(["-protocol_whitelist", "file", "-f", format.reader(), "-i"]);
    command.arg(input(source));
}

/// Makes the picture `source` ready to be sent. Unless `full`, it becomes an
/// upright JPEG in the folder `work`, at most 2048 px on the longer side,
/// white where it was clear, without what the camera wrote about it, the
/// place above all. With `full` it stays the file it is. `work` is made if
/// needed, and is the caller's to remove, also after an error.
///
/// [`AppError::NotAPicture`] for another kind of file than Base takes as a
/// photo, or one ffmpeg cannot decode. One that is cut off or damaged but
/// still decoded is taken: it becomes what ffmpeg made of it, with `full` it
/// goes as it is. [`AppError::PictureTool`] without ffmpeg,
/// [`AppError::MediaFile`] if the file cannot be read, the result not be
/// written, or a program takes longer than [`Tools::limit`].
pub fn prepare(source: &Path, full: bool, work: &Path) -> Result<Prepared, AppError> {
    prepare_with(source, full, work, TOOLS)
}

fn prepare_with(
    source: &Path,
    full: bool,
    work: &Path,
    tools: Tools<'_>,
) -> Result<Prepared, AppError> {
    let known = picture_ext(source)?.and_then(|_| Format::of(source));
    let format = known.ok_or_else(|| AppError::NotAPicture(source.display().to_string()))?;
    if full {
        let (width, height) = measure(source, format, tools)?;
        return Ok(Prepared {
            path: source.to_owned(),
            width,
            height,
        });
    }
    let mut command = upright(source, format, Some(SMALLER), true, tools)?;
    command.args(["-map_metadata", "-1", "-q:v", "3"]);
    // Written here, not by ffmpeg: so an error in writing is told from a
    // picture that is none.
    command.args(["-c:v", "mjpeg", "-f", "image2pipe", "-"]);
    let picture = run(&mut command, tools.limit)?;
    let path = work.join("picture.jpg");
    std::fs::create_dir_all(work)
        .and_then(|()| std::fs::write(&path, picture))
        .map_err(|e| AppError::MediaFile(format!("{}: {e}", path.display())))?;
    let (width, height) = measure(&path, Format::Jpeg, tools)?;
    Ok(Prepared {
        path,
        width,
        height,
    })
}

/// Why a program made nothing of a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// It cannot be started.
    Start(String),
    /// It was stopped, after [`Tools::limit`] or by somebody else.
    Stopped(String),
    /// The picture is none, or not one that can be read.
    Picture(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Failed::Start(text) | Failed::Stopped(text) | Failed::Picture(text)) = self;
        f.write_str(text)
    }
}

impl From<String> for Failed {
    fn from(text: String) -> Self {
        Failed::Picture(text)
    }
}

impl From<&str> for Failed {
    fn from(text: &str) -> Self {
        Failed::Picture(text.to_owned())
    }
}

impl From<Failed> for AppError {
    fn from(failed: Failed) -> Self {
        match failed {
            Failed::Start(text) => AppError::PictureTool(text),
            Failed::Stopped(text) => AppError::MediaFile(text),
            Failed::Picture(text) => AppError::NotAPicture(text),
        }
    }
}

/// ffmpeg reading the picture `source`, turned upright and then changed by
/// `filter`, with `on_white` also white where it is clear. The output is for
/// the caller to add.
pub fn upright(
    source: &Path,
    format: Format,
    filter: Option<&'static str>,
    on_white: bool,
    tools: Tools<'_>,
) -> Result<Command, Failed> {
    let tiles = match format {
        Format::Heif => heif::tile_filters(source, tools)?,
        _ => None,
    };
    let white = on_white && matches!(format, Format::Png | Format::Webp);
    let filters: Vec<&str> = filter
        .into_iter()
        .chain(white.then_some(ON_WHITE))
        .collect();
    let mut command = Command::new(tools.ffmpeg);
    command.args(["-v", "error"]);
    if let Some(tiles) = tiles {
        // A decoder per tile; each with a thread per processor would take
        // gigabytes. The filters turn the whole picture themselves.
        command.args(["-noautorotate", "-threads", "1"]);
        read_from(&mut command, source, format);
        let chain = [&[tiles.as_str()], &filters[..]].concat().join(",");
        command.args(["-filter_complex", &format!("{chain}[out]")]);
        command.args(["-map", "[out]"]);
    } else {
        // Only of HEIC does ffmpeg know best how it is turned. Of the others
        // it depends on the format and on its version, so EXIF is read here.
        let turn = match format {
            Format::Heif => "null",
            _ => {
                command.arg("-noautorotate");
                turn(source)
            }
        };
        read_from(&mut command, source, format);
        command.args(["-vf", &[&[turn], &filters[..]].concat().join(",")]);
    }
    command.args(["-frames:v", "1"]);
    Ok(command)
}

/// The filter that turns a picture upright as its EXIF data say.
fn turn(source: &Path) -> &'static str {
    let orientation = || {
        let mut file = BufReader::new(File::open(source).ok()?);
        let exif = exif::Reader::new().read_from_container(&mut file).ok()?;
        let field = exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)?;
        field.value.get_uint(0)
    };
    match orientation() {
        Some(2) => "hflip",
        Some(3) => "hflip,vflip",
        Some(4) => "vflip",
        Some(5) => "transpose=cclock_flip",
        Some(6) => "transpose=clock",
        Some(7) => "transpose=clock_flip",
        Some(8) => "transpose=cclock",
        _ => "null",
    }
}

/// Width and height of a picture as it is shown. It is decoded for that, so
/// it is one.
fn measure(source: &Path, format: Format, tools: Tools<'_>) -> Result<(u32, u32), AppError> {
    let mut command = upright(source, format, None, false, tools)?;
    // A checksum of the picture, with its measures before it.
    let output = run(command.args(["-f", "framecrc", "-"]), tools.limit)?;
    let output = String::from_utf8_lossy(&output);
    let size = output.lines().find_map(|line| {
        let (width, height) = line.strip_prefix("#dimensions 0: ")?.split_once('x')?;
        Some((width.trim().parse().ok()?, height.trim().parse().ok()?))
    });
    // The line of the picture itself is missing if there was none to decode.
    let decoded = output.lines().any(|line| line.starts_with("0,"));
    size.filter(|_| decoded)
        .ok_or_else(|| AppError::NotAPicture(source.display().to_string()))
}

/// Runs ffmpeg or ffprobe and returns what it wrote to its output. After
/// `limit` it is killed.
pub fn run(command: &mut Command, limit: Duration) -> Result<Vec<u8>, Failed> {
    let name = command.get_program().to_string_lossy().into_owned();
    let stopped = |e: &dyn std::fmt::Display| Failed::Stopped(format!("{name} was stopped: {e}"));
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| {
            Failed::Start(format!(
                "{name} could not be started ({e}); is it installed?"
            ))
        })?;
    // Read meanwhile: it would wait at a full pipe.
    let (output, errors) = (read_all(child.stdout.take()), read_all(child.stderr.take()));
    let until = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < until => std::thread::sleep(POLL),
            waited => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match waited {
                    Err(e) => stopped(&e),
                    Ok(_) => stopped(&format!("it took longer than {} s", limit.as_secs())),
                });
            }
        }
    };
    let output = output.join().unwrap_or_default();
    if status.success() {
        return Ok(output);
    }
    let errors = errors.join().unwrap_or_default();
    let text = String::from_utf8_lossy(&errors);
    Err(match status.code() {
        Some(_) => Failed::Picture(format!("{name} failed: {}", text.trim())),
        // Killed, as when memory runs out.
        None => stopped(&status),
    })
}

/// How often [`run`] looks whether the program has ended.
const POLL: Duration = Duration::from_millis(5);

/// Reads a pipe to its end on a thread of its own.
fn read_all(pipe: Option<impl Read + Send + 'static>) -> JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut bytes = Vec::new();
        if let Some(mut pipe) = pipe {
            let _ = pipe.read_to_end(&mut bytes);
        }
        bytes
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::media::ffmpeg_available;
    use crate::media::tests::{corners, jpeg_size};

    /// A folder of its own for a test, removed at its end.
    pub(crate) struct Folder(PathBuf);

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    impl Folder {
        pub(crate) fn new(name: &str) -> Folder {
            let name = format!("base-pictures-{}-{name}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }

        fn work(&self) -> PathBuf {
            self.0.join("work")
        }

        /// A picture: red, blue above green, yellow.
        fn drawn(&self, name: &str, width: u32, height: u32) -> PathBuf {
            let (w, h) = (width / 2, height / 2);
            let boxes = format!(
                "color=red:size={width}x{height},format=rgb24,\
                 drawbox={w}:0:{w}:{h}:blue:fill,drawbox=0:{h}:{w}:{h}:green:fill,\
                 drawbox={w}:{h}:{w}:{h}:yellow:fill"
            );
            self.made(name, &boxes)
        }

        fn made(&self, name: &str, filters: &str) -> PathBuf {
            let path = self.0.join(name);
            // For WebP it would otherwise write an animation of one picture.
            let encoder: &[&str] = match name.ends_with(".webp") {
                true => &["-c:v", "libwebp"],
                false => &[],
            };
            let made = Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", filters])
                .args(["-frames:v", "1", "-q:v", "2"])
                .args(encoder)
                .arg(&path)
                .status()
                .unwrap();
            assert!(made.success());
            path
        }
    }

    const UPRIGHT: [&str; 4] = ["red", "blue", "green", "yellow"];

    /// EXIF data as a camera writes it: the orientation and a place.
    fn exif(orientation: u16) -> Vec<u8> {
        let mut tiff = b"MM\0*\0\0\0\x08".to_vec();
        let entry = |tag: u16, kind: u16, count: u32, value: [u8; 4]| {
            let mut bytes = Vec::new();
            bytes.extend(tag.to_be_bytes());
            bytes.extend(kind.to_be_bytes());
            bytes.extend(count.to_be_bytes());
            bytes.extend(value);
            bytes
        };
        let [high, low] = orientation.to_be_bytes();
        let entries = [
            entry(0x0112, 3, 1, [high, low, 0, 0]),
            entry(0x8825, 4, 1, 38_u32.to_be_bytes()),
        ];
        let place = [
            entry(1, 2, 2, *b"N\0\0\0"),
            entry(2, 5, 3, 92_u32.to_be_bytes()),
            entry(3, 2, 2, *b"E\0\0\0"),
            entry(4, 5, 3, 116_u32.to_be_bytes()),
        ];
        for list in [&entries[..], &place[..]] {
            tiff.extend(u16::try_from(list.len()).unwrap().to_be_bytes());
            tiff.extend(list.concat());
            tiff.extend([0; 4]);
        }
        for value in [47_u32, 1, 30, 1, 0, 1, 11, 1, 15, 1, 0, 1] {
            tiff.extend(value.to_be_bytes());
        }
        tiff
    }

    /// The JPEG at `path` with EXIF data.
    fn with_exif(path: &Path, orientation: u16) {
        let jpeg = std::fs::read(path).unwrap();
        let body = [b"Exif\0\0", exif(orientation).as_slice()].concat();
        let length = u16::try_from(body.len() + 2).unwrap().to_be_bytes();
        let bytes = [&jpeg[..2], &[0xFF, 0xE1], &length, &body, &jpeg[2..]].concat();
        std::fs::write(path, bytes).unwrap();
    }

    fn read_exif(path: &Path) -> Option<exif::Exif> {
        let mut file = BufReader::new(File::open(path).unwrap());
        exif::Reader::new().read_from_container(&mut file).ok()
    }

    /// Size and corners of a prepared JPEG, which must be as it says.
    fn look(prepared: &Prepared, folder: &Folder) -> ((u32, u32), [&'static str; 4]) {
        let bytes = std::fs::read(&prepared.path).unwrap();
        let (width, height) = jpeg_size(&bytes);
        let size = (u32::from(width), u32::from(height));
        assert_eq!(size, (prepared.width, prepared.height));
        (size, corners(&bytes, &folder.0))
    }

    macro_rules! needs_ffmpeg {
        () => {
            if !ffmpeg_available() {
                eprintln!("skipped: ffmpeg is not installed");
                return;
            }
        };
    }

    #[test]
    fn scales_down_and_never_up() {
        needs_ffmpeg!();
        let folder = Folder::new("scales");
        for (name, size, expected) in [
            ("large.jpg", (4000, 3000), (2048, 1536)),
            ("tall.jpg", (1000, 4096), (500, 2048)),
            ("small.jpg", (800, 600), (800, 600)),
            ("odd.png", (301, 201), (301, 201)),
        ] {
            let source = folder.drawn(name, size.0, size.1);
            let made = prepare(&source, false, &folder.work()).unwrap();
            assert!(made.path.starts_with(folder.work()), "{name}");
            let (size, corners) = look(&made, &folder);
            assert_eq!((size, corners), (expected, UPRIGHT), "{name}");
        }
    }

    #[test]
    fn turns_upright() {
        needs_ffmpeg!();
        let folder = Folder::new("turns");
        // What EXIF's values 1 to 8 mean for the corners.
        let turned = [
            ["red", "blue", "green", "yellow"],
            ["blue", "red", "yellow", "green"],
            ["yellow", "green", "blue", "red"],
            ["green", "yellow", "red", "blue"],
            ["red", "green", "blue", "yellow"],
            ["green", "red", "yellow", "blue"],
            ["yellow", "blue", "green", "red"],
            ["blue", "yellow", "red", "green"],
        ];
        for (value, colours) in (1..).zip(turned) {
            let source = folder.drawn("turned.jpg", 400, 300);
            with_exif(&source, value);
            let size = if value < 5 { (400, 300) } else { (300, 400) };
            let made = prepare(&source, false, &folder.work()).unwrap();
            assert_eq!(look(&made, &folder), (size, colours), "{value}");
            assert!(read_exif(&made.path).is_none(), "{value}");
            // As it is, it is turned when shown: so are its measures.
            let full = prepare(&source, true, &folder.work()).unwrap();
            assert_eq!((full.width, full.height), size, "{value}");
        }
        // A large one: the turned picture is the one that is made smaller.
        let source = folder.drawn("large.jpg", 4000, 3000);
        with_exif(&source, 6);
        let made = prepare(&source, false, &folder.work()).unwrap();
        assert_eq!(look(&made, &folder), ((1536, 2048), turned[5]));
    }

    /// 400 x 300 as stored, to be turned clockwise when shown.
    pub(crate) fn turned_webp(folder: &Folder) -> PathBuf {
        let source = folder.drawn("turned.webp", 400, 300);
        let mut bytes = std::fs::read(&source).unwrap();
        let exif = exif(6);
        bytes.extend(b"EXIF");
        bytes.extend(u32::try_from(exif.len()).unwrap().to_le_bytes());
        bytes.extend(exif);
        let size = u32::try_from(bytes.len() - 8).unwrap().to_le_bytes();
        bytes[4..8].copy_from_slice(&size);
        std::fs::write(&source, bytes).unwrap();
        source
    }

    /// Clear but for the red top left quarter; black beneath what is clear.
    pub(crate) fn clear(folder: &Folder, name: &str) -> PathBuf {
        let filters = "color=black@0:size=400x300,format=rgba,\
                       drawbox=0:0:200:150:red@1:fill:replace=1";
        folder.made(name, filters)
    }

    /// ffmpeg itself does not turn these.
    #[test]
    fn turns_webp_upright() {
        needs_ffmpeg!();
        let folder = Folder::new("webp");
        let made = prepare(&turned_webp(&folder), false, &folder.work()).unwrap();
        let colours = ["green", "red", "yellow", "blue"];
        assert_eq!(look(&made, &folder), ((300, 400), colours));
    }

    #[test]
    fn heic_becomes_a_whole_upright_jpeg() {
        needs_ffmpeg!();
        let folder = Folder::new("heic");
        let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/heic");
        let portrait = ((100, 144), ["green", "red", "yellow", "blue"]);
        for (name, expected) in [
            ("tiled", ((144, 100), UPRIGHT)),
            // With the orientation in its EXIF data too, as iPhones do.
            ("tiled-rotated", portrait),
            ("single-rotated", portrait),
        ] {
            let source = fixtures.join(name).with_extension("heic");
            let made = prepare(&source, false, &folder.work()).unwrap();
            assert_eq!(look(&made, &folder), expected, "{name}");
            assert!(read_exif(&made.path).is_none(), "{name}");
            let full = prepare(&source, true, &folder.work()).unwrap();
            assert_eq!((full.width, full.height), expected.0, "{name}");
        }
        for name in ["broken-tile-missing", "broken-too-large"] {
            let source = fixtures.join(name).with_extension("heic");
            let error = prepare(&source, false, &folder.work()).unwrap_err();
            assert_eq!(error.code(), "not_a_picture", "{name}");
        }
    }

    #[test]
    fn drops_the_place() {
        needs_ffmpeg!();
        let folder = Folder::new("place");
        let source = folder.drawn("place.jpg", 400, 300);
        with_exif(&source, 1);
        let place = |path: &Path| {
            let exif = read_exif(path)?;
            exif.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY)?;
            Some(())
        };
        assert!(place(&source).is_some());
        let made = prepare(&source, false, &folder.work()).unwrap();
        assert!(place(&made.path).is_none());
        let bytes = std::fs::read(&made.path).unwrap();
        assert!(!bytes.windows(4).any(|w| w == b"Exif"));
    }

    #[test]
    fn full_is_byte_identical() {
        needs_ffmpeg!();
        let folder = Folder::new("full");
        let source = folder.drawn("full.png", 3000, 100);
        let before = std::fs::read(&source).unwrap();
        let made = prepare(&source, true, &folder.work()).unwrap();
        assert_eq!((made.width, made.height), (3000, 100));
        assert_eq!(made.path.extension().unwrap(), "png");
        assert_eq!(std::fs::read(&made.path).unwrap(), before);
    }

    #[test]
    fn a_text_file_is_no_picture() {
        let folder = Folder::new("text");
        let write = |name: &str, bytes: &[u8]| {
            let path = folder.0.join(name);
            std::fs::write(&path, bytes).unwrap();
            path
        };
        let voice = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures/tours/src/voice.m4a"),
        );
        let mut files = vec![
            write("text.jpg", b"this is not a picture at all"),
            write("empty.png", b""),
            write("notes.txt", b"hello"),
            write("drawing.svg", b"<svg xmlns='http://www.w3.org/2000/svg'/>"),
            // Sound in the same kind of file as HEIC.
            write("voice.heic", &voice.unwrap()),
        ];
        if ffmpeg_available() {
            // Begins like one only.
            files.push(write("cut.jpg", b"\xFF\xD8\xFF\xE0 and then nothing"));
            files.push(write("cut.png", b"\x89PNG\r\n\x1a\n and then nothing"));
        }
        for file in files {
            for full in [false, true] {
                let error = prepare(&file, full, &folder.work()).unwrap_err();
                assert_eq!(error.code(), "not_a_picture", "{}", file.display());
            }
        }
        let gone = prepare(&folder.0.join("gone.jpg"), false, &folder.work()).unwrap_err();
        assert_eq!(gone.code(), "media_file");
    }

    #[test]
    fn transparency_becomes_white() {
        needs_ffmpeg!();
        let folder = Folder::new("white");
        for name in ["clear.png", "clear.webp"] {
            let source = clear(&folder, name);
            let made = prepare(&source, false, &folder.work()).unwrap();
            let (size, colours) = look(&made, &folder);
            assert_eq!(size, (400, 300), "{name}");
            assert_eq!(colours, ["red", "white", "white", "white"], "{name}");
        }
    }

    /// A name is never an option, a pattern or an address for ffmpeg.
    #[test]
    fn odd_names_are_only_names() {
        needs_ffmpeg!();
        let folder = Folder::new("names");
        let picture = std::fs::read(folder.drawn("plain.jpg", 400, 300)).unwrap();
        let dir = folder.0.join("http:");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["-y.jpg", "a%03d.jpg", "concat:x|y.jpg", "a b'\"$(id);ü.jpg"] {
            let path = dir.join(name);
            std::fs::write(&path, &picture).unwrap();
            let made = prepare(&path, false, &folder.work()).unwrap();
            assert_eq!(look(&made, &folder), ((400, 300), UPRIGHT), "{name}");
        }
        // Also where the whole path is the name.
        assert_eq!(input(Path::new("-y.jpg")), "file:-y.jpg");
        assert_eq!(input(Path::new("http://x/y.jpg")), "file:http://x/y.jpg");
    }

    #[test]
    fn without_ffmpeg_it_says_so() {
        let folder = Folder::new("no-ffmpeg");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures");
        let tools = Tools {
            ffmpeg: "no-such-ffmpeg-binary",
            ffprobe: "no-such-ffprobe-binary",
            ..TOOLS
        };
        for name in ["tours/src/a.jpg", "heic/tiled.heic"] {
            for full in [false, true] {
                let error = prepare_with(&source.join(name), full, &folder.work(), tools);
                assert_eq!(error.unwrap_err().code(), "picture_tool", "{name}");
            }
        }
    }

    pub(crate) const STUCK: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/stuck-ffmpeg.sh"
    );

    #[test]
    fn what_never_ends_is_stopped() {
        let folder = Folder::new("stuck");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../fixtures");
        let tools = Tools {
            ffmpeg: STUCK,
            ffprobe: STUCK,
            limit: Duration::from_millis(300),
        };
        let began = Instant::now();
        // The second one gets stuck at ffprobe.
        for name in ["tours/src/a.jpg", "heic/tiled.heic"] {
            for full in [false, true] {
                let made = prepare_with(&source.join(name), full, &folder.work(), tools);
                assert_eq!(made.unwrap_err().code(), "media_file", "{name}");
            }
        }
        assert!(began.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_picture_that_cannot_be_written_is_still_a_picture() {
        needs_ffmpeg!();
        let folder = Folder::new("unwritable");
        let source = folder.drawn("good.jpg", 400, 300);
        // In the way of the prepared picture.
        std::fs::create_dir_all(folder.work().join("picture.jpg")).unwrap();
        let error = prepare(&source, false, &folder.work()).unwrap_err();
        assert_eq!(error.code(), "media_file");
    }

    #[test]
    fn the_work_folder_goes_at_the_end() {
        let folder = Folder::new("work");
        let app = folder.0.join("media");
        let work = Work::beside(&app);
        assert_ne!(work.path(), Work::beside(&app).path());
        std::fs::create_dir_all(work.path()).unwrap();
        std::fs::write(work.path().join("picture.jpg"), b"half").unwrap();
        let path = work.path().to_owned();
        drop(work);
        assert!(!path.exists());
        // What a crash left goes at the next start.
        std::fs::create_dir_all(&path).unwrap();
        clear_work(&folder.0);
        assert!(!folder.0.join(WORK_DIR).exists());
    }
}
