//! Tours whose pace does not fit their sport (`App::check_tours`), what the
//! user said about them, and the sport of many tours at once
//! (`App::set_tours_activity`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::rides::{
    DAY_MS, JUNE, add_account, alex, hand_flight, import, kim, ride, rolling, section, set_setting,
    setting, switch, take_points, two_accounts,
};
use common::{open, temp_dir};
use core_app::{App, AppError, TourCheck};
use core_storage::{Storage, StorageError};
use core_track::{Activity, Hint, SegmentReason};
use uuid::Uuid;

fn own_key(user: Uuid) -> String {
    format!("tour_check:{}", user.simple())
}

fn found(check: &TourCheck) -> Vec<(Uuid, Hint)> {
    check.suspects.iter().map(|s| (s.id, s.hint)).collect()
}

fn activity(app: &App, id: Uuid) -> Activity {
    app.track_detail(id).unwrap().record.activity
}

fn is_no_owner<T>(result: Result<T, AppError>) -> bool {
    matches!(result, Err(AppError::Storage(StorageError::NoOwner)))
}

#[test]
fn finds_each_kind_and_leaves_the_rest() {
    let (app, dir) = two_accounts("kinds");
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    // Not imported in the order of their days.
    let bike = ride(
        &app,
        JUNE + 2 * DAY_MS,
        Activity::Hike,
        &[(20.0, 20), (24.0, 20)],
    );
    let longboard = rolling(&app, JUNE + DAY_MS);
    let parts = [(25.0, 60), (90.0, 5)];
    let partly = ride(&app, JUNE + 4 * DAY_MS, Activity::Bike, &parts);
    let car = ride(&app, JUNE + 3 * DAY_MS, Activity::Bike, &[(90.0, 20)]);
    ride(&app, JUNE + 5 * DAY_MS, Activity::Hike, &[(5.0, 60)]);
    hand_flight(&app);
    let missing = ride(&app, JUNE + 6 * DAY_MS, Activity::Bike, &[(90.0, 20)]);
    take_points(&dir, missing);

    let check = app.check_tours().unwrap();

    assert_eq!(
        found(&check),
        [
            (partly, Hint::PartlyCar),
            (car, Hint::Car),
            (bike, Hint::Bike),
            (longboard, Hint::Longboard),
        ]
    );
    assert_eq!((check.checked, check.waiting), (5, 1));
    assert_eq!(check.longboard_since.as_deref(), Some("2026-06-01"));
    let first = &check.suspects[1];
    assert_eq!(first.activity, Activity::Bike);
    assert!((first.distance_m - 30_000.0).abs() < 100.0, "{first:?}");
    assert!((first.median_kmh - 90.0).abs() < 1.0, "{first:?}");
    assert!((first.car_m - 30_000.0).abs() < 100.0, "{first:?}");

    let json = serde_json::to_value(&check).unwrap();
    assert_eq!(json["suspects"][0]["hint"], "partly_car");
    assert_eq!(json["suspects"][0]["activity"], "bike");
}

#[test]
fn a_recording_without_times_is_checked_without_a_hint() {
    let app = open(&temp_dir("check-no-times"));
    let mut section = section(JUNE, Activity::Bike, &[(90.0, 20)]);
    for point in &mut section.points {
        point.time_ms = None;
    }
    import(&app, Activity::Bike, vec![section]);
    let check = app.check_tours().unwrap();
    assert_eq!((check.suspects.len(), check.checked), (0, 1));
}

#[test]
fn without_a_date_there_is_no_longboard() {
    let app = open(&temp_dir("check-no-date"));
    let tour = rolling(&app, JUNE);
    let check = app.check_tours().unwrap();
    assert_eq!((found(&check), check.longboard_since), (vec![], None));

    app.set_longboard_since(Some("2026-06-01")).unwrap();
    let check = app.check_tours().unwrap();
    assert_eq!(found(&check), [(tour, Hint::Longboard)]);
    app.set_longboard_since(None).unwrap();
    let check = app.check_tours().unwrap();
    assert_eq!((found(&check), check.longboard_since), (vec![], None));
}

#[test]
fn before_the_date_there_is_none() {
    let app = open(&temp_dir("check-before"));
    // It ends on the day, but begins before it.
    rolling(&app, JUNE - 60_000);
    let on_the_day = rolling(&app, JUNE);
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    let check = app.check_tours().unwrap();
    assert_eq!(found(&check), [(on_the_day, Hint::Longboard)]);
    assert_eq!(check.checked, 2);
}

#[test]
fn sections_of_different_sports_are_only_looked_at_for_a_car() {
    let app = open(&temp_dir("check-mixed"));
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    let hour = 3_600_000;
    let mixed = |start, kmh| {
        let first = section(start, Activity::Hike, &[(kmh, 20)]);
        let second = section(start + hour, Activity::Bike, &[(kmh, 20)]);
        import(&app, Activity::Hike, vec![first, second])
    };
    mixed(JUNE, 15.0);
    mixed(JUNE + DAY_MS, 20.0);
    assert_eq!(found(&app.check_tours().unwrap()), []);
    let car = mixed(JUNE + 2 * DAY_MS, 90.0);
    assert_eq!(found(&app.check_tours().unwrap()), [(car, Hint::Car)]);
}

#[test]
fn a_damaged_tour_waits_and_the_others_go_on() {
    let dir = temp_dir("check-damaged");
    let app = open(&dir);
    let damaged = ride(&app, JUNE, Activity::Bike, &[(90.0, 20)]);
    let car = ride(&app, JUNE + DAY_MS, Activity::Bike, &[(90.0, 20)]);
    rusqlite::Connection::open(dir.join("app.sqlite"))
        .unwrap()
        .execute(
            "UPDATE tracks SET activity = 'unknown' WHERE id = ?1",
            [damaged],
        )
        .unwrap();
    let check = app.check_tours().unwrap();
    assert_eq!(found(&check), [(car, Hint::Car)]);
    assert_eq!((check.checked, check.waiting), (1, 1));
}

#[test]
fn fine_stays_fine_after_a_restart() {
    let dir = temp_dir("check-fine");
    let app = open(&dir);
    let [fine, gone, other] =
        [0, 1, 2].map(|day| ride(&app, JUNE + day * DAY_MS, Activity::Bike, &[(90.0, 20)]));
    app.tour_is_fine(&[fine, gone]).unwrap();
    app.delete_track(gone).unwrap();
    drop(app);

    let app = open(&dir);
    let check = app.check_tours().unwrap();
    assert_eq!(found(&check), [(other, Hint::Car)]);
    assert_eq!((check.checked, check.waiting), (2, 0));

    // The next change drops what is gone and keeps the rest.
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    let stored: serde_json::Value =
        serde_json::from_str(&setting(&dir, "tour_check").unwrap()).unwrap();
    assert_eq!(
        stored,
        serde_json::json!({ "longboard_since": "2026-06-01", "fine": [fine] })
    );
}

#[test]
fn an_unreadable_setting_counts_as_empty_and_stays_until_a_change() {
    let dir = temp_dir("check-unreadable");
    let app = open(&dir);
    let tour = rolling(&app, JUNE);
    set_setting(&dir, "tour_check", "{\"longboard_since\":");
    let check = app.check_tours().unwrap();
    assert_eq!((found(&check), check.longboard_since), (vec![], None));
    assert_eq!(
        setting(&dir, "tour_check").as_deref(),
        Some("{\"longboard_since\":")
    );
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    let check = app.check_tours().unwrap();
    assert_eq!(found(&check), [(tour, Hint::Longboard)]);
}

#[test]
fn a_day_that_is_none_is_refused() {
    let app = open(&temp_dir("check-day"));
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    for day in ["2026-13-01", "2026-02-30", "2026-6-1", "", "gestern"] {
        let refused = app.set_longboard_since(Some(day));
        assert!(refused.is_err(), "{day}");
    }
    let since = app.check_tours().unwrap().longboard_since;
    assert_eq!(since.as_deref(), Some("2026-06-01"));
}

#[test]
fn another_account_sees_neither_suspects_nor_settings() {
    let (app, dir) = two_accounts("accounts");
    let fine = ride(&app, JUNE, Activity::Bike, &[(90.0, 20)]);
    let car = ride(&app, JUNE + DAY_MS, Activity::Bike, &[(90.0, 20)]);
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    app.tour_is_fine(&[fine]).unwrap();

    switch(&app, kim());
    let empty = TourCheck::default();
    assert_eq!(app.check_tours().unwrap(), empty);
    // Kim cannot change them either.
    let done = app.set_tours_activity(&[car], Activity::Hike).unwrap();
    assert_eq!((done.changed, done.failed), (vec![], 1));
    app.tour_is_fine(&[car]).unwrap();
    let kims = setting(&dir, &own_key(kim())).unwrap();
    assert!(!kims.contains(&car.to_string()), "{kims}");

    app.lock().unwrap();
    assert_eq!(app.check_tours().unwrap(), empty);
    assert!(is_no_owner(app.set_longboard_since(None)));
    assert!(is_no_owner(app.tour_is_fine(&[car])));
    assert!(is_no_owner(app.set_tours_activity(&[car], Activity::Hike)));

    switch(&app, alex());
    let check = app.check_tours().unwrap();
    assert_eq!(found(&check), [(car, Hint::Car)]);
    assert_eq!(check.longboard_since.as_deref(), Some("2026-06-01"));
}

#[test]
fn the_setting_goes_to_the_account_that_owns_all_tours() {
    let dir = temp_dir("check-takeover");
    let app = open(&dir);
    let tour = ride(&app, JUNE, Activity::Bike, &[(90.0, 20)]);
    app.tour_is_fine(&[tour]).unwrap();
    let before = setting(&dir, "tour_check");
    add_account(&dir, alex());
    add_account(&dir, kim());

    // The tour is nobody's yet: the setting stays where it is.
    switch(&app, kim());
    app.check_tours().unwrap();
    assert_eq!(setting(&dir, "tour_check"), before);
    assert_eq!(setting(&dir, &own_key(kim())), None);

    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.claim_unowned(alex()).unwrap();
    drop(storage);
    app.check_tours().unwrap();
    assert_eq!(setting(&dir, "tour_check"), before);
    switch(&app, alex());
    // Also if the first thing alex does is a change.
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    assert_eq!(setting(&dir, "tour_check"), None);
    let check = app.check_tours().unwrap();
    assert_eq!((found(&check), check.checked), (vec![], 1));
}

#[test]
fn removing_the_account_removes_its_setting() {
    let (app, dir) = two_accounts("removed");
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    switch(&app, kim());
    app.set_longboard_since(Some("2026-06-02")).unwrap();
    app.remove_account_from_device().unwrap();
    assert_eq!(setting(&dir, &own_key(kim())), None);
    assert!(setting(&dir, &own_key(alex())).is_some());
}

#[test]
fn a_tour_changed_to_longboard_is_no_suspect_any_more() {
    let app = open(&temp_dir("check-changed"));
    app.set_longboard_since(Some("2026-06-01")).unwrap();
    let tour = rolling(&app, JUNE);
    assert_eq!(
        found(&app.check_tours().unwrap()),
        [(tour, Hint::Longboard)]
    );
    app.set_tours_activity(&[tour], Activity::Longboard)
        .unwrap();
    let check = app.check_tours().unwrap();
    assert_eq!((found(&check), check.checked), (vec![], 1));
}

#[test]
fn changes_many_and_counts_what_failed() {
    let (app, dir) = two_accounts("many");
    let mut lunch = section(JUNE + 1_200_000, Activity::Hike, &[(0.0, 10)]);
    lunch.reason = SegmentReason::Rest;
    let with_rest = vec![section(JUNE, Activity::Bike, &[(15.0, 20)]), lunch];
    let first = import(&app, Activity::Bike, with_rest);
    let [second, third, gone, missing] = [1, 2, 3, 4].map(|day| rolling(&app, JUNE + day * DAY_MS));
    let flight = hand_flight(&app);
    app.delete_track(gone).unwrap();
    let ids = [first, gone, second, flight, third];

    let refused = app.set_tours_activity(&ids, Activity::Flight);
    assert!(matches!(refused, Err(AppError::FlightActivity)));
    assert_eq!(activity(&app, first), Activity::Bike);

    let done = app.set_tours_activity(&ids, Activity::Longboard).unwrap();

    assert_eq!(done.changed, [first, second, third]);
    assert_eq!(done.failed, 2);
    for id in done.changed {
        assert_eq!(activity(&app, id), Activity::Longboard);
    }
    assert_eq!(activity(&app, flight), Activity::Flight);
    assert_eq!(activity(&app, missing), Activity::Bike);
    let sections = app.track_points(first).unwrap().segments;
    let sports: Vec<_> = sections.iter().map(|s| s.activity).collect();
    assert_eq!(sports, [Some(Activity::Longboard), Some(Activity::Hike)]);

    take_points(&dir, missing);
    let recording = app.start_recording(Activity::Hike).unwrap().track_id;
    let recording = recording.unwrap();
    let done = app
        .set_tours_activity(&[missing, recording, first], Activity::Bike)
        .unwrap();
    assert_eq!((done.changed, done.failed), (vec![first], 2));
    assert_eq!(activity(&app, recording), Activity::Hike);
}

#[test]
fn a_tour_that_has_the_sport_already_is_not_written() {
    let (app, _dir) = two_accounts("same");
    let tour = rolling(&app, JUNE);
    let first = section(JUNE + DAY_MS, Activity::Bike, &[(15.0, 20)]);
    let second = section(JUNE + DAY_MS + 3_600_000, Activity::Hike, &[(5.0, 20)]);
    let mixed = import(&app, Activity::Bike, vec![first, second]);
    let record = |id| app.track_detail(id).unwrap().record;
    let before = record(tour);
    core_app::testing::take_sync_asked(&app);

    let done = app.set_tours_activity(&[tour], Activity::Bike).unwrap();
    assert_eq!((done.changed, done.failed), (vec![tour], 0));
    assert_eq!(record(tour), before);
    assert!(!core_app::testing::take_sync_asked(&app));

    // Listed as a ride, but one of its sections is a hike.
    let rev = record(mixed).rev;
    let done = app.set_tours_activity(&[mixed], Activity::Bike).unwrap();
    assert_eq!((done.changed, done.failed), (vec![mixed], 0));
    assert!(record(mixed).rev > rev);
    let sections = app.track_points(mixed).unwrap().segments;
    assert!(sections.iter().all(|s| s.activity == Some(Activity::Bike)));
    assert!(core_app::testing::take_sync_asked(&app));
}
