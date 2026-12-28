//! Which files and folders could not be read.

use super::*;

fn paths(f: &Fixture) -> Vec<PathBuf> {
    f.library.unreadable(None, f.folder).unwrap()
}

#[test]
fn what_cannot_be_read_is_known_by_its_path() {
    let f = Fixture::new();
    f.draw("good.jpg", "good");
    f.draw("half", "half");
    f.read();
    // At the list and at the reading: known and now empty, broken, on a bad place
    // with the name of a photo and with none, and no text.
    write(&f.at("half"), b"");
    write(&f.at("z.jpg"), b"no picture");
    let bad = [format!("sub/{BAD}1.jpg"), format!("sub/{BAD}2")];
    for name in &bad {
        f.draw(name, name);
    }
    let no_text = PathBuf::from(OsStr::from_bytes(b"a\xff.jpg"));
    write(&f.at(&no_text), b"no picture");
    assert_eq!(f.read().0, ReadEnd::Done);
    let [bad1, bad2] = bad.map(PathBuf::from);
    assert_eq!(
        paths(&f),
        [no_text, "half".into(), bad1, bad2, "z.jpg".into()]
    );
    assert_eq!(f.state().left_out.unreadable, 5);

    // The next reading has a list of its own.
    for gone in ["half", "z.jpg", "sub"] {
        let _ = fs::remove_file(f.at(gone));
        let _ = fs::remove_dir_all(f.at(gone));
    }
    f.read();
    assert_eq!(paths(&f).len(), 1);
    assert_eq!(f.state().left_out.unreadable, 1);
}

#[test]
fn a_closed_folder_is_named_itself() {
    let f = Fixture::new();
    f.draw("closed/deep/a.jpg", "a");
    f.draw("b.jpg", "b");
    if !close(&f.at("closed")) {
        return;
    }
    f.read();
    open(&f.at("closed"));
    assert_eq!(paths(&f), [PathBuf::from("closed")]);
}

#[test]
fn of_many_only_the_first_are_named_but_all_counted() {
    let f = Fixture::new();
    for n in 0..520 {
        write(&f.at(format!("{n:03}.jpg")), b"no picture");
    }
    f.read();
    let named = paths(&f);
    assert_eq!((named.len(), f.state().left_out.unreadable), (500, 520));
    assert_eq!(named[0], PathBuf::from("000.jpg"));
    assert_eq!(named[499], PathBuf::from("499.jpg"));
}

#[test]
fn a_reading_that_does_not_end_leaves_the_list() {
    let f = Fixture::new();
    write(&f.at("a.jpg"), b"no picture");
    f.read();
    let as_before = |f: &Fixture| {
        assert_eq!(paths(f), [PathBuf::from("a.jpg")]);
        assert_eq!(f.state().left_out.unreadable, 1);
    };
    for n in 0..20 {
        write(&f.at(format!("b{n}.jpg")), b"no picture");
    }
    let stop = AtomicBool::new(false);
    let job = Job {
        skip: &[],
        stop: &stop,
        tell: &|progress| stop.store(progress.done >= 5, Ordering::Relaxed),
        tools: NONE,
    };
    let end = f.library.read_with(None, f.folder, &job).unwrap();
    assert_eq!(end, ReadEnd::Stopped);
    as_before(&f);
    fs::rename(f.at(""), f.dir.path().join("off")).unwrap();
    assert_eq!(f.read().0, ReadEnd::Away);
    as_before(&f);
}

#[test]
fn the_list_is_of_the_owner_and_goes_with_the_folder() {
    let f = Fixture::new();
    write(&f.at("a.jpg"), b"no picture");
    f.read();
    let other = Some(Uuid::from_u128(1));
    let asked = f.library.unreadable(other, f.folder);
    assert_eq!(asked, Err(LibraryError::NotFound));
    f.library.remove_folder(None, f.folder).unwrap();
    let asked = f.library.unreadable(None, f.folder);
    assert_eq!(asked, Err(LibraryError::NotFound));
    let db = rusqlite::Connection::open(f.dir.path().join("data/photos.sqlite")).unwrap();
    let left = db.query_row("SELECT count(*) FROM unreadable", [], |row| row.get(0));
    assert_eq!(left, Ok(0));
}
