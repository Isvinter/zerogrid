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

/// Reading this file fails as one of a disk that was pulled out.
#[cfg(target_os = "linux")]
#[test]
fn a_disk_that_fails_is_away() {
    let f = Fixture::new();
    let place = Place::of(Path::new("/proc/self")).unwrap();
    let photo = Found {
        path: "mem".into(),
        mtime_ns: 0,
        print: None,
    };
    let stop = AtomicBool::new(false);
    let job = Job {
        skip: &[],
        stop: &stop,
        tell: &|_| {},
        tools: NONE,
    };
    let end = f.library.read_photos(&place, &[photo], &job, &|_| Ok(()));
    assert!(matches!(end, Ok(Err(ReadEnd::Away))));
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
