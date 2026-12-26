#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::io::{Cursor, ErrorKind};
use std::net::TcpListener;
use std::os::unix::fs::symlink;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Arc;
use std::time::SystemTime;

use core_app::{App, AppListener, MediaInput, MediaKind, MediaSource, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_storage::{AccountRow, Storage};
use exif::experimental::Writer;
use exif::{Field, In, Tag, Value};
use image::RgbImage;
use image::codecs::jpeg::JpegEncoder;
use tempfile::TempDir;
use uuid::Uuid;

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

/// Where it has to be there, a test without it fails.
fn ffmpeg_available() -> bool {
    let available = ["ffmpeg", "ffprobe"].iter().all(|tool| {
        let found = Command::new(tool).arg("-version").output();
        found.is_ok_and(|o| o.status.success())
    });
    if !available {
        assert!(std::env::var_os("CI").is_none(), "CI needs ffmpeg");
        eprintln!("skipped: ffmpeg is not installed");
    }
    available
}

/// A photo of 1200 x 900 with a pattern of its own, taken at `time`.
fn photo(file: &Path, seed: u32, time: Option<&str>) {
    let picture = RgbImage::from_fn(1200, 900, |x, y| {
        let cell = (x / 100 * (seed * 7 + 3) + y / 100 * (seed * 5 + 1)) % 11;
        image::Rgb([(cell * 20) as u8, (x / 5) as u8, (y / 4) as u8])
    });
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, 90)
        .encode_image(&picture)
        .unwrap();
    if let Some(time) = time {
        let field = Field {
            tag: Tag::DateTimeOriginal,
            ifd_num: In::PRIMARY,
            value: Value::Ascii(vec![time.as_bytes().to_vec()]),
        };
        let mut writer = Writer::new();
        writer.push_field(&field);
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

#[test]
fn a_folder_becomes_a_pdf() {
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
    let home = Home::new();
    let folder = photo_folder(&home);
    let before = snapshot(&folder);
    succeeds(&home.run(&["folder", text(&folder), "-o", "buch.pdf", "--print"]));
    assert_eq!(snapshot(&folder), before);
}

#[test]
fn a_photo_that_cannot_be_read_does_not_stop_the_book() {
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
        stdout(&o).contains("1 Foto ist von einem anderen Tag"),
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
    assert!(home.path(&format!("kept/{near}.jpg")).is_file());
    assert_eq!(snapshot(&home.path("kept")).len(), 2);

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
    assert!(home.path(&format!("all/{far}.jpg")).is_file());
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
    if !ffmpeg_available() {
        return;
    }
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
        (&["folder"], "Es fehlt"),
        (&["buch"], "buch"),
        (&[], "--help"),
    ] {
        let o = home.run(args);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        let err = stderr(&o);
        assert!(err.starts_with("Fehler: ") && err.contains(says), "{err}");
        assert!(!err.contains("error") && !err.contains("Usage"), "{err}");
    }
    for args in [&["--help"][..], &["folder", "--help"], &["tours", "-h"]] {
        let o = home.run(args);
        succeeds(&o);
        let out = stdout(&o);
        assert!(out.contains("Aufruf:"), "{out}");
        for english in [
            "Usage", "Options", "Commands", "Print", "default", "possible",
        ] {
            assert!(!out.contains(english), "{english}: {out}");
        }
    }
}
