//! The small pictures.

use super::*;

#[test]
fn previews_are_small_jpegs() {
    if !has_ffmpeg() {
        return;
    }
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    fs::copy(
        Path::new(FIXTURES).join("heic/tiled-rotated.heic"),
        f.at("b.heic"),
    )
    .unwrap();
    draw_red(&f.at("large.png"), "1200x600");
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
    assert_eq!(size_of(&preview), "400,200");
}

#[test]
fn without_ffmpeg_the_next_reading_makes_the_previews() {
    if !has_ffmpeg() {
        return;
    }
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
    if !has_ffmpeg() {
        return;
    }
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
fn an_empty_preview_is_made_again() {
    if !has_ffmpeg() {
        return;
    }
    let f = Fixture::new();
    f.draw("a.jpg", "a");
    f.read_with(TOOLS, &|_| {});
    let preview = f.library.preview(&f.photo("a").unwrap().print);
    let whole = fs::read(&preview).unwrap();
    // As after a power cut.
    write(&preview, b"");
    assert_eq!(f.read_with(TOOLS, &|_| {}), (ReadEnd::Done, 1));
    assert!(fs::read(&preview).unwrap() == whole);
}

#[test]
fn a_preview_is_upright() {
    if !has_ffmpeg() {
        return;
    }
    let f = Fixture::new();
    let plain = f.dir.path().join("plain.jpg");
    draw_red(&plain, "1200x600");
    let turned = Field {
        tag: Tag::Orientation,
        ifd_num: In::PRIMARY,
        value: Value::Short(vec![6]),
    };
    let bytes = fs::read(&plain).unwrap();
    let bytes = [&bytes[..2], &segment(&[turned]), &bytes[2..]].concat();
    write(&f.at("a.jpg"), &bytes);
    assert_eq!(f.read_with(TOOLS, &|_| {}), (ReadEnd::Done, 1));
    let preview = f.library.preview(&f.photos()[0].print);
    assert_eq!(size_of(&preview), "200,400");
}

fn draw_red(path: &Path, size: &str) {
    let drawn = Command::new("ffmpeg")
        .args(["-v", "error", "-f", "lavfi", "-i"])
        .arg(format!("color=red:size={size}"))
        .args(["-frames:v", "1"])
        .arg(path)
        .status();
    assert!(drawn.unwrap().success());
}

/// Width and height as they are stored.
fn size_of(picture: &Path) -> String {
    let size = Command::new("ffprobe")
        .args(["-v", "error", "-show_entries", "stream=width,height"])
        .args(["-of", "csv=p=0"])
        .arg(picture)
        .output();
    String::from_utf8(size.unwrap().stdout)
        .unwrap()
        .trim()
        .to_owned()
}
