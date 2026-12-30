use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_location::{Fix, SourceStatus};
use core_storage::{AccountRow, Storage};
use core_track::{Segment, TrackPoint};

use super::*;
use crate::{AppListener, RecordingStatus};

struct Quiet;
impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn new_app(name: &str) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("core-app-gpx-{name}-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    (app, dir)
}

fn storage(dir: &Path) -> Storage {
    Storage::open(&dir.join("app.sqlite")).unwrap()
}

/// Adds the account `user` to the device, as a sign-in would.
fn add_account(dir: &Path, user: Uuid) {
    let account = AccountRow {
        user_id: user,
        login: format!("{user}"),
        display: "Emma".into(),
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
    storage(dir).save_account(&account).unwrap();
}

fn switch(app: &App, user: Uuid) {
    crate::testing::open_account(app, user).unwrap();
}

/// One `<trk>` of two segments; `timed` gives every point a time.
fn trk(kind: Option<&str>, timed: bool) -> String {
    let mut xml = String::from("<trk><name>Seeweg</name>");
    if let Some(kind) = kind {
        write!(xml, "<type>{kind}</type>").unwrap();
    }
    for segment in 0..2 {
        xml.push_str("<trkseg>");
        for i in 0..3 {
            let n = segment * 3 + i;
            write!(xml, r#"<trkpt lat="50.{n:04}" lon="10.0">"#).unwrap();
            if timed {
                write!(xml, "<time>2024-05-01T10:00:{n:02}Z</time>").unwrap();
            }
            xml.push_str("</trkpt>");
        }
        xml.push_str("</trkseg>");
    }
    xml + "</trk>"
}

fn gpx(tracks: &[String]) -> String {
    format!(
        r#"<gpx version="1.1" creator="t" xmlns="http://www.topografix.com/GPX/1/1">{}</gpx>"#,
        tracks.concat()
    )
}

fn hike() -> String {
    gpx(&[trk(Some("hike"), true)])
}

fn take(app: &App, xml: &str, mode: ImportMode) -> GpxImport {
    app.take_gpx(xml, None, mode).unwrap()
}

fn recorded(times: &[Option<i64>]) -> Track {
    let points = times
        .iter()
        .enumerate()
        .map(|(i, &time_ms)| TrackPoint {
            time_ms,
            ..TrackPoint::new(50.0 + i as f64 / 1000.0, 10.0)
        })
        .collect();
    Track {
        segments: vec![Segment {
            points,
            ..Segment::default()
        }],
        ..Track::default()
    }
}

#[test]
fn the_same_recording_has_the_same_id() {
    let track = recorded(&[Some(1000), Some(2000), Some(3000)]);
    let id = gpx_recording_id(&track).unwrap();
    let mut other = track.clone();
    other.name = Some("Seeweg".into());
    other.activity = Some(Activity::Bike);
    other.segments[0].points[0].ele = Some(12.0);
    let rest = other.segments[0].points.split_off(1);
    other.segments.push(Segment {
        points: rest,
        ..Segment::default()
    });
    assert_eq!(gpx_recording_id(&other), Some(id));
    let mut later = track.clone();
    later.segments[0].points[1].time_ms = Some(2001);
    assert_ne!(gpx_recording_id(&later), Some(id));
    let mut moved = track.clone();
    moved.segments[0].points[1].lat += 1e-6;
    assert_ne!(gpx_recording_id(&moved), Some(id));
}

#[test]
fn a_recording_without_times_has_none() {
    assert_eq!(gpx_recording_id(&recorded(&[Some(1), None, Some(3)])), None);
    assert_eq!(gpx_recording_id(&recorded(&[Some(1)])), None);
}

#[test]
fn a_file_is_taken_once() {
    let (app, _dir) = new_app("once");
    let first = take(&app, &hike(), ImportMode::Default);
    assert_eq!(first.imported.len(), 1);
    let id = first.imported[0].id;
    app.rename_track(id, "Runde mit Oma").unwrap();
    app.set_track_activity(id, Activity::Bike).unwrap();
    let before = app.track_detail(id).unwrap().record;
    let second = take(&app, &hike(), ImportMode::Default);
    assert!(second.imported.is_empty());
    assert_eq!((second.known, second.deleted), (vec![id], vec![]));
    assert_eq!(app.list_tracks().unwrap(), vec![before]);
}

#[test]
fn a_new_tour_has_the_time_of_its_last_point() {
    let (app, _dir) = new_app("time");
    let last = 1_714_557_605_000;
    let tour = take(&app, &hike(), ImportMode::Default).imported.remove(0);
    assert_eq!(tour.created_at_ms, last);
    app.delete_track(tour.id).unwrap();
    let back = take(&app, &hike(), ImportMode::Recreate).imported.remove(0);
    assert!(back.created_at_ms > last);
}

#[test]
fn one_file_with_the_same_track_twice_gives_one_tour() {
    let (app, _dir) = new_app("twice");
    let xml = gpx(&[trk(Some("hike"), true), trk(Some("bike"), true)]);
    let taken = take(&app, &xml, ImportMode::Default);
    assert_eq!(taken.imported.len(), 1);
    assert!(taken.known.is_empty());
    // Once it is there, it is known once.
    let again = take(&app, &xml, ImportMode::Default);
    assert_eq!(again.known, vec![taken.imported[0].id]);
    assert_eq!(app.list_tracks().unwrap().len(), 1);
}

#[test]
fn a_deleted_tour_comes_back_only_if_wanted() {
    let (app, _dir) = new_app("deleted");
    let id = take(&app, &hike(), ImportMode::Default).imported[0].id;
    let sections = app.section_ids(id).unwrap();
    app.delete_track(id).unwrap();
    let again = take(&app, &hike(), ImportMode::Default);
    assert!(again.imported.is_empty() && again.known.is_empty());
    assert_eq!(again.deleted, vec![id]);
    assert!(app.list_tracks().unwrap().is_empty());
    // The same deleted recording twice in one file is one tour.
    let both = gpx(&[trk(Some("hike"), true), trk(Some("hike"), true)]);
    assert_eq!(take(&app, &both, ImportMode::Default).deleted, vec![id]);
    let back = take(&app, &hike(), ImportMode::Recreate);
    assert_eq!(back.imported.len(), 1);
    assert_eq!((back.imported[0].id, back.deleted), (id, vec![]));
    assert_eq!(app.section_ids(id).unwrap(), sections);
    assert_eq!(app.list_tracks().unwrap().len(), 1);
}

#[test]
fn without_times_each_import_is_a_tour() {
    let (app, _dir) = new_app("untimed");
    let xml = gpx(&[trk(Some("hike"), false)]);
    for _ in 0..2 {
        let taken = take(&app, &xml, ImportMode::Default);
        assert_eq!((taken.imported.len(), taken.known.len()), (1, 0));
    }
    assert_eq!(app.list_tracks().unwrap().len(), 2);
}

#[test]
fn another_account_gets_an_id_of_its_own() {
    let (app, dir) = new_app("accounts");
    let (emma, oma) = (Uuid::from_u128(0xa), Uuid::from_u128(0xb));
    add_account(&dir, emma);
    add_account(&dir, oma);
    switch(&app, emma);
    let first = take(&app, &hike(), ImportMode::Default).imported.remove(0);
    switch(&app, oma);
    let second = take(&app, &hike(), ImportMode::Default);
    assert_eq!(second.imported.len(), 1);
    let id = second.imported[0].id;
    assert_ne!(id, first.id);
    let again = take(&app, &hike(), ImportMode::Default);
    assert!(again.imported.is_empty());
    assert_eq!(again.known, vec![id]);
    app.delete_track(id).unwrap();
    assert_eq!(take(&app, &hike(), ImportMode::Default).deleted, vec![id]);
    let back = take(&app, &hike(), ImportMode::Recreate);
    assert_eq!(back.imported[0].id, id);
    switch(&app, emma);
    assert_eq!(app.list_tracks().unwrap(), vec![first]);
}

#[test]
fn the_id_does_not_depend_on_other_accounts() {
    let (emma, oma) = (Uuid::from_u128(0xa), Uuid::from_u128(0xb));
    let [alone, shared] = [false, true].map(|with_other| {
        let (app, dir) = new_app("others");
        add_account(&dir, emma);
        if with_other {
            add_account(&dir, oma);
            switch(&app, oma);
            take(&app, &hike(), ImportMode::Default);
        }
        switch(&app, emma);
        take(&app, &hike(), ImportMode::Default).imported[0].id
    });
    assert_eq!(alone, shared);
}

#[test]
fn a_tour_from_before_the_account_is_known() {
    let (app, dir) = new_app("claimed");
    let id = take(&app, &hike(), ImportMode::Default).imported[0].id;
    let emma = Uuid::from_u128(0xa);
    add_account(&dir, emma);
    storage(&dir).claim_unowned(emma).unwrap();
    switch(&app, emma);
    let again = take(&app, &hike(), ImportMode::Default);
    assert!(again.imported.is_empty());
    assert_eq!(again.known, vec![id]);
    app.delete_track(id).unwrap();
    assert_eq!(take(&app, &hike(), ImportMode::Default).deleted, vec![id]);
}

#[test]
fn a_failed_recreation_leaves_the_tour_deleted() {
    let (app, dir) = new_app("failed");
    let mut storage = storage(&dir);
    // The recording's tour, deleted, with sections of other ids.
    let tracks = read_tracks(&hike(), None).unwrap();
    let (track, activity) = &tracks[0];
    let id = gpx_recording_id(track).unwrap();
    let values = tour_values(track);
    let ids = [Uuid::now_v7(), Uuid::now_v7()];
    storage
        .import_track_with_ids(id, &ids, track, *activity, &values, 1)
        .unwrap();
    storage.delete_track(id, 2).unwrap();
    // Another tour has the id the first section is to get.
    let ids = [Uuid::new_v5(&id, &0u32.to_le_bytes()), Uuid::now_v7()];
    storage
        .import_track_with_ids(Uuid::now_v7(), &ids, track, *activity, &values, 1)
        .unwrap();
    assert!(app.take_gpx(&hike(), None, ImportMode::Recreate).is_err());
    assert_eq!(storage.track_presence(id).unwrap(), Presence::Deleted);
}

#[test]
fn signed_out_nothing_is_taken() {
    let (app, dir) = new_app("signed-out");
    add_account(&dir, Uuid::from_u128(0xa));
    app.lock().unwrap();
    let refused = app.take_gpx(&hike(), None, ImportMode::Default);
    let expected = app.import_gpx(&hike(), None);
    assert_eq!(
        refused.unwrap_err().to_string(),
        expected.unwrap_err().to_string()
    );
}

#[test]
fn two_devices_make_the_same_tour() {
    let user = Uuid::from_u128(0xa);
    let [a, b] = ["device-a", "device-b"].map(|name| {
        let (app, dir) = new_app(name);
        add_account(&dir, user);
        switch(&app, user);
        let id = take(&app, &hike(), ImportMode::Default).imported[0].id;
        (id, app.section_ids(id).unwrap())
    });
    assert_eq!(a.1.len(), 2);
    assert_eq!(a, b);
}

#[test]
fn a_file_without_sport_stores_nothing() {
    let (app, _dir) = new_app("sport");
    let xml = gpx(&[trk(Some("hike"), true), trk(None, false)]);
    let refused = app.take_gpx(&xml, None, ImportMode::Default);
    assert!(matches!(refused, Err(AppError::ActivityRequired)));
    assert!(app.list_tracks().unwrap().is_empty());
}
