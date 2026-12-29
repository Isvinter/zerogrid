//! Folders that are not there, wholly or in part.

use super::*;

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
fn a_subfolder_that_cannot_be_read_loses_nothing() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("gone.jpg", "gone");
    f.draw("closed/b.jpg", "b");
    f.draw("closed/deep/c.jpg", "c");
    f.read();
    // Moved into the folder that cannot be read; its place has another photo.
    f.label("a");
    fs::rename(f.at("a.jpg"), f.at("closed/a.jpg")).unwrap();
    f.draw("a.jpg", "other");
    fs::remove_file(f.at("gone.jpg")).unwrap();
    if !close(&f.at("closed")) {
        return;
    }
    let end = f.read().0;
    let folder = f.state();
    let tidied = f.library.tidy(None).unwrap();
    open(&f.at("closed"));
    assert_eq!(end, ReadEnd::Done);
    // What is gone may be in there too.
    assert_eq!((folder.missing, folder.left_out.unreadable), (0, 1));
    assert_eq!((folder.photos, tidied), (3, 0));
    assert!(f.photo("b").is_some() && f.photo("c").is_some());
    assert_eq!(f.read(), (ReadEnd::Done, 1));
    assert_eq!(f.sentence("a").unwrap(), "a");
    assert_eq!((f.state().missing, f.library.tidy(None).unwrap()), (1, 1));
}

#[test]
fn a_photo_moved_to_a_closed_file_keeps_its_label() {
    // With the name of a photo, and with none.
    for name in ["b.jpg", "b"] {
        let f = Fixture::new();
        f.draw("a.jpg", "a");
        f.draw("other.jpg", "other");
        f.read();
        f.label("a");
        fs::rename(f.at("a.jpg"), f.at(name)).unwrap();
        if !close(&f.at(name)) {
            return;
        }
        f.read();
        assert_eq!(f.state().left_out.unreadable, 1, "{name}");
        assert_eq!((f.state().missing, f.library.tidy(None).unwrap()), (0, 0));
        open(&f.at(name));
        f.read();
        assert_eq!(f.sentence("a").unwrap(), "a");
    }
}

#[test]
fn a_known_file_that_is_closed_is_not_missing() {
    let f = Fixture::new();
    f.draw("a", "a");
    f.draw("b.jpg", "b");
    f.read();
    f.draw("a", "changed");
    if !close(&f.at("a")) {
        return;
    }
    f.read();
    let folder = f.state();
    assert_eq!((folder.photos, folder.missing), (2, 0));
    assert_eq!(folder.left_out.unreadable, 1);
}

/// Files with an I/O error, newer than all others, so that they come first.
fn add_bad(f: &Fixture, count: u64, extension: &str) {
    for n in 0..count {
        let name = format!("{BAD}{n}{extension}");
        f.draw(&name, &name);
        age(&f.at(&name), 5_000_000_000 + n);
    }
}

#[test]
fn some_bad_files_do_not_end_the_reading() {
    // With the name of a photo, and with none: then it is looked at for the list.
    for extension in [".jpg", ""] {
        for bad in [1, 9, 25] {
            let f = Fixture::new();
            f.draw("gone.jpg", "gone");
            f.read();
            fs::remove_file(f.at("gone.jpg")).unwrap();
            for n in 0..60 {
                f.draw(format!("{n}.jpg"), &n.to_string());
            }
            add_bad(&f, bad, extension);
            assert_eq!(f.read().0, ReadEnd::Done);
            assert_eq!(f.photos().len(), 60);
            // Now the good ones between them are known, and not read again.
            f.draw("new.jpg", "new");
            assert_eq!(f.read().0, ReadEnd::Done, "{bad}{extension}");
            assert!(f.photo("new").is_some());
            let folder = f.state();
            assert_eq!(folder.left_out.unreadable, bad as usize);
            // It may be one of the bad ones.
            assert_eq!((folder.state, folder.missing), (FolderState::Ready, 0));
        }
    }
}

#[test]
fn a_folder_where_nothing_can_be_read_is_away() {
    for (bad, end) in [(9, ReadEnd::Done), (10, ReadEnd::Away)] {
        for extension in [".jpg", ""] {
            let f = Fixture::new();
            add_bad(&f, bad, extension);
            assert_eq!(f.read().0, end, "{bad}{extension}");
        }
    }
}

#[test]
fn good_photos_behind_ten_bad_ones_are_read() {
    let f = Fixture::new();
    for name in ["a.jpg", "b.jpg"] {
        f.draw(name, name);
        age(&f.at(name), 1_000_000_000);
    }
    // Newer, so they come first.
    add_bad(&f, 10, ".jpg");
    assert_eq!(f.read().0, ReadEnd::Done);
    assert_eq!(f.photos().len(), 2);
}

#[test]
fn a_disk_that_fails_while_it_is_read_is_away() {
    for known in [0, 20] {
        let f = Fixture::new();
        for n in 0..known {
            f.draw(format!("old {n}.jpg"), &format!("old {n}"));
        }
        f.read();
        for n in 0..200 {
            f.draw(format!("{n}.jpg"), &n.to_string());
        }
        // The folder can still be listed, as from memory.
        let (end, done) = f.read_with(NONE, &|progress| {
            if progress.done == 1 {
                write(&f.at(FAILED_DISK), b"");
            }
        });
        assert_eq!(end, ReadEnd::Away);
        assert!(done < 40, "{done}");
        assert_eq!(f.state().missing, 0);
        assert!(f.photos().len() > known);
    }
}

#[test]
fn only_faults_in_a_row_count() {
    let mut faults = Faults::default();
    for _ in 0..3 {
        assert!((0..9).all(|_| !faults.one_more()));
        faults.none();
    }
    assert!((0..9).all(|_| !faults.one_more()));
    assert!(faults.one_more());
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

#[test]
fn a_folder_is_entered_to_see_whether_it_is_there() {
    let f = Fixture::new();
    for name in ["1.jpg", "2.jpg"] {
        f.draw(name, name);
    }
    f.read();
    let id = f.photos()[0].id;
    let is_there = |owner| f.library.is_folder_there(owner, id).unwrap();
    assert!(is_there(None));
    assert!(!is_there(Some(Uuid::from_u128(1))));
    // Pulled, though the last reading found it.
    let (path, aside) = (f.at(""), f.dir.path().join("aside"));
    fs::rename(&path, &aside).unwrap();
    assert!(!is_there(None));
    // An empty mount point, also with something else in it.
    fs::create_dir(&path).unwrap();
    assert!(!is_there(None));
    fs::write(path.join("note.txt"), "x").unwrap();
    assert!(!is_there(None));
    fs::remove_dir_all(&path).unwrap();
    // Back, though the last reading did not find it.
    assert_eq!(f.read().0, ReadEnd::Away);
    fs::rename(&aside, &path).unwrap();
    assert!(is_there(None));
    // The disk answers, but nothing on it can be read.
    fs::write(f.at(FAILED_DISK), "").unwrap();
    assert!(!is_there(None));
    fs::remove_file(f.at(FAILED_DISK)).unwrap();
    // Only the files are gone: others are there, known or not.
    fs::remove_file(f.at("1.jpg")).unwrap();
    assert!(is_there(None));
    fs::rename(f.at("2.jpg"), f.at("3.jpg")).unwrap();
    assert!(is_there(None));
    f.read();
    assert!(is_there(None), "its file counts as missing by now");
}

#[test]
fn a_photo_without_its_file_tells_whether_its_folder_went() {
    let f = Fixture::new();
    for name in ["a", "b", "c"] {
        f.draw(format!("{name}.jpg"), name);
    }
    f.read();
    let [a, b] = ["a", "b"].map(|name| f.photo(name).unwrap().id);
    let mut seen = Seen::default();
    let mut gone = |photo| f.library.folders_gone(None, photo, &mut seen).unwrap();
    // Its file is there, or only that is gone.
    assert!(gone(a).is_empty());
    fs::remove_file(f.at("a.jpg")).unwrap();
    assert!(gone(a).is_empty());
    assert_eq!(f.state().state, FolderState::Ready);
    // The disk fails: the files still seem to be there.
    write(&f.at(FAILED_DISK), b"");
    assert_eq!(gone(b), [f.folder]);
    assert_eq!(f.state().state, FolderState::Away);
    // Also if that is known already, as from a reading.
    assert_eq!(gone(b), [f.folder]);
    fs::remove_file(f.at(FAILED_DISK)).unwrap();
    f.read();
    assert_eq!(f.state().state, FolderState::Ready);
    // It is gone altogether, though it was found there before.
    assert!(gone(b).is_empty());
    fs::rename(f.at(""), f.dir.path().join("off")).unwrap();
    let theirs = f
        .library
        .folders_gone(Some(Uuid::from_u128(1)), b, &mut Seen::default());
    assert!(theirs.unwrap().is_empty());
    assert_eq!(gone(b), [f.folder]);
    // Only the deleted one is missing.
    assert_eq!((f.state().state, f.state().missing), (FolderState::Away, 1));
}

#[test]
fn one_file_that_cannot_be_read_is_no_folder_that_went() {
    let f = Fixture::new();
    f.draw("good.jpg", "good");
    f.draw("bad.jpg", "bad");
    f.read();
    let photo = f.photo("bad").unwrap().id;
    if !close(&f.at("bad.jpg")) {
        return;
    }
    let gone = f.library.folders_gone(None, photo, &mut Seen::default());
    assert!(gone.unwrap().is_empty());
    assert_eq!(f.state().state, FolderState::Ready);
}
