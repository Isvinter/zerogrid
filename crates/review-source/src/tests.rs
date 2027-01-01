#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod away;
mod days;
mod elsewhere;
mod home;
mod matching;
mod people;
mod sources;
mod without_values;

use std::fs;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use core_app::{
    App, AppListener, FlightImport, FlightMode, MediaInput, MediaKind, MediaSource, RecordingStatus,
};
use core_book::LocalTime;
use core_book::review::{PhotoFrom, ReviewInput, ReviewPhoto};
use core_gpx::{GpxDocument, write_gpx};
use core_location::{Fix, SourceStatus};
use core_storage::{AccountRow, HandTime, Storage};
use core_track::{Activity, Segment, SegmentReason, Track, TrackPoint};
use exif::experimental::Writer;
use exif::{Field, In, Rational, Tag, Value};
use photo_library::{Library, Owner, ReadEnd};
use rusqlite::Connection;
use tempfile::TempDir;
use time::format_description::well_known::{Iso8601, Rfc3339};
use time::{OffsetDateTime, PrimitiveDateTime};
use uuid::Uuid;

use crate::{Asked, gather};

const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");
const MINUTE: i64 = 60_000;
/// The place all tours begin at, but for those of other countries.
const HERE: [f64; 2] = [47.0, 11.0];
const M_PER_DEG: f64 = 111_195.0;

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// The computer is two hours ahead of UTC, all year.
fn zone(_: i64) -> i32 {
    120
}

/// "2026-06-10T08:00:00Z"
fn utc(time: &str) -> i64 {
    OffsetDateTime::parse(time, &Rfc3339)
        .unwrap()
        .unix_timestamp()
        * 1000
}

/// "2026-06-10T10:00:00", as a clock showed it.
fn clock(time: &str) -> LocalTime {
    let time = PrimitiveDateTime::parse(time, &Iso8601::DEFAULT).unwrap();
    LocalTime(time.assume_utc().unix_timestamp() * 1000)
}

fn date(day: &str) -> time::Date {
    time::Date::parse(day, &Iso8601::DATE).unwrap()
}

/// So many metres to the east.
fn beside([lat, lon]: [f64; 2], metres: f64) -> [f64; 2] {
    [lat, lon + metres / M_PER_DEG / lat.to_radians().cos()]
}

/// Everything from these days.
fn from_to(from: &str, to: &str) -> Asked {
    Asked {
        from: date(from),
        to: date(to),
        tours: true,
        flights: true,
        folders: None,
        always_outdoor: Default::default(),
    }
}

fn of_2026() -> Asked {
    from_to("2026-01-01", "2026-12-31")
}

/// What the file of a photo says of it.
#[derive(Default)]
struct Says<'a> {
    /// "2026:06:10 10:00:00"
    taken: Option<&'a str>,
    /// "+02:00"
    offset: Option<&'a str>,
    place: Option<[f64; 2]>,
}

/// At a time of 10 June 2026, as "10:00:00".
fn at(time: &str) -> String {
    format!("2026:06:10 {time}")
}

fn fields(says: &Says) -> Vec<Field> {
    let text = |tag, text: &str| Field {
        tag,
        ifd_num: In::PRIMARY,
        value: Value::Ascii(vec![text.as_bytes().to_vec()]),
    };
    let degrees = |tag, value: f64| {
        let whole = Rational {
            num: (value.abs() * 1e7).round() as u32,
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
    fields.extend(says.taken.map(|taken| text(Tag::DateTimeOriginal, taken)));
    fields.extend(says.offset.map(|by| text(Tag::OffsetTimeOriginal, by)));
    if let Some([lat, lon]) = says.place {
        fields.push(text(Tag::GPSLatitudeRef, "N"));
        fields.push(degrees(Tag::GPSLatitude, lat));
        fields.push(text(Tag::GPSLongitudeRef, "E"));
        fields.push(degrees(Tag::GPSLongitude, lon));
    }
    fields
}

/// A photo with a content of its own for each `name`.
fn picture(name: &str, says: &Says) -> Vec<u8> {
    let mut bytes = fs::read(Path::new(FIXTURES).join("tours/src/a.jpg")).unwrap();
    let fields = fields(says);
    if !fields.is_empty() {
        let mut writer = Writer::new();
        fields.iter().for_each(|field| writer.push_field(field));
        let mut tiff = Cursor::new(Vec::new());
        writer.write(&mut tiff, false).unwrap();
        let tiff = tiff.into_inner();
        let mut part = vec![0xFF, 0xE1];
        part.extend(u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        part.extend(b"Exif\0\0");
        part.extend(tiff);
        bytes.splice(2..2, part);
    }
    bytes.extend(name.as_bytes());
    bytes
}

/// Northwards from `begin`: a fix every 10 s, each speed for its minutes.
fn section(start_ms: i64, begin: [f64; 2], parts: &[(f64, i64)]) -> Vec<TrackPoint> {
    let mut point = TrackPoint::new(begin[0], begin[1]);
    point.ele = Some(500.0);
    point.time_ms = Some(start_ms);
    let mut points = vec![point];
    for &(kmh, minutes) in parts {
        for _ in 0..minutes * 6 {
            point.lat += kmh / 3.6 * 10.0 / M_PER_DEG;
            point.time_ms = point.time_ms.map(|ms| ms + 10_000);
            points.push(point);
        }
    }
    points
}

/// Made up data as Base has them: a database of tours and one of photo folders.
struct Setup {
    dir: TempDir,
    app: App,
    library: Library,
    owner: Owner,
}

impl Setup {
    fn new() -> Self {
        let dir = TempDir::new().unwrap();
        fs::create_dir(dir.path().join("data")).unwrap();
        let data = dir.path().join("data");
        let app = App::open(&data.join("outdoor.sqlite"), Arc::new(Quiet)).unwrap();
        fs::create_dir_all(app.media_dir()).unwrap();
        let library = Library::open(&data).unwrap();
        Setup {
            dir,
            app,
            library,
            owner: None,
        }
    }

    fn database(&self) -> PathBuf {
        self.dir.path().join("data/outdoor.sqlite")
    }

    /// Changes the database behind the back of the app.
    fn change(&self, sql: &str, id: Uuid) {
        let raw = Connection::open(self.database()).unwrap();
        assert_eq!(raw.execute(sql, [id]).unwrap(), 1, "{sql}");
    }

    /// Opens the account, which is new on this device the first time.
    fn sign_in(&mut self, user: Uuid) {
        let mut storage = Storage::open(&self.database()).unwrap();
        let account = AccountRow {
            user_id: user,
            login: format!("{user}"),
            display: "Someone".into(),
            server: "http://192.0.2.1:8080".into(),
            device_id: Uuid::from_u128(0xd1),
            token: None,
            verifier: None,
            cursor: 0,
            added_at: 1,
            last_login_at: None,
            last_sync_at: None,
            sync_level: 1,
        };
        storage.save_account(&account).unwrap();
        core_app::testing::open_account(&self.app, user).unwrap();
        self.owner = Some(user);
    }

    fn import(&self, activity: Activity, points: Vec<TrackPoint>) -> Uuid {
        let track = Track {
            name: Some("Geheimtal".into()),
            activity: Some(activity),
            segments: vec![Segment {
                points,
                activity: Some(activity),
                reason: SegmentReason::Start,
            }],
        };
        let document = GpxDocument {
            name: None,
            waypoints: Vec::new(),
            tracks: vec![track],
        };
        let xml = write_gpx(&document).unwrap();
        self.app.import_gpx(&xml, None).unwrap().remove(0).id
    }

    /// A walk from `start` on, such as "2026-06-10T08:00:00Z", for so many minutes.
    fn walk(&self, start: &str, minutes: i64) -> Uuid {
        self.walk_from(HERE, start, minutes)
    }

    fn walk_from(&self, begin: [f64; 2], start: &str, minutes: i64) -> Uuid {
        let points = section(utc(start), begin, &[(4.0, minutes)]);
        self.import(Activity::Hike, points)
    }

    fn ride(&self, start: &str, parts: &[(f64, i64)]) -> Uuid {
        let points = section(utc(start), HERE, parts);
        self.import(Activity::Bike, points)
    }

    /// A flight entered by hand.
    fn flight(&self, day: &str, start: Option<&str>, minutes: Option<u32>) -> Uuid {
        let hand = HandTime {
            date: day.into(),
            start_ms: start.map(utc),
            duration_s: minutes.map(|minutes| minutes * 60),
        };
        self.app.add_flight(hand).unwrap()
    }

    fn igc(&self) -> Uuid {
        self.igc_of("gaggle.igc")
    }

    fn igc_of(&self, name: &str) -> Uuid {
        let file = Path::new(FIXTURES).join("flights").join(name);
        match self.app.import_flight(&file, FlightMode::Default).unwrap() {
            FlightImport::Imported { flight } => flight,
            other => panic!("{other:?}"),
        }
    }

    /// Adds a photo to a tour or a flight as an import does.
    fn attach(&self, track: Uuid, name: &str, says: &Says) -> Uuid {
        self.attach_as(track, name, says, MediaSource::Library, None)
    }

    fn attach_as(
        &self,
        track: Uuid,
        name: &str,
        says: &Says,
        source: MediaSource,
        time_ms: Option<i64>,
    ) -> Uuid {
        let file = format!("{}.jpg", Uuid::now_v7());
        fs::write(self.app.media_dir().join(&file), picture(name, says)).unwrap();
        let input = MediaInput {
            kind: MediaKind::Photo,
            source,
            file: Some(format!("media/{file}")),
            text: None,
            time_ms,
            lat: says.place.map(|[lat, _]| lat),
            lon: says.place.map(|[_, lon]| lon),
        };
        let added = self.app.add_track_media(track, None, input);
        added.unwrap().record.id
    }

    fn note(&self, track: Uuid, text: &str, time_ms: i64) {
        let input = MediaInput {
            kind: MediaKind::Text,
            source: MediaSource::Typed,
            file: None,
            text: Some(text.into()),
            time_ms: Some(time_ms),
            lat: None,
            lon: None,
        };
        self.app.add_track_media(track, None, input).unwrap();
    }

    /// A photo folder with these photos, read as Base does.
    fn folder(&self, name: &str, photos: &[(&str, Says)]) -> Uuid {
        let path = self.path(name);
        fs::create_dir(&path).unwrap();
        for (file, says) in photos {
            fs::write(path.join(file), picture(file, says)).unwrap();
        }
        let folder = self.library.add_folder(self.owner, &path).unwrap();
        let stop = AtomicBool::new(false);
        let library = &self.library;
        let end = library.read_folder(self.owner, folder, &[], &stop, &|_| {});
        assert_eq!(end.unwrap(), ReadEnd::Done);
        folder
    }

    fn path(&self, folder: &str) -> PathBuf {
        self.dir.path().join(folder)
    }

    /// The id of the photo with this file in the library.
    fn id(&self, folder: &str, file: &str) -> Uuid {
        let print = photo_library::print_of(&self.path(folder).join(file)).unwrap();
        let photo = self.library.content_with(self.owner, &print).unwrap();
        photo.unwrap().id
    }

    fn gather(&self, asked: &Asked) -> ReviewInput {
        gather(&self.app, &self.library, asked, &zone).unwrap()
    }

    /// What the photos of a new folder were taken on, in the order of `photos`.
    fn from(&self, photos: &[(&str, Says)]) -> Vec<PhotoFrom> {
        self.folder("matched", photos);
        let input = self.gather(&of_2026());
        let from = |(file, _): &(&str, Says)| of(&input, self.id("matched", file)).from;
        photos.iter().map(from).collect()
    }
}

fn of(input: &ReviewInput, id: Uuid) -> &ReviewPhoto {
    let mut photos = input.photos.iter();
    photos.find(|photo| photo.offer.id == id).unwrap()
}

fn ids(input: &ReviewInput) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = input.photos.iter().map(|photo| photo.offer.id).collect();
    ids.sort_unstable();
    ids
}

fn sorted<const N: usize>(mut ids: [Uuid; N]) -> [Uuid; N] {
    ids.sort_unstable();
    ids
}
