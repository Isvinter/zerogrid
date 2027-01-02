//! A made-up year of 2025, and reviews of it: four hikes with photos, three rides, days
//! on skis and one in the mountains nobody recorded, and Emma in December.

use std::path::PathBuf;

use core_app::MediaInput;
use core_book::Progress;
use core_book::review::{Extent, OutlineEdit, ReviewAsked, ReviewKind, ReviewOrder};
use core_storage::{MediaKind, MediaSource};
use photo_library::Label;
use time::{Date, Month};

use super::super::forms::ListForm;
use super::super::gathered::Sources;
use super::super::job::{Work, run};
use super::*;
use crate::book_models::ModelSettings;
use crate::library::find::tests::{Setup, label, picture, west};

/// There is room on the disk.
pub(in crate::reviews) const MUCH: fn(&Path) -> std::io::Result<u64> = |_| Ok(u64::MAX);

/// How a run goes.
#[derive(Clone, Copy)]
pub(in crate::reviews) struct How<'a> {
    pub models: Option<&'a ModelSettings>,
    /// Hears each step, before the next.
    pub tell: &'a (dyn Fn(&'static str, usize, usize) + Sync),
}

pub(in crate::reviews) const PLAIN: How = How {
    models: None,
    tell: &|_, _, _| {},
};

pub(in crate::reviews) struct Year {
    pub s: Setup,
    pub zone: jiff::tz::TimeZone,
    /// The photo folder of the days outdoors, which is ticked as such.
    pub outdoor: Uuid,
    pub path: PathBuf,
    pub hikes: Vec<Uuid>,
    pub rides: Vec<Uuid>,
}

pub(in crate::reviews) fn date(month: u8, day: u8) -> Date {
    Date::from_calendar_date(2025, Month::try_from(month).unwrap(), day).unwrap()
}

/// All of 2025.
pub(in crate::reviews) fn asked() -> ReviewAsked {
    ReviewAsked {
        order: ReviewOrder {
            from: date(1, 1),
            to: date(12, 31),
            kind: ReviewKind::Mixed,
            extent: Extent::Normal,
            persons: Vec::new(),
            title: "2025".to_owned(),
            below: "Unser Jahr".to_owned(),
        },
        tours: true,
        flights: true,
        folders: None,
    }
}

/// An hour from 08:00 UTC on.
pub(in crate::reviews) fn add_tour(place: &Place, sport: &str, day: &str) -> Uuid {
    add_tour_at(place, sport, day, 10)
}

/// All others are at 10 degrees north, which counts as home.
pub(in crate::reviews) fn add_tour_at(place: &Place, sport: &str, day: &str, north: u8) -> Uuid {
    let gpx = format!(
        r#"<?xml version="1.0"?><gpx version="1.1" creator="t"><trk>
        <name>Geheime Runde</name><type>{sport}</type><trkseg>
        <trkpt lat="{north}.0" lon="20.0"><ele>500</ele><time>{day}T08:00:00Z</time></trkpt>
        <trkpt lat="{north}.02" lon="20.0"><ele>600</ele><time>{day}T08:30:00Z</time></trkpt>
        <trkpt lat="{north}.04" lon="20.0"><ele>700</ele><time>{day}T09:00:00Z</time></trkpt>
        </trkseg></trk></gpx>"#
    );
    place.app.import_gpx(&gpx, None).unwrap()[0].id
}

/// With photos of these days, as "0206-1", which all show the same.
pub(super) fn folder_of(s: &Setup, name: &str, days: &[&str], kind: &str) -> (Uuid, PathBuf) {
    let names = days.iter().map(|day| format!("IMG-2025{day}.jpg"));
    let names: Vec<String> = names.collect();
    let all: Vec<&str> = names.iter().map(|name| &**name).collect();
    let (folder, path) = s.folder(name, &all);
    let label = Label {
        kind: kind.into(),
        people: u32::from(kind == "people"),
        words: vec!["Schnee".into()],
        sentence: "Geheimer Satz.".into(),
        model: "gespielt:1b".into(),
        version: 1,
        made_at_ms: 1,
    };
    let owner = owner_of(s.accounts.scope()).unwrap();
    let library = s.place.photos.library().unwrap();
    for name in all {
        let photo = s.id(&path.join(name));
        assert!(library.set_label(owner, photo, &label).unwrap());
    }
    (folder, path)
}

impl Year {
    pub fn new() -> Year {
        Year::of(Setup::new())
    }

    /// With the account of ALEX open; whoever makes it removes its folder.
    pub fn signed_in(name: &str) -> Year {
        let (place, accounts) = Place::signed_in(name);
        Year::of(Setup {
            accounts,
            ..Setup::of(place)
        })
    }

    fn of(s: Setup) -> Year {
        let outdoors = ["0206-1", "0206-2", "0207-1", "0207-2", "0213-1", "1110-1"];
        let emma = ["1204-1", "1205-1", "1211-1", "1212-1", "1218-1"];
        let (outdoor, path) = folder_of(&s, "outdoors", &outdoors, "landscape");
        folder_of(&s, "emma", &emma, "people");
        s.place.app.set_outdoor_folder(outdoor, true).unwrap();
        let hikes = ["2025-09-05", "2025-09-12", "2025-09-19", "2025-09-26"];
        let hikes = hikes.map(|day| add_tour(&s.place, "hiking", day));
        let rides = ["2025-05-02", "2025-05-04", "2025-05-06"];
        let rides = rides.map(|day| add_tour(&s.place, "cycling", day));
        let year = Year {
            s,
            zone: west(),
            outdoor,
            path,
            hikes: hikes.into(),
            rides: rides.into(),
        };
        for hike in year.hikes.clone() {
            for minute in [10, 25, 40] {
                year.add_photo(hike, minute);
            }
        }
        year
    }

    /// Taken so many minutes after the begin of the tour.
    pub fn add_photo(&self, tour: Uuid, minute: i64) -> Uuid {
        let app = &self.s.place.app;
        let begin = app.track_detail(tour).unwrap().record.started_at_ms;
        let file = format!("media/{}.jpg", Uuid::now_v7());
        picture(&self.s.place.dir.join(&file), &format!("{tour} {minute}"));
        let input = MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Library,
            file: Some(file),
            text: None,
            time_ms: begin.map(|ms| ms + minute * 60_000),
            lat: None,
            lon: None,
        };
        let id = app.add_track_media(tour, None, input).unwrap().record.id;
        app.set_photo_label(id, &label(&["Himmel"])).unwrap();
        id
    }

    pub fn reviews(&self) -> &Reviews {
        &self.s.place.reviews
    }

    pub fn scope(&self) -> Scope {
        self.s.accounts.scope()
    }

    pub fn sources(&self) -> Sources<'_> {
        Sources {
            app: &self.s.place.app,
            photos: &self.s.place.photos,
            accounts: &self.s.accounts,
            zone: &self.zone,
        }
    }

    pub fn composed(&self) -> Uuid {
        self.reviews().compose(&self.sources(), asked()).unwrap()
    }

    pub fn open(&self, id: Uuid) -> OpenReview {
        self.reviews().open(&self.sources(), id).unwrap()
    }

    pub fn list(&self, id: Uuid) -> ListForm {
        self.open(id).list.unwrap()
    }

    pub fn edit(&self, id: Uuid, edit: OutlineEdit) -> CommandResult<ListForm> {
        let edited = self.reviews().edit(&self.sources(), id, edit);
        edited.map(|open| open.list.unwrap())
    }

    pub fn begin(&self, id: Uuid) -> Started {
        self.reviews().begin(self.scope(), id, &MUCH).unwrap()
    }

    /// As the thread of a review does it.
    pub fn run(&self, started: &Started, how: &How) {
        run(&Work {
            reviews: self.reviews(),
            from: self.sources(),
            review: started.review,
            stop: &started.stop,
            models: how.models,
            tell: &|stage, done, total| {
                self.reviews().progress(stage, done, total);
                (how.tell)(stage, done, total);
            },
        });
        self.reviews().end();
    }

    pub fn state(&self, id: Uuid) -> (ReviewStage, Vec<String>) {
        let state = self.reviews().store.state(id).unwrap();
        (state.stage, state.remarks)
    }

    /// With its book, made without a model.
    pub fn made(&self) -> Uuid {
        let id = self.composed();
        self.run(&self.begin(id), &PLAIN);
        let (stage, remarks) = self.state(id);
        assert_eq!(stage, ReviewStage::Book(Progress::Finished), "{remarks:?}");
        id
    }
}
