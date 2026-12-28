#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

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

macro_rules! needs_ffmpeg {
    () => {
        if Command::new("ffmpeg").arg("-version").output().is_err() {
            eprintln!("skipped: ffmpeg is not installed");
            return;
        }
    };
}

#[test]
fn reading_again_reads_only_what_is_new() {
    let f = Fixture::new();
    for n in 0..60 {
        f.draw(format!("{n}.jpg"), &n.to_string());
    }
    assert_eq!(f.read(), (ReadEnd::Done, 60));
    assert_eq!(f.photos().len(), 60);
    let folder = f.state();
    assert_eq!((folder.photos, folder.state), (60, FolderState::Ready));
    assert!(folder.read_at_ms.unwrap() > 1_700_000_000_000);
    assert_eq!(folder.left_out, LeftOut::default());
    assert_eq!(f.read(), (ReadEnd::Done, 0));

    f.draw("sub/new.jpg", "new");
    f.draw("1.jpg", "changed");
    assert_eq!(f.read(), (ReadEnd::Done, 2));
    assert_eq!(f.photos().len(), 61);
    assert_eq!(f.state().missing, 1);
}

#[test]
fn a_renamed_file_keeps_its_photo_and_label() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    f.read();
    let id = f.photo("a").unwrap().id;
    f.label("a");
    f.label("b");
    fs::create_dir(f.at("sub")).unwrap();
    fs::rename(f.at("a.jpg"), f.at("sub/c.jpg")).unwrap();
    // This one gives its place to another.
    fs::rename(f.at("b.jpg"), f.at("d.jpg")).unwrap();
    f.draw("b.jpg", "e");
    assert_eq!(f.read(), (ReadEnd::Done, 3));
    assert_eq!(f.state().missing, 0);
    assert_eq!(f.library.tidy(None).unwrap(), 0);
    assert_eq!(f.photo("a").unwrap().id, id);
    assert_eq!(f.sentence("a").unwrap(), "a");
    assert_eq!(f.sentence("b").unwrap(), "b");
    assert_eq!(f.library.file(None, id).unwrap(), Some(f.at("sub/c.jpg")));
}

#[test]
fn a_file_that_is_back_is_there_again() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    f.read();
    fs::rename(f.at("a.jpg"), f.dir.path().join("a.jpg")).unwrap();
    f.read();
    assert_eq!((f.photos().len(), f.state().missing), (1, 1));
    // With the same size and time as before.
    fs::rename(f.dir.path().join("a.jpg"), f.at("a.jpg")).unwrap();
    f.read();
    assert_eq!((f.photos().len(), f.state().missing), (2, 0));
}

#[test]
fn an_empty_or_missing_folder_is_away_and_loses_nothing() {
    let f = Fixture::new();
    // Never had any: that is no reason to be away.
    assert_eq!(f.read().0, ReadEnd::Done);
    f.draw("a.jpg", "a");
    f.draw("sub/b.jpg", "b");
    f.read();
    f.label("a");
    let away = f.dir.path().join("elsewhere");
    fs::rename(f.at(""), &away).unwrap();
    let check = || {
        assert_eq!(f.read(), (ReadEnd::Away, 0));
        let folder = f.state();
        assert_eq!((folder.state, folder.photos), (FolderState::Away, 2));
        assert_eq!((folder.missing, f.photos().len()), (0, 2));
        assert_eq!(f.library.tidy(None).unwrap(), 0);
    };
    check();
    // The mount point, empty or with something else than photos.
    fs::create_dir(f.at("")).unwrap();
    check();
    write(&f.at("notes.txt"), b"hello");
    check();
    fs::remove_dir_all(f.at("")).unwrap();
    fs::rename(&away, f.at("")).unwrap();
    assert_eq!(f.read(), (ReadEnd::Done, 0));
    assert_eq!(f.state().state, FolderState::Ready);
    assert_eq!(f.sentence("a").unwrap(), "a");
}

#[test]
fn a_folder_that_goes_while_it_is_read_loses_nothing() {
    for empty_mount_point in [false, true] {
        let f = Fixture::new();
        f.draw("old.jpg", "old");
        f.read();
        for n in 0..200 {
            f.draw(format!("{n}.jpg"), &n.to_string());
        }
        let away = f.dir.path().join("elsewhere");
        let (end, done) = f.read_with(NONE, &|progress| {
            if progress.done == 1 {
                fs::rename(f.at(""), &away).unwrap();
                if empty_mount_point {
                    // As a link, so that it is another folder also on this disk.
                    let other = f.dir.path().join("other");
                    fs::create_dir(&other).unwrap();
                    symlink(&other, f.at("")).unwrap();
                }
            }
        });
        assert_eq!(end, ReadEnd::Away);
        assert!(done < 200);
        let folder = f.state();
        assert_eq!((folder.state, folder.missing), (FolderState::Away, 0));
        assert!(f.photo("old").is_some());
    }
}

#[test]
fn a_folder_that_goes_after_the_last_file_is_away() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    let away = f.dir.path().join("elsewhere");
    let (end, done) = f.read_with(NONE, &|progress| {
        if progress.done == progress.total {
            fs::rename(f.at(""), &away).unwrap();
        }
    });
    assert_eq!((end, done), (ReadEnd::Away, 1));
    assert_eq!((f.state().state, f.photos().len()), (FolderState::Away, 1));
}

#[test]
fn the_end_of_a_jpeg_is_that_of_the_photo() {
    let f = Fixture::new();
    // A segment with a whole small picture, then the photo with a mark to start again at.
    let mut bytes = b"\xFF\xD8\xFF\xE1\0\x08\xFF\xD8\xFF\xD9ab".to_vec();
    bytes.extend(b"\xFF\xDA\0\x02data\xFF\0data\xFF\xD0data");
    write(&f.at("a.jpg"), &bytes);
    assert_eq!(f.read(), (ReadEnd::Done, 1));
    assert_eq!(f.state().left_out.unreadable, 1);
    bytes.extend(b"\xFF\xD9 and more");
    write(&f.at("a.jpg"), &bytes);
    f.read();
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (1, 0));
}

#[test]
fn a_subfolder_that_cannot_be_read_loses_nothing() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("gone.jpg", "gone");
    f.draw("closed/b.jpg", "b");
    f.draw("closed/deep/c.jpg", "c");
    f.read();
    let allow = |mode| fs::set_permissions(f.at("closed"), Permissions::from_mode(mode)).unwrap();
    // Moved into the folder that cannot be read; its place has another photo.
    f.label("a");
    fs::rename(f.at("a.jpg"), f.at("closed/a.jpg")).unwrap();
    f.draw("a.jpg", "other");
    fs::remove_file(f.at("gone.jpg")).unwrap();
    allow(0o000);
    if fs::read_dir(f.at("closed")).is_ok() {
        eprintln!("skipped: this user may read everything");
        return allow(0o755);
    }
    let end = f.read().0;
    let folder = f.state();
    let tidied = f.library.tidy(None).unwrap();
    allow(0o755);
    assert_eq!(end, ReadEnd::Done);
    assert_eq!((folder.missing, folder.left_out.unreadable), (1, 1));
    assert_eq!(tidied, 1);
    assert!(f.photo("b").is_some() && f.photo("c").is_some());
    assert_eq!(f.read(), (ReadEnd::Done, 1));
    assert_eq!(f.sentence("a").unwrap(), "a");
    assert_eq!(f.state().missing, 0);
}

#[test]
fn replaced_content_is_missing_after_everything_was_read() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.read();
    f.draw("a.jpg", "other");
    let half = drawn("");
    write(&f.at("half.jpg"), &half[..half.len() / 2]);
    f.read();
    assert_eq!((f.state().missing, f.library.tidy(None).unwrap()), (0, 0));
    fs::remove_file(f.at("half.jpg")).unwrap();
    f.read();
    assert_eq!((f.state().missing, f.library.tidy(None).unwrap()), (1, 1));
}

#[test]
fn a_stopped_reading_goes_on_where_it_was() {
    let f = Fixture::new();
    f.draw("old.jpg", "old");
    f.read();
    fs::remove_file(f.at("old.jpg")).unwrap();
    for n in 0..120 {
        f.draw(format!("{n}.jpg"), &n.to_string());
    }
    let stop = AtomicBool::new(false);
    let job = Job {
        skip: &[],
        stop: &stop,
        tell: &|progress| {
            if progress.done == 60 {
                stop.store(true, Ordering::Relaxed);
            }
        },
        tools: NONE,
    };
    let end = f.library.read_with(None, f.folder, &job).unwrap();
    assert_eq!(end, ReadEnd::Stopped);
    let read = f.photos().len() - 1;
    assert!((60..120).contains(&read), "{read}");
    // Nothing is missing before the end.
    assert_eq!(f.state().missing, 0);
    assert_eq!(f.read(), (ReadEnd::Done, 120 - read));
    assert_eq!((f.photos().len(), f.state().missing), (120, 1));
    // Stopped before it began.
    assert_eq!(
        f.library.read_with(None, f.folder, &job).unwrap(),
        ReadEnd::Stopped
    );
}

#[test]
fn the_newest_files_come_first() {
    let f = Fixture::new();
    // In no order that a disk may have by itself.
    for made in 0..100u64 {
        let n = made * 37 % 100;
        let name = format!("{n}.jpg");
        f.draw(&name, &n.to_string());
        age(&f.at(&name), 1_000_000 + n);
    }
    let stop = AtomicBool::new(false);
    let job = Job {
        skip: &[],
        stop: &stop,
        tell: &|progress| stop.store(progress.done >= 20, Ordering::Relaxed),
        tools: NONE,
    };
    f.library.read_with(None, f.folder, &job).unwrap();
    assert!(f.photo("99").is_some() && f.photo("90").is_some());
    assert!(f.photo("0").is_none() && f.photo("10").is_none());
}

#[test]
fn a_half_file_is_tried_again() {
    let f = Fixture::new();
    let whole = drawn("");
    let heic = fs::read(Path::new(FIXTURES).join("heic/tiled.heic")).unwrap();
    // One picture of one pixel, drawn by hand.
    let png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0\x3a\x7e\x9b\x55\
        \0\0\0\0IEND\xae\x42\x60\x82";
    let webp = b"RIFF\x08\0\0\0WEBPVP8 ";
    let files: [(&str, &[u8]); 4] = [
        ("a.jpg", &whole),
        ("b.heic", &heic),
        ("c.png", png),
        ("d.webp", webp),
    ];
    for (name, bytes) in files {
        write(&f.at(name), &bytes[..bytes.len() - 5]);
    }
    write(&f.at("empty.jpg"), b"");
    write(&f.at("text.jpg"), b"no picture at all");
    assert_eq!(f.read(), (ReadEnd::Done, 6));
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (0, 6));
    for (name, bytes) in files {
        write(&f.at(name), bytes);
    }
    assert_eq!(f.read(), (ReadEnd::Done, 6));
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (4, 2));
}

#[test]
fn a_known_file_that_is_half_there_is_not_missing() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    write(&f.at("c"), &drawn("c"));
    f.read();
    assert_eq!(f.photos().len(), 3);
    let half = drawn("a");
    write(&f.at("a.jpg"), &half[..half.len() / 2]);
    write(&f.at("c"), b"");
    f.read();
    assert_eq!((f.state().missing, f.state().left_out.unreadable), (0, 2));
}

#[test]
fn a_file_that_changes_while_it_is_read_is_tried_again() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    let tools = Tools {
        ffmpeg: concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/changing-ffmpeg.sh"
        ),
        ..NONE
    };
    assert_eq!(f.read_with(tools, &|_| {}), (ReadEnd::Done, 1));
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (0, 1));
    // No preview is left of what it was.
    let previews = f.dir.path().join("data/photo-previews");
    assert_eq!(files_below(&previews), 0);
    assert_eq!(f.read(), (ReadEnd::Done, 1));
    assert!(f.photo("ax").is_some());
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

#[test]
fn names_of_any_bytes_can_be_read() {
    needs_ffmpeg!();
    let f = Fixture::new();
    let long = format!("{}.jpg", "ü".repeat(125) + "x");
    assert_eq!(long.len(), 255);
    let mut names: Vec<&[u8]> = vec![
        "Gru\u{308}ße.jpg".as_bytes(),
        "Grüße.jpg".as_bytes(),
        b"two\nlines.jpg",
        b"-y %03d 'a' \"b\".jpg",
        long.as_bytes(),
    ];
    // macOS takes no other names.
    if cfg!(target_os = "linux") {
        names.push(b"gr\xfc\xdfe.jpg");
    }
    let deep = PathBuf::from_iter(["ein sehr langer Ordnername, wie ihn manche haben"; 20]);
    for (n, name) in names.iter().enumerate() {
        f.draw(deep.join(OsStr::from_bytes(name)), &n.to_string());
    }
    assert_eq!(f.read_with(TOOLS, &|_| {}), (ReadEnd::Done, names.len()));
    for (n, name) in names.iter().enumerate() {
        let photo = f.photo(&n.to_string()).unwrap();
        let file = f.library.file(None, photo.id).unwrap().unwrap();
        assert_eq!(file, f.at(deep.join(OsStr::from_bytes(name))));
        assert!(f.library.preview(&photo.print).exists());
    }
    assert_eq!(f.read().1, 0);
}

#[test]
fn links_are_not_followed() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("sub/b.jpg", "b");
    write(&f.dir.path().join("outside/c.jpg"), &drawn("c"));
    symlink(f.at(""), f.at("sub/round")).unwrap();
    symlink(f.dir.path().join("outside"), f.at("outside")).unwrap();
    symlink(f.dir.path().join("outside/c.jpg"), f.at("c.jpg")).unwrap();
    symlink("nowhere", f.at("broken.jpg")).unwrap();
    assert_eq!(f.read(), (ReadEnd::Done, 2));
    assert_eq!(f.state().left_out.links, 4);
    assert!(f.photo("c").is_none());
}

#[test]
fn the_folder_itself_may_be_a_link() {
    let f = Fixture::new();
    let old = f.dir.path().join("old");
    fs::rename(f.at(""), &old).unwrap();
    symlink(&old, f.at("")).unwrap();
    f.draw("a.jpg", "a");
    f.read();
    // It points elsewhere now: that is where the folder is.
    let new = f.dir.path().join("new");
    write(&new.join("a.jpg"), &drawn("a"));
    fs::remove_file(f.at("")).unwrap();
    symlink(&new, f.at("")).unwrap();
    assert_eq!(f.read().0, ReadEnd::Done);
    let id = f.photo("a").unwrap().id;
    assert_eq!(f.library.file(None, id).unwrap(), Some(f.at("a.jpg")));
    let nested = Err(LibraryError::Nested);
    assert_eq!(f.library.add_folder(None, &new), nested);
    assert!(f.library.add_folder(None, &old).is_ok());
}

#[test]
fn the_data_of_base_is_skipped() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    write(
        &f.dir.path().join("data/photo-previews/ab/x.jpg"),
        &drawn("preview"),
    );
    // The folder around both.
    let user = Some(Uuid::from_u128(1));
    let around = f.library.add_folder(user, f.dir.path()).unwrap();
    let link = f.dir.path().join("fotos/data-link");
    symlink(f.dir.path().join("data"), &link).unwrap();
    for skip in [f.dir.path().join("data"), link] {
        let stop = AtomicBool::new(false);
        f.library
            .read_folder(user, around, &[skip], &stop, &|_| {})
            .unwrap();
        assert_eq!(f.library.photos(user).unwrap().len(), 1);
    }
}

#[test]
fn hidden_files_and_folders_are_left_out() {
    let f = Fixture::new();
    for name in [".a.jpg", ".trash/b.jpg", "$RECYCLE.BIN/c.jpg", "d.jpg"] {
        f.draw(name, name);
    }
    assert_eq!(f.read(), (ReadEnd::Done, 1));
    assert_eq!(f.state().left_out, LeftOut::default());
}

#[test]
fn videos_and_raw_files_are_counted() {
    let f = Fixture::new();
    for name in [
        "a.MOV",
        "b.mp4",
        "sub/c.webm",
        "d.CR2",
        "e.dng",
        "notes.txt",
        "f",
    ] {
        write(&f.at(name), b"\0\0\0\x18ftypqt  something");
    }
    // The content counts, not the name.
    write(&f.at("photo.mp4"), &drawn("1"));
    write(&f.at("photo"), &drawn("2"));
    write(&f.at("photo.png"), &drawn("3"));
    assert_eq!(f.read(), (ReadEnd::Done, 3));
    let left_out = LeftOut {
        videos: 3,
        raw: 2,
        ..LeftOut::default()
    };
    assert_eq!((f.state().left_out, f.photos().len()), (left_out, 3));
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

#[test]
fn nothing_in_the_folder_changes() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("sub/b.jpg", "b");
    fs::copy(
        Path::new(FIXTURES).join("heic/tiled.heic"),
        f.at("sub/c.heic"),
    )
    .unwrap();
    write(&f.at("half.jpg"), &drawn("")[..100]);
    write(&f.at("film.mp4"), b"film");
    symlink("a.jpg", f.at("link.jpg")).unwrap();
    fs::set_permissions(f.at("a.jpg"), Permissions::from_mode(0o444)).unwrap();
    let copy = f.dir.path().join("copy");
    write(&copy.join("b.jpg"), &drawn("b"));
    let (before, before_copy) = (snapshot(&f.at("")), snapshot(&copy));
    let read = || f.read_with(TOOLS, &|_| {});
    read();
    read();
    f.library.move_folder(None, f.folder, &copy).unwrap();
    read();
    f.library.tidy(None).unwrap();
    f.library.move_folder(None, f.folder, &f.at("")).unwrap();
    read();
    f.library.claim(Uuid::from_u128(1)).unwrap();
    f.library
        .remove_folder(Some(Uuid::from_u128(1)), f.folder)
        .unwrap();
    assert!(snapshot(&f.at("")) == before);
    assert!(snapshot(&copy) == before_copy);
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
    let mut writer = Writer::new();
    fields.iter().for_each(|field| writer.push_field(field));
    let mut tiff = Cursor::new(Vec::new());
    writer.write(&mut tiff, false).unwrap();
    let tiff = tiff.into_inner();
    let mut bytes = vec![0xFF, 0xD8, 0xFF, 0xE1];
    bytes.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
    bytes.extend(b"Exif\0\0");
    bytes.extend(tiff);
    bytes.extend([0xFF, 0xD9]);
    bytes
}

#[test]
fn time_and_place_come_from_the_photo_and_else_the_day_from_its_name() {
    let f = Fixture::new();
    write(&f.at("IMG-20240512-WA0003.jpg"), &with_exif());
    f.draw("IMG-20240512-WA0004.jpg", "named");
    f.draw("plain.jpg", "plain");
    f.read();
    let photos = f.photos();
    let taken: Vec<Option<Taken>> = photos.iter().map(|photo| photo.taken).collect();
    let day = Taken {
        local_ms: 1_715_472_000_000,
        day_only: true,
    };
    // As the clock showed it, not in UTC.
    let time = Taken {
        local_ms: 1_373_757_600_000,
        day_only: false,
    };
    assert_eq!(taken, [Some(day), Some(time), None]);
    assert_eq!(photos[1].place, Some([47.5, 11.5]));
    assert_eq!(photos[0].place, None);
}

#[test]
fn previews_are_small_jpegs() {
    needs_ffmpeg!();
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    fs::copy(
        Path::new(FIXTURES).join("heic/tiled-rotated.heic"),
        f.at("b.heic"),
    )
    .unwrap();
    let large = Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=red:size=1200x600",
        ])
        .args(["-frames:v", "1"])
        .arg(f.at("large.png"))
        .status();
    assert!(large.unwrap().success());
    // Whole, but no picture.
    write(&f.at("bare.jpg"), &with_exif());
    assert_eq!(f.read_with(TOOLS, &|_| {}), (ReadEnd::Done, 4));
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (3, 1));
    for photo in f.photos() {
        let preview = f.library.preview(&photo.print);
        assert_eq!(Format::of(&preview), Some(Format::Jpeg));
    }
    let print = print_of(&f.at("large.png")).unwrap();
    let preview = f.library.preview(&print);
    let hex: String = print.iter().map(|byte| format!("{byte:02x}")).collect();
    let name = format!("data/photo-previews/{}/{hex}.jpg", &hex[..2]);
    assert_eq!(preview, f.dir.path().join(name));
    let size = Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=width,height",
            "-of",
            "csv=p=0",
        ])
        .arg(&preview)
        .output();
    assert_eq!(size.unwrap().stdout.trim_ascii(), b"400,200");
}

#[test]
fn without_ffmpeg_the_next_reading_makes_the_previews() {
    needs_ffmpeg!();
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    assert_eq!(f.read(), (ReadEnd::Done, 2));
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (2, 0));
    assert_eq!(f.read(), (ReadEnd::Done, 0));
    assert_eq!(f.read_with(TOOLS, &|_| {}), (ReadEnd::Done, 2));
    let previews: Vec<PathBuf> = f
        .photos()
        .iter()
        .map(|p| f.library.preview(&p.print))
        .collect();
    assert!(previews.iter().all(|path| path.exists()));
    assert_eq!(f.read_with(TOOLS, &|_| {}), (ReadEnd::Done, 0));
}

#[test]
fn a_preview_goes_with_the_last_photo_of_its_content() {
    needs_ffmpeg!();
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    f.draw("c.jpg", "c");
    f.read_with(TOOLS, &|_| {});
    let [a, b, c] = ["a", "b", "c"].map(|name| f.library.preview(&f.photo(name).unwrap().print));
    let there = || [&a, &b, &c].map(|path| path.exists());
    // Another account has one of them.
    let user = Uuid::from_u128(1);
    write(&f.dir.path().join("theirs/a.jpg"), &drawn("a"));
    let theirs = f
        .library
        .add_folder(Some(user), &f.dir.path().join("theirs"))
        .unwrap();
    let stop = AtomicBool::new(false);
    f.library
        .read_folder(Some(user), theirs, &[], &stop, &|_| {})
        .unwrap();

    fs::remove_file(f.at("b.jpg")).unwrap();
    f.read();
    assert_eq!(there(), [true, true, true]);
    f.library.tidy(None).unwrap();
    assert_eq!(there(), [true, false, true]);
    f.library.remove_folder(None, f.folder).unwrap();
    assert_eq!(there(), [true, false, false]);
    f.library.delete_of(user).unwrap();
    assert_eq!(there(), [false, false, false]);
    assert_eq!(files_below(&f.dir.path().join("data/photo-previews")), 0);
}

#[test]
fn the_library_can_be_used_while_a_folder_is_read() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    // It would wait for ever if the reading held the lock.
    let (end, _) = f.read_with(NONE, &|_| drop(f.photos()));
    assert_eq!(end, ReadEnd::Done);
}

#[test]
fn a_folder_that_is_moved_or_removed_ends_its_reading() {
    for removed in [false, true] {
        let f = Fixture::new();
        for n in 0..100 {
            f.draw(format!("{n}.jpg"), &n.to_string());
        }
        let new = f.dir.path().join("new");
        fs::create_dir(&new).unwrap();
        let stop = AtomicBool::new(false);
        let tell = |progress: ReadProgress| match (progress.done, removed) {
            (1, true) => f.library.remove_folder(None, f.folder).unwrap(),
            (1, false) => f.library.move_folder(None, f.folder, &new).unwrap(),
            _ => {}
        };
        let end = f.library.read_folder(None, f.folder, &[], &stop, &tell);
        let why = if removed {
            LibraryError::NotFound
        } else {
            LibraryError::Moved
        };
        assert_eq!(end, Err(why));
        assert_eq!(f.photos().len(), 0);
        assert_eq!(files_below(&f.dir.path().join("data/photo-previews")), 0);
    }
}
