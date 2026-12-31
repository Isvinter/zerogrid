//! The statistics of the current account (`App::tour_statistics`,
//! `App::flight_statistics`, `App::statistics_extent`) and the start value of
//! the flight log, kept per account.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::{open, temp_dir};
use core_app::{App, StartValue, TourStatisticsView};
use core_gpx::{GpxDocument, write_gpx};
use core_stats::{Before, FlightRecordKind, FlightStatistics, Metric, Query, Span};
use core_storage::{AccountRow, HandTime, Storage};
use core_track::{Activity, BodyFields, SECTION_RULES_VERSION, Segment, Sex, Track, TrackPoint};
use uuid::Uuid;

/// 2026-11-08 12:00:00 UTC.
const NOON: i64 = 1_794_139_200_000;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// A hike north from 47° N, 11° E, of `points` points 0.001° apart, a
/// minute each, beginning at `start` ("YYYY-MM-DDTHH:MM:SSZ" without the
/// minutes and seconds, e.g. "2026-01-15T08").
fn gpx(name: &str, start: &str, points: u32) -> String {
    let points: String = (0..points)
        .map(|i| {
            format!(
                r#"<trkpt lat="{}" lon="11"><ele>500</ele><time>{start}:{:02}:00Z</time></trkpt>"#,
                47.0 + f64::from(i) * 0.001,
                i
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>{name}</name><type>hike</type>
 <trkseg>{points}</trkseg></trk></gpx>"#
    )
}

fn import_tour(app: &App, name: &str, start: &str, points: u32) -> Uuid {
    app.import_gpx(&gpx(name, start, points), None)
        .unwrap()
        .remove(0)
        .id
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/flights")
        .join(name)
}

fn import_igc(app: &App, name: &str) -> Uuid {
    match app
        .import_flight(&fixture(name), core_app::FlightMode::Default)
        .unwrap()
    {
        core_app::FlightImport::Imported { flight } => flight,
        other => panic!("{name}: {other:?}"),
    }
}

fn hand(date: &str, start_ms: Option<i64>, duration_s: Option<u32>) -> HandTime {
    HandTime {
        date: date.into(),
        start_ms,
        duration_s,
    }
}

fn everything() -> Query {
    Query {
        period: None,
        previous: None,
        bars: Vec::new(),
        metric: Metric::Distance,
    }
}

fn tours(app: &App) -> TourStatisticsView {
    app.tour_statistics(&everything()).unwrap()
}

fn flights(app: &App) -> FlightStatistics {
    app.flight_statistics(&everything()).unwrap()
}

/// The database of the app in `dir`, seen from outside.
fn raw(dir: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(dir.join("app.sqlite")).unwrap()
}

fn setting(dir: &Path, key: &str) -> Option<String> {
    Storage::open(&dir.join("app.sqlite"))
        .unwrap()
        .setting(key)
        .unwrap()
}

fn own_key(user: Uuid) -> String {
    format!("flight_start_value:{}", user.simple())
}

/// Adds the account `user` to the device, as a sign-in would.
fn add_account(dir: &Path, user: Uuid) {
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

/// The first sign-in on a device: its entries without owner go to `user`.
fn first_sign_in(dir: &Path, app: &App, user: Uuid) {
    add_account(dir, user);
    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.claim_unowned(user).unwrap();
    drop(storage);
    core_app::testing::open_account(app, user).unwrap();
}

fn switch(app: &App, user: Uuid) {
    core_app::testing::open_account(app, user).unwrap();
}

/// An app with the accounts of Alex and Kim, Alex's open.
fn two_accounts(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(&format!("stats-{name}"));
    let app = open(&dir);
    add_account(&dir, alex());
    add_account(&dir, kim());
    switch(&app, alex());
    (app, dir)
}

#[test]
fn statistics_are_per_account() {
    let (app, _dir) = two_accounts("per-account");
    import_tour(&app, "Alex", "2026-01-15T08", 3);
    app.add_flight(hand("2026-11-08", None, Some(600))).unwrap();
    let alex_tours = tours(&app);
    switch(&app, kim());
    import_tour(&app, "Kim", "2026-01-16T08", 6);
    let kim_tours = tours(&app);
    assert_eq!(flights(&app).sums.flights, 0);
    assert!(!app.statistics_extent().unwrap().has_flights);

    assert_eq!(alex_tours.statistics.sums.tours, 1);
    assert_eq!(kim_tours.statistics.sums.tours, 1);
    let (a, k) = (
        alex_tours.statistics.sums.distance_m,
        kim_tours.statistics.sums.distance_m,
    );
    // 2 and 5 steps of about 111 m.
    assert!((a - 222.0).abs() < 2.0, "{a}");
    assert!((k - 556.0).abs() < 3.0, "{k}");
    switch(&app, alex());
    assert_eq!(tours(&app).statistics.sums.distance_m, a);
    let alex_flights = flights(&app);
    assert_eq!(
        (alex_flights.sums.flights, alex_flights.sums.seconds),
        (1, 600)
    );
}

#[test]
fn signed_out_gives_empty_statistics() {
    let (app, _dir) = two_accounts("signed-out");
    import_tour(&app, "Alex", "2026-01-15T08", 3);
    app.add_flight(hand("2026-11-08", None, Some(600))).unwrap();
    app.set_start_value(StartValue {
        flights: 4,
        minutes: None,
    })
    .unwrap();
    app.lock().unwrap();

    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (0, 0));
    assert_eq!(view.statistics.sums.distance_m, 0.0);
    assert!(view.statistics.records.is_empty());
    let flights = flights(&app);
    assert_eq!((flights.sums.flights, flights.sums.seconds), (0, 0));
    assert_eq!(flights.before, None);
    let extent = app.statistics_extent().unwrap();
    assert_eq!(extent.first_tour_ms, None);
    assert_eq!(extent.first_flight_ms, None);
    assert_eq!(extent.first_flight_day, None);
    assert!(!extent.has_flights);
}

#[test]
fn a_tour_without_values_waits() {
    let dir = temp_dir("stats-waits");
    let app = open(&dir);
    let counted = import_tour(&app, "Counted", "2026-01-15T08", 3);
    let waits = import_tour(&app, "Waits", "2026-01-16T08", 6);
    let before = tours(&app).statistics.sums.distance_m;
    raw(&dir)
        .execute(
            "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
            [waits],
        )
        .unwrap();

    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (1, 1));
    let only = app.track_detail(counted).unwrap().record.stats.unwrap();
    assert!((view.statistics.sums.distance_m - only.distance_m).abs() < 1e-6);

    app.refresh_tour_values().unwrap();
    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (2, 0));
    assert!((view.statistics.sums.distance_m - before).abs() < 1e-6);
}

#[test]
fn a_tour_whose_values_do_not_fit_its_sections_waits() {
    let dir = temp_dir("stats-unfit");
    let app = open(&dir);
    let tour = import_tour(&app, "Tour", "2026-01-15T08", 3);
    // A second section that the stored values do not know of.
    raw(&dir)
        .execute(
            "INSERT INTO track_segments (id, track_id, seq, created_at, activity, reason)
             SELECT ?2, track_id, seq + 1, created_at, activity, reason FROM track_segments
             WHERE track_id = ?1",
            [tour, Uuid::now_v7()],
        )
        .unwrap();
    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (0, 1));
}

#[test]
fn a_tour_with_values_of_newer_rules_counts_if_they_can_be_read() {
    let dir = temp_dir("stats-newer");
    let app = open(&dir);
    let readable = import_tour(&app, "Readable", "2026-01-15T08", 3);
    let other_shape = import_tour(&app, "Other shape", "2026-01-16T08", 3);
    let before = tours(&app).statistics.sums.distance_m;
    let newer = SECTION_RULES_VERSION + 1;
    // The values of a newer build: the same shape with more in it, and
    // another shape this build cannot read.
    raw(&dir)
        .execute(
            "UPDATE tracks SET sections_json = json_set(json_set(sections_json, '$.v', ?2),
                 '$.sections[0].more', 'x')
             WHERE id = ?1",
            rusqlite::params![readable, newer],
        )
        .unwrap();
    raw(&dir)
        .execute(
            "UPDATE tracks SET sections_json = json_object('v', ?2, 'sections', json_object())
             WHERE id = ?1",
            rusqlite::params![other_shape, newer],
        )
        .unwrap();

    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (1, 1));
    let only = app.track_detail(readable).unwrap().record.stats.unwrap();
    assert!((view.statistics.sums.distance_m - only.distance_m).abs() < 1e-6);
    assert!(view.statistics.sums.distance_m < before);
}

#[test]
fn a_damaged_tour_is_left_out() {
    let dir = temp_dir("stats-damaged");
    let app = open(&dir);
    let counted = import_tour(&app, "Counted", "2026-01-15T08", 3);
    let damaged = import_tour(&app, "Damaged", "2026-01-16T08", 6);
    raw(&dir)
        .execute(
            "UPDATE tracks SET sections_json = '{' WHERE id = ?1",
            [damaged],
        )
        .unwrap();

    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (1, 1));
    let only = app.track_detail(counted).unwrap().record.stats.unwrap();
    assert!((view.statistics.sums.distance_m - only.distance_m).abs() < 1e-6);
    assert!(view.statistics.records.iter().all(|r| r.tour == counted));
}

#[test]
fn tours_being_recorded_do_not_count() {
    let dir = temp_dir("stats-recording");
    let app = open(&dir);
    import_tour(&app, "Done", "2026-01-15T08", 3);
    app.start_recording(Activity::Hike).unwrap();
    let view = tours(&app);
    assert_eq!((view.statistics.sums.tours, view.waiting), (1, 0));
}

#[test]
fn flights_use_the_stored_flight_data() {
    let dir = temp_dir("stats-flight-data");
    let app = open(&dir);
    let id = import_igc(&app, "gaggle.igc");
    app.change_flight(id, core_app::FlightChange::TakeoffSite("Hohe Wand".into()))
        .unwrap();
    let detail = app.track_detail(id).unwrap().flight.unwrap();
    let data = detail.data.clone().unwrap();

    let stats = flights(&app);
    assert_eq!(stats.sums.flights, 1);
    assert_eq!(stats.sums.sites, 1);
    assert_eq!(
        stats.sums.seconds,
        u64::from(detail.entry.duration_s.unwrap())
    );
    let record = |kind: FlightRecordKind| {
        stats
            .records
            .iter()
            .find(|r| r.kind == kind)
            .unwrap_or_else(|| panic!("{kind:?}: {:?}", stats.records))
    };
    let altitude = record(FlightRecordKind::Altitude);
    assert_eq!(altitude.value, f64::from(data.max_altitude_m.unwrap()));
    assert_eq!(
        (altitude.flight, altitude.label.as_str()),
        (id, "Hohe Wand")
    );
    assert_eq!(record(FlightRecordKind::Path).value, data.distance_m);
    if let Some(climb) = data.max_climb_mps.filter(|c| *c > 0.0) {
        assert_eq!(record(FlightRecordKind::Climb).value, climb);
    }
    let extent = app.statistics_extent().unwrap();
    assert_eq!(extent.first_flight_ms, detail.entry.start_ms);
    assert!(extent.has_flights);
}

#[test]
fn unconfirmed_flights_do_not_count() {
    let dir = temp_dir("stats-unconfirmed");
    let app = open(&dir);
    let id = import_igc(&app, "sky-no-takeoff.igc");
    let detail = app.track_detail(id).unwrap().flight.unwrap();
    assert!(!detail.entry.confirmed);

    let stats = flights(&app);
    assert_eq!(stats.sums.flights, 0);
    assert!(stats.records.is_empty());
    let extent = app.statistics_extent().unwrap();
    assert_eq!(extent.first_flight_ms, None);
    assert!(!extent.has_flights);
}

#[test]
fn a_flight_by_hand_counts_with_its_duration() {
    let dir = temp_dir("stats-by-hand");
    let app = open(&dir);
    let id = app
        .add_flight(hand("2026-11-08", Some(NOON), Some(1800)))
        .unwrap();
    let stats = flights(&app);
    assert_eq!((stats.sums.flights, stats.sums.seconds), (1, 1800));
    let longest: Vec<_> = stats.records.iter().map(|r| (r.kind, r.flight)).collect();
    assert_eq!(longest, vec![(FlightRecordKind::Longest, id)]);

    // It lies on its day, whatever the times of the span say.
    let day = Span {
        from_ms: 0,
        to_ms: 1,
        from_day: "2026-11-08".into(),
        to_day: "2026-11-09".into(),
    };
    let query = Query {
        period: Some(day.clone()),
        bars: vec![day],
        ..everything()
    };
    let in_day = app.flight_statistics(&query).unwrap();
    assert_eq!(in_day.sums.flights, 1);
    assert_eq!(in_day.bars[0].seconds, 1800);
    let extent = app.statistics_extent().unwrap();
    assert_eq!(extent.first_flight_day.as_deref(), Some("2026-11-08"));
    assert_eq!(extent.first_flight_ms, None);
}

#[test]
fn the_start_value_moves_to_the_account_that_owns_the_flights() {
    let dir = temp_dir("stats-start-moves");
    let app = open(&dir);
    app.add_flight(hand("2026-11-08", None, Some(600))).unwrap();
    let value = StartValue {
        flights: 12,
        minutes: Some(600),
    };
    app.set_start_value(value).unwrap();
    assert_eq!(app.tours_overview().unwrap().start_value, value);

    first_sign_in(&dir, &app, alex());
    let stats = flights(&app);
    assert_eq!(
        stats.before,
        Some(Before {
            flights: 12,
            minutes: Some(600)
        })
    );
    assert_eq!((stats.sums.flights, stats.sums.seconds), (13, 600 + 36_000));
    assert_eq!(app.tours_overview().unwrap().start_value, value);
    assert_eq!(setting(&dir, "flight_start_value"), None);
    assert!(setting(&dir, &own_key(alex())).is_some());
    // Again: nothing more happens.
    assert_eq!(app.tours_overview().unwrap().start_value, value);

    add_account(&dir, kim());
    switch(&app, kim());
    assert_eq!(
        app.tours_overview().unwrap().start_value,
        StartValue::default()
    );
    assert_eq!(flights(&app).before, None);
}

#[test]
fn with_flights_of_two_accounts_it_stays_unowned() {
    let dir = temp_dir("stats-start-stays");
    let app = open(&dir);
    let value = StartValue {
        flights: 3,
        minutes: None,
    };
    app.set_start_value(value).unwrap();
    add_account(&dir, alex());
    add_account(&dir, kim());

    // No flights on the device: it stays.
    switch(&app, alex());
    assert_eq!(
        app.tours_overview().unwrap().start_value,
        StartValue::default()
    );

    app.add_flight(hand("2026-11-08", None, None)).unwrap();
    switch(&app, kim());
    app.add_flight(hand("2026-11-09", None, None)).unwrap();
    for user in [alex(), kim()] {
        switch(&app, user);
        assert_eq!(
            app.tours_overview().unwrap().start_value,
            StartValue::default()
        );
        assert!(!flights(&app).before.is_some_and(|b| b.flights > 0));
        assert_eq!(setting(&dir, &own_key(user)), None);
    }
    let stored = setting(&dir, "flight_start_value").unwrap();
    assert_eq!(serde_json::from_str::<StartValue>(&stored).unwrap(), value);
}

#[test]
fn each_account_has_its_own_start_value() {
    let (app, _dir) = two_accounts("start-own");
    let five = StartValue {
        flights: 5,
        minutes: Some(50),
    };
    let seven = StartValue {
        flights: 7,
        minutes: None,
    };
    app.set_start_value(five).unwrap();
    switch(&app, kim());
    app.set_start_value(seven).unwrap();

    assert_eq!(app.tours_overview().unwrap().start_value, seven);
    assert_eq!(flights(&app).before.unwrap().flights, 7);
    assert!(app.statistics_extent().unwrap().has_flights);
    switch(&app, alex());
    assert_eq!(app.tours_overview().unwrap().start_value, five);
    assert_eq!(flights(&app).before.unwrap().flights, 5);

    app.lock().unwrap();
    assert_eq!(
        app.tours_overview().unwrap().start_value,
        StartValue::default()
    );
    let refused = app.set_start_value(five).unwrap_err();
    assert_eq!(refused.code(), "account_not_signed_in");
}

#[test]
fn extent_names_the_first_tour_and_flight() {
    let dir = temp_dir("stats-extent");
    let app = open(&dir);
    let empty = app.statistics_extent().unwrap();
    assert_eq!(
        (
            empty.first_tour_ms,
            empty.first_flight_ms,
            empty.first_flight_day
        ),
        (None, None, None)
    );
    assert!(!empty.has_flights);

    import_tour(&app, "Later", "2026-03-01T08", 3);
    let first = import_tour(&app, "First", "2026-01-15T08", 3);
    let first_ms = app.track_detail(first).unwrap().record.started_at_ms;
    let flight = import_igc(&app, "gaggle.igc");
    let flight_ms = app
        .track_detail(flight)
        .unwrap()
        .flight
        .unwrap()
        .entry
        .start_ms;
    app.add_flight(hand("2026-11-08", None, Some(60))).unwrap();
    app.add_flight(hand("2025-06-01", None, Some(60))).unwrap();

    let extent = app.statistics_extent().unwrap();
    assert!(first_ms.is_some());
    assert_eq!(extent.first_tour_ms, first_ms);
    assert_eq!(extent.first_flight_ms, flight_ms);
    assert_eq!(extent.first_flight_day.as_deref(), Some("2025-06-01"));
    assert!(extent.has_flights);
}

const DAY: i64 = 86_400_000;
/// Local midnight of a day in the past, and the day after it.
const DAY_ONE: i64 = 1_700_000_000_000 - 1_700_000_000_000 % DAY;
const DAY_TWO: i64 = DAY_ONE + DAY;

fn fields(kg: f64) -> BodyFields {
    BodyFields {
        sex: Sex::Female,
        birth_year: Some(1987),
        height_cm: Some(168.0),
        bike_kg: 14.0,
        weight_kg: Some(kg),
    }
}

/// About 5.5 km northwards at 5 km/h, beginning on the morning of `DAY_ONE`.
fn energy_gpx(activity: Activity) -> String {
    let start = DAY_ONE + 8 * 3_600_000;
    let point = |i: i64| TrackPoint {
        lat: 47.0 + i as f64 * 0.000_125,
        lon: 11.0,
        ele: Some(600.0 + i as f64 * 0.5),
        time_ms: Some(start + i * 10_000),
        h_accuracy_m: None,
        speed_mps: None,
    };
    write_gpx(&GpxDocument {
        name: None,
        waypoints: Vec::new(),
        tracks: vec![Track {
            name: Some("Runde".into()),
            activity: Some(activity),
            segments: vec![Segment {
                points: (0..=400).map(point).collect(),
                ..Default::default()
            }],
        }],
    })
    .unwrap()
}

fn import_hike(app: &App) -> Uuid {
    app.import_gpx(&energy_gpx(Activity::Hike), None).unwrap()[0].id
}

fn execute_all(dir: &Path, sql: &str) {
    raw(dir).execute(sql, []).unwrap();
}

#[test]
fn statistics_energy_matches_the_tour() {
    let dir = temp_dir("stats-energy-matches");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let id = import_hike(&app);

    let view = tours(&app);
    let net = app.tour_energy(id).unwrap().net_kcal;
    assert!(view.body);
    assert!(net.is_some());
    assert_eq!(view.statistics.sums.energy_kcal, net);
    assert_eq!(view.statistics.sums.energy_missing, 0);

    app.set_tour_extra_load(id, Some(8_000)).unwrap();
    let loaded = tours(&app).statistics.sums.energy_kcal;
    assert_eq!(loaded, app.tour_energy(id).unwrap().net_kcal);
    assert!(loaded.unwrap() > net.unwrap());
}

#[test]
fn statistics_without_body() {
    let dir = temp_dir("stats-energy-no-body");
    let app = open(&dir);
    import_hike(&app);

    let view = tours(&app);
    assert!(!view.body);
    assert_eq!(view.statistics.sums.energy_kcal, None);
    assert_eq!(view.statistics.sums.energy_missing, 1);

    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    assert!(tours(&app).body);
    execute_all(&dir, "UPDATE body_profiles SET json = 'not json'");
    let view = tours(&app);
    assert!(!view.body);
    assert_eq!(view.statistics.sums.energy_kcal, None);
    assert_eq!(view.statistics.sums.energy_missing, 1);
}

#[test]
fn later_weight_does_not_change_old_tours() {
    let dir = temp_dir("stats-energy-later-weight");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    import_hike(&app);
    let before = tours(&app).statistics.sums.energy_kcal;
    assert!(before.is_some());

    app.save_body(&fields(90.0), DAY_TWO).unwrap();

    assert_eq!(tours(&app).statistics.sums.energy_kcal, before);
}

#[test]
fn taken_over_tour_counts_only_when_counted() {
    let (world, kim) = common::chat::chat("stats-energy-taken");
    let track = world
        .b
        .import_gpx(&energy_gpx(Activity::Hike), None)
        .unwrap()[0]
        .id;
    let message = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let taken = kim.one.take_over(message).unwrap().item;
    kim.one.save_body(&fields(58.0), DAY_ONE).unwrap();

    let view = tours(&kim.one);
    assert_eq!(view.statistics.sums.energy_kcal, None);
    assert_eq!(view.statistics.sums.energy_missing, 0);

    kim.one.set_track_counts(taken, true).unwrap();
    let view = tours(&kim.one);
    assert_eq!(
        view.statistics.sums.energy_kcal,
        kim.one.tour_energy(taken).unwrap().net_kcal
    );
    assert!(view.statistics.sums.energy_kcal.is_some());
}

#[test]
fn statistics_read_no_points() {
    let dir = temp_dir("stats-energy-no-points");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    import_hike(&app);
    let before = tours(&app).statistics.sums.energy_kcal;
    assert!(before.is_some());

    raw(&dir).execute("DELETE FROM track_points", []).unwrap();

    assert_eq!(tours(&app).statistics.sums.energy_kcal, before);
}

#[test]
fn the_inputs_are_those_the_statistics_count() {
    let dir = temp_dir("stats-inputs");
    let app = open(&dir);
    import_tour(&app, "First", "2026-01-15T08", 3);
    let waits = import_tour(&app, "Waits", "2026-01-16T08", 6);
    let theirs = import_tour(&app, "Theirs", "2026-01-17T08", 9);
    import_tour(&app, "Last", "2026-01-18T08", 12);
    let change = |sql: &str, id: Uuid| raw(&dir).execute(sql, [id]).unwrap();
    change(
        "UPDATE tracks SET sections_json = NULL WHERE id = ?1",
        waits,
    );
    change(
        "UPDATE tracks SET taken_from = 'Kim', counts = 0 WHERE id = ?1",
        theirs,
    );
    let flown = import_igc(&app, "gaggle.igc");
    import_igc(&app, "sky-no-takeoff.igc");
    let by_hand = hand("2026-11-08", None, Some(600));
    let by_hand = app.add_flight(by_hand).unwrap();

    let inputs = app.tour_inputs().unwrap();
    let shown = tours(&app).statistics;
    assert_eq!(shown.sums.tours, 2);
    assert_eq!(core_stats::tour_statistics(&inputs, &everything()), shown);

    let inputs = app.flight_inputs().unwrap();
    let mut ids: Vec<Uuid> = inputs.iter().map(|flight| flight.id).collect();
    ids.sort_unstable();
    let mut counted = [flown, by_hand];
    counted.sort_unstable();
    assert_eq!(ids, counted);
    let shown = flights(&app);
    let before = shown.before.clone().unwrap_or(Before {
        flights: 0,
        minutes: None,
    });
    let again = core_stats::flight_statistics(&inputs, before, &everything());
    assert_eq!(again, shown);
}

/// With a body there are energies in the statistics, but not in these.
#[test]
fn the_inputs_have_no_energy() {
    let dir = temp_dir("stats-inputs-energy");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    import_hike(&app);
    assert!(tours(&app).statistics.sums.energy_kcal.is_some());
    let inputs = app.tour_inputs().unwrap();
    assert_eq!(inputs.len(), 1);
    assert!(inputs[0].energy_kcal.is_empty());
}

#[test]
fn the_inputs_are_those_of_the_account() {
    let (app, _dir) = two_accounts("inputs-account");
    import_tour(&app, "Alex", "2026-01-15T08", 3);
    app.add_flight(hand("2026-11-08", None, Some(600))).unwrap();
    let counts = || {
        let (tours, flights) = (app.tour_inputs(), app.flight_inputs());
        (tours.unwrap().len(), flights.unwrap().len())
    };
    assert_eq!(counts(), (1, 1));
    switch(&app, kim());
    assert_eq!(counts(), (0, 0));
    switch(&app, alex());
    app.lock().unwrap();
    assert_eq!(counts(), (0, 0));
}
