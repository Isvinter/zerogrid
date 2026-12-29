#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod again;
mod away;
mod files;
mod previews;
mod unreadable;

use std::ffi::OsStr;
use std::fs::{self, File, Permissions};
use std::io::Cursor;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use tempfile::TempDir;

use super::*;
use crate::{FolderState, Label, LeftOut, LibraryPhoto};

/// The programs of a computer without them.
const NONE: Tools<'static> = Tools {
    ffmpeg: "no-such-ffmpeg-binary",
    ffprobe: "no-such-ffprobe-binary",
    ..TOOLS
};
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

/// How the names of files begin whose reading fails as on a bad sector.
const BAD: &str = "bad sector ";
/// Beside this file every reading fails so.
const FAILED_DISK: &str = ".failed-disk";

/// Whether opening the file is to fail with an I/O error.
pub(super) fn is_faulty(file: &Path) -> bool {
    file.file_name()
        .is_some_and(|name| name.as_bytes().starts_with(BAD.as_bytes()))
        || file.with_file_name(FAILED_DISK).exists()
}

/// A folder `fotos` in the library, beside the data.
struct Fixture {
    dir: TempDir,
    library: Library,
    folder: Uuid,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        for name in ["data", "fotos"] {
            fs::create_dir(dir.path().join(name)).unwrap();
        }
        let library = Library::open(&dir.path().join("data")).unwrap();
        let folder = library.add_folder(None, &dir.path().join("fotos")).unwrap();
        Fixture {
            dir,
            library,
            folder,
        }
    }

    fn at(&self, name: impl AsRef<Path>) -> PathBuf {
        match name.as_ref() {
            // Joined, it would end with a slash and mean what a link points at.
            name if name.as_os_str().is_empty() => self.dir.path().join("fotos"),
            name => self.dir.path().join("fotos").join(name),
        }
    }

    /// Writes a drawn photo whose content differs by `content`.
    fn draw(&self, name: impl AsRef<Path>, content: &str) {
        write(&self.at(name), &drawn(content));
    }

    /// Reads without ffmpeg; the end, and how many files were read.
    fn read(&self) -> (ReadEnd, usize) {
        self.read_with(NONE, &|_| {})
    }

    fn read_with(
        &self,
        tools: Tools<'_>,
        tell: &(dyn Fn(ReadProgress) + Sync),
    ) -> (ReadEnd, usize) {
        self.read_so(tools, false, tell)
    }

    /// As "Neu einlesen" by hand.
    fn read_anew(&self) -> (ReadEnd, usize) {
        self.read_so(NONE, true, &|_| {})
    }

    fn read_so(
        &self,
        tools: Tools<'_>,
        anew: bool,
        tell: &(dyn Fn(ReadProgress) + Sync),
    ) -> (ReadEnd, usize) {
        let last = Mutex::new(0);
        let stop = AtomicBool::new(false);
        let job = Job {
            skip: &[self.dir.path().join("data")],
            stop: &stop,
            tell: &|progress| {
                *last.lock().unwrap() = progress.done;
                tell(progress);
            },
            tools,
            anew,
        };
        let end = self.library.read_with(None, self.folder, &job).unwrap();
        (end, last.into_inner().unwrap())
    }

    fn photos(&self) -> Vec<LibraryPhoto> {
        self.library.photos(None).unwrap()
    }

    fn state(&self) -> crate::Folder {
        self.library.folders(None).unwrap().remove(0)
    }

    /// The photo with this drawn content.
    fn photo(&self, content: &str) -> Option<LibraryPhoto> {
        let print: [u8; 32] = Sha256::digest(drawn(content)).into();
        self.photos().into_iter().find(|photo| photo.print == print)
    }

    fn label(&self, content: &str) {
        let label = Label {
            kind: "landscape".into(),
            people: 0,
            words: Vec::new(),
            sentence: content.into(),
            model: "drawn".into(),
            version: 1,
            made_at_ms: 1,
        };
        let photo = self.photo(content).unwrap().id;
        assert!(self.library.set_label(None, photo, &label).unwrap());
    }

    fn sentence(&self, content: &str) -> Option<String> {
        Some(self.photo(content)?.label?.sentence)
    }
}

/// What stands behind the picture is part of the content, but not of the picture.
fn drawn(content: &str) -> Vec<u8> {
    let mut bytes = fs::read(Path::new(FIXTURES).join("tours/src/a.jpg")).unwrap();
    bytes.extend(content.as_bytes());
    bytes
}

fn write(path: &Path, bytes: &[u8]) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, bytes).unwrap();
}

fn age(path: &Path, seconds: u64) {
    let file = File::options().write(true).open(path).unwrap();
    file.set_modified(UNIX_EPOCH + Duration::from_secs(seconds))
        .unwrap();
}

/// Whether a test that needs ffmpeg can run here.
fn has_ffmpeg() -> bool {
    let there = Command::new("ffmpeg").arg("-version").output().is_ok();
    if !there {
        eprintln!("skipped: ffmpeg is not installed");
    }
    there
}

/// Takes the rights from a file or folder; `false` for a user who needs none.
fn close(path: &Path) -> bool {
    fs::set_permissions(path, Permissions::from_mode(0o000)).unwrap();
    let closed = File::open(path).is_err();
    if !closed {
        eprintln!("skipped: this user may read everything");
        open(path);
    }
    closed
}

fn open(path: &Path) {
    fs::set_permissions(path, Permissions::from_mode(0o755)).unwrap();
}

fn files_below(dir: &Path) -> usize {
    let Ok(entries) = fs::read_dir(dir) else {
        return 0;
    };
    let count = |path: PathBuf| match path.is_dir() {
        true => files_below(&path),
        false => 1,
    };
    entries.map(|entry| count(entry.unwrap().path())).sum()
}

/// Paths, kind, content, time of change and rights of everything in a folder.
fn snapshot(dir: &Path) -> Vec<(PathBuf, Option<Vec<u8>>, SystemTime, u32)> {
    let mut all = Vec::new();
    let meta = fs::symlink_metadata(dir).unwrap();
    let bytes = meta.is_file().then(|| fs::read(dir).unwrap());
    all.push((dir.to_owned(), bytes, meta.modified().unwrap(), meta.mode()));
    if meta.is_dir() {
        for entry in fs::read_dir(dir).unwrap() {
            all.extend(snapshot(&entry.unwrap().path()));
        }
    }
    all.sort();
    all
}

/// A JPEG without a picture, taken at a time and a place.
fn with_exif() -> Vec<u8> {
    let field = |tag, value| Field {
        tag,
        ifd_num: In::PRIMARY,
        value,
    };
    let text = |tag, text: &str| field(tag, Value::Ascii(vec![text.as_bytes().to_vec()]));
    let degrees = |tag, n| {
        let part = |num| Rational { num, denom: 1 };
        field(tag, Value::Rational(vec![part(n), part(30), part(0)]))
    };
    let fields = [
        text(Tag::DateTimeOriginal, "2013:07:13 23:20:00"),
        text(Tag::OffsetTimeOriginal, "-03:00"),
        text(Tag::GPSLatitudeRef, "N"),
        degrees(Tag::GPSLatitude, 47),
        text(Tag::GPSLongitudeRef, "E"),
        degrees(Tag::GPSLongitude, 11),
    ];
    let mut bytes = b"\xFF\xD8".to_vec();
    bytes.extend(segment(&fields));
    bytes.extend(b"\xFF\xD9");
    bytes
}

/// The part of a JPEG with these EXIF data.
fn segment(fields: &[Field]) -> Vec<u8> {
    let mut writer = Writer::new();
    fields.iter().for_each(|field| writer.push_field(field));
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).unwrap();
    let tiff = tiff.into_inner();
    let mut bytes = vec![0xFF, 0xE1];
    bytes.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
    bytes.extend(b"Exif\0\0");
    bytes.extend(tiff);
    bytes
}
