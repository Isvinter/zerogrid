//! Another account is opened while the tours are gone through.

use std::path::PathBuf;
use std::sync::Arc;

use core_location::{Fix, SourceStatus};
use core_storage::AccountRow;
use core_track::{Segment, TrackPoint, tour_values};

use super::*;
use crate::{AppListener, RecordingStatus};

struct Quiet;
impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

const ALEX: Uuid = Uuid::from_u128(0xa1);
const KIM: Uuid = Uuid::from_u128(0xb2);

/// An app with a drive stored as a ride `tours` times for each of two
/// accounts, that of alex open.
fn app_of_two(name: &str, tours: usize) -> (App, PathBuf) {
    let dir = std::env::temp_dir().join(format!("core-app-check-{name}-{}", Uuid::now_v7()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    let mut track = Track {
        activity: Some(Activity::Bike),
        segments: vec![Segment::default()],
        ..Track::default()
    };
    // 90 km/h, 125 m every 5 s.
    track.segments[0].points = (0..240)
        .map(|i| TrackPoint {
            time_ms: Some(i * 5000),
            ..TrackPoint::new(47.0 + i as f64 * 125.0 / 111_195.0, 11.0)
        })
        .collect();
    for user in [KIM, ALEX] {
        let account = AccountRow {
            user_id: user,
            login: user.to_string(),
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
        app.shared.inner().storage.save_account(&account).unwrap();
        app.open_unchecked(user).unwrap();
        let storage = &mut app.shared.inner().storage;
        for _ in 0..tours {
            let values = tour_values(&track);
            storage
                .import_track(&track, Activity::Bike, &values, 1)
                .unwrap();
        }
    }
    (app, dir)
}

/// Does `what` when it is called for the `n`th time.
fn at(n: u32, mut what: impl FnMut()) -> impl FnMut() {
    let mut calls = 0;
    move || {
        calls += 1;
        if calls == n {
            what();
        }
    }
}

fn activities(app: &App, user: Uuid) -> Vec<Activity> {
    app.open_unchecked(user).unwrap();
    let tracks = app.list_tracks().unwrap();
    tracks.iter().map(|track| track.activity).collect()
}

#[test]
fn the_check_ends_when_the_account_changes() {
    let (app, dir) = app_of_two("switch", 3);
    assert_eq!(app.check_tours().unwrap().suspects.len(), 3);
    for n in 1..=3 {
        app.open_unchecked(ALEX).unwrap();
        let check = app.check_tours_with(at(n, || app.open_unchecked(KIM).unwrap()));
        assert!(matches!(check, Err(AppError::NotSignedIn)), "{n}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_tour_that_vanishes_is_skipped() {
    let (app, dir) = app_of_two("vanish", 3);
    let mut ids = app.shared.inner().storage.finished_tours().unwrap();
    let last = ids.pop().unwrap();
    app.tour_is_fine(&ids[..1]).unwrap();
    let check = app
        .check_tours_with(at(1, || {
            app.delete_track(ids[0]).unwrap();
            app.delete_track(last).unwrap();
        }))
        .unwrap();
    assert_eq!((check.checked, check.waiting), (1, 0));
    assert_eq!(check.suspects.len(), 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn no_tour_changes_once_the_account_has_changed() {
    let (app, dir) = app_of_two("change", 3);
    app.open_unchecked(KIM).unwrap();
    let kims = app.shared.inner().storage.finished_tours().unwrap();
    app.open_unchecked(ALEX).unwrap();
    let mut ids = app.shared.inner().storage.finished_tours().unwrap();
    ids.truncate(2);
    // Even if the other account had them.
    ids.extend(kims);

    let to_kim = at(2, || {
        app.open_unchecked(KIM).unwrap();
        crate::sync::take_asked(&app);
    });
    let done = app.set_tours_activity_with(&ids, Activity::Hike, to_kim);

    assert!(matches!(done, Err(AppError::NotSignedIn)));
    // Nothing of kim changed, so there is nothing to send.
    assert!(!crate::sync::take_asked(&app));
    assert_eq!(activities(&app, KIM), [Activity::Bike; 3]);
    let alex = activities(&app, ALEX);
    let hikes = alex.iter().filter(|a| **a == Activity::Hike).count();
    assert_eq!(hikes, 1);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn others_get_the_lock_between_two_changes() {
    let (app, dir) = app_of_two("lock", 60);
    let ids = app.shared.inner().storage.finished_tours().unwrap();
    let (app, (begun, wait)) = (&app, std::sync::mpsc::channel());
    let mut started = 0;
    let done = std::thread::scope(|threads| {
        threads.spawn(move || {
            wait.recv().unwrap();
            app.open_unchecked(KIM).unwrap();
        });
        app.set_tours_activity_with(&ids, Activity::Hike, || {
            started += 1;
            // Once the switch has happened, nobody listens any more.
            let _ = begun.send(());
        })
    });
    assert!(matches!(done, Err(AppError::NotSignedIn)));
    assert!(started < 30, "the switch waited for {started} tours");
    let _ = std::fs::remove_dir_all(dir);
}
