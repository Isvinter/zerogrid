//! Made up tours of a given pace, and accounts without a server.

use std::path::{Path, PathBuf};

use core_app::App;
use core_gpx::{GpxDocument, write_gpx};
use core_storage::{AccountRow, HandTime, Scope, Storage, SyncFile};
use core_sync::items::ROLE_POINTS;
use core_track::{Activity, Segment, SegmentReason, Track, TrackPoint};
use uuid::Uuid;

use super::{open, temp_dir};

pub const DAY_MS: i64 = 86_400_000;
/// 2026-06-01 00:00:00 UTC.
pub const JUNE: i64 = 1_780_272_000_000;

pub fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

pub fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// Flat northwards from `start_ms`: a fix every 5 s, each speed for its minutes.
pub fn section(start_ms: i64, activity: Activity, parts: &[(f64, i64)]) -> Segment {
    let mut p = TrackPoint::new(47.0, 11.0);
    p.ele = Some(500.0);
    p.time_ms = Some(start_ms);
    let mut points = vec![p];
    for &(kmh, minutes) in parts {
        for _ in 0..minutes * 12 {
            p.lat += kmh / 3.6 * 5.0 / 111_195.0;
            p.time_ms = p.time_ms.map(|t| t + 5000);
            points.push(p);
        }
    }
    Segment {
        points,
        activity: Some(activity),
        reason: SegmentReason::Start,
    }
}

pub fn import(app: &App, activity: Activity, segments: Vec<Segment>) -> Uuid {
    let track = Track {
        name: Some("Runde".into()),
        activity: Some(activity),
        segments,
    };
    let xml = write_gpx(&GpxDocument {
        name: None,
        waypoints: Vec::new(),
        tracks: vec![track],
    })
    .unwrap();
    app.import_gpx(&xml, None).unwrap().remove(0).id
}

pub fn ride(app: &App, start_ms: i64, activity: Activity, parts: &[(f64, i64)]) -> Uuid {
    import(app, activity, vec![section(start_ms, activity, parts)])
}

/// A tour stored as a ride that looks like one on a longboard.
pub fn rolling(app: &App, start_ms: i64) -> Uuid {
    ride(app, start_ms, Activity::Bike, &[(15.0, 20)])
}

pub fn hand_flight(app: &App) -> Uuid {
    app.add_flight(HandTime {
        date: "2026-06-05".into(),
        start_ms: None,
        duration_s: Some(600),
    })
    .unwrap()
}

/// Adds the account `user` to the device, as a sign-in would.
pub fn add_account(dir: &Path, user: Uuid) {
    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage
        .save_account(&AccountRow {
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
        })
        .unwrap();
}

pub fn switch(app: &App, user: Uuid) {
    core_app::testing::open_account(app, user).unwrap();
}

/// An app with the accounts of Alex and Kim, Alex's open.
pub fn two_accounts(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(&format!("rides-{name}"));
    let app = open(&dir);
    add_account(&dir, alex());
    add_account(&dir, kim());
    switch(&app, alex());
    (app, dir)
}

pub fn setting(dir: &Path, key: &str) -> Option<String> {
    let storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.setting(key).unwrap()
}

pub fn set_setting(dir: &Path, key: &str, value: &str) {
    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.set_setting(key, value, 1).unwrap();
}

/// Makes the points of a tour of alex ones the server has and this device lacks.
pub fn take_points(dir: &Path, id: Uuid) {
    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.set_scope(Scope::Owner(alex()));
    storage
        .put_sync_file(&SyncFile {
            item: id,
            role: ROLE_POINTS.into(),
            sha256: [7; 32],
            size: 10,
            held: false,
            at_server: true,
            wanted: 1,
            failed: false,
        })
        .unwrap();
}
