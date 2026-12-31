//! Reading photos with `ffmpeg`: what format a file is, and turning it upright,
//! HEIC pictures made of tiles included.
//!
//! The files come from the user or from somebody else, so `ffmpeg` gets them
//! by a format that is told from their first bytes, never guessed by it, and
//! as a file whatever their name says ([`read_from`]).

use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

mod heif;
pub mod metadata;

pub use heif::color_profile;

/// The file extensions, in lower case, of the pictures of these formats.
pub const EXTENSIONS: [&str; 6] = ["jpg", "jpeg", "png", "heic", "heif", "webp"];

/// The picture over a white one of its size.
const ON_WHITE: &str = "format=rgba,split[picture][copy];\
     [copy]lutrgb=r=255:g=255:b=255:a=255[white];[white][picture]overlay=format=auto";

/// The programs that convert pictures.
#[derive(Clone, Copy)]
pub struct Tools<'a> {
    pub ffmpeg: &'a str,
    pub ffprobe: &'a str,
    /// How long one of them may work at a picture.
    pub limit: Duration,
}

/// The programs as they are found on the system.
pub const TOOLS: Tools<'static> = Tools {
    ffmpeg: "ffmpeg",
    ffprobe: "ffprobe",
    limit: Duration::from_secs(60),
};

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

/// Why a program made nothing of a picture.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    /// It cannot be started.
    Start(String),
    /// It was stopped by somebody else, as when memory runs out. That says
    /// nothing of the picture.
    Stopped(String),
    /// It was stopped after [`Tools::limit`].
    TooLong(String),
    /// The picture is none, or not one that can be read.
    Picture(String),
}

impl std::fmt::Display for Failed {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let (Failed::Start(text)
        | Failed::Stopped(text)
        | Failed::TooLong(text)
        | Failed::Picture(text)) = self;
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

/// ffmpeg reading the picture `source`, turned upright and then changed by
/// `filter`, with `on_white` also white where it is clear. The output is for
/// the caller to add.
pub fn upright(
    source: &Path,
    format: Format,
    filter: Option<&str>,
    on_white: bool,
    tools: Tools<'_>,
) -> Result<Command, Failed> {
    upright_while(source, format, filter, on_white, tools, &|| true)
}

/// As [`upright`]; ffprobe, which is asked about HEIC pictures, ends as in
/// [`run_while`].
pub fn upright_while(
    source: &Path,
    format: Format,
    filter: Option<&str>,
    on_white: bool,
    tools: Tools<'_>,
    go_on: &dyn Fn() -> bool,
) -> Result<Command, Failed> {
    let tiles = match format {
        Format::Heif => heif::tile_filters(source, tools, go_on)?,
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

/// Runs ffmpeg or ffprobe and returns what it wrote to its output. After
/// `limit` it is killed.
pub fn run(command: &mut Command, limit: Duration) -> Result<Vec<u8>, Failed> {
    run_while(command, limit, &|| true)
}

/// As [`run`]; it is killed too, as [`Failed::Stopped`], once `go_on` says `false`,
/// which is asked all the time.
pub fn run_while(
    command: &mut Command,
    limit: Duration,
    go_on: &dyn Fn() -> bool,
) -> Result<Vec<u8>, Failed> {
    let name = command.get_program().to_string_lossy().into_owned();
    let stopped = |e: &dyn std::fmt::Display| format!("{name} was stopped: {e}");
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
        let is_wanted = go_on();
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if is_wanted && Instant::now() < until => std::thread::sleep(POLL),
            waited => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(match waited {
                    Err(e) => Failed::Stopped(stopped(&e)),
                    Ok(_) if !is_wanted => Failed::Stopped(stopped(&"it is not wanted any more")),
                    Ok(_) => {
                        let why = format!("it took longer than {} s", limit.as_secs());
                        Failed::TooLong(stopped(&why))
                    }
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
        // It would crash at this picture again.
        None if crashed(status) => Failed::Picture(format!("{name} crashed: {status}")),
        None => Failed::Stopped(stopped(&status)),
    })
}

/// Whether a program ended by a fault of its own, not by somebody's will.
#[cfg(unix)]
fn crashed(status: ExitStatus) -> bool {
    use std::os::unix::process::ExitStatusExt;
    // SIGILL, SIGABRT, SIGFPE, SIGSEGV, and SIGBUS of Linux and of macOS.
    const FAULTS: [i32; 6] = [4, 6, 8, 11, 7, 10];
    status
        .signal()
        .is_some_and(|signal| FAULTS.contains(&signal))
}

#[cfg(not(unix))]
fn crashed(_: ExitStatus) -> bool {
    false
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
mod tests {
    use super::*;

    /// A name is never an option or an address, also where the whole path is
    /// the name.
    #[test]
    fn a_path_is_always_a_file() {
        assert_eq!(input(Path::new("-y.jpg")), "file:-y.jpg");
        assert_eq!(input(Path::new("http://x/y.jpg")), "file:http://x/y.jpg");
    }

    #[cfg(unix)]
    #[test]
    fn it_is_told_who_ended_a_program() {
        let end = |script: &str, limit| {
            let mut shell = Command::new("sh");
            run(shell.args(["-c", script]), Duration::from_millis(limit)).unwrap_err()
        };
        let of_picture = |end| matches!(end, Failed::Picture(_));
        assert!(matches!(end("kill -9 $$", 9000), Failed::Stopped(_)));
        assert!(matches!(end("kill $$", 9000), Failed::Stopped(_)));
        assert!(matches!(end("exec sleep 9", 50), Failed::TooLong(_)));
        assert!(of_picture(end("exit 1", 9000)));
        assert!(of_picture(end("kill -SEGV $$", 9000)));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_ends_when_it_is_not_wanted_any_more() {
        let began = Instant::now();
        let go_on = || began.elapsed() < Duration::from_millis(50);
        let mut sleep = Command::new("sleep");
        let ended = run_while(sleep.arg("9"), Duration::from_secs(9), &go_on);
        assert!(matches!(ended, Err(Failed::Stopped(_))));
        assert!(began.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[test]
    fn asking_for_the_tiles_ends_too() {
        let dir = tempfile::tempdir().unwrap();
        let ffprobe = dir.path().join("ffprobe");
        // Written by a program of its own: a file open for writing cannot be started, and
        // the programs of other tests would inherit it from here for a moment.
        let script = r#"printf '#!/bin/sh\nexec sleep 9\n' > "$1" && chmod 755 "$1""#;
        let mut shell = Command::new("sh");
        let written = shell.args(["-c", script, "sh"]).arg(&ffprobe).status();
        assert!(written.unwrap().success());
        let tools = Tools {
            ffprobe: ffprobe.to_str().unwrap(),
            ..TOOLS
        };
        let tiled = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/heic/tiled.heic");
        let began = Instant::now();
        let go_on = || began.elapsed() < Duration::from_millis(50);
        let ended = upright_while(&tiled, Format::Heif, None, false, tools, &go_on);
        assert!(matches!(ended, Err(Failed::Stopped(_))));
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
