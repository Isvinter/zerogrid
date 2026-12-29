//! Reading again, stopping, and files that are not whole.

use super::*;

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
fn replaced_content_is_missing_after_everything_was_read() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.read();
    f.draw("a.jpg", "other");
    let half = drawn("");
    // One that is broken for good holds nothing back.
    write(&f.at("half.jpg"), &half[..half.len() / 2]);
    f.read();
    assert_eq!(f.state().left_out.unreadable, 1);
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
        anew: false,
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
        anew: false,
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
    // The other two are as they were.
    assert_eq!(f.read(), (ReadEnd::Done, 4));
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (4, 2));
}

#[test]
fn a_png_of_something_else_is_not_whole() {
    let f = Fixture::new();
    let end = b"\0\0\0\0IEND\xae\x42\x60\x82";
    let png = |kind: &[u8]| [b"\x89PNG\r\n\x1a\n\0\0\0\x02", kind, b"abcrc4", end].concat();
    write(&f.at("a.png"), &png(b"tEXt"));
    write(&f.at("b.png"), &png(b"\0\x01\x02\x03"));
    f.read();
    assert_eq!((f.photos().len(), f.state().left_out.unreadable), (1, 1));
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

#[test]
fn the_library_can_be_used_while_a_folder_is_read() {
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.draw("b.jpg", "b");
    // It would wait for ever if the reading held the lock.
    let (end, _) = f.read_with(NONE, &|_| drop(f.photos()));
    assert_eq!(end, ReadEnd::Done);
}
