#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// The one of the crate that asks Ollama.
#[allow(dead_code)]
#[path = "../../../crates/ollama-model/src/server.rs"]
mod server;

#[path = "cli/calendar.rs"]
mod calendar;
#[path = "cli/review.rs"]
mod review;

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, ErrorKind};
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use core_app::{App, AppListener, MediaInput, MediaKind, MediaSource, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_storage::{AccountRow, Storage};
use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use serde_json::{Value as Json, json};
use tempfile::TempDir;
use uuid::Uuid;

use server::{Nobody, Reply, Request, Server, always_thinks, says, sees, status};

const BASE: &str = "de.zeibig.zerogrid.base";
const REFUSED: &str = "Datenordner von Base";

struct Quiet;
impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// A home of its own for each test, so that the real one is never looked at.
struct Home(TempDir);

impl Home {
    fn new() -> Home {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("home/.local/share")).unwrap();
        fs::create_dir(dir.path().join("xdg")).unwrap();
        Home(dir)
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn command(&self) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_book-cli"));
        command
            .current_dir(self.0.path())
            .env("HOME", self.path("home"))
            .env("XDG_DATA_HOME", self.path("xdg"))
            .env_remove("OUTDOOR_DATA_DIR")
            .env("TZ", "UTC");
        command
    }

    fn run(&self, args: &[&str]) -> Output {
        self.command().args(args).output().unwrap()
    }

    fn json(&self, file: &str) -> Json {
        serde_json::from_slice(&fs::read(self.path(file)).unwrap()).unwrap()
    }
}

fn text(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn stdout(o: &Output) -> String {
    String::from_utf8(o.stdout.clone()).unwrap()
}

fn stderr(o: &Output) -> String {
    String::from_utf8(o.stderr.clone()).unwrap()
}

#[track_caller]
fn fails(o: &Output, says: &str) {
    assert_eq!(o.status.code(), Some(1), "{}{}", stdout(o), stderr(o));
    assert!(stderr(o).starts_with("Fehler: "), "{}", stderr(o));
    assert!(stderr(o).contains(says), "{}", stderr(o));
}

#[track_caller]
fn succeeds(o: &Output) {
    assert!(o.status.success(), "{}{}", stdout(o), stderr(o));
}

/// Without them a test would show nothing.
#[track_caller]
fn needs_ffmpeg() {
    for tool in ["ffmpeg", "ffprobe"] {
        let found = Command::new(tool).arg("-version").output();
        assert!(
            found.is_ok_and(|o| o.status.success()),
            "This test needs {tool}. To install it: sudo apt install ffmpeg"
        );
    }
}

/// A photo of 1200 x 900 with a pattern of its own, taken at `time`.
fn photo(file: &Path, seed: u32, time: Option<&str>) {
    photo_at(file, seed, time, None);
}

/// The same, taken at a place in the north and east.
fn photo_at(file: &Path, seed: u32, time: Option<&str>, place: Option<[f64; 2]>) {
    let picture = RgbImage::from_fn(1200, 900, |x, y| {
        let cell = (x / 100 * (seed * 7 + 3) + y / 100 * (seed * 5 + 1)) % 11;
        // The pattern comes again after 11, the photo must not.
        let blue = y / 4 + seed / 11 * 3;
        image::Rgb([(cell * 20) as u8, (x / 5) as u8, blue as u8])
    });
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&picture)
        .unwrap();
    let text = |tag, text: &str| Field {
        tag,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![text.as_bytes().to_vec()]),
    };
    let degrees = |tag, value: f64| {
        let whole = Rational {
            num: (value * 1e7).round() as u32,
            denom: 10_000_000,
        };
        let none = Rational { num: 0, denom: 1 };
        Field {
            tag,
            ifd_num: In::PRIMARY,
            value: Value::Rational(vec![whole, none, none]),
        }
    };
    let mut fields = Vec::new();
    fields.extend(time.map(|time| text(Tag::DateTimeOriginal, time)));
    if let Some([lat, lon]) = place {
        fields.push(text(Tag::GPSLatitudeRef, "N"));
        fields.push(degrees(Tag::GPSLatitude, lat));
        fields.push(text(Tag::GPSLongitudeRef, "E"));
        fields.push(degrees(Tag::GPSLongitude, lon));
    }
    if !fields.is_empty() {
        let mut writer = Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let tiff = tiff.into_inner();
        let mut head = vec![0xFF, 0xD8, 0xFF, 0xE1];
        head.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        head.extend(b"Exif\0\0");
        head.extend(tiff);
        jpeg.splice(..2, head);
    }
    fs::write(file, jpeg).unwrap();
}

fn gpx(name: &str) -> String {
    format!(
        r#"<gpx version="1.1"><trk><name>{name}</name><type>hiking</type><trkseg>
        <trkpt lat="10" lon="20"><ele>500</ele><time>2013-07-13T08:00:00Z</time></trkpt>
        <trkpt lat="10.01" lon="20.01"><ele>700</ele><time>2013-07-13T09:00:00Z</time></trkpt>
        <trkpt lat="10.02" lon="20"><ele>650</ele><time>2013-07-13T10:00:00Z</time></trkpt>
        </trkseg></trk></gpx>"#
    )
}

/// Five photos and a track.
fn photo_folder(home: &Home) -> PathBuf {
    let dir = home.path("Sommer");
    fs::create_dir(&dir).unwrap();
    for i in 0..5 {
        let time = format!("2013:07:13 08:{:02}:00", i * 10 + 5);
        photo(&dir.join(format!("{i}.jpg")), i, Some(&time));
    }
    fs::write(dir.join("walk.gpx"), gpx("Up")).unwrap();
    dir
}

/// All files and links below `dir` with what is in them and when they changed.
fn snapshot(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut all = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let changed = path.symlink_metadata().unwrap().modified().unwrap();
        if path.is_dir() && !path.is_symlink() {
            all.extend(snapshot(&path));
            all.insert(path, (Vec::new(), changed));
        } else {
            let content = match fs::read_link(&path) {
                Ok(target) => target.into_os_string().into_encoded_bytes(),
                Err(_) => fs::read(&path).unwrap(),
            };
            all.insert(path, (content, changed));
        }
    }
    all
}

fn open(data: &Path) -> App {
    fs::create_dir_all(data).unwrap();
    App::open(&data.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap()
}

fn tour(app: &App, name: &str) -> Uuid {
    app.import_gpx(&gpx(name), None).unwrap()[0].id
}

fn add_photo(app: &App, tour: Uuid, seed: u32, time: &str) -> Uuid {
    let name = format!("media/{seed}.jpg");
    photo(
        &app.media_dir().join(format!("{seed}.jpg")),
        seed,
        Some(time),
    );
    let input = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some(name),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    app.add_track_media(tour, None, input).unwrap().record.id
}

/// A data folder as Base has it, for the tests of the refusal. Its database is
/// none, so opening it would fail or change it.
fn live(folder: &Path) -> PathBuf {
    let live = folder.join(BASE);
    fs::create_dir_all(live.join("media")).unwrap();
    fs::write(live.join("outdoor.sqlite"), "of the running Base").unwrap();
    live
}

/// Runs `run`, which works in the folder "arbeit", and again with a link in place of
/// what is in there: its file `state`, each of its `folders`, or something in these.
fn links_are_refused(home: &Home, state: &str, folders: &[&str], run: &dyn Fn(&str) -> Output) {
    succeeds(&run("a.pdf"));
    let away = home.path("woanders");
    fs::create_dir(&away).unwrap();
    let refused = |what: &str| {
        let before = snapshot(&away);
        fails(&run("b.pdf"), "ist ein Link");
        assert_eq!(snapshot(&away), before, "{what}");
        assert!(!home.path("b.pdf").exists());
    };
    for name in [&[state], folders].concat() {
        let (inside, outside) = (home.path("arbeit").join(name), away.join(name));
        fs::rename(&inside, &outside).unwrap();
        symlink(&outside, &inside).unwrap();
        refused(name);
        fs::remove_file(&inside).unwrap();
        fs::rename(&outside, &inside).unwrap();
    }
    for name in folders {
        let link = home.path("arbeit").join(name).join("link");
        symlink(away.join("neu"), &link).unwrap();
        refused(name);
        fs::remove_file(link).unwrap();
    }
    succeeds(&run("b.pdf"));
}

#[test]
fn a_folder_becomes_a_pdf() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    fs::create_dir(home.path("out")).unwrap();
    let o = home.run(&["folder", text(&folder), "-o", "out/buch.pdf"]);
    succeeds(&o);
    let pdf = fs::read(home.path("out/buch.pdf")).unwrap();
    assert!(pdf.starts_with(b"%PDF"));
    assert!(stdout(&o).contains("5 Fotos"), "{}", stdout(&o));
    // Cover, a day, the route, back cover.
    assert!(stdout(&o).contains("6 Seiten"), "{}", stdout(&o));
    assert_eq!(stderr(&o), "");
    // Nothing else is left beside it.
    assert_eq!(snapshot(&home.path("out")).len(), 1);
}

#[test]
fn what_is_not_in_the_book_is_told() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = home.path("Fotos");
    fs::create_dir(&folder).unwrap();
    photo(&folder.join("a.jpg"), 1, Some("2013:07:13 09:00:00"));
    fs::write(folder.join("b.mov"), "").unwrap();
    fs::write(folder.join("2013-07-13 a.txt"), "x".repeat(161)).unwrap();
    fs::write(folder.join("2013-07-13 b.txt"), "Kurz.").unwrap();
    fs::write(folder.join("2013-07-13 c.txt"), "Auch kurz.").unwrap();
    let o = home.run(&["folder", text(&folder), "-o", "buch.pdf"]);
    succeeds(&o);
    let told = stdout(&o);
    let (_, missing) = told.split_once("Nicht alles ist im Buch:").unwrap();
    assert!(
        missing.contains("  2 Notizen stehen nicht im Buch: "),
        "{told}"
    );
    assert!(missing.contains("(.mov)"), "{told}");
}

#[test]
fn the_folder_of_base_is_refused() {
    let home = Home::new();
    for data_home in ["home/.local/share", "xdg"] {
        let live = live(&home.path(data_home));
        let link = home.path("link");
        symlink(&live, &link).unwrap();
        let linked_parent = home.path("linked-parent");
        symlink(home.path(data_home), &linked_parent).unwrap();
        let before = snapshot(&live);
        let first = data_home.split('/').next().unwrap();
        let relative = format!("{first}/../{data_home}/{BASE}");
        let ways = [
            live.clone(),
            link.clone(),
            linked_parent.join(BASE),
            PathBuf::from(relative),
            live.join("media"),
            home.path(data_home),
            linked_parent.clone(),
            home.path(""),
        ];
        for way in &ways {
            for more in [&["--list"][..], &["--tour", "Up", "-o", "buch.pdf"][..]] {
                let args = [&["tours", "--data", text(way)][..], more].concat();
                fails(&home.run(&args), REFUSED);
            }
        }
        assert!(!home.path("buch.pdf").exists());
        assert_eq!(snapshot(&live), before);
        fs::remove_file(link).unwrap();
        fs::remove_file(linked_parent).unwrap();
        fs::remove_dir_all(live).unwrap();
    }
}

#[test]
fn a_place_for_the_folder_of_base_is_refused_before_there_is_one() {
    let home = Home::new();
    fs::write(home.path("home/.local/outdoor.sqlite"), "").unwrap();
    let data = home.path("home/.local");
    fails(
        &home.run(&["tours", "--data", text(&data), "--list"]),
        REFUSED,
    );
    let missing = home.run(&["tours", "--data", "nowhere", "--list"]);
    fails(&missing, "nowhere");
}

#[test]
fn a_folder_of_base_that_is_a_link_is_refused_from_both_sides() {
    let home = Home::new();
    let target = live(&home.path("disk/deep"));
    let share = home.path("home/.local/share");
    symlink(&target, share.join(BASE)).unwrap();
    // A stray database, so that only the check of the place can refuse them.
    let holders = [
        home.path("home/.local"),
        home.path("home"),
        home.path("disk"),
    ];
    for holder in &holders {
        fs::write(holder.join("outdoor.sqlite"), "").unwrap();
    }
    let before = snapshot(&home.path(""));
    let places = [
        target.clone(),
        target.join("media"),
        share.join(BASE),
        share,
    ];
    for place in places.iter().chain(&holders) {
        fails(
            &home.run(&["tours", "--data", text(place), "--list"]),
            REFUSED,
        );
    }
    assert_eq!(snapshot(&home.path("")), before);
}

#[test]
fn a_link_above_the_folder_of_base_is_refused_too() {
    let home = Home::new();
    live(&home.path("disk/share"));
    fs::remove_dir(home.path("home/.local/share")).unwrap();
    symlink(home.path("disk/share"), home.path("home/.local/share")).unwrap();
    fs::write(home.path("home/.local/outdoor.sqlite"), "").unwrap();
    let before = snapshot(&home.path(""));
    let o = home.run(&["tours", "--data", "home/.local", "--list"]);
    fails(&o, REFUSED);
    assert_eq!(snapshot(&home.path("")), before);
}

#[test]
fn the_folder_base_was_told_to_use_is_refused() {
    let home = Home::new();
    let own = home.path("own/data");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("outdoor.sqlite"), "of the running Base").unwrap();
    let before = snapshot(&own);
    for (set, data) in [
        (text(&own), text(&own)),
        ("own/data", "own"),
        (text(&own), "own/data"),
    ] {
        let args = ["tours", "--data", data, "--list"];
        let mut command = home.command();
        let o = command.args(args).env("OUTDOOR_DATA_DIR", set).output();
        fails(&o.unwrap(), REFUSED);
    }
    assert_eq!(snapshot(&own), before);
}

#[test]
fn the_database_itself_is_not_the_folder() {
    let home = Home::new();
    drop(open(&home.path("copy")));
    let o = home.run(&["tours", "--data", "copy/outdoor.sqlite", "--list"]);
    fails(&o, "Gemeint ist der Ordner");
}

#[test]
fn a_copy_that_leads_into_the_folder_of_base_is_refused() {
    let home = Home::new();
    let live = live(&home.path("xdg"));
    let before = snapshot(&live);
    let refused = |name: &str, link: &dyn Fn(&Path)| {
        let copy = home.path(name);
        fs::create_dir(&copy).unwrap();
        link(&copy);
        fails(&home.run(&["tours", "--data", name, "--list"]), REFUSED);
    };
    let database = live.join("outdoor.sqlite");
    refused("a", &|copy| {
        symlink(&database, copy.join("outdoor.sqlite")).unwrap();
    });
    refused("b", &|copy| {
        fs::hard_link(&database, copy.join("outdoor.sqlite")).unwrap();
    });
    refused("c", &|copy| {
        fs::write(copy.join("outdoor.sqlite"), "").unwrap();
        symlink(live.join("media"), copy.join("media")).unwrap();
    });
    assert_eq!(snapshot(&live), before);
}

#[test]
fn nothing_is_written_into_the_folder_of_base() {
    let home = Home::new();
    let folder = photo_folder(&home);
    let live = live(&home.path("xdg"));
    let before = snapshot(&live);
    let inside = live.join("new");
    let pdf = live.join("buch.pdf");
    let folder = text(&folder);
    for args in [
        &["-o", text(&pdf)][..],
        &["-o", "buch.pdf", "--keep", text(&inside)],
        &["-o", "buch.pdf", "--png", text(&inside)],
    ] {
        fails(&home.run(&[&["folder", folder], args].concat()), REFUSED);
    }
    let photos = live.join("media");
    let o = home.run(&["folder", text(&photos), "-o", "buch.pdf"]);
    fails(&o, REFUSED);
    assert_eq!(snapshot(&live), before);
    assert!(!home.path("buch.pdf").exists());
}

/// `media` of Base may lie on another disk.
#[test]
fn nothing_is_written_where_links_of_the_folder_of_base_lead() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let live = live(&home.path("xdg"));
    let media = home.path("platte/media");
    fs::create_dir_all(&media).unwrap();
    fs::remove_dir(live.join("media")).unwrap();
    symlink(&media, live.join("media")).unwrap();
    // As a program leaves it that locks a folder.
    symlink("nowhere", live.join("lock")).unwrap();
    drop(open(&home.path("kopie")));
    let book = ["folder", text(&folder)];
    let calendar = ["calendar", text(&folder), "--begin", "2028-01", "--plain"];
    let review = "rueckblick --data kopie --jahr 2025 --art outdoor --ohne-modell";
    let review: Vec<&str> = review.split(' ').collect();
    for command in [&book[..], &calendar, &review] {
        let inside = [command, &["-o", "platte/media/a.pdf"]].concat();
        fails(&home.run(&inside), REFUSED);
    }
    for command in [&calendar[..], &review] {
        let inside = [command, &["-o", "a.pdf", "--work", "platte/media/neu"]].concat();
        fails(&home.run(&inside), REFUSED);
    }
    assert!(snapshot(&media).is_empty());
    succeeds(&home.run(&[&book[..], &["-o", "platte/a.pdf"]].concat()));
}

/// As `cp -r` copies a folder with links. Opening a copy tidies many of its folders.
#[test]
fn a_copy_may_share_only_media_and_maps_with_base() {
    let home = Home::new();
    let live = live(&home.path("xdg"));
    drop(open(&home.path("kopie")));
    fs::remove_dir(home.path("kopie/media")).unwrap();
    fs::remove_dir(live.join("media")).unwrap();
    let shared = ["media", "regions"];
    let own = [
        "photo-previews",
        "photo-faces",
        "flights",
        "outbox",
        "sync",
        "of a later Base",
    ];
    for name in [&own[..], &shared].concat() {
        let place = home.path("platte").join(name);
        fs::create_dir_all(place.join("new")).unwrap();
        fs::write(place.join("new/a.jpg"), "of the running Base").unwrap();
        symlink(place, live.join(name)).unwrap();
    }
    let platte = home.path("platte");
    // What a Base is writing just now; to another program they are leftovers.
    let tour = "01a2ca74-e131-746a-9443-a0b48a16c480";
    for half in [
        format!("flights/{tour}.igc.{}.part", tour.replace('-', "")),
        format!("outbox/{tour}.zip.part"),
    ] {
        fs::write(platte.join(half), "half").unwrap();
    }
    let before = snapshot(&platte);
    let review = "rueckblick --data kopie --jahr 2025 --art outdoor --liste";
    let review: Vec<&str> = review.split(' ').collect();
    for name in own {
        // To the same place, into it, or to what it lies in.
        for target in [
            platte.join(name),
            platte.join(name).join("new"),
            platte.clone(),
        ] {
            let link = home.path("kopie").join(name);
            symlink(&target, &link).unwrap();
            for command in [&["tours", "--data", "kopie", "--list"][..], &review] {
                let o = home.run(command);
                fails(&o, REFUSED);
                assert!(stderr(&o).contains(name), "{}", stderr(&o));
            }
            assert_eq!(snapshot(&platte), before, "{name}");
            fs::remove_file(link).unwrap();
        }
    }
    // What is only read may be shared, as it can be large.
    for name in shared {
        let link = home.path("kopie").join(name);
        let _ = fs::remove_dir(&link);
        symlink(platte.join(name), link).unwrap();
    }
    succeeds(&home.run(&review));
    assert_eq!(snapshot(&platte), before);
}

/// The library of Base lies on another disk, and that of the copy is a link to it.
#[test]
fn a_copy_whose_library_is_that_of_base_is_refused() {
    let home = Home::new();
    let live = live(&home.path("xdg"));
    drop(open(&home.path("kopie")));
    let platte = home.path("platte");
    fs::create_dir(&platte).unwrap();
    for name in ["photos.sqlite", "photos.sqlite-wal"] {
        fs::write(platte.join(name), "of the running Base").unwrap();
        let _ = fs::remove_file(live.join(name));
        symlink(platte.join(name), live.join(name)).unwrap();
        let link = home.path("kopie").join(name);
        let _ = fs::remove_file(&link);
        symlink(platte.join(name), &link).unwrap();
        let before = snapshot(&platte);
        fails(&home.run(&["tours", "--data", "kopie", "--list"]), REFUSED);
        assert_eq!(snapshot(&platte), before, "{name}");
        fs::remove_file(link).unwrap();
    }
}

#[test]
fn a_folder_without_a_database_stays_as_it_is() {
    let home = Home::new();
    fs::create_dir(home.path("copy")).unwrap();
    for more in [&["--list"][..], &["--tour", "Up", "-o", "buch.pdf"][..]] {
        let o = home.run(&[&["tours", "--data", "copy"], more].concat());
        fails(&o, "outdoor.sqlite");
    }
    assert!(snapshot(&home.path("copy")).is_empty());
}

#[test]
fn an_existing_pdf_is_not_replaced() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let pdf = home.path("buch.pdf");
    fs::write(&pdf, "an older book").unwrap();
    let args = ["folder", text(&folder), "-o", "buch.pdf"];
    fails(&home.run(&args), "--force");
    assert_eq!(fs::read(&pdf).unwrap(), b"an older book");
    succeeds(&home.run(&[&args[..], &["--force"]].concat()));
    assert!(fs::read(&pdf).unwrap().starts_with(b"%PDF"));
}

#[test]
fn only_a_pdf_in_a_folder_that_is_there_is_written() {
    let home = Home::new();
    let folder = photo_folder(&home);
    let before = snapshot(&folder);
    let photo = folder.join("0.jpg");
    let run = |target: &str| home.run(&["folder", text(&folder), "--force", "-o", target]);
    fails(&run(text(&photo)), ".pdf");
    fails(&run("nowhere/buch.pdf"), "nowhere");
    fails(&home.run(&["folder", text(&folder)]), "-o");
    // Neither do the copies go to where there is something already.
    for option in ["--keep", "--png"] {
        let args = ["folder", text(&folder), "-o", "buch.pdf", option];
        fails(&home.run(&[&args[..], &[text(&folder)]].concat()), "leer");
    }
    assert_eq!(snapshot(&folder), before);
}

#[test]
fn the_photos_are_not_changed() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let before = snapshot(&folder);
    succeeds(&home.run(&["folder", text(&folder), "-o", "buch.pdf", "--print"]));
    assert_eq!(snapshot(&folder), before);
}

#[test]
fn a_photo_that_cannot_be_read_does_not_stop_the_book() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    fs::write(folder.join("broken.jpg"), "not a picture").unwrap();
    fs::write(folder.join("broken.gpx"), "<gpx><trk>").unwrap();
    let o = home.run(&["folder", text(&folder), "-o", "buch.pdf"]);
    succeeds(&o);
    let out = stdout(&o);
    assert!(
        out.contains("broken.jpg: Dieses Foto lässt sich nicht lesen"),
        "{out}"
    );
    assert!(
        out.contains("broken.gpx: Diese GPX-Datei lässt sich nicht lesen"),
        "{out}"
    );
}

#[test]
fn a_folder_without_anything_readable_gives_no_book() {
    needs_ffmpeg();
    let home = Home::new();
    fs::create_dir(home.path("photos")).unwrap();
    let run = || home.run(&["folder", "photos", "-o", "buch.pdf"]);
    fails(&run(), "nichts");
    fs::write(home.path("photos/broken.jpg"), "not a picture").unwrap();
    let o = run();
    fails(&o, "nichts");
    assert!(stderr(&o).contains("broken.jpg"), "{}", stderr(&o));
    assert!(!home.path("buch.pdf").exists());
}

#[test]
fn a_tour_becomes_a_pdf_with_pictures_and_copies() {
    needs_ffmpeg();
    let home = Home::new();
    let app = open(&home.path("copy"));
    let id = tour(&app, "Über den Grat");
    let near = add_photo(&app, id, 1, "2013:07:13 08:30:00");
    let far = add_photo(&app, id, 2, "2013:07:20 08:30:00");
    drop(app);
    let media = snapshot(&home.path("copy/media"));
    let run = |more: &[&str]| {
        let args = ["tours", "--data", "copy", "--tour", "über den grat"];
        home.run(&[&args[..], more].concat())
    };
    let o = run(&[
        "-o",
        "buch.pdf",
        "--keep",
        "kept",
        "--png",
        "pages",
        "--title",
        "Mein Sommer",
        "--amount",
        "kurz",
    ]);
    succeeds(&o);
    assert!(
        stdout(&o).contains("1 Foto ist von einem anderen Tag, mit --other-days kommt es mit"),
        "{}",
        stdout(&o)
    );
    assert!(
        fs::read(home.path("buch.pdf"))
            .unwrap()
            .starts_with(b"%PDF")
    );

    let json = fs::read_to_string(home.path("kept/book.json")).unwrap();
    assert!(
        !json.contains(text(&home.path(""))) && !json.contains("media"),
        "{json}"
    );
    let book: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(book["title"]["edited"], "Mein Sommer");
    assert_eq!(book["title"]["suggested"], "Über den Grat");
    assert_eq!(book["amount"], "Short");
    assert!(home.path(&format!("kept/photos/{near}.jpg")).is_file());
    // The folder, too.
    assert_eq!(snapshot(&home.path("kept")).len(), 3);

    let pages: Vec<_> = snapshot(&home.path("pages")).into_iter().collect();
    assert_eq!(pages.len(), 6);
    assert!(pages[0].0.ends_with("seite-01.png") && pages[5].0.ends_with("seite-06.png"));
    let size = |png: &[u8]| {
        let side = |at: usize| u32::from_be_bytes(png[at..at + 4].try_into().unwrap());
        (side(16), side(20))
    };
    // 297 x 210 mm at 100 dpi.
    let (w, h) = size(&pages[0].1.0);
    assert!(w.abs_diff(1169) <= 1 && h.abs_diff(827) <= 1, "{w} x {h}");

    let o = run(&[
        "-o",
        "alle.pdf",
        "--other-days",
        "--print",
        "--keep",
        "all",
        "--png",
        "bleed",
    ]);
    succeeds(&o);
    assert!(home.path(&format!("all/photos/{far}.jpg")).is_file());
    // 3 mm more on each side.
    let (w, _) = size(&fs::read(home.path("bleed/seite-01.png")).unwrap());
    assert!(w.abs_diff(1193) <= 1, "{w}");
    assert_eq!(snapshot(&home.path("copy/media")), media);
}

#[test]
fn the_list_shows_each_tour_with_its_id() {
    let home = Home::new();
    let app = open(&home.path("copy"));
    let first = tour(&app, "Up");
    let second = tour(&app, "Down");
    add_photo(&app, first, 1, "2013:07:13 08:30:00");
    drop(app);
    let o = home.run(&["tours", "--data", "copy", "--list"]);
    succeeds(&o);
    let out = stdout(&o);
    let line = |id: Uuid| {
        let id = id.to_string();
        out.lines().find(|l| l.contains(&id)).unwrap().to_owned()
    };
    for part in ["13.07.2013", "Up", "1 Foto"] {
        assert!(line(first).contains(part), "{out}");
    }
    assert!(
        line(second).contains("Down") && line(second).contains("0 Fotos"),
        "{out}"
    );
}

#[test]
fn a_name_of_several_tours_is_an_error_that_lists_them() {
    let home = Home::new();
    let app = open(&home.path("copy"));
    let ids = [tour(&app, "Up"), tour(&app, "up")];
    let other = tour(&app, "Down");
    drop(app);
    let run = |name: &str| {
        let args = ["tours", "--data", "copy", "-o", "buch.pdf", "--tour", name];
        home.run(&args)
    };
    needs_ffmpeg();
    let o = run("UP");
    fails(&o, "13.07.2013");
    for id in ids {
        assert!(stderr(&o).contains(&id.to_string()), "{}", stderr(&o));
    }
    assert!(!stderr(&o).contains(&other.to_string()));
    fails(&run("Nowhere"), "Nowhere");
    assert!(!home.path("buch.pdf").exists());
    succeeds(&run(&ids[1].to_string()));
}

#[test]
fn an_exact_name_wins_and_an_id_may_be_in_capitals() {
    needs_ffmpeg();
    let home = Home::new();
    let app = open(&home.path("copy"));
    let exact = tour(&app, "Up");
    tour(&app, "UP");
    let igc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights/gaggle.igc");
    app.import_flight(&igc, core_app::FlightMode::Default)
        .unwrap();
    let tracks = app.list_tracks().unwrap();
    let flight = tracks
        .iter()
        .find(|t| t.activity.as_str() == "flight")
        .unwrap()
        .id;
    app.rename_track(flight, "up").unwrap();
    drop(app);
    let run = |wanted: &str, pdf: &str| {
        home.run(&["tours", "--data", "copy", "--tour", wanted, "-o", pdf])
    };
    succeeds(&run("Up", "a.pdf"));
    succeeds(&run(&exact.to_string().to_uppercase(), "b.pdf"));
    // Written like none of them.
    let o = run("uP", "c.pdf");
    fails(&o, "mehrere");
    let err = stderr(&o);
    let flights: Vec<_> = err.lines().filter(|l| l.contains("Flug")).collect();
    assert_eq!(flights.len(), 1, "{err}");
    assert!(flights[0].contains(&flight.to_string()), "{err}");
}

#[test]
fn a_flight_is_named_as_such() {
    needs_ffmpeg();
    let home = Home::new();
    let app = open(&home.path("copy"));
    let igc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights/gaggle.igc");
    app.import_flight(&igc, core_app::FlightMode::Default)
        .unwrap();
    let flight = app.list_tracks().unwrap()[0].id.to_string();
    drop(app);
    let o = home.run(&[
        "tours", "--data", "copy", "-o", "buch.pdf", "--tour", &flight,
    ]);
    fails(&o, "Flug");
    let o = home.run(&["tours", "--data", "copy", "--list"]);
    succeeds(&o);
    assert!(!stdout(&o).contains(&flight), "{}", stdout(&o));
}

/// A copy with an account for each of `logins`, their server at `server`; the
/// first one has the tour "Up".
fn with_accounts(home: &Home, logins: &[&str], server: &str, token: Option<&str>) {
    let data = home.path("copy");
    fs::create_dir(&data).unwrap();
    let mut storage = Storage::open(&data.join("outdoor.sqlite")).unwrap();
    let mut users = Vec::new();
    for &login in logins {
        let user_id = Uuid::now_v7();
        users.push(user_id);
        let row = AccountRow {
            user_id,
            login: login.into(),
            display: login.to_uppercase(),
            server: server.into(),
            device_id: Uuid::now_v7(),
            token: token.map(str::to_owned),
            verifier: None,
            cursor: 0,
            added_at: 0,
            last_login_at: None,
            last_sync_at: None,
            sync_level: 1,
        };
        storage.save_account(&row).unwrap();
    }
    // Else the account counts as one of another server, and nobody calls it.
    storage.set_setting("publish.server", server, 0).unwrap();
    drop(storage);
    let app = open(&data);
    core_app::testing::set_sync_manual(&app, true);
    core_app::testing::open_account(&app, users[0]).unwrap();
    tour(&app, "Up");
}

#[test]
fn a_login_without_accounts_is_told_to_count_for_nothing() {
    let home = Home::new();
    tour(&open(&home.path("copy")), "Up");
    let o = home.run(&["tours", "--data", "copy", "--login", "alex", "--list"]);
    succeeds(&o);
    assert!(stdout(&o).contains("keine Konten"), "{}", stdout(&o));
    assert!(stdout(&o).contains("Up"), "{}", stdout(&o));
}

#[test]
fn the_server_of_the_account_is_never_called() {
    needs_ffmpeg();
    let home = Home::new();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    server.set_nonblocking(true).unwrap();
    // Written as the apps store it, else nobody would call it anyway.
    let address = format!("http://{}/", server.local_addr().unwrap());
    // As the server gives them out: 32 bytes in base64.
    let token = "A".repeat(43);
    with_accounts(&home, &["alex"], &address, Some(&token));
    let args = ["tours", "--data", "copy", "--login", "alex"];
    succeeds(&home.run(&[&args[..], &["--list"]].concat()));
    succeeds(&home.run(&[&args[..], &["--tour", "Up", "-o", "buch.pdf"]].concat()));
    // Whoever connected stands in line, also after the program ended.
    let called = server.accept().map(|(_, from)| from);
    assert_eq!(called.unwrap_err().kind(), ErrorKind::WouldBlock);
}

#[test]
fn with_accounts_a_login_is_needed() {
    let home = Home::new();
    with_accounts(&home, &["alex", "kim"], "http://127.0.0.1:9", None);
    let run = |more: &[&str]| home.run(&[&["tours", "--data", "copy", "--list"], more].concat());
    for wrong in [&[][..], &["--login", "sam"]] {
        let o = run(wrong);
        fails(&o, "--login");
        assert!(stderr(&o).contains("alex, kim"), "{}", stderr(&o));
    }
    let o = run(&["--login", "alex"]);
    succeeds(&o);
    assert!(stdout(&o).contains("Up"), "{}", stdout(&o));
    let o = run(&["--login", "kim"]);
    succeeds(&o);
    assert!(!stdout(&o).contains("Up"), "{}", stdout(&o));
}

#[test]
fn without_ffmpeg_it_says_so_at_once() {
    let home = Home::new();
    let folder = photo_folder(&home);
    let args = ["folder", text(&folder), "-o", "buch.pdf"];
    let o = home.command().args(args).env("PATH", "").output().unwrap();
    fails(&o, "ffmpeg");
    assert_eq!(stderr(&o).lines().count(), 1, "{}", stderr(&o));
    assert_eq!(stdout(&o), "");
}

#[test]
fn an_unknown_zone_is_told_and_utc_counts() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let run = |zone: &str, pdf: &str, keep: &str| {
        let args = ["folder", text(&folder), "-o", pdf, "--keep", keep];
        let mut command = home.command();
        let o = command.args(args).env("TZ", zone).output().unwrap();
        succeeds(&o);
        let json = fs::read_to_string(home.path(keep).join("book.json")).unwrap();
        (stdout(&o), json)
    };
    let (out, json) = run("Nowhere/Land", "a.pdf", "a");
    assert!(out.contains("UTC"), "{out}");
    assert!(json.contains("08:00 bis 10:00 Uhr"), "{json}");
    // Two hours ahead, written as POSIX has it.
    let (out, json) = run("XXX-2", "b.pdf", "b");
    assert!(!out.contains("UTC"), "{out}");
    assert!(json.contains("bis 12:00 Uhr"), "{json}");
}

#[test]
fn a_wrong_call_is_explained_in_german() {
    let home = Home::new();
    for (args, says) in [
        (&["folder", "x", "--gibtsnicht"][..], "--gibtsnicht"),
        (
            &["folder", "x", "-o", "a.pdf", "--amount", "riesig"],
            "riesig",
        ),
        (&["folder", "x", "--temperature", "2.1"], "0 bis 2"),
        (&["folder", "x", "--temperature", "-1"], "0 bis 2"),
        (&["folder", "x", "--temperature", "NaN"], "0 bis 2"),
        (&["folder", "x", "--temperature", "warm"], "0 bis 2"),
        (&["folder"], "Es fehlt"),
        (&["buch"], "buch"),
        (&[], "cargo run --release -p book-cli -- --help"),
    ] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        let err = stderr(&o);
        assert!(err.starts_with("Fehler: ") && err.contains(says), "{err}");
        assert!(!err.contains("error") && !err.contains("Usage"), "{err}");
    }
    for args in [
        &["--help"][..],
        &["folder", "--help"],
        &["tours", "-h"],
        &["calendar", "-h"],
        &["rueckblick", "-h"],
    ] {
        let o = home.run(args);
        succeeds(&o);
        let out = stdout(&o);
        assert!(out.contains("Aufruf:"), "{out}");
        assert!(
            ["models", "--judge-model", "--plain", "--ohne-modell"]
                .iter()
                .any(|part| out.contains(part)),
            "{out}"
        );
        for english in [
            "Usage", "Options", "Commands", "Print", "default", "possible",
        ] {
            assert!(!out.contains(english), "{english}: {out}");
        }
    }
}

const LOADING: &str = "erst laden";
const CHAT: &str = "/v1/chat/completions";
const DAY_TEXT: &str = "Früh ging es los. Am Nachmittag war es geschafft.";
const QUOTE: &str = "Jetzt gibt es Kuchen am See.";
const CAPTIONS: [&str; 5] = [
    "Hütte am Hang",
    "Kuh am Zaun",
    "Ein Brunnen",
    "Rote Tür",
    "Zelt im Gras",
];

/// Answers every order of a book. The photos get `marks`, one after the other.
fn answers(marks: impl Into<Vec<u8>>) -> impl Fn(&Request) -> Reply + Send + 'static {
    let marks = marks.into();
    let (judged, written) = (AtomicUsize::new(0), AtomicUsize::new(0));
    let next = |count: &AtomicUsize, of: usize| count.fetch_add(1, Ordering::SeqCst) % of;
    move |request| {
        let order = request.body.to_string();
        let text = if order.contains("Antworte als JSON") {
            r#"{"art": "Landschaft"}"#.to_owned()
        } else if order.contains("Antworte nur mit einer Ziffer") {
            marks[next(&judged, marks.len())].to_string()
        } else if order.contains("Schreibe die Bildunterschrift") {
            CAPTIONS[next(&written, CAPTIONS.len())].to_owned()
        } else if order.contains("Wähle die eine oder die zwei") {
            "1".to_owned()
        } else if order.contains("Glätte die gesprochene Notiz") {
            QUOTE.to_owned()
        } else if order.contains("Schreibe den Titel") {
            "Wege am See".to_owned()
        } else {
            DAY_TEXT.to_owned()
        };
        says(&text).into()
    }
}

fn ollama() -> Server {
    Server::ollama(sees(), answers([5; 5]))
}

fn decides() -> Json {
    json!({"capabilities": ["decision", "vision"]})
}

/// Whether a request is for the mark or the kind of a photo.
fn judges(sent: &Json) -> bool {
    let order = sent.to_string();
    ["Antworte als JSON", "Antworte nur mit einer Ziffer"]
        .iter()
        .any(|part| order.contains(part))
}

impl Home {
    /// A book of the folder that all is kept of.
    fn with_model(&self, folder: &Path, server: &Server, more: &[&str]) -> Output {
        let address = server.address();
        let args = [
            "folder",
            text(folder),
            "-o",
            "buch.pdf",
            "--keep",
            "kept",
            "--ollama",
            &address,
        ];
        self.run(&[&args[..], more].concat())
    }

    fn kept(&self, file: &str) -> Json {
        let json = fs::read(self.path("kept").join(file)).unwrap();
        serde_json::from_slice(&json).unwrap()
    }

    fn captions(&self) -> Vec<String> {
        let book = self.kept("book.json");
        let photos = book["photos"].as_object().unwrap().values();
        let mut captions: Vec<String> = photos
            .map(|p| p["caption"]["suggested"].as_str().unwrap().to_owned())
            .collect();
        captions.sort_unstable();
        captions
    }

    fn day_text(&self) -> String {
        let book = self.kept("book.json");
        let text = &book["days"][0]["text"]["suggested"];
        text.as_str().unwrap().to_owned()
    }
}

#[test]
fn with_a_model_the_book_has_its_texts() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let before = snapshot(&folder);
    let server = ollama();
    let o = home.with_model(&folder, &server, &["--model", "a"]);
    succeeds(&o);
    let mut captions = CAPTIONS.map(str::to_owned);
    captions.sort_unstable();
    assert_eq!(home.captions(), captions);
    assert_eq!(home.day_text(), DAY_TEXT);
    assert!(!stdout(&o).contains("schlicht"), "{}", stdout(&o));
    assert_eq!(stdout(&o).matches(LOADING).count(), 1, "{}", stdout(&o));
    assert_eq!(stderr(&o), "");
    assert_eq!(snapshot(&folder), before);
}

#[test]
fn without_a_model_nobody_is_asked() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let server = ollama();
    // An address alone asks nobody either, but is most likely a mistake.
    fails(&home.with_model(&folder, &server, &[]), "--model");
    assert_eq!(server.requests(), 0);
    let args = ["folder", text(&folder), "-o", "buch.pdf", "--keep", "kept"];
    let o = home.run(&args);
    succeeds(&o);
    assert!(!stdout(&o).contains(LOADING), "{}", stdout(&o));
    assert_eq!(home.captions(), [""; 5]);
    assert!(!home.path("kept/judgements.json").exists());
}

#[test]
fn each_part_can_have_its_own_model() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let server = ollama();
    let roles = ["--judge-model", "a", "--caption-model", "b", "--model", "c"];
    succeeds(&home.with_model(&folder, &server, &roles));
    let mut models: Vec<String> = server
        .sent(CHAT)
        .iter()
        .map(|sent| sent["model"].as_str().unwrap().to_owned())
        .collect();
    models.dedup();
    assert_eq!(models, ["a:local", "b:local", "c:local"]);
}

#[test]
fn a_model_for_one_part_leaves_the_others_plain() {
    needs_ffmpeg();
    let made = |more: &[&str]| {
        let home = Home::new();
        let folder = photo_folder(&home);
        let server = ollama();
        let o = home.with_model(&folder, &server, more);
        succeeds(&o);
        assert!(!stdout(&o).contains("schlicht"), "{}", stdout(&o));
        let sent = server.sent(CHAT);
        assert!(!sent.is_empty());
        (home, sent.iter().filter(|s| judges(s)).count(), sent.len())
    };
    let (home, judged, all) = made(&["--judge-model", "a"]);
    assert_eq!((judged, all), (10, 10));
    assert_eq!(home.captions(), [""; 5]);
    assert_ne!(home.day_text(), DAY_TEXT);

    let (home, judged, _) = made(&["--caption-model", "a"]);
    assert_eq!(judged, 0);
    assert!(home.captions().iter().all(|caption| !caption.is_empty()));
    assert_ne!(home.day_text(), DAY_TEXT);

    let (home, judged, _) = made(&["--text-model", "a"]);
    assert_eq!(judged, 0);
    assert_eq!(home.captions(), [""; 5]);
    assert_eq!(home.day_text(), DAY_TEXT);
    assert!(!home.path("kept/judgements.json").exists());
}

#[test]
fn the_temperature_is_for_writing_only() {
    needs_ffmpeg();
    for (more, captions, texts) in [(&["--temperature", "0,7"][..], 0.7, 0.7), (&[], 0.2, 0.5)] {
        let home = Home::new();
        let folder = photo_folder(&home);
        let server = ollama();
        let args = [&["--model", "a"], more].concat();
        succeeds(&home.with_model(&folder, &server, &args));
        for sent in server.sent(CHAT) {
            let wanted = match sent.to_string().contains("image_url") {
                _ if judges(&sent) => 0.0,
                true => captions,
                false => texts,
            };
            let temperature = sent["temperature"].as_f64().unwrap();
            assert!((temperature - wanted).abs() < 1e-6, "{temperature}");
        }
    }
    let home = Home::new();
    let folder = photo_folder(&home);
    for judge in [&[][..], &["--judge-model", "a"]] {
        let args = [&["folder", text(&folder), "-o", "buch.pdf"][..], judge];
        let args = [&args.concat()[..], &["--temperature", "0.7"]].concat();
        fails(&home.run(&args), "--text-model");
    }
}

#[test]
fn the_marks_decide_and_are_kept() {
    needs_ffmpeg();
    // Four of five get in: of the last two the better one.
    for (marks, out) in [([5, 6, 7, 9, 1], 4), ([5, 6, 7, 1, 9], 3)] {
        let home = Home::new();
        let folder = photo_folder(&home);
        let server = Server::ollama(sees(), answers(marks));
        let args = ["--judge-model", "a", "--amount", "kurz"];
        succeeds(&home.with_model(&folder, &server, &args));
        let kept = home.kept("judgements.json");
        let book = home.kept("book.json");
        let kept = kept.as_array().unwrap();
        assert_eq!(kept.len(), 5);
        for (i, photo) in kept.iter().enumerate() {
            assert_eq!(photo["file"], format!("{i}.jpg"));
            assert_eq!(photo["mark"].as_f64(), Some(marks[i].into()));
            assert_eq!(photo["kind"], "Landscape");
            assert_eq!(photo["chosen"], i != out, "{photo}");
            let id = photo["id"].as_str().unwrap();
            assert_eq!(book["photos"].get(id).is_some(), i != out);
        }
        assert_eq!(kept[if out == 4 { 3 } else { 4 }]["rank"], 1.0);
        assert_eq!(kept[out]["rank"], 0.0);
    }
}

#[test]
fn a_photo_without_a_mark_is_kept_without_one() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let server = Server::ollama(sees(), answers([5, 0, 7, 8, 9]));
    let o = home.with_model(&folder, &server, &["--judge-model", "a"]);
    succeeds(&o);
    let told = stdout(&o);
    assert!(
        told.contains("1 Foto konnte das Modell nicht bewerten."),
        "{told}"
    );
    let photo = &home.kept("judgements.json")[1];
    assert_eq!(
        (&photo["mark"], &photo["kind"], &photo["rank"]),
        (&Json::Null, &Json::Null, &Json::Null)
    );
    assert_eq!(photo["chosen"], true);
}

#[test]
fn a_title_of_the_user_is_not_written_by_a_model() {
    needs_ffmpeg();
    let home = Home::new();
    let app = open(&home.path("copy"));
    let ids = [tour(&app, "Up"), tour(&app, "Down")].map(|id| id.to_string());
    drop(app);
    let server = ollama();
    let address = server.address();
    let mut args = vec!["tours", "--data", "copy", "--ollama", &address];
    args.extend(["--text-model", "a", "--tour", &ids[0], "--tour", &ids[1]]);
    let titles = || {
        let sent = server.sent(CHAT);
        let title = |s: &&Json| s.to_string().contains("Schreibe den Titel");
        sent.iter().filter(title).count()
    };
    let own = ["-o", "a.pdf", "--keep", "own", "--title", " Mein Sommer "];
    succeeds(&home.run(&[&args[..], &own].concat()));
    assert_eq!(titles(), 0);
    let book = fs::read_to_string(home.path("own/book.json")).unwrap();
    let book: Json = serde_json::from_str(&book).unwrap();
    assert_eq!(book["title"]["edited"], "Mein Sommer");
    assert_eq!(book["title"]["suggested"], "Touren");

    // An empty one is none.
    for (title, keep) in [(&[][..], "kept"), (&["--title", " "], "again")] {
        let more = ["-o", "b.pdf", "--force", "--keep", keep];
        succeeds(&home.run(&[&args[..], &more, title].concat()));
        let book = fs::read_to_string(home.path(keep).join("book.json")).unwrap();
        let book: Json = serde_json::from_str(&book).unwrap();
        assert_eq!(book["title"]["suggested"], "Wege am See");
    }
    assert_eq!(titles(), 2);
}

#[test]
fn an_unknown_model_is_named_before_any_work() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let server = Server::start(|_| status(404));
    let o = home.with_model(&folder, &server, &["--model", "nobody:1b"]);
    fails(&o, "„nobody:1b“ gibt es in Ollama nicht");
    assert!(!home.path("kept").exists() && !home.path("buch.pdf").exists());
}

#[test]
fn a_model_that_cannot_do_its_part_is_refused_with_a_way_out() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let blind = || json!({"capabilities": ["completion"]});
    for (show, option, why, instead) in [
        (
            decides(),
            "--model",
            "keine Texte schreiben",
            "--judge-model m --model",
        ),
        (
            always_thinks(),
            "--model",
            "denkt immer nach",
            "--judge-model",
        ),
        (
            blind(),
            "--model",
            "keine Fotos sehen",
            "--text-model m --model",
        ),
        (
            always_thinks(),
            "--judge-model",
            "denkt immer nach",
            "--judge-model",
        ),
        (
            blind(),
            "--judge-model",
            "keine Fotos sehen",
            "--judge-model",
        ),
        (
            blind(),
            "--caption-model",
            "keine Fotos sehen",
            "--caption-model",
        ),
        (
            decides(),
            "--caption-model",
            "keine Texte schreiben",
            "--caption-model",
        ),
        (
            decides(),
            "--text-model",
            "keine Texte schreiben",
            "--text-model",
        ),
    ] {
        let server = Server::ollama(show, answers([5; 5]));
        let o = home.with_model(&folder, &server, &[option, "m"]);
        fails(&o, why);
        let err = stderr(&o);
        let (_, advice) = err.split_once(why).unwrap();
        assert!(err.contains("„m“") && advice.contains(instead), "{err}");
        assert!(server.sent(CHAT).is_empty());
        assert!(!home.path("kept").exists());
    }
}

#[test]
fn a_model_for_everything_only_has_to_do_what_is_left_to_it() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let answer = answers([5; 5]);
    let server = Server::start(move |request| match request.path.as_str() {
        "/api/show" => match request.body["model"].as_str() {
            Some("thinks" | "thinks:local") => always_thinks().into(),
            _ => sees().into(),
        },
        _ => answer(request),
    });
    let args = ["--model", "thinks", "--judge-model", "a"];
    succeeds(&home.with_model(&folder, &server, &args));
    assert_eq!(home.day_text(), DAY_TEXT);
}

#[test]
fn without_ollama_it_says_so() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let nobody = Nobody::new().address();
    let args = ["folder", text(&folder), "-o", "buch.pdf"];
    let more = ["--model", "a", "--ollama", &nobody];
    fails(
        &home.run(&[&args[..], &more].concat()),
        "Ollama antwortet nicht",
    );
    fails(
        &home.run(&["models", "--ollama", &nobody]),
        "Ollama antwortet nicht",
    );
    assert!(!home.path("buch.pdf").exists());
}

#[test]
fn only_an_ollama_on_this_computer_is_asked() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let args = ["folder", text(&folder), "-o", "buch.pdf"];
    let more = ["--model", "a", "--ollama", "http://192.0.2.1:11434"];
    fails(
        &home.run(&[&args[..], &more].concat()),
        "auf diesem Rechner",
    );
    let o = home.run(&["models", "--ollama", "http://example.org"]);
    fails(&o, "auf diesem Rechner");
}

#[test]
fn when_the_model_fails_on_the_way_there_is_a_book() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let (answer, asked) = (answers([5; 5]), AtomicUsize::new(0));
    // Two photos are judged, then the model is gone.
    let server = Server::ollama(sees(), move |request| {
        match asked.fetch_add(1, Ordering::SeqCst) {
            0..4 => answer(request),
            _ => status(404),
        }
    });
    let o = home.with_model(&folder, &server, &["--model", "a"]);
    assert!(o.status.success(), "{}", stderr(&o));
    let text = stdout(&o);
    let (_, plain) = text.split_once("schlicht").unwrap();
    for part in [
        "3 Fotos sind ohne Bewertung geblieben.",
        "5 Fotos sind ohne Unterschrift geblieben",
        "1 Tagestext ist schlicht geblieben",
    ] {
        assert!(plain.contains(part), "{part}: {text}");
    }
    assert!(home.path("buch.pdf").is_file());
    // Each of the three parts asked once more.
    assert_eq!(server.sent(CHAT).len(), 7);
}

#[test]
fn the_models_are_listed_with_what_they_can_do() {
    let home = Home::new();
    let tags = json!({"models": [
        {"name": "sees:31b", "size": 19_900_000_000u64, "capabilities": ["completion", "vision"]},
        {"name": "thinks:27b", "size": 17_000_000_000u64, "capabilities": ["completion", "vision"]},
        {"name": "decides", "size": 940_000_000, "capabilities": ["decision", "vision"]},
        {"name": "blind", "size": 2_000_000_000, "capabilities": ["completion"]},
        {"name": "embeds", "size": 1, "capabilities": ["embedding"]},
        {"name": "odd", "size": 1, "capabilities": ["completion"]},
        {"name": "blind-decides", "size": 1, "capabilities": ["decision"]},
        {"name": "far:cloud", "size": 1, "capabilities": ["completion", "vision"]},
    ]});
    let server = Server::start(move |request| match request.path.as_str() {
        "/api/tags" => tags.clone().into(),
        "/api/show" => {
            let name = request.body["model"].as_str().unwrap();
            match name.strip_suffix(":local").unwrap_or(name) {
                "sees:31b" => sees().into(),
                "thinks:27b" => always_thinks().into(),
                "decides" => decides().into(),
                "odd" => status(500),
                "blind-decides" => json!({"capabilities": ["decision"]}).into(),
                _ => json!({"capabilities": ["completion"]}).into(),
            }
        }
        _ => status(500),
    });
    let o = home.run(&["models", "--ollama", &server.address()]);
    succeeds(&o);
    let out = stdout(&o);
    let lines: Vec<Vec<&str>> = out
        .lines()
        .map(|line| {
            line.split("  ")
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect()
        })
        .collect();
    assert_eq!(
        lines,
        [
            ["sees:31b", "19,9 GB", "bewerten, Unterschriften, Texte"],
            ["thinks:27b", "17,0 GB", "Unterschriften, Texte"],
            ["decides", "0,9 GB", "bewerten"],
            ["blind", "2,0 GB", "Texte"],
        ]
    );
}

#[test]
fn without_a_model_that_fits_the_list_says_so() {
    let home = Home::new();
    let embeds = json!({"name": "embeds", "capabilities": ["embedding"]});
    for models in [json!([]), json!([embeds])] {
        let server = Server::start(move |_| json!({"models": models}).into());
        let o = home.run(&["models", "--ollama", &server.address()]);
        succeeds(&o);
        assert!(stdout(&o).contains("kein Modell"), "{}", stdout(&o));
    }
}

#[test]
fn a_model_that_can_do_nothing_for_a_book_gets_no_advice_to_use_it() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    for can in [&["embedding"][..], &["embedding", "vision"], &["decision"]] {
        let show = json!({"capabilities": can});
        let server = Server::ollama(show, |_| status(500));
        for option in [
            "--model",
            "--judge-model",
            "--caption-model",
            "--text-model",
        ] {
            let o = home.with_model(&folder, &server, &[option, "m"]);
            fails(
                &o,
                "„m“ kann bei einem Buch nicht helfen. Nimm ein anderes.",
            );
            let err = stderr(&o);
            assert!(err.contains(MODELS) && !err.contains("-model"), "{err}");
        }
    }
}

const MODELS: &str = "cargo run --release -p book-cli -- models";

#[test]
fn an_ollama_that_is_too_old_is_told_as_such() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let server = Server::start(|request| match request.path.as_str() {
        "/api/version" => json!({"version": "0.11.0"}).into(),
        "/api/tags" => json!({"models": [{"name": "m", "capabilities": ["completion"]}]}).into(),
        _ if request.body["model"] == "m" => sees().into(),
        _ => status(404),
    });
    let o = home.with_model(&folder, &server, &["--model", "m"]);
    fails(&o, "Ollama 0.11.0 ist zu alt");
    assert!(!home.path("kept").exists());
    let o = home.run(&["models", "--ollama", &server.address()]);
    fails(&o, "Ollama 0.11.0 ist zu alt");
}

#[test]
fn an_answer_that_is_no_good_is_told_in_german() {
    let home = Home::new();
    let odd: [fn(&Request) -> Reply; 2] = [|_| status(500), |_| says("x").into()];
    for answer in odd {
        let server = Server::start(answer);
        let o = home.run(&["models", "--ollama", &server.address()]);
        fails(&o, "keine brauchbare Antwort");
        let err = stderr(&o);
        assert!(!err.contains("status") && !err.contains("form"), "{err}");
    }
}

#[test]
fn what_the_model_did_is_kept_when_the_pages_fail() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let (answer, kept) = (answers([5; 5]), home.path("kept"));
    let server = Server::ollama(sees(), move |request| {
        // The last order: from now on a photo is missing.
        if request
            .body
            .to_string()
            .contains("Schreibe den Text zu einem Tag")
        {
            let files = snapshot(&kept).into_keys();
            for photo in files.filter(|file| file.extension().is_some_and(|e| e == "jpg")) {
                fs::remove_file(photo).unwrap();
            }
        }
        answer(request)
    });
    let o = home.with_model(&folder, &server, &["--model", "a"]);
    fails(&o, "Ein Foto lässt sich nicht vorbereiten");
    assert!(!home.path("buch.pdf").exists());
    assert_eq!(home.day_text(), DAY_TEXT);
    assert_eq!(home.kept("judgements.json").as_array().unwrap().len(), 5);
}

#[test]
fn the_marks_are_kept_before_anything_is_written() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let (answer, kept) = (answers([5, 6, 7, 1, 9]), home.path("kept"));
    let seen = Arc::new(Mutex::new(Vec::new()));
    let there = seen.clone();
    let server = Server::ollama(sees(), move |request| {
        if !judges(&request.body) {
            let marks = fs::read_to_string(kept.join("judgements.json"));
            let book = kept.join("book.json").exists();
            there.lock().unwrap().push((marks.ok(), book));
        }
        answer(request)
    });
    let args = ["--model", "a", "--amount", "kurz"];
    succeeds(&home.with_model(&folder, &server, &args));
    let last = fs::read_to_string(home.path("kept/judgements.json")).unwrap();
    // All of it, also which photos were chosen.
    assert!(last.contains(r#""chosen": false"#));
    let seen = seen.lock().unwrap();
    assert_eq!(seen.len(), 5);
    for (marks, book) in seen.iter() {
        assert_eq!((marks.as_ref(), *book), (Some(&last), false));
    }
}

#[test]
fn marks_that_cannot_be_kept_stop_the_run_before_the_writing() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = photo_folder(&home);
    let (answer, in_the_way) = (answers([5; 5]), home.path("kept/judgements.json"));
    let server = Server::ollama(sees(), move |request| {
        let _ = fs::create_dir(&in_the_way);
        answer(request)
    });
    let o = home.with_model(&folder, &server, &["--model", "a"]);
    fails(&o, "judgements.json“ lässt sich nicht schreiben");
    let sent = server.sent(CHAT);
    assert_eq!((sent.len(), sent.iter().all(judges)), (10, true));
    assert!(!home.path("buch.pdf").exists());
}

#[test]
fn only_quotes_that_were_written_change_what_is_said_of_notes() {
    needs_ffmpeg();
    // The quote rests on the first notes only.
    for (notes, says) in [
        (
            ["Jetzt gibt es Kuchen am See.", "Zum See.", "Kuchen."],
            "höchstens zwei",
        ),
        (
            ["Nasse Schuhe.", "Zelt steht.", "Bus verpasst."],
            "höchstens eine kurze",
        ),
    ] {
        let home = Home::new();
        let folder = photo_folder(&home);
        for (i, note) in notes.iter().enumerate() {
            fs::write(folder.join(format!("2013-07-13 {i}.txt")), note).unwrap();
        }
        let o = home.with_model(&folder, &ollama(), &["--text-model", "a"]);
        succeeds(&o);
        assert!(stdout(&o).contains(says), "{}", stdout(&o));
    }
}

#[test]
fn marks_are_ranked_over_all_days_and_stay_with_their_photos() {
    needs_ffmpeg();
    let home = Home::new();
    let folder = home.path("Sommer");
    fs::create_dir(&folder).unwrap();
    for i in 0..10 {
        let time = format!("2013:07:{} 08:{:02}:00", 13 + i / 5, i % 5 * 10 + 5);
        photo(&folder.join(format!("{i}.jpg")), i, Some(&time));
    }
    // All of the second day are better than all of the first.
    let marks = [1, 2, 1, 3, 2, 7, 8, 7, 8, 9];
    let server = Server::ollama(sees(), answers(marks));
    let args = ["--judge-model", "a", "--amount", "kurz"];
    succeeds(&home.with_model(&folder, &server, &args));

    let kept = home.kept("judgements.json");
    let kept = kept.as_array().unwrap();
    let ranks: Vec<f64> = kept.iter().map(|p| p["rank"].as_f64().unwrap()).collect();
    let worst = ranks[5..].iter().copied().fold(1.0, f64::min);
    assert!(ranks[..5].iter().all(|rank| *rank < worst), "{ranks:?}");
    assert_eq!(ranks[9], 1.0);

    // Of the last two of each day the better one.
    let book = home.kept("book.json");
    let ids = |places: [usize; 4]| Json::from(places.map(|i| kept[i]["id"].clone()).to_vec());
    assert_eq!(book["days"][0]["photos"], ids([0, 1, 2, 3]));
    assert_eq!(book["days"][1]["photos"], ids([5, 6, 7, 9]));
    assert_eq!(book["cover"]["suggested"], kept[9]["id"]);
}
