//! What counts as a photo, and what is known of it.

use super::*;

#[test]
fn names_of_any_bytes_can_be_read() {
    if !has_ffmpeg() {
        return;
    }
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
