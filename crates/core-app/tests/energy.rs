//! The energy of a tour as the app shows it (`App::tour_energy`): from the
//! stored building blocks, the body data of the account and the extra load
//! of the tour, which travels to the other devices of the account and
//! nowhere else.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use common::chat::chat;
use common::sync::{PASSWORD, World, now_ms, quiet};
use common::{app_with_ramp, open, open_with, position, temp_dir};
use core_app::testing::terrain_values;
use core_app::{
    App, AppError, AppKind, AppListener, EnergyStatus, FlightImport, FlightMode, RecordingStatus,
    SignIn,
};
use core_gpx::{GpxDocument, write_gpx};
use core_location::{Fix, SourceStatus};
use core_storage::{Storage, StorageError};
use core_sync::items::{PushOutcome, ROLE_POINTS};
use core_sync::link::{CodeLink, parse_code_link};
use core_track::{
    Activity, BodyError, BodyFields, Segment, SegmentReason, Sex, TourValues, Track, TrackPoint,
};
use uuid::Uuid;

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

/// About 5.5 km northwards at 5 km/h, slightly uphill, beginning on the
/// morning of `DAY_ONE`.
fn tour_gpx(activity: Activity) -> String {
    gpx_of(activity, true)
}

/// [`tour_gpx`], with or without times.
fn gpx_of(activity: Activity, timed: bool) -> String {
    let start = DAY_ONE + 8 * 3_600_000;
    let point = |i: i64| TrackPoint {
        lat: 47.0 + i as f64 * 0.000_125,
        lon: 11.0,
        ele: Some(600.0 + i as f64 * 0.5),
        time_ms: timed.then_some(start + i * 10_000),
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

fn import(app: &App, activity: Activity) -> Uuid {
    app.import_gpx(&tour_gpx(activity), None).unwrap()[0].id
}

fn hike_app(name: &str) -> (App, PathBuf, Uuid) {
    let dir = temp_dir(name);
    let app = open(&dir);
    let id = import(&app, Activity::Hike);
    (app, dir, id)
}

fn execute(dir: &Path, sql: &str) {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    assert_eq!(conn.execute(sql, []).unwrap(), 1, "{sql}");
}

#[test]
fn energy_of_a_hike() {
    let (app, _dir, id) = hike_app("energy-hike");
    app.save_body(&fields(70.0), DAY_ONE).unwrap();

    let view = app.tour_energy(id).unwrap();

    assert_eq!(view.status, EnergyStatus::Value);
    assert!(view.asks_load);
    assert!(!view.partial);
    assert_eq!(view.extra_load_g, None);
    let net = view.net_kcal.unwrap();
    assert!(net > 100.0, "{net}");
    assert_eq!(net % 10.0, 0.0);
    assert_eq!(view.net_kj.unwrap() % 10.0, 0.0);
    // The kJ are rounded from the joules, not from the rounded kcal.
    assert!((view.net_kj.unwrap() - net * 4.184).abs() < 60.0);
    let gross = view.gross_kcal.unwrap();
    assert!(gross > net && gross % 10.0 == 0.0, "{gross}");
    assert_eq!(view.sections, vec![Some(net)]);
    assert_eq!(app.track_detail(id).unwrap().energy, view);
}

#[test]
fn no_body_says_so() {
    let (app, dir, id) = hike_app("energy-no-body");
    let view = app.tour_energy(id).unwrap();
    assert_eq!(view.status, EnergyStatus::NoBody);
    assert!(view.asks_load);
    assert_eq!(
        (view.net_kcal, view.net_kj, view.gross_kcal),
        (None, None, None)
    );
    assert_eq!(view.sections, vec![None]);

    // Incomplete body data are none either.
    let mut no_height = fields(70.0);
    no_height.height_cm = None;
    app.save_body(&no_height, DAY_ONE).unwrap();
    assert_eq!(app.tour_energy(id).unwrap().status, EnergyStatus::NoBody);

    // Stored body data that cannot be read do not keep the tour from showing.
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    execute(&dir, "UPDATE body_profiles SET json = 'not json'");
    assert!(matches!(app.body_state(), Err(AppError::BodyDamaged)));
    let detail = app.track_detail(id).unwrap();
    assert_eq!(detail.energy.status, EnergyStatus::NoBody);
    assert_eq!(detail.energy.net_kcal, None);
}

#[test]
fn longboard_tour_has_no_model() {
    let dir = temp_dir("energy-longboard");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let id = import(&app, Activity::Longboard);

    let view = app.tour_energy(id).unwrap();

    assert_eq!(view.status, EnergyStatus::NoModel);
    assert!(!view.asks_load);
    assert_eq!(view.net_kcal, None);
    assert_eq!(view.sections, vec![None]);
}

/// A track on the elevation ramp with one section for each of `parts`, in a
/// row from west to east, with times.
fn sectioned_track(parts: &[(Activity, SegmentReason)]) -> Track {
    let mut index = 0u32;
    let segments = parts
        .iter()
        .map(|(activity, reason)| Segment {
            points: (0..=60)
                .map(|_| {
                    let at = position(10.0 + f64::from(index) / 10.0, 32.0);
                    index += 1;
                    TrackPoint {
                        lat: at.lat,
                        lon: at.lon,
                        ele: Some(500.0),
                        time_ms: Some(1_700_000_000_000 + i64::from(index) * 8000),
                        h_accuracy_m: None,
                        speed_mps: None,
                    }
                })
                .collect(),
            activity: Some(*activity),
            reason: *reason,
        })
        .collect();
    Track {
        name: Some("Ramp".into()),
        activity: Some(Activity::Hike),
        segments,
    }
}

fn import_track(app: &App, track: &Track) -> Uuid {
    let xml = write_gpx(&GpxDocument {
        name: None,
        waypoints: Vec::new(),
        tracks: vec![track.clone()],
    })
    .unwrap();
    app.import_gpx(&xml, None).unwrap()[0].id
}

#[test]
fn load_activity_is_the_first_section_with_a_model() {
    let dir = temp_dir("energy-load-activity");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let track = sectioned_track(&[
        (Activity::Longboard, SegmentReason::Resume),
        (Activity::Hike, SegmentReason::Rest),
        (Activity::Bike, SegmentReason::ActivityChange),
        (Activity::Hike, SegmentReason::ActivityChange),
    ]);
    let id = import_track(&app, &track);

    let view = app.tour_energy(id).unwrap();

    assert_eq!(view.load_activity, Some(Activity::Bike));
    assert!(view.asks_load);
    assert_eq!(app.track_detail(id).unwrap().energy, view);
    // Waiting for body data or blocks, the activity is told all the same.
    let other = open(&temp_dir("energy-load-activity-no-body"));
    let id = import_track(&other, &track);
    let view = other.tour_energy(id).unwrap();
    assert_eq!(view.status, EnergyStatus::NoBody);
    assert_eq!(view.load_activity, Some(Activity::Bike));
    assert_eq!(
        serde_json::to_value(view.load_activity).unwrap(),
        serde_json::json!("bike")
    );
}

#[test]
fn load_activity_is_none_without_a_model() {
    let dir = temp_dir("energy-load-activity-none");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let id = import(&app, Activity::Longboard);

    let view = app.tour_energy(id).unwrap();

    assert!(!view.asks_load);
    assert_eq!(view.load_activity, None);
}

#[test]
fn load_activity_is_none_for_a_tour_that_does_not_count() {
    let (world, kim) = chat("energy-load-activity-taken");
    let track = import(&world.b, Activity::Hike);
    let message = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let taken = kim.one.take_over(message).unwrap().item;

    let view = kim.one.tour_energy(taken).unwrap();

    assert_eq!(view.status, EnergyStatus::NotCounted);
    assert!(!view.asks_load);
    assert_eq!(view.load_activity, None);
}

#[test]
fn track_detail_computes_no_blocks() {
    let app = app_with_ramp("energy-no-blocks");
    let track = sectioned_track(&[
        (Activity::Hike, SegmentReason::Resume),
        (Activity::Bike, SegmentReason::ActivityChange),
    ]);
    import_track(&app, &track);

    let (total, sections, blocks) = terrain_values(&app, &track, true).unwrap().unwrap();
    let (total_without, sections_without, none) =
        terrain_values(&app, &track, false).unwrap().unwrap();

    assert_eq!(total_without, total);
    assert_eq!(sections_without, sections);
    assert_eq!(blocks.len(), 2);
    assert!(blocks.iter().all(Option::is_some));
    assert_eq!(none, vec![None, None]);
}

#[test]
fn track_detail_is_unchanged() {
    let app = app_with_ramp("energy-detail-unchanged");
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let track = sectioned_track(&[
        (Activity::Hike, SegmentReason::Resume),
        (Activity::Bike, SegmentReason::ActivityChange),
    ]);
    let id = import_track(&app, &track);
    app.refresh_tour_values().unwrap();

    let detail = app.track_detail(id).unwrap();

    let (total, sections, _) = terrain_values(&app, &track, true).unwrap().unwrap();
    // Distance, times and the climb come from the terrain model; the GPX
    // import rounds the coordinates a little.
    let dem = detail.dem_stats.as_ref().unwrap();
    assert!((dem.distance_m - total.distance_m).abs() < 1.0);
    assert!((dem.ascent_m - total.ascent_m).abs() < 0.5);
    assert!(dem.ascent_m > 15.0, "{}", dem.ascent_m);
    assert_eq!(dem.moving_time_s, total.moving_time_s);
    assert_eq!(dem.total_time_s, total.total_time_s);
    assert_eq!(detail.sections.len(), 2);
    for (section, stats) in detail.sections.iter().zip(&sections) {
        assert!((section.stats.ascent_m - stats.ascent_m).abs() < 0.5);
        assert_eq!(section.stats.moving_time_s, stats.moving_time_s);
    }
    assert_eq!(detail.energy, app.tour_energy(id).unwrap());
    assert_eq!(detail.energy.status, EnergyStatus::Value);
    assert_eq!(detail.energy.sections.len(), 2);
    assert!(detail.energy.net_kcal.is_some());
    // Reading the tour leaves the stored blocks as they were.
    assert_eq!(detail.record, app.track_detail(id).unwrap().record);
}

#[test]
fn flights_have_no_model_and_no_load() {
    let dir = temp_dir("energy-flight");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights/gaggle.igc");
    let FlightImport::Imported { flight } = app.import_flight(&path, FlightMode::Default).unwrap()
    else {
        panic!("not imported");
    };

    let view = app.track_detail(flight).unwrap().energy;
    assert_eq!(view.status, EnergyStatus::NoModel);
    assert!(!view.asks_load);
    assert!(matches!(
        app.set_tour_extra_load(flight, Some(1_000)),
        Err(AppError::FlightActivity)
    ));
    assert!(matches!(
        app.set_tour_extra_load(Uuid::now_v7(), Some(1_000)),
        Err(AppError::Storage(core_storage::StorageError::NotFound(_)))
    ));
}

#[test]
fn tour_without_blocks_waits() {
    let (app, dir, id) = hike_app("energy-waits");
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    // The values as an app of rules 1 stored them: without building blocks.
    let record = app.track_detail(id).unwrap().record;
    let mut values = TourValues {
        stats: record.stats.unwrap(),
        sections: record.sections.unwrap(),
    };
    values.sections.v = 1;
    for section in &mut values.sections.sections {
        section.energy = None;
        section.dem_energy = None;
    }
    Storage::open(&dir.join("app.sqlite"))
        .unwrap()
        .set_tour_values(id, &values, 7, 1_800_000_000_000)
        .unwrap();

    let view = app.tour_energy(id).unwrap();

    assert_eq!(view.status, EnergyStatus::Waiting);
    assert!(view.asks_load);
    assert_eq!(view.net_kcal, None);
    assert_eq!(view.sections, vec![None]);

    // Brought up to date, the number is there.
    app.refresh_tour_values().unwrap();
    assert_eq!(app.tour_energy(id).unwrap().status, EnergyStatus::Value);
}

#[test]
fn bike_tour_without_times_is_unavailable() {
    let dir = temp_dir("energy-unavailable");
    let app = open(&dir);
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let id = app
        .import_gpx(&gpx_of(Activity::Bike, false), None)
        .unwrap()[0]
        .id;
    app.refresh_tour_values().unwrap();
    let sections = app.track_detail(id).unwrap().record.sections.unwrap();
    assert_eq!(sections.v, core_track::SECTION_RULES_VERSION);
    assert_eq!(sections.sections[0].blocks(), None);

    let view = app.tour_energy(id).unwrap();

    // Values of the current rules without blocks: none will ever come.
    assert_eq!(view.status, EnergyStatus::Unavailable);
    assert_eq!((view.net_kcal, view.gross_kcal), (None, None));
    assert_eq!(view.sections, vec![None]);
    assert_eq!(app.track_detail(id).unwrap().energy, view);
    assert_eq!(
        serde_json::to_value(view.status).unwrap(),
        serde_json::json!("unavailable")
    );
}

#[test]
fn taken_tour_that_does_not_count_has_none() {
    let (world, kim) = chat("energy-taken");
    let track = import(&world.b, Activity::Hike);
    world.b.set_tour_extra_load(track, Some(5_000)).unwrap();
    let message = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);
    world.round_of(&kim.one, kim.user);
    let taken = kim.one.take_over(message).unwrap().item;
    kim.one.save_body(&fields(58.0), DAY_ONE).unwrap();

    let view = kim.one.tour_energy(taken).unwrap();

    assert_eq!(view.status, EnergyStatus::NotCounted);
    assert!(!view.asks_load);
    assert_eq!(view.net_kcal, None);
    // The copy starts without the sender's extra load.
    assert_eq!(view.extra_load_g, None);

    // Counted, it is the receiver's own effort, with the receiver's body.
    kim.one.set_track_counts(taken, true).unwrap();
    let view = kim.one.tour_energy(taken).unwrap();
    assert_eq!(view.status, EnergyStatus::Value);
    assert!(view.asks_load);
    assert!(view.net_kcal.is_some());
}

/// A Trail that holds a hike of Base without its points: the server lost them.
fn tour_without_points(name: &str) -> (World, Uuid) {
    let world = World::new(name);
    let id = import(&world.b, Activity::Hike);
    world.round(&world.b);
    let item = world.server_item(id).unwrap();
    let points = item.files.iter().find(|f| f.role == ROLE_POINTS).unwrap();
    std::fs::remove_file(world.stored(points)).unwrap();
    assert_eq!(world.round(&world.a).failed_files, 1);
    assert!(!world.a.track_detail(id).unwrap().points_here);
    (world, id)
}

#[test]
fn extra_load_raises_the_number_without_points() {
    let (world, id) = tour_without_points("energy-load-no-points");
    world.a.save_body(&fields(70.0), DAY_ONE).unwrap();
    let before = world.a.tour_energy(id).unwrap();
    assert_eq!(before.status, EnergyStatus::Value);

    let view = world.a.set_tour_extra_load(id, Some(20_000)).unwrap();

    assert_eq!(view.extra_load_g, Some(20_000));
    assert!(view.net_kcal.unwrap() > before.net_kcal.unwrap());
    assert_eq!(world.a.track_detail(id).unwrap().energy, view);
    assert_eq!(
        world.a.track_detail(id).unwrap().record.extra_load_g,
        Some(20_000)
    );

    // Nothing is no load; above 100 kg is refused and changes nothing.
    assert_eq!(world.a.set_tour_extra_load(id, Some(0)).unwrap(), before);
    assert_eq!(world.a.track_detail(id).unwrap().record.extra_load_g, None);
    world.a.set_tour_extra_load(id, Some(100_000)).unwrap();
    assert!(matches!(
        world.a.set_tour_extra_load(id, Some(100_001)),
        Err(AppError::Body(BodyError::ExtraLoad))
    ));
    assert_eq!(world.a.tour_energy(id).unwrap().extra_load_g, Some(100_000));
}

/// Puts the state of the tour `id` at the server as an app from before the
/// extra load would send it: without the field, renamed, `later_ms` after
/// the state there.
fn push_from_an_old_app(world: &World, id: Uuid, name: &str, later_ms: i64) {
    let mut item = world.server_item(id).unwrap();
    item.updated_at_ms += later_ms;
    let data = item.data.as_object_mut().unwrap();
    data.remove("extra_load_g");
    data.insert("name".into(), name.into());
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(
        matches!(outcomes[..], [PushOutcome::Accepted { .. }]),
        "{outcomes:?}"
    );
}

fn later() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

#[test]
fn extra_load_travels_by_sync() {
    let world = World::new("energy-load-sync");
    let id = import(&world.b, Activity::Hike);
    world.b.set_tour_extra_load(id, Some(7_500)).unwrap();
    assert_eq!(world.round(&world.b).pushed, 1);
    let item = world.server_item(id).unwrap();
    assert_eq!(item.data["extra_load_g"], 7_500);
    // Only the extra load goes: no energy number, nothing of the body.
    let text = item.data.to_string();
    assert!(!text.contains("kcal") && !text.contains("gross"), "{text}");

    world.round(&world.a);
    let record = world.a.track_detail(id).unwrap().record;
    assert_eq!(record.extra_load_g, Some(7_500));
    assert_eq!(world.round(&world.a), quiet());

    later();
    world.a.set_tour_extra_load(id, None).unwrap();
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(world.b.tour_energy(id).unwrap().extra_load_g, None);
    assert!(
        world
            .server_item(id)
            .unwrap()
            .data
            .get("extra_load_g")
            .is_none()
    );

    // An older app's state, older than a change here: the change wins as a
    // whole, the extra load with it.
    push_from_an_old_app(&world, id, "Alt", 1);
    later();
    world.b.set_tour_extra_load(id, Some(3_000)).unwrap();
    world.round(&world.b);
    world.round(&world.b);
    let record = world.b.track_detail(id).unwrap().record;
    assert_eq!(record.extra_load_g, Some(3_000));
    assert_eq!(record.name.as_deref(), Some("Runde"));
    assert_eq!(world.server_item(id).unwrap().data["extra_load_g"], 3_000);

    // A later one wins as a whole: without the field there is none, as
    // with the name it brings.
    push_from_an_old_app(&world, id, "Alt", 60_000);
    world.round(&world.b);
    let record = world.b.track_detail(id).unwrap().record;
    assert_eq!(record.name.as_deref(), Some("Alt"));
    assert_eq!(record.extra_load_g, None);
}

#[test]
fn a_new_weight_leaves_old_tours() {
    let (app, _dir, id) = hike_app("energy-new-weight");
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    let before = app.tour_energy(id).unwrap();

    app.save_body(&fields(80.0), DAY_TWO).unwrap();

    assert_eq!(app.tour_energy(id).unwrap(), before);
    // A tour of the new day counts with the new weight.
    let xml = tour_gpx(Activity::Hike).replace(&year_day(DAY_ONE), &year_day(DAY_TWO));
    let today = app.import_gpx(&xml, None).unwrap()[0].id;
    assert!(app.tour_energy(today).unwrap().net_kcal.unwrap() > before.net_kcal.unwrap());
}

/// The date of `ms` as GPX writes it (`2023-11-14`).
fn year_day(ms: i64) -> String {
    let t = time::OffsetDateTime::from_unix_timestamp(ms / 1000).unwrap();
    format!("{:04}-{:02}-{:02}", t.year(), u8::from(t.month()), t.day())
}

/// Every file of a zip as text, for looking for what must not be there.
fn zip_text(path: &Path) -> String {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(path).unwrap()).unwrap();
    let mut all = String::new();
    for i in 0..zip.len() {
        let mut file = zip.by_index(i).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        all.push_str(&String::from_utf8_lossy(&bytes));
    }
    all
}

/// Neither the extra load nor a number made with the body data. The
/// building blocks of the sections (`energy` in the values) may travel: they
/// depend on the points alone.
fn assert_carries_nothing(what: &str, text: &str) {
    for word in [
        "extra_load",
        "kcal",
        "gross",
        "net_j",
        "37913",
        "37.913",
        "37,913",
    ] {
        assert!(!text.contains(word), "{what} holds {word}: {text}");
    }
}

#[test]
fn sent_and_exported_tours_carry_no_load() {
    let (world, kim) = chat("energy-sent");
    let track = import(&world.b, Activity::Hike);
    world.b.save_body(&fields(70.0), DAY_ONE).unwrap();
    world.b.set_tour_extra_load(track, Some(37_913)).unwrap();

    // GPX.
    assert_carries_nothing("GPX", &world.b.export_gpx(track).unwrap());

    // Tour package.
    let zip = temp_dir("energy-sent-zip").join("tour.zip");
    world.b.export_tour(track, &zip, 60).unwrap();
    assert_carries_nothing("package", &zip_text(&zip));

    // Message: the attachment as it goes to the server and as it arrives.
    let message = world.b.send_tour(kim.user, track, true, "").unwrap().id;
    world.round(&world.b);
    let item = world
        .server_item(message)
        .expect("the message at the server");
    assert_carries_nothing("message", &item.data.to_string());
    world.round_of(&kim.one, kim.user);
    let taken = kim.one.take_over(message).unwrap().item;
    let record = kim.one.track_detail(taken).unwrap().record;
    assert_eq!(record.extra_load_g, None);

    // And the copy that kim's other device gets.
    world.round_of(&kim.one, kim.user);
    world.round_of(&kim.two, kim.user);
    assert_eq!(
        kim.two.track_detail(taken).unwrap().record.extra_load_g,
        None
    );
}

/// Body data without an owner in the database of `dir`, as a device kept
/// them from before its first account (a copy of the only stored ones).
/// Since an account exists the storage creates none such itself.
fn unowned_body(dir: &Path) {
    let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
    let added = conn
        .execute(
            "INSERT INTO body_profiles (id, owner, json, updated_at)
             SELECT zeroblob(16), NULL, json, updated_at FROM body_profiles",
            [],
        )
        .unwrap();
    assert_eq!(added, 1);
}

#[test]
fn other_account_sees_no_energy() {
    let world = World::new("energy-other-account");
    let base = &world.b;
    base.save_body(&fields(70.0), DAY_ONE).unwrap();
    let alex_tour = import(base, Activity::Hike);
    let alex_view = base.tour_energy(alex_tour).unwrap();
    assert_eq!(alex_view.status, EnergyStatus::Value);
    world.round(base);

    // kim on the same Base, in the same database.
    let code = world
        .server
        .accounts()
        .unwrap()
        .add_user("kim", "Kim", now_ms())
        .unwrap();
    base.lock().unwrap();
    let way = SignIn::Invite {
        code,
        password: PASSWORD.into(),
    };
    base.sign_in(way, "Base", true).unwrap();
    let kim_tour = import(base, Activity::Hike);

    // alex's body data are in the database, but not kim's.
    let view = base.tour_energy(kim_tour).unwrap();
    assert_eq!(view.status, EnergyStatus::NoBody);
    assert_eq!(view.net_kcal, None);
    assert!(matches!(
        base.tour_energy(alex_tour),
        Err(AppError::Storage(StorageError::NotFound(_)))
    ));
    assert!(base.track_detail(alex_tour).is_err());

    // Body data without an owner do not count for an account either.
    unowned_body(&world.b_dir);
    assert_eq!(
        base.tour_energy(kim_tour).unwrap().status,
        EnergyStatus::NoBody
    );

    // kim's own body data count for kim's tour, with kim's weight.
    base.save_body(&fields(55.0), DAY_ONE).unwrap();
    let kim_view = base.tour_energy(kim_tour).unwrap();
    assert_eq!(kim_view.status, EnergyStatus::Value);
    assert!(kim_view.net_kcal.unwrap() < alex_view.net_kcal.unwrap());

    // Back to alex: alex's tour as before, neither kim's nor the unowned
    // body data in it.
    base.lock().unwrap();
    base.unlock(world.user, PASSWORD).unwrap();
    assert_eq!(base.tour_energy(alex_tour).unwrap(), alex_view);
    assert_eq!(base.track_detail(alex_tour).unwrap().energy, alex_view);
    assert!(base.tour_energy(kim_tour).is_err());
}

/// Counts what the app tells of changed body data.
#[derive(Default)]
struct BodyListener(AtomicUsize);

impl AppListener for BodyListener {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
    fn on_body_changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

#[test]
fn a_body_change_is_told() {
    let listener = Arc::new(BodyListener::default());
    let app = open_with(&temp_dir("energy-told"), listener.clone());
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    assert_eq!(listener.0.load(Ordering::SeqCst), 1);
    // The same again changes nothing.
    app.save_body(&fields(70.0), DAY_ONE).unwrap();
    assert_eq!(listener.0.load(Ordering::SeqCst), 1);
}

#[test]
fn giving_the_body_password_is_told() {
    let world = World::new("energy-told-password");
    let listener = Arc::new(BodyListener::default());
    let dir = world.dir.join("third");
    std::fs::create_dir_all(&dir).unwrap();
    let app = open_with(&dir, listener.clone());
    core_app::testing::set_sync_manual(&app, true);
    app.set_app_kind(AppKind::Trail);
    app.set_account_server(&world.server.url).unwrap();
    let (link, _) = world.b.device_login_link().unwrap();
    let Some(CodeLink::Login { code, .. }) = parse_code_link(&link) else {
        panic!("{link}");
    };
    app.sign_in(SignIn::DeviceCode { code }, "third", true)
        .unwrap();
    let told = listener.0.load(Ordering::SeqCst);

    app.give_body_password(PASSWORD).unwrap();

    assert_eq!(listener.0.load(Ordering::SeqCst), told + 1);
    // A wrong password tells nothing.
    assert!(app.give_body_password("wrong").is_err());
    assert_eq!(listener.0.load(Ordering::SeqCst), told + 1);
}
