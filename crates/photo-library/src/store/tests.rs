#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod answers;
mod claim;
mod faces;
mod gone;
mod migrate;
mod people;
mod privacy;
mod reachable;

use std::ffi::OsStr;
use std::fs;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use rusqlite::Connection;
use tempfile::TempDir;
use uuid::Uuid;

use super::migrate::SCHEMA_VERSION;
use super::{Ending, FILE, Library, NewFile, TourPrint};
use crate::{FolderState, Label, LeftOut, LibraryError, LibraryPhoto, Owner, Taken};

/// A library and a place for folders next to it.
struct Fixture {
    dir: TempDir,
    library: Library,
}

impl Fixture {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        let library = Library::open(&dir.path().join("data")).unwrap();
        Fixture { dir, library }
    }

    fn path(&self, name: &str) -> PathBuf {
        let path = self.dir.path().join(name);
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn folder(&self, owner: Owner, name: &str) -> Uuid {
        self.library.add_folder(owner, &self.path(name)).unwrap()
    }

    /// Writes files into the folder and stores them; the content is the print.
    fn put(&self, owner: Owner, folder: Uuid, files: &[(&str, u8)]) {
        let root = self.root(owner, folder);
        let new: Vec<NewFile> = files
            .iter()
            .map(|(name, c)| write(&root, name, *c))
            .collect();
        self.library.put_files(owner, folder, &root, &new).unwrap();
    }

    fn root(&self, owner: Owner, folder: Uuid) -> PathBuf {
        let folders = self.library.folders(owner).unwrap();
        folders.into_iter().find(|f| f.id == folder).unwrap().path
    }

    /// Ends a reading of the folder that did not find these files.
    fn gone(&self, owner: Owner, folder: Uuid, names: &[&str]) {
        let root = self.root(owner, folder);
        let names: Vec<PathBuf> = names.iter().map(PathBuf::from).collect();
        self.library
            .end_reading(owner, folder, &root, &ending(&root, &names))
            .unwrap();
    }

    fn photos(&self, owner: Owner) -> Vec<LibraryPhoto> {
        self.library.photos(owner).unwrap()
    }

    fn photo(&self, owner: Owner, content: u8) -> Option<LibraryPhoto> {
        let photos = self.photos(owner).into_iter();
        photos.into_iter().find(|p| p.print == [content; 32])
    }

    fn label(&self, owner: Owner, content: u8, sentence: &str) {
        let photo = self.photo(owner, content).unwrap().id;
        assert!(
            self.library
                .set_label(owner, photo, &label(sentence))
                .unwrap()
        );
    }

    fn sentence(&self, owner: Owner, content: u8) -> Option<String> {
        Some(self.photo(owner, content)?.label?.sentence)
    }

    fn rows(&self, table: &str) -> i64 {
        let sql = format!("SELECT count(*) FROM {table}");
        let conn = Connection::open(self.dir.path().join("data").join(FILE)).unwrap();
        conn.query_row(&sql, [], |row| row.get(0)).unwrap()
    }
}

fn write(root: &Path, name: &str, content: u8) -> NewFile {
    let file = root.join(name);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, [content; 4]).unwrap();
    let meta = fs::metadata(&file).unwrap();
    let changed = meta.modified().unwrap().duration_since(UNIX_EPOCH).unwrap();
    NewFile {
        path: name.into(),
        size: meta.len(),
        mtime_ns: changed.as_nanos() as i64,
        print: [content; 32],
        taken: None,
        place: None,
        preview: None,
    }
}

fn ending<'a>(real: &'a Path, gone: &'a [PathBuf]) -> Ending<'a> {
    Ending {
        real,
        gone,
        complete: true,
        left_out: LeftOut::default(),
        now_ms: 1_000,
        unreadable: &[],
    }
}

fn label(sentence: &str) -> Label {
    Label {
        kind: "landscape".into(),
        people: 2,
        words: vec!["see".into(), "berg".into()],
        sentence: sentence.into(),
        model: "drawn".into(),
        version: 1,
        made_at_ms: 5,
    }
}

const USER: Owner = Some(Uuid::from_u128(1));
const OTHER: Owner = Some(Uuid::from_u128(2));

#[test]
fn the_same_content_twice_is_one_photo() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(None, a, &[("1.jpg", 1), ("sub/copy.jpg", 1), ("2.jpg", 2)]);
    f.put(None, b, &[("else.jpg", 1)]);
    assert_eq!(f.photos(None).len(), 2);
    assert_eq!(f.library.counts(None).unwrap(), (2, 2));
    assert_eq!(f.photo(None, 1).unwrap().folders, [a, b]);
    assert_eq!(f.photo(None, 2).unwrap().folders, [a]);
    let folders = f.library.folders(None).unwrap();
    assert_eq!((folders[0].photos, folders[1].photos), (2, 1));
}

#[test]
fn a_photo_keeps_what_was_read_of_it() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    let taken = |local_ms, day_only| Some(Taken { local_ms, day_only });
    let root = f.root(None, a);
    let files = [
        NewFile {
            taken: taken(10, false),
            place: Some([47.5, 11.25]),
            ..write(&root, "1.jpg", 1)
        },
        write(&root, "2.jpg", 2),
        NewFile {
            taken: taken(20, true),
            ..write(&root, "3.jpg", 3)
        },
        // A copy without a day in its name takes nothing away, one with a day adds it.
        write(&root, "3b.jpg", 3),
        write(&root, "4.jpg", 4),
        NewFile {
            taken: taken(15, true),
            ..write(&root, "4b.jpg", 4)
        },
    ];
    f.library.put_files(None, a, &root, &files).unwrap();
    f.label(None, 1, "Ein See.");
    let photos = f.photos(None);
    // The newest first, those without a time at the end.
    let times: Vec<Option<Taken>> = photos.iter().map(|p| p.taken).collect();
    assert_eq!(
        times,
        [taken(20, true), taken(15, true), taken(10, false), None]
    );
    let first = f.photo(None, 1).unwrap();
    assert_eq!(first.place, Some([47.5, 11.25]));
    assert_eq!(first.label, Some(label("Ein See.")));
}

#[test]
fn a_photo_stays_while_one_of_its_files_is_there() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    f.put(None, a, &[("1.jpg", 1), ("copy.jpg", 1), ("2.jpg", 2)]);
    f.label(None, 1, "Ein See.");
    f.gone(None, a, &["1.jpg"]);
    assert_eq!(f.photos(None).len(), 2);
    // It is not missing, as its content is still there.
    assert_eq!(f.library.folders(None).unwrap()[0].missing, 0);
    let photo = f.photo(None, 1).unwrap().id;
    assert_eq!(
        f.library.file(None, photo).unwrap(),
        Some(f.path("a").join("copy.jpg"))
    );

    f.gone(None, a, &["copy.jpg"]);
    assert_eq!(f.photo(None, 1), None);
    assert_eq!(f.library.counts(None).unwrap(), (1, 1));
    assert_eq!(f.library.file(None, photo).unwrap(), None);
    let folder = &f.library.folders(None).unwrap()[0];
    assert_eq!((folder.photos, folder.missing), (1, 1));

    // Back again, under another name: with its label.
    f.put(None, a, &[("back.jpg", 1)]);
    assert_eq!(f.sentence(None, 1).unwrap(), "Ein See.");
    assert_eq!(f.photo(None, 1).unwrap().id, photo);
    // Or under its old one.
    f.gone(None, a, &["back.jpg"]);
    f.put(None, a, &[("1.jpg", 1)]);
    assert_eq!(f.sentence(None, 1).unwrap(), "Ein See.");
}

#[test]
fn a_file_is_only_given_with_the_content_that_was_read() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    f.put(None, a, &[("1.jpg", 1)]);
    let photo = f.photo(None, 1).unwrap().id;
    let file = f.path("a").join("1.jpg");
    assert_eq!(f.library.file(None, photo).unwrap(), Some(file.clone()));
    // Of the same size, but changed later.
    let opened = fs::File::options().write(true).open(&file).unwrap();
    opened.set_modified(UNIX_EPOCH).unwrap();
    assert_eq!(f.library.file(None, photo).unwrap(), None);
    f.put(None, a, &[("1.jpg", 1)]);
    assert_eq!(f.library.file(None, photo).unwrap(), Some(file.clone()));
    fs::write(&file, "something else").unwrap();
    assert_eq!(f.library.file(None, photo).unwrap(), None);
    fs::remove_file(&file).unwrap();
    assert_eq!(f.library.file(None, photo).unwrap(), None);
}

#[test]
fn names_need_no_utf_8() {
    let f = Fixture::new();
    // Not on the disk: macOS refuses such names.
    let a = f.folder(None, "a");
    let name = Path::new(OsStr::from_bytes(b"gr\xfc\xdfe\n.jpg"));
    let file = NewFile {
        path: name.into(),
        ..write(&f.path("a"), "1.jpg", 1)
    };
    f.library.put_files(None, a, &f.path("a"), &[file]).unwrap();
    assert_eq!(f.photos(None).len(), 1);
    // Nor when the folder becomes a part of another.
    let outer = f.folder(USER, ".");
    f.library.claim(USER.unwrap()).unwrap();
    assert_eq!(f.photos(USER).len(), 1);
    let root = f.root(USER, outer);
    f.library
        .end_reading(
            USER,
            outer,
            &root,
            &ending(&root, &[Path::new("a").join(name)]),
        )
        .unwrap();
    assert_eq!(f.photos(USER).len(), 0);
}

#[test]
fn a_folder_that_goes_takes_its_labels_with_it() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.put(None, b, &[("1.jpg", 1)]);
    f.label(None, 1, "In beiden.");
    f.label(None, 2, "Nur hier.");
    f.library.remove_folder(None, a).unwrap();
    assert_eq!(f.sentence(None, 1).unwrap(), "In beiden.");
    assert_eq!(f.photo(None, 1).unwrap().folders, [b]);
    assert_eq!(
        (f.rows("photos"), f.rows("labels"), f.rows("files")),
        (1, 1, 1)
    );
    assert!(f.path("a").join("2.jpg").exists());
    assert_eq!(
        f.library.remove_folder(None, a),
        Err(LibraryError::NotFound)
    );
}

#[test]
fn a_folder_inside_a_known_one_is_refused() {
    let f = Fixture::new();
    f.folder(None, "a/fotos");
    let add = |name: &str| f.library.add_folder(None, &f.path(name)).map(|_| ());
    assert_eq!(add("a/fotos/2024"), Err(LibraryError::Nested));
    assert_eq!(add("a"), Err(LibraryError::Nested));
    assert_eq!(add("a/fotos"), Err(LibraryError::Nested));
    assert_eq!(add("a/fotos2"), Ok(()));
    let link = f.dir.path().join("link");
    std::os::unix::fs::symlink(f.path("a/fotos/2024"), &link).unwrap();
    assert_eq!(f.library.add_folder(None, &link), Err(LibraryError::Nested));
    // Another account may have the same one.
    f.folder(USER, "a/fotos");
    assert_eq!(f.library.folders(None).unwrap().len(), 2);
}

#[test]
fn only_a_folder_can_be_added() {
    let f = Fixture::new();
    fs::write(f.dir.path().join("file"), "x").unwrap();
    for name in ["file", "nowhere"] {
        let path = f.dir.path().join(name);
        assert_eq!(
            f.library.add_folder(None, &path),
            Err(LibraryError::NoFolder)
        );
    }
}

#[test]
fn an_account_sees_nothing_of_another() {
    let f = Fixture::new();
    let a = f.folder(USER, "a");
    f.put(USER, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.label(USER, 1, "Geheim.");
    f.gone(USER, a, &["2.jpg"]);
    let photo = f.photo(USER, 1).unwrap().id;
    let lib = &f.library;
    for owner in [None, OTHER] {
        assert!(lib.folders(owner).unwrap().is_empty());
        assert!(lib.photos(owner).unwrap().is_empty());
        assert_eq!(lib.counts(owner).unwrap(), (0, 0));
        assert_eq!(lib.file(owner, photo).unwrap(), None);
        assert!(!lib.set_label(owner, photo, &label("Fremd.")).unwrap());
        assert_eq!(lib.tidy(owner).unwrap(), 0);
        let not_found = Err(LibraryError::NotFound);
        assert_eq!(lib.move_folder(owner, a, &f.path("b")), not_found);
        assert_eq!(lib.remove_folder(owner, a), not_found);
        assert_eq!(lib.put_files(owner, a, &f.path("a"), &[]), not_found);
        assert_eq!(lib.set_away(owner, a, &f.path("a")), not_found);
        assert_eq!(
            lib.end_reading(owner, a, &f.path("a"), &ending(&f.path("a"), &[])),
            not_found
        );
    }
    // The same content is a photo of its own for each.
    let b = f.folder(OTHER, "b");
    f.put(OTHER, b, &[("1.jpg", 1)]);
    assert_eq!(f.sentence(OTHER, 1), None);
    lib.delete_of(OTHER.unwrap()).unwrap();
    assert_eq!(lib.counts(OTHER).unwrap(), (0, 0));
    assert_eq!(f.sentence(USER, 1).unwrap(), "Geheim.");
    assert_eq!(lib.folders(USER).unwrap()[0].missing, 1);
    lib.delete_of(USER.unwrap()).unwrap();
    for table in ["folders", "files", "photos", "labels"] {
        assert_eq!(f.rows(table), 0, "{table}");
    }
}

#[test]
fn claiming_joins_the_same_content() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(USER, "b"));
    let c = f.folder(OTHER, "c");
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2), ("3.jpg", 3)]);
    f.put(USER, b, &[("x.jpg", 1), ("y.jpg", 2)]);
    f.put(OTHER, c, &[("1.jpg", 1)]);
    f.label(None, 1, "Ohne Konto.");
    f.label(None, 2, "Ohne Konto.");
    f.label(None, 3, "Ohne Konto.");
    f.label(USER, 2, "Mit Konto.");
    f.library.claim(USER.unwrap()).unwrap();
    // Once more changes nothing.
    f.library.claim(USER.unwrap()).unwrap();
    assert_eq!(f.library.counts(None).unwrap(), (0, 0));
    assert_eq!(f.library.counts(USER).unwrap(), (2, 3));
    assert_eq!(f.photo(USER, 1).unwrap().folders, [a, b]);
    assert_eq!(f.sentence(USER, 1).unwrap(), "Ohne Konto.");
    assert_eq!(f.sentence(USER, 2).unwrap(), "Mit Konto.");
    assert_eq!(f.sentence(USER, 3).unwrap(), "Ohne Konto.");
    assert_eq!(f.library.counts(OTHER).unwrap(), (1, 1));
    assert_eq!(f.sentence(OTHER, 1), None);
    assert_eq!(f.rows("photos"), 4);
}

#[test]
fn claiming_leaves_no_folder_in_another() {
    // The outer one belongs to the account, or to no one yet.
    for (outer, inner) in [(USER, None), (None, USER)] {
        let f = Fixture::new();
        let (big, small) = (f.folder(outer, "a"), f.folder(inner, "a/b"));
        f.put(outer, big, &[("1.jpg", 1), ("b/2.jpg", 2)]);
        f.put(inner, small, &[("2.jpg", 2), ("c/3.jpg", 3)]);
        f.label(inner, 3, "Innen.");
        f.gone(outer, big, &["b/2.jpg"]);
        f.library.claim(USER.unwrap()).unwrap();
        let folders = f.library.folders(USER).unwrap();
        assert_eq!(folders.len(), 1);
        assert_eq!(folders[0].id, big);
        // What one of both saw is there.
        assert_eq!((folders[0].photos, folders[0].missing), (3, 0));
        assert_eq!(f.sentence(USER, 3).unwrap(), "Innen.");
        let photo = f.photo(USER, 3).unwrap().id;
        assert_eq!(
            f.library.file(USER, photo).unwrap(),
            Some(f.path("a").join("b/c/3.jpg"))
        );
    }
}

#[test]
fn claiming_the_same_folder_keeps_one() {
    let f = Fixture::new();
    let (b, a) = (f.folder(USER, "a"), f.folder(None, "a"));
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.put(USER, b, &[("1.jpg", 1)]);
    f.gone(None, a, &["2.jpg"]);
    f.gone(USER, b, &[]);
    f.library.set_away(None, a, &f.root(None, a)).unwrap();
    f.library.claim(USER.unwrap()).unwrap();
    let folders = f.library.folders(USER).unwrap();
    assert_eq!((folders.len(), folders[0].id), (1, b));
    assert_eq!((folders[0].photos, folders[0].missing), (1, 1));
    // One of both was away, so nothing is tidied before the next reading.
    assert_eq!(folders[0].state, FolderState::Away);
    assert_eq!(f.library.tidy(USER).unwrap(), 0);

    // The same if one of both was moved and not read since.
    let a = f.folder(None, "a");
    f.put(None, a, &[("1.jpg", 1)]);
    f.gone(USER, b, &[]);
    f.library.move_folder(None, a, &f.path("a")).unwrap();
    f.library.claim(USER.unwrap()).unwrap();
    assert_eq!(f.library.tidy(USER).unwrap(), 0);
}

#[test]
fn tidying_removes_only_what_is_missing() {
    let f = Fixture::new();
    let (a, b) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(
        None,
        a,
        &[
            ("1.jpg", 1),
            ("2.jpg", 2),
            ("old name.jpg", 3),
            ("3.jpg", 3),
        ],
    );
    f.put(None, b, &[("4.jpg", 4), ("5.jpg", 5)]);
    for content in 1..=5 {
        f.label(None, content, "Bild.");
    }
    f.gone(None, a, &["1.jpg", "old name.jpg"]);
    f.gone(None, b, &["4.jpg"]);
    f.library.set_away(None, b, &f.root(None, b)).unwrap();
    assert_eq!(f.library.tidy(None).unwrap(), 1);
    assert_eq!((f.rows("photos"), f.rows("labels")), (4, 4));
    assert_eq!((f.photos(None).len(), f.rows("files")), (3, 4));
    let folders = f.library.folders(None).unwrap();
    assert_eq!((folders[0].missing, folders[1].missing), (0, 1));
    // Photos of a folder that is away stay in the list.
    assert_eq!(folders[1].state, FolderState::Away);
    assert_eq!(f.photo(None, 5).unwrap().folders, [b]);

    f.gone(None, b, &[]);
    assert_eq!(f.library.tidy(None).unwrap(), 1);
    assert_eq!(f.library.tidy(None).unwrap(), 0);
}

#[test]
fn the_number_to_be_tidied_is_that_of_the_photos_that_go() {
    let f = Fixture::new();
    let other = Some(Uuid::from_u128(0xa1));
    let [a, b, away, moved] = ["a", "b", "away", "moved"].map(|name| f.folder(None, name));
    let theirs = f.folder(other, "theirs");
    // 1 is missing in two folders, 2 only here, 3 still in b, 4 also in the one
    // that is away, 5 also in the one that was moved, 7 has other content now.
    let all = [("1", 1), ("2", 2), ("3", 3), ("4", 4), ("5", 5), ("7", 7)];
    f.put(None, a, &all);
    f.put(None, b, &[("1", 1), ("3", 3)]);
    f.put(None, away, &[("4", 4), ("6", 6)]);
    f.put(None, moved, &[("5", 5)]);
    f.put(other, theirs, &[("1", 1)]);
    f.put(None, a, &[("7", 8)]);
    f.gone(None, a, &["1", "2", "3", "4", "5"]);
    f.gone(None, b, &["1"]);
    f.gone(None, away, &["4", "6"]);
    f.gone(None, moved, &["5"]);
    f.gone(other, theirs, &["1"]);
    f.library.set_away(None, away, &f.root(None, away)).unwrap();
    f.library.move_folder(None, moved, &f.path("new")).unwrap();
    let count = |owner| f.library.tidy_count(owner).unwrap();
    assert_eq!((count(None), count(other)), (3, 1));
    let before = f.rows("photos");
    assert_eq!(f.library.tidy(None).unwrap(), 3);
    assert_eq!(f.rows("photos"), before - 3);
    assert_eq!((count(None), count(other)), (0, 1));
}

#[test]
fn a_moved_folder_keeps_its_photos() {
    let f = Fixture::new();
    let (a, _) = (f.folder(None, "a"), f.folder(None, "b"));
    f.put(None, a, &[("sub/1.jpg", 1), ("2.jpg", 2)]);
    f.label(None, 1, "Ein See.");
    f.label(None, 2, "Ein Berg.");
    f.gone(None, a, &["2.jpg"]);
    f.library.set_away(None, a, &f.root(None, a)).unwrap();
    let photo = f.photo(None, 1).unwrap();
    let nested = f.library.move_folder(None, a, &f.path("b/in"));
    assert_eq!(nested, Err(LibraryError::Nested));
    let nowhere = f
        .library
        .move_folder(None, a, &f.dir.path().join("nowhere"));
    assert_eq!(nowhere, Err(LibraryError::NoFolder));

    let new = f.dir.path().join("new");
    fs::rename(f.path("a"), &new).unwrap();
    f.library.move_folder(None, a, &new).unwrap();
    assert_eq!(f.photos(None), std::slice::from_ref(&photo));
    assert_eq!(
        f.library.file(None, photo.id).unwrap(),
        Some(new.join("sub/1.jpg"))
    );
    let folder = f.library.folders(None).unwrap().remove(0);
    assert_eq!((folder.id, &folder.path), (a, &new));
    assert_eq!(
        (folder.state, folder.read_at_ms),
        (FolderState::Ready, None)
    );
    // What was missing at the old place may be at the new one: not before it is read.
    assert_eq!(f.library.tidy(None).unwrap(), 0);
    f.gone(None, a, &[]);
    assert_eq!(f.library.tidy(None).unwrap(), 1);
}

#[test]
fn a_reading_leaves_its_numbers() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    let left_out = LeftOut {
        videos: 1,
        raw: 2,
        links: 3,
        unreadable: 4,
    };
    f.library.set_away(None, a, &f.root(None, a)).unwrap();
    let root = f.path("a");
    let read = Ending {
        left_out,
        now_ms: 77,
        ..ending(&root, &[])
    };
    f.library.end_reading(None, a, &root, &read).unwrap();
    // They are still there after Base was closed.
    let Fixture { dir, library } = f;
    drop(library);
    let library = Library::open(&dir.path().join("data")).unwrap();
    let folder = library.folders(None).unwrap().remove(0);
    assert_eq!((folder.left_out, folder.read_at_ms), (left_out, Some(77)));
    assert_eq!(folder.state, FolderState::Ready);
}

#[test]
fn a_newer_schema_is_refused_and_left_as_it_is() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join(FILE);
    let conn = Connection::open(&file).unwrap();
    conn.execute_batch("CREATE TABLE later (x)").unwrap();
    conn.pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    drop(conn);
    let refused = LibraryError::SchemaTooNew {
        found: SCHEMA_VERSION + 1,
        supported: SCHEMA_VERSION,
    };
    let before = fs::read(&file).unwrap();
    assert_eq!(Library::open(dir.path()).err(), Some(refused));
    assert_eq!(fs::read(&file).unwrap(), before);

    // The same with changes still in the log, as after a crash.
    let conn = Connection::open(&file).unwrap();
    conn.pragma_update(None, "journal_mode", "WAL").unwrap();
    conn.execute_batch("CREATE TABLE later_still (x)").unwrap();
    let crashed = TempDir::new().unwrap();
    for name in [FILE.to_owned(), format!("{FILE}-wal")] {
        fs::copy(dir.path().join(&name), crashed.path().join(&name)).unwrap();
    }
    let before = fs::read(crashed.path().join(FILE)).unwrap();
    assert_eq!(Library::open(crashed.path()).err(), Some(refused));
    assert_eq!(fs::read(crashed.path().join(FILE)).unwrap(), before);
}

#[test]
fn a_broken_file_is_refused_and_left_as_it_is() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join(FILE);
    let bytes = [7u8; 8192];
    fs::write(&file, bytes).unwrap();
    let error = Library::open(dir.path()).err();
    assert!(matches!(
        error,
        Some(LibraryError::Database { code: Some(_) })
    ));
    assert_eq!(fs::read(&file).unwrap(), bytes);
}

#[test]
fn nothing_private_is_written_to_logs() {
    let f = Fixture::new();
    let a = f.folder(None, "secret");
    f.put(None, a, &[("1.jpg", 1)]);
    f.label(None, 1, "Geheim.");
    let folder = format!("{:?}", f.library.folders(None).unwrap());
    let photo = format!("{:?}", f.photos(None));
    let error = Library::open(&f.dir.path().join("secret/nowhere"))
        .err()
        .unwrap();
    let text = format!("{folder} {photo} {error} {error:?}");
    for word in ["secret", "Geheim", "berg"] {
        assert!(!text.contains(word), "{word}");
    }
}

/// `1.jpg` became `2.jpg` and `2.jpg` became `3.jpg`; both labelled before.
fn shifted_names() -> (Fixture, Uuid) {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    f.put(None, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.gone(None, a, &[]);
    f.label(None, 1, "Eins.");
    f.label(None, 2, "Zwei.");
    f.put(None, a, &[("2.jpg", 1)]);
    (f, a)
}

#[test]
fn a_photo_whose_path_was_taken_stays_until_the_reading_ends() {
    // Unplugged in between: the folder stays as it is.
    let (f, a) = shifted_names();
    f.library.set_away(None, a, &f.root(None, a)).unwrap();
    assert_eq!(f.library.tidy(None).unwrap(), 0);
    f.put(None, a, &[("3.jpg", 2)]);
    assert_eq!(f.sentence(None, 2).unwrap(), "Zwei.");

    // Stopped in between, so the folder counts as read before; or another one goes.
    let (f, a) = shifted_names();
    let other = f.folder(None, "b");
    assert_eq!(f.library.tidy(None).unwrap(), 0);
    f.library.remove_folder(None, other).unwrap();
    f.put(None, a, &[("3.jpg", 2)]);
    f.gone(None, a, &["1.jpg"]);
    assert_eq!(f.library.tidy(None).unwrap(), 0);
    assert_eq!(f.sentence(None, 1).unwrap(), "Eins.");
    assert_eq!(f.sentence(None, 2).unwrap(), "Zwei.");
    assert_eq!(f.rows("files"), 2);
}

#[test]
fn content_that_was_replaced_is_missing_after_the_reading() {
    let (f, a) = shifted_names();
    assert_eq!(f.photo(None, 2), None);
    assert_eq!(f.library.folders(None).unwrap()[0].missing, 0);
    f.gone(None, a, &["1.jpg"]);
    let folder = f.library.folders(None).unwrap().remove(0);
    assert_eq!((folder.photos, folder.missing), (1, 1));
    // The old content is back at its path.
    f.put(None, a, &[("2.jpg", 2)]);
    assert_eq!(f.sentence(None, 2).unwrap(), "Zwei.");
    f.gone(None, a, &[]);
    assert_eq!(f.library.tidy(None).unwrap(), 1);
    assert_eq!(f.photo(None, 1), None);
    assert_eq!(f.sentence(None, 2).unwrap(), "Zwei.");
}

#[test]
fn a_folder_that_goes_takes_replaced_content_with_it() {
    let (f, a) = shifted_names();
    f.library.remove_folder(None, a).unwrap();
    assert_eq!((f.rows("photos"), f.rows("labels")), (0, 0));
}

#[test]
fn claiming_keeps_both_contents_of_one_path() {
    // The same folder on both sides, or one in the other.
    let folders = [("a", "1.jpg"), ("a/b", "b/1.jpg")];
    // `known`: the account knew the content of the other side there and missed it.
    for ((inner, in_outer), known) in folders.into_iter().flat_map(|f| [(f, false), (f, true)]) {
        let f = Fixture::new();
        let (own, new) = (f.folder(USER, "a"), f.folder(None, inner));
        f.put(None, new, &[("1.jpg", 1)]);
        f.label(None, 1, "Ohne Konto.");
        f.gone(None, new, &[]);
        if known {
            f.put(USER, own, &[(in_outer, 1)]);
            f.gone(USER, own, &[in_outer]);
        }
        f.put(USER, own, &[(in_outer, 2)]);
        f.label(USER, 2, "Mit Konto.");
        f.gone(USER, own, &[]);
        f.library.claim(USER.unwrap()).unwrap();
        assert_eq!(f.library.tidy(USER).unwrap(), 0);
        // One path holds one content.
        assert_eq!(f.photos(USER).len(), 1);
        assert_eq!(f.sentence(USER, 2).unwrap(), "Mit Konto.");
        f.put(USER, own, &[("moved.jpg", 1)]);
        f.gone(USER, own, &[]);
        assert_eq!(f.library.tidy(USER).unwrap(), 0);
        assert_eq!(f.sentence(USER, 1).unwrap(), "Ohne Konto.");
        assert_eq!(f.sentence(USER, 2).unwrap(), "Mit Konto.");
    }
}

#[test]
fn claiming_folds_nothing_hidden() {
    for inner in ["a/.b", "a/.b/c", "a/b/.c"] {
        let f = Fixture::new();
        let (own, new) = (f.folder(USER, "a"), f.folder(None, inner));
        f.put(None, new, &[("1.jpg", 1)]);
        f.library.claim(USER.unwrap()).unwrap();
        f.gone(USER, own, &[]);
        assert_eq!(f.library.folders(USER).unwrap().len(), 2, "{inner}");
        assert_eq!(f.photo(USER, 1).unwrap().folders, [new]);
    }
    // A hidden folder above both hides nothing.
    let f = Fixture::new();
    f.folder(USER, ".x/a");
    f.folder(None, ".x/a/b");
    f.library.claim(USER.unwrap()).unwrap();
    assert_eq!(f.library.folders(USER).unwrap().len(), 1);
}

#[test]
fn a_database_of_something_else_is_left_as_it_is() {
    let dir = TempDir::new().unwrap();
    let file = dir.path().join(FILE);
    let conn = Connection::open(&file).unwrap();
    conn.execute_batch("CREATE TABLE theirs (x)").unwrap();
    drop(conn);
    let before = fs::read(&file).unwrap();
    assert_eq!(Library::open(dir.path()).err(), Some(LibraryError::Foreign));
    assert_eq!(fs::read(&file).unwrap(), before);
}

fn tour_print(content: u8) -> TourPrint {
    TourPrint {
        size: 1,
        mtime_ns: 2,
        print: [content; 32],
    }
}

#[test]
fn prints_of_tour_photos_belong_to_their_owner() {
    let f = Fixture::new();
    let [a, b, c] = [1, 2, 3].map(Uuid::from_u128);
    let (alex, kim) = (Uuid::from_u128(0xa1), Uuid::from_u128(0xb2));
    let put = |owner, media, content| {
        let print = tour_print(content);
        f.library.put_tour_print(owner, media, &print).unwrap();
    };
    put(None, a, 7);
    put(None, a, 8);
    put(None, b, 8);
    put(Some(kim), c, 8);
    assert_eq!(f.library.tour_prints(None).unwrap()[&a], tour_print(8));
    assert_eq!(f.library.tours_with(None, &[8; 32]).unwrap(), [a, b]);
    assert!(f.library.tours_with(None, &[7; 32]).unwrap().is_empty());

    f.library.claim(alex).unwrap();
    assert!(f.library.tour_prints(None).unwrap().is_empty());
    assert_eq!(f.library.tours_with(Some(alex), &[8; 32]).unwrap(), [a, b]);
    f.library
        .forget_tour_prints(Some(alex), &[a, c].into())
        .unwrap();
    assert_eq!(f.library.tours_with(Some(alex), &[8; 32]).unwrap(), [b]);
    f.library.delete_of(alex).unwrap();
    assert_eq!(f.rows("tour_prints"), 1);
    assert_eq!(f.library.tours_with(Some(kim), &[8; 32]).unwrap(), [c]);
}

#[test]
fn a_photo_is_found_by_its_content_also_if_its_file_is_missing() {
    let f = Fixture::new();
    let folder = f.folder(None, "a");
    f.put(None, folder, &[("1.jpg", 1), ("2.jpg", 2)]);
    f.label(None, 1, "Ein Berg.");
    let (first, second) = (f.photo(None, 1).unwrap().id, f.photo(None, 2).unwrap().id);
    f.gone(None, folder, &["1.jpg"]);
    let with = |owner, content| f.library.content_with(owner, &[content; 32]).unwrap();
    let found = with(None, 1).unwrap();
    assert_eq!((found.id, found.print), (first, [1; 32]));
    assert_eq!(found.label.unwrap().sentence, "Ein Berg.");
    let found = f.library.content(None, second).unwrap().unwrap();
    assert_eq!(
        (found.id, found.print, found.label),
        (second, [2; 32], None)
    );
    assert!(with(None, 3).is_none());
    let other = Some(Uuid::from_u128(0xa1));
    assert!(with(other, 1).is_none());
    assert!(f.library.content(other, first).unwrap().is_none());
}

#[test]
fn a_tour_photo_is_read_with_its_state() {
    let f = Fixture::new();
    let file = f.path("a").join("1.jpg");
    fs::write(&file, b"photo").unwrap();
    let read = TourPrint::read(&file).unwrap();
    assert_eq!(read.print, crate::print_of(&file).unwrap());
    assert!(read.is_of(&file));
    fs::write(&file, b"another").unwrap();
    assert!(!read.is_of(&file));
    assert!(TourPrint::read(&f.path("a")).is_none());
}

#[test]
fn a_folder_moved_while_it_is_read_takes_nothing_from_the_old_place() {
    let f = Fixture::new();
    let a = f.folder(None, "a");
    f.put(None, a, &[("1.jpg", 1)]);
    let old = f.root(None, a);
    f.library.move_folder(None, a, &f.path("new")).unwrap();
    let moved = Err(LibraryError::Moved);
    let lib = &f.library;
    let file = write(&old, "2.jpg", 2);
    assert_eq!(lib.put_files(None, a, &old, &[file]), moved);
    let gone = [PathBuf::from("1.jpg")];
    let ended = lib.end_reading(None, a, &old, &ending(&old, &gone));
    assert_eq!(ended, moved);
    assert_eq!(lib.set_away(None, a, &old), moved);
    let folder = lib.folders(None).unwrap().remove(0);
    assert_eq!((folder.photos, folder.missing), (1, 0));
    assert_eq!(
        (folder.state, folder.read_at_ms),
        (FolderState::Ready, None)
    );
}

#[test]
fn a_photo_tells_where_it_is_or_was() {
    let f = Fixture::new();
    let a = f.folder(USER, "a");
    f.put(USER, a, &[("1.jpg", 1), ("2.jpg", 1)]);
    let photo = f.photo(USER, 1).unwrap().id;
    let (first, second) = (f.path("a").join("1.jpg"), f.path("a").join("2.jpg"));
    let place = |owner| f.library.place(owner, photo).unwrap();
    let opened = |owner| f.library.open_file(owner, photo).unwrap();
    assert_eq!(place(USER), Some((first.clone(), true)));
    assert_eq!((place(OTHER), place(None)), (None, None));
    assert!(opened(OTHER).is_none() && opened(None).is_none());

    // The one that is there, though it comes later.
    fs::remove_file(&first).unwrap();
    assert_eq!(place(USER), Some((second.clone(), true)));
    let (path, mut file) = opened(USER).unwrap();
    let mut content = Vec::new();
    std::io::Read::read_to_end(&mut file, &mut content).unwrap();
    assert_eq!((path, content), (second.clone(), vec![1; 4]));
    // Not what a link leads to.
    fs::rename(&second, f.dir.path().join("away.jpg")).unwrap();
    std::os::unix::fs::symlink(f.dir.path().join("away.jpg"), &second).unwrap();
    assert!(opened(USER).is_none());
    assert_eq!(place(USER), Some((first, false)));
    f.gone(USER, a, &["1.jpg", "2.jpg"]);
    assert_eq!(place(USER), None);
}

#[test]
fn every_change_is_noticed_and_looking_is_none() {
    let f = Fixture::new();
    let a = f.folder(USER, "a");
    let numbers = || [f.library.changes(), f.library.photo_changes()];
    let mut last = numbers();
    let mut changed = |what: &str| {
        let now = numbers();
        assert!(now[0] != last[0] && now[1] != last[1], "{what}");
        last = now;
        f.photos(USER);
        f.library.folders(USER).unwrap();
        f.library.tour_prints(USER).unwrap();
        assert_eq!(numbers(), now, "{what}");
    };
    f.put(USER, a, &[("1.jpg", 1), ("2.jpg", 2)]);
    changed("reading");
    f.label(USER, 1, "Ein See.");
    changed("label");
    let root = f.root(USER, a);
    f.library.set_away(USER, a, &root).unwrap();
    changed("away");
    f.gone(USER, a, &["2.jpg"]);
    changed("gone");
    f.library.tidy(USER).unwrap();
    changed("tidy");
    let print = TourPrint {
        size: 4,
        mtime_ns: 1,
        print: [1; 32],
    };
    let tour = Uuid::from_u128(9);
    f.library.put_tour_print(USER, tour, &print).unwrap();
    changed("print of a tour");
    f.library.remove_folder(USER, a).unwrap();
    changed("removal");
    let b = f.folder(None, "b");
    f.put(None, b, &[("1.jpg", 1)]);
    changed("another owner");
    f.library.claim(USER.unwrap()).unwrap();
    changed("claim");
    f.library.delete_of(USER.unwrap()).unwrap();
    changed("account");
}

#[test]
fn the_places_of_all_owners_are_told_with_and_without_links() {
    let f = Fixture::new();
    assert_eq!(f.library.places_of_all().unwrap(), Vec::<PathBuf>::new());
    let (real, link) = (f.path("real"), f.dir.path().join("link"));
    std::os::unix::fs::symlink(&real, &link).unwrap();
    f.library.add_folder(None, &link).unwrap();
    f.folder(Some(Uuid::from_u128(1)), "other");
    let mut expected = vec![real, link, f.path("other")];
    expected.sort();
    let mut places = f.library.places_of_all().unwrap();
    places.sort();
    assert_eq!(places, expected);
}
