//! The packing list of a saved route (`App::pack_list` and the steps beside it).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::{open, temp_dir};
use core_app::{App, AppError, PackListView};
use core_pack::{
    Category, Conditions, GearInput, ListData, ModuleInput, ModuleItem, PackError, PackSport,
    TourLength,
};
use core_storage::{AccountRow, PackListRow, Scope, Storage, StorageError, pack_list_id};
use uuid::Uuid;

fn new_app(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(&format!("pack-list-{name}"));
    let app = open(&dir);
    (app, dir)
}

/// The storage of the app in `dir`, without account, like the app's.
fn storage(dir: &Path) -> Storage {
    Storage::open(&dir.join("app.sqlite")).unwrap()
}

/// A plan as `core-app` stores it, with only what the list reads.
fn plan(legs: &[&str], max_ele_m: Option<f64>) -> String {
    serde_json::json!({
        "format": 3,
        "request": {},
        "legs": legs.iter().map(|p| serde_json::json!({ "profile": p, "line": [] })).collect::<Vec<_>>(),
        "elevation": [],
        "stages": [],
        "total": { "distance_m": 1000.0, "max_ele_m": max_ele_m, "failed_legs": 0 },
    })
    .to_string()
}

fn save_route(dir: &Path, profile: &str, plan_json: &str) -> Uuid {
    storage(dir)
        .save_route("Runde", profile, 1000.0, None, plan_json, 1)
        .unwrap()
}

fn row(dir: &Path, route: Uuid) -> Option<PackListRow> {
    storage(dir).pack_list(route).unwrap()
}

fn stored(dir: &Path, route: Uuid) -> ListData {
    serde_json::from_str(&row(dir, route).unwrap().data_json).unwrap()
}

fn route_rev(dir: &Path, route: Uuid) -> i64 {
    storage(dir)
        .list_routes()
        .unwrap()
        .into_iter()
        .find(|r| r.id == route)
        .unwrap()
        .rev
}

fn gear(app: &App, name: &str, category: Category) -> Uuid {
    app.add_gear(GearInput {
        name: name.into(),
        category,
        weight_g: Some(100),
        worn: false,
    })
    .unwrap()
}

fn module_input(name: &str, conditions: Conditions, items: &[Uuid]) -> ModuleInput {
    ModuleInput {
        name: name.into(),
        conditions,
        items: items
            .iter()
            .map(|&gear| ModuleItem { gear, count: 1 })
            .collect(),
    }
}

fn module(app: &App, name: &str, conditions: Conditions, items: &[Uuid]) -> Uuid {
    app.add_module(module_input(name, conditions, items))
        .unwrap()
}

fn sport_on(view: &PackListView, sport: PackSport) -> (bool, bool) {
    let state = view.list.sports.iter().find(|s| s.sport == sport).unwrap();
    (state.on, state.from_route)
}

fn module_state(view: &PackListView, id: Uuid) -> Option<(bool, bool)> {
    view.list
        .modules
        .iter()
        .find(|m| m.id == id)
        .map(|m| (m.on, m.automatic))
}

/// `(id, checked)` of every entry of the list.
fn items(view: &PackListView) -> Vec<(Uuid, bool)> {
    view.list
        .groups
        .iter()
        .flat_map(|g| &g.items)
        .map(|i| (i.id, i.checked))
        .collect()
}

fn removed(view: &PackListView) -> Vec<Uuid> {
    view.list.removed.iter().map(|r| r.id).collect()
}

fn is_not_found(error: &AppError, id: Uuid) -> bool {
    matches!(error, AppError::Storage(StorageError::NotFound(found)) if *found == id)
}

#[test]
fn list_of_a_route_takes_its_sports_and_height() {
    let (app, dir) = new_app("facts");
    let route = save_route(
        &dir,
        "mtb+hike+manual",
        &plan(&["mtb", "hike", "manual"], Some(2140.0)),
    );
    let high = module(
        &app,
        "Hoch",
        Conditions {
            min_ele_m: Some(2000),
            ..Conditions::default()
        },
        &[],
    );

    let view = app.pack_list(route).unwrap();
    assert_eq!(view.route_id, route);
    assert_eq!(view.route_name, "Runde");
    assert!(view.has_modules);
    assert_eq!(sport_on(&view, PackSport::Mtb), (true, true));
    assert_eq!(sport_on(&view, PackSport::Hike), (true, true));
    assert_eq!(sport_on(&view, PackSport::SkiTour), (false, false));
    assert_eq!(sport_on(&view, PackSport::RoadBike), (false, false));
    assert_eq!(module_state(&view, high), Some((true, true)));
    let order: Vec<PackSport> = view.list.sports.iter().map(|s| s.sport).collect();
    assert_eq!(order, PackSport::ALL);
}

#[test]
fn opening_writes_nothing() {
    let (app, dir) = new_app("open");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let view = app.pack_list(route).unwrap();
    assert!(!view.exists);
    assert!(!view.has_modules);
    assert_eq!(view.list.total, 0);
    assert!(row(&dir, route).is_none());
}

#[test]
fn first_change_creates_the_list_with_the_derived_id() {
    let (app, dir) = new_app("first-change");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let view = app.set_pack_length(route, TourLength::MultiDay).unwrap();
    assert!(view.exists);
    assert_eq!(view.list.length, TourLength::MultiDay);
    let row = row(&dir, route).unwrap();
    assert_eq!(row.id, pack_list_id(route));
    assert_eq!(row.rev, 1);
    assert_eq!(stored(&dir, route).length, TourLength::MultiDay);
    assert_eq!(stored(&dir, route).format, core_pack::LIST_FORMAT);
}

#[test]
fn a_step_that_changes_nothing_writes_nothing() {
    let (app, dir) = new_app("no-change");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let view = app.set_pack_sport(route, PackSport::Mtb, true).unwrap();
    assert!(!view.exists);
    app.set_pack_length(route, TourLength::Day).unwrap();
    app.reset_pack_checks(route).unwrap();
    assert!(row(&dir, route).is_none());

    app.set_pack_length(route, TourLength::MultiDayTent)
        .unwrap();
    let rev = row(&dir, route).unwrap().rev;
    let view = app.set_pack_sport(route, PackSport::Mtb, true).unwrap();
    assert!(view.exists);
    app.set_pack_length(route, TourLength::MultiDayTent)
        .unwrap();
    assert_eq!(row(&dir, route).unwrap().rev, rev);
}

#[test]
fn ticking_back_to_automatic_drops_the_override() {
    let (app, dir) = new_app("back-to-auto");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let view = app.set_pack_sport(route, PackSport::SkiTour, true).unwrap();
    assert_eq!(sport_on(&view, PackSport::SkiTour), (true, false));
    assert_eq!(stored(&dir, route).sports_on, [PackSport::SkiTour]);

    let view = app
        .set_pack_sport(route, PackSport::SkiTour, false)
        .unwrap();
    assert_eq!(sport_on(&view, PackSport::SkiTour), (false, false));
    let data = stored(&dir, route);
    assert!(data.sports_on.is_empty());
    assert!(data.sports_off.is_empty());

    // Off against the route is kept, and on again drops it.
    app.set_pack_sport(route, PackSport::Mtb, false).unwrap();
    assert_eq!(stored(&dir, route).sports_off, [PackSport::Mtb]);
    app.set_pack_sport(route, PackSport::Mtb, true).unwrap();
    assert!(stored(&dir, route).sports_off.is_empty());

    // Modules too.
    let tent = module(
        &app,
        "Zelt",
        Conditions {
            manual_only: true,
            ..Conditions::default()
        },
        &[],
    );
    let view = app.set_pack_module(route, tent, true).unwrap();
    assert_eq!(module_state(&view, tent), Some((true, false)));
    assert_eq!(stored(&dir, route).modules_on, [tent]);
    app.set_pack_module(route, tent, false).unwrap();
    assert!(stored(&dir, route).modules_on.is_empty());

    let unknown = Uuid::now_v7();
    let error = app.set_pack_module(route, unknown, true).unwrap_err();
    assert!(is_not_found(&error, unknown), "{error:?}");
}

#[test]
fn checks_and_hand_changes_survive_module_edits() {
    let (app, dir) = new_app("module-edits");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let jacket = gear(&app, "Jacke", Category::Clothing);
    let tube = gear(&app, "Schlauch", Category::Tools);
    let basis = module(&app, "Basis", Conditions::default(), &[jacket, tube]);

    app.set_pack_checked(route, jacket, true).unwrap();
    let view = app.remove_pack_item(route, tube).unwrap();
    assert_eq!(items(&view), [(jacket, true)]);
    assert_eq!(removed(&view), [tube]);
    let rev = row(&dir, route).unwrap().rev;

    let hat = gear(&app, "Mütze", Category::Clothing);
    app.update_module(
        basis,
        module_input(
            "Grundausstattung",
            Conditions::default(),
            &[jacket, tube, hat],
        ),
    )
    .unwrap();

    let view = app.pack_list(route).unwrap();
    assert_eq!(items(&view), [(jacket, true), (hat, false)]);
    assert_eq!(removed(&view), [tube]);
    assert_eq!(view.list.groups[0].items[0].sources, ["Grundausstattung"]);
    assert_eq!(row(&dir, route).unwrap().rev, rev);
}

#[test]
fn the_list_follows_a_changed_route_and_keeps_overrides() {
    let (app, dir) = new_app("route-changed");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    app.set_pack_sport(route, PackSport::SkiTour, true).unwrap();
    let rev = row(&dir, route).unwrap().rev;

    storage(&dir)
        .replace_route(
            route,
            "Runde",
            "hike",
            1000.0,
            None,
            &plan(&["hike"], None),
            2,
        )
        .unwrap();

    let view = app.pack_list(route).unwrap();
    assert_eq!(sport_on(&view, PackSport::Mtb), (false, false));
    assert_eq!(sport_on(&view, PackSport::Hike), (true, true));
    assert_eq!(sport_on(&view, PackSport::SkiTour), (true, false));
    assert_eq!(row(&dir, route).unwrap().rev, rev);
}

#[test]
fn a_step_that_changes_nothing_writes_nothing_after_a_route_change() {
    let (app, dir) = new_app("route-changed-no-op");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    app.set_pack_sport(route, PackSport::Hike, true).unwrap();
    assert_eq!(stored(&dir, route).sports_on, [PackSport::Hike]);
    let rev = row(&dir, route).unwrap().rev;

    // The route itself now has Hike, so the stored override says nothing more.
    storage(&dir)
        .replace_route(
            route,
            "Runde",
            "mtb+hike",
            1000.0,
            None,
            &plan(&["mtb", "hike"], None),
            2,
        )
        .unwrap();

    let view = app.pack_list(route).unwrap();
    assert_eq!(sport_on(&view, PackSport::Hike), (true, true));
    assert_eq!(row(&dir, route).unwrap().rev, rev);

    let view = app.set_pack_sport(route, PackSport::Hike, true).unwrap();
    assert_eq!(sport_on(&view, PackSport::Hike), (true, true));
    app.set_pack_length(route, TourLength::Day).unwrap();
    assert_eq!(row(&dir, route).unwrap().rev, rev);
}

#[test]
fn a_step_does_not_touch_the_route() {
    let (app, dir) = new_app("route-untouched");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let jacket = gear(&app, "Jacke", Category::Clothing);
    let before = route_rev(&dir, route);
    app.set_pack_length(route, TourLength::MultiDay).unwrap();
    app.add_pack_item(route, jacket, 2).unwrap();
    app.set_pack_checked(route, jacket, true).unwrap();
    app.delete_pack_list(route).unwrap();
    assert_eq!(route_rev(&dir, route), before);
}

#[test]
fn deleted_gear_and_modules_leave_the_list_readable() {
    let (app, dir) = new_app("deleted-gear");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let jacket = gear(&app, "Jacke", Category::Clothing);
    let tube = gear(&app, "Schlauch", Category::Tools);
    let extra = module(
        &app,
        "Extra",
        Conditions {
            manual_only: true,
            ..Conditions::default()
        },
        &[tube],
    );
    app.add_pack_item(route, jacket, 1).unwrap();
    app.set_pack_checked(route, jacket, true).unwrap();
    let view = app.set_pack_module(route, extra, true).unwrap();
    assert_eq!(items(&view), [(jacket, true), (tube, false)]);

    app.delete_gear(jacket).unwrap();
    app.delete_module(extra).unwrap();

    let view = app.pack_list(route).unwrap();
    assert!(items(&view).is_empty());
    assert!(view.list.modules.is_empty());
    assert!(!view.has_modules);

    // A step keeps what it cannot place.
    app.set_pack_length(route, TourLength::MultiDay).unwrap();
    let data = stored(&dir, route);
    assert_eq!(data.added.len(), 1);
    assert_eq!(data.added[0].gear, jacket);
    assert_eq!(data.checked, [jacket]);
    assert_eq!(data.modules_on, [extra]);
}

#[test]
fn old_plan_without_legs_uses_the_profile_column() {
    let (app, dir) = new_app("old-plan");
    let old = serde_json::json!({
        "route": { "profile": "mtb", "waypoints": [], "line": [] },
    })
    .to_string();
    let route = save_route(&dir, "mtb+hike", &old);
    let view = app.pack_list(route).unwrap();
    assert_eq!(sport_on(&view, PackSport::Mtb), (true, true));
    assert_eq!(sport_on(&view, PackSport::Hike), (true, true));
    assert_eq!(sport_on(&view, PackSport::Trekking), (false, false));

    // Car and manual bring no sport; nor does a plan that cannot be read.
    let car = save_route(&dir, "car+manual", &plan(&["car", "manual"], None));
    let view = app.pack_list(car).unwrap();
    assert!(view.list.sports.iter().all(|s| !s.from_route));
    let broken = save_route(&dir, "longboard", "not json");
    let view = app.pack_list(broken).unwrap();
    assert_eq!(sport_on(&view, PackSport::Longboard), (true, true));
}

#[test]
fn unknown_route_is_not_found() {
    let (app, _dir) = new_app("unknown-route");
    let route = Uuid::now_v7();
    let error = app.pack_list(route).unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");
    let error = app
        .set_pack_length(route, TourLength::MultiDay)
        .unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");
    let error = app.delete_pack_list(route).unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");
}

#[test]
fn deleting_the_route_makes_its_list_not_found() {
    let (app, dir) = new_app("route-deleted");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    app.set_pack_length(route, TourLength::MultiDay).unwrap();
    app.delete_route(route).unwrap();
    assert!(row(&dir, route).is_none());
    let error = app.pack_list(route).unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");
    let error = app.reset_pack_checks(route).unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");
}

#[test]
fn unreadable_or_newer_list_refuses_reads_and_writes_and_stays_as_it_is() {
    let (app, dir) = new_app("unreadable");
    let jacket = gear(&app, "Jacke", Category::Clothing);
    for data_json in ["{", r#"{"format":2}"#] {
        let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
        storage(&dir).put_pack_list(route, data_json, 1).unwrap();

        let error = app.pack_list(route).unwrap_err();
        assert!(matches!(error, AppError::PackListUnreadable), "{error:?}");
        assert_eq!(error.code(), "pack_list_unreadable");
        let error = app.set_pack_checked(route, jacket, true).unwrap_err();
        assert!(matches!(error, AppError::PackListUnreadable), "{error:?}");
        assert_eq!(row(&dir, route).unwrap().data_json, data_json);

        let view = app.delete_pack_list(route).unwrap();
        assert!(!view.exists);
        assert!(row(&dir, route).is_none());
    }
}

#[test]
fn remove_restore_and_add() {
    let (app, dir) = new_app("remove-restore-add");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let jacket = gear(&app, "Jacke", Category::Clothing);
    let tube = gear(&app, "Schlauch", Category::Tools);
    module(&app, "Basis", Conditions::default(), &[tube]);

    // Taken by hand, then taken out: gone, not struck.
    let view = app.add_pack_item(route, jacket, 2).unwrap();
    let entry = view.list.groups[0].items[0].clone();
    assert_eq!((entry.id, entry.count, entry.by_hand), (jacket, 2, true));
    let view = app.remove_pack_item(route, jacket).unwrap();
    assert!(!items(&view).iter().any(|&(id, _)| id == jacket));
    assert!(removed(&view).is_empty());
    assert!(stored(&dir, route).removed.is_empty());

    // Brought by a module: struck.
    let view = app.remove_pack_item(route, tube).unwrap();
    assert_eq!(removed(&view), [tube]);
    assert!(items(&view).is_empty());
    let view = app.restore_pack_item(route, tube).unwrap();
    assert_eq!(items(&view), [(tube, false)]);
    assert!(removed(&view).is_empty());

    // Struck, then added by hand: back from the struck ones.
    app.remove_pack_item(route, tube).unwrap();
    let view = app.add_pack_item(route, tube, 3).unwrap();
    assert!(removed(&view).is_empty());
    assert_eq!(view.list.groups[0].items[0].count, 3);

    for count in [0, core_pack::COUNT_MAX + 1] {
        let error = app.add_pack_item(route, jacket, count).unwrap_err();
        assert!(
            matches!(error, AppError::Pack(PackError::Count)),
            "{error:?}"
        );
    }
    let unknown = Uuid::now_v7();
    let error = app.add_pack_item(route, unknown, 1).unwrap_err();
    assert!(is_not_found(&error, unknown), "{error:?}");
    let error = app.set_pack_checked(route, unknown, true).unwrap_err();
    assert!(is_not_found(&error, unknown), "{error:?}");
}

#[test]
fn reset_clears_all_checks() {
    let (app, dir) = new_app("reset");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    let jacket = gear(&app, "Jacke", Category::Clothing);
    let tube = gear(&app, "Schlauch", Category::Tools);
    module(&app, "Basis", Conditions::default(), &[jacket, tube]);
    app.set_pack_checked(route, jacket, true).unwrap();
    let view = app.set_pack_checked(route, tube, true).unwrap();
    assert_eq!(view.list.packed, 2);
    let view = app.set_pack_checked(route, tube, false).unwrap();
    assert_eq!(view.list.packed, 1);

    let view = app.reset_pack_checks(route).unwrap();
    assert_eq!(view.list.packed, 0);
    assert_eq!(view.list.total, 2);
    assert!(stored(&dir, route).checked.is_empty());
}

#[test]
fn delete_then_change_revives_the_same_id() {
    let (app, dir) = new_app("revive");
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    app.set_pack_length(route, TourLength::MultiDay).unwrap();
    let view = app.delete_pack_list(route).unwrap();
    assert!(!view.exists);
    assert_eq!(view.list.length, TourLength::Day);
    assert!(row(&dir, route).is_none());
    // Nothing to delete is no error either.
    app.delete_pack_list(route).unwrap();

    let view = app
        .set_pack_length(route, TourLength::MultiDayTent)
        .unwrap();
    assert!(view.exists);
    let row = row(&dir, route).unwrap();
    assert_eq!(row.id, pack_list_id(route));
    assert!(row.rev > 1);
}

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// Adds the account `user` to the device, as a sign-in would.
fn add_account(dir: &Path, user: Uuid) {
    storage(dir)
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

fn switch(app: &App, user: Uuid) {
    core_app::testing::open_account(app, user).unwrap();
}

#[test]
fn lists_are_per_account() {
    let (app, dir) = new_app("per-account");
    add_account(&dir, alex());
    add_account(&dir, kim());
    let mut store = storage(&dir);
    store.set_scope(Scope::Owner(alex()));
    let route = store
        .save_route("Runde", "mtb", 1000.0, None, &plan(&["mtb"], None), 1)
        .unwrap();
    drop(store);

    switch(&app, alex());
    app.set_pack_length(route, TourLength::MultiDay).unwrap();

    switch(&app, kim());
    let error = app.pack_list(route).unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");
    let error = app.set_pack_length(route, TourLength::Day).unwrap_err();
    assert!(is_not_found(&error, route), "{error:?}");

    switch(&app, alex());
    let view = app.pack_list(route).unwrap();
    assert!(view.exists);
    assert_eq!(view.list.length, TourLength::MultiDay);
}

fn save_named_route(dir: &Path, name: &str, plan_json: &str) -> Uuid {
    storage(dir)
        .save_route(name, "mtb", 1000.0, None, plan_json, 1)
        .unwrap()
}

/// `(route, name, packed, total)` of every list of the overview.
fn overview(app: &App) -> Vec<(Uuid, String, u32, u32)> {
    app.pack_lists()
        .unwrap()
        .into_iter()
        .map(|s| (s.route_id, s.route_name, s.packed, s.total))
        .collect()
}

#[test]
fn the_overview_names_stored_lists_with_their_state() {
    let (app, dir) = new_app("overview");
    let jacket = gear(&app, "Jacke", Category::Clothing);
    let lamp = gear(&app, "Lampe", Category::Tech);
    module(&app, "Immer", Conditions::default(), &[jacket, lamp]);
    let zugspitze = save_named_route(&dir, "Zugspitze", &plan(&["mtb"], None));
    let oetztal = save_named_route(&dir, "Ötztal", &plan(&["hike"], None));
    let without = save_named_route(&dir, "Alpsee", &plan(&["mtb"], None));
    let no_plan = save_named_route(&dir, "Bodensee", "");
    storage(&dir).put_pack_list(no_plan, "{}", 1).unwrap();
    app.set_pack_checked(zugspitze, jacket, true).unwrap();
    app.set_pack_length(oetztal, TourLength::MultiDay).unwrap();
    app.pack_list(without).unwrap();

    let expected = |route: Uuid| {
        let view = app.pack_list(route).unwrap();
        (route, view.route_name, view.list.packed, view.list.total)
    };
    assert_eq!(overview(&app), [expected(oetztal), expected(zugspitze)]);
    assert_eq!(overview(&app)[1].2, 1);
    assert_eq!(overview(&app)[1].3, 2);
    assert_eq!(overview(&app)[0].1, "Ötztal");

    // A deleted list or route leaves the overview.
    app.delete_pack_list(zugspitze).unwrap();
    assert_eq!(overview(&app), [expected(oetztal)]);
    storage(&dir).delete_route(oetztal, 2).unwrap();
    assert!(overview(&app).is_empty());
}

#[test]
fn the_overview_is_per_account() {
    let (app, dir) = new_app("overview-per-account");
    add_account(&dir, alex());
    add_account(&dir, kim());
    let mut store = storage(&dir);
    store.set_scope(Scope::Owner(alex()));
    let route = store
        .save_route("Runde", "mtb", 1000.0, None, &plan(&["mtb"], None), 1)
        .unwrap();
    drop(store);

    switch(&app, alex());
    app.set_pack_length(route, TourLength::MultiDay).unwrap();
    assert_eq!(overview(&app).len(), 1);

    switch(&app, kim());
    assert!(overview(&app).is_empty());

    switch(&app, alex());
    assert_eq!(overview(&app)[0].0, route);
}

#[test]
fn the_overview_writes_nothing() {
    let (app, dir) = new_app("overview-writes-nothing");
    let jacket = gear(&app, "Jacke", Category::Clothing);
    module(&app, "Immer", Conditions::default(), &[jacket]);
    let route = save_route(&dir, "mtb", &plan(&["mtb"], None));
    // Stored as an older step left it: not normalised, so a step would write.
    storage(&dir)
        .put_pack_list(route, r#"{"format":1,"checked":[]}"#, 1)
        .unwrap();
    let before = row(&dir, route).unwrap();
    let route_before = route_rev(&dir, route);

    assert_eq!(overview(&app), [(route, "Runde".into(), 0, 1)]);
    assert_eq!(row(&dir, route).unwrap(), before);
    assert_eq!(route_rev(&dir, route), route_before);
}

#[test]
fn an_unreadable_list_is_in_the_overview() {
    let (app, dir) = new_app("overview-unreadable");
    let jacket = gear(&app, "Jacke", Category::Clothing);
    module(&app, "Immer", Conditions::default(), &[jacket]);
    let broken = save_named_route(&dir, "A kaputt", &plan(&["mtb"], None));
    let newer = save_named_route(&dir, "B neuer", &plan(&["mtb"], None));
    storage(&dir).put_pack_list(broken, "{", 1).unwrap();
    storage(&dir)
        .put_pack_list(newer, r#"{"format":2}"#, 1)
        .unwrap();

    assert_eq!(
        overview(&app),
        [
            (broken, "A kaputt".into(), 0, 0),
            (newer, "B neuer".into(), 0, 0)
        ]
    );
    // It can be opened (and refuses) and removed.
    let error = app.pack_list(broken).unwrap_err();
    assert!(matches!(error, AppError::PackListUnreadable), "{error:?}");
    app.delete_pack_list(broken).unwrap();
    assert_eq!(overview(&app), [(newer, "B neuer".into(), 0, 0)]);
}
