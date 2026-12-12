//! Saved routes in the store of a sync round: a Trail (`a`) and a Base (`b`)
//! of the same user in throw-away folders, a real test server, rounds run by
//! hand. Routes are planned with the profile `manual`, which needs no
//! routing data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::time::Duration;

use common::position;
use common::sync::{PASSWORD, Unsigned, World, now_ms, quiet, upload};
use core_app::{App, AppError, LegSpec, PlanRequest, RoutePlan, SignIn};
use core_routing::{Profile, RouteOptions};
use core_storage::{Storage, SyncKind, SyncState};
use core_sync::content::RouteData;
use core_sync::items::{FileRef, Item, KIND_ROUTE, PushOutcome, ROLE_PLAN, sha_hex};
use core_sync::plan_file::encode_plan;
use serde_json::json;
use sha2::{Digest, Sha256};
use uuid::Uuid;

const TWO: [(f64, f64); 2] = [(10.0, 32.0), (50.0, 32.0)];
const THREE: [(f64, f64); 3] = [(10.0, 32.0), (30.0, 20.0), (50.0, 32.0)];
const FOUR: [(f64, f64); 4] = [(10.0, 32.0), (20.0, 40.0), (40.0, 40.0), (50.0, 32.0)];

fn request(points: &[(f64, f64)]) -> PlanRequest {
    PlanRequest {
        waypoints: points.iter().map(|&(c, r)| position(c, r)).collect(),
        legs: vec![
            LegSpec {
                profile: Profile::Manual,
                options: RouteOptions::default(),
            };
            points.len() - 1
        ],
        stage_ends: Vec::new(),
    }
}

/// Plans and saves a new route in `app`.
fn save_new(app: &App, points: &[(f64, f64)], name: &str) -> Uuid {
    app.start_new_route();
    app.plan_route(&request(points)).unwrap();
    app.save_planned_route_as_new(name, &request(points))
        .unwrap()
        .id
}

/// Saves route `id` of `app` with a new plan through `points`, as a change
/// in the planner.
fn replan(app: &App, id: Uuid, points: &[(f64, f64)]) {
    let name = name_in(app, id).unwrap();
    app.saved_route(id).unwrap();
    app.plan_route(&request(points)).unwrap();
    let saved = app.save_planned_route(&name, &request(points)).unwrap();
    assert_eq!(saved.id, id);
}

fn name_in(app: &App, id: Uuid) -> Option<String> {
    let routes = app.saved_routes().unwrap();
    routes.into_iter().find(|r| r.id == id).map(|r| r.name)
}

/// The stored plan text of a listed route.
fn plan_text(storage: &Storage, id: Uuid) -> Option<String> {
    storage.route_plan(id).ok()
}

fn sha_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// The plan file the server's entry of route `id` names.
fn plan_ref(world: &World, id: Uuid) -> FileRef {
    let item = world.server_item(id).unwrap();
    let file = item.files.into_iter().find(|f| f.role == ROLE_PLAN);
    file.unwrap()
}

/// The server forgets the file `sha` of alex, as if it had never been
/// uploaded; the entries still name it.
fn drop_file_at_the_server(world: &World, file: &FileRef) {
    let path = world.dir.join("server/data/zerogrid.sqlite");
    let conn = rusqlite::Connection::open(path).unwrap();
    let removed = conn
        .execute(
            "DELETE FROM files WHERE user_id = ?1 AND sha256 = ?2",
            rusqlite::params![world.user, file.sha256],
        )
        .unwrap();
    assert_eq!(removed, 1);
    std::fs::remove_file(world.stored(file)).unwrap();
}

/// Pushes `item` to the server as another device would.
fn push(world: &World, item: Item) {
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(
        matches!(outcomes[..], [PushOutcome::Accepted { .. }]),
        "{outcomes:?}"
    );
}

/// The server's entry of route `id` names `bytes` as its plan, as a newer state.
fn name_plan_at_the_server(world: &World, id: Uuid, bytes: &[u8]) {
    let mut item = world.server_item(id).unwrap();
    item.files = vec![FileRef {
        role: ROLE_PLAN.into(),
        sha256: sha_hex(&sha_of(bytes)),
        size: bytes.len() as u64,
        present: false,
    }];
    item.updated_at_ms = now_ms();
    push(world, item);
}

/// A new route entry at the server, named `name`, whose plan file is `bytes`.
fn new_route_at_the_server(world: &World, name: &str, bytes: &[u8]) -> Uuid {
    let id = Uuid::now_v7();
    let data = RouteData {
        name: name.into(),
        profile: "manual".into(),
        distance_m: 1234.0,
        ascent_m: None,
        created_at_ms: now_ms(),
        taken_from: None,
    };
    push(
        world,
        Item {
            kind: KIND_ROUTE.into(),
            id,
            parent: None,
            updated_at_ms: now_ms(),
            deleted: false,
            format: 1,
            data: serde_json::to_value(data).unwrap(),
            files: vec![FileRef {
                role: ROLE_PLAN.into(),
                sha256: sha_hex(&sha_of(bytes)),
                size: bytes.len() as u64,
                present: false,
            }],
        },
    );
    id
}

/// A route saved in `b` and synchronised to `a`.
fn synced_route(world: &World) -> Uuid {
    let id = save_new(&world.b, &TWO, "Runde");
    world.round(&world.b);
    world.round(&world.a);
    assert!(plan_text(&world.a_storage(), id).is_some());
    id
}

/// Whether a round fetched any file.
fn fetched_files(world: &World, start: usize) -> usize {
    let requests = world.requests_since(start);
    let files = requests.iter().filter(|l| l.contains("GET /api/v1/files/"));
    files.count()
}

#[test]
fn route_arrives_with_its_plan() {
    let world = World::new("route-arrives");
    let id = save_new(&world.b, &TWO, "Runde am Hang");
    world.round(&world.b);
    world.round(&world.a);

    let (a, b) = (
        world.a.saved_routes().unwrap(),
        world.b.saved_routes().unwrap(),
    );
    assert_eq!(a.len(), 1);
    assert_eq!(a[0].id, id);
    assert_eq!(a[0].name, "Runde am Hang");
    assert_eq!(a[0].profile, b[0].profile);
    assert_eq!(a[0].distance_m, b[0].distance_m);
    let text = plan_text(&world.a_storage(), id).unwrap();
    assert_eq!(Some(&text), plan_text(&world.b_storage(), id).as_ref());
    assert_eq!(
        world.a.saved_route(id).unwrap(),
        world.b.saved_route(id).unwrap()
    );
    assert_eq!(world.a.sync_states().unwrap()[&id], SyncState::Synced);
    assert_eq!(world.b.sync_states().unwrap()[&id], SyncState::Synced);
    let file = plan_ref(&world, id);
    assert!(file.present);
    assert_eq!(
        std::fs::read(world.stored(&file)).unwrap(),
        encode_plan(&text)
    );
}

#[test]
fn rename_and_delete_travel_back() {
    let world = World::new("route-rename");
    let id = synced_route(&world);
    world.a.rename_route(id, "Neuer Name").unwrap();
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(name_in(&world.b, id).as_deref(), Some("Neuer Name"));

    world.a.delete_route(id).unwrap();
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(world.b.saved_routes().unwrap(), vec![]);
    assert!(world.b_storage().sync_route(id).unwrap().deleted);
    assert!(world.server_item(id).unwrap().deleted);
}

#[test]
fn taking_does_not_bounce() {
    let world = World::new("route-bounce");
    let id = synced_route(&world);
    world.a.rename_route(id, "Hin").unwrap();
    world.round(&world.a);
    world.round(&world.b);
    replan(&world.b, id, &THREE);
    world.round(&world.b);
    world.round(&world.a);

    for _ in 0..2 {
        for app in [&world.a, &world.b] {
            let report = world.round(app);
            assert_eq!(
                (report.pushed, report.uploaded, report.downloaded),
                (0, 0, 0),
                "{report:?}"
            );
        }
    }
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn later_plan_wins() {
    let world = World::new("route-later");
    let id = synced_route(&world);
    replan(&world.b, id, &THREE);
    std::thread::sleep(Duration::from_millis(5));
    replan(&world.a, id, &FOUR);
    let wanted = plan_text(&world.a_storage(), id).unwrap();

    world.round(&world.b);
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(plan_text(&world.a_storage(), id).as_ref(), Some(&wanted));
    assert_eq!(plan_text(&world.b_storage(), id).as_ref(), Some(&wanted));
    assert_eq!(world.b.saved_route(id).unwrap().request, request(&FOUR));
}

#[test]
fn rename_while_the_new_plan_is_on_its_way() {
    let world = World::new("route-on-its-way");
    let id = synced_route(&world);
    replan(&world.b, id, &THREE);
    let new_plan = plan_text(&world.b_storage(), id).unwrap();
    world.round(&world.b);
    // The entry is at the server, its new plan not yet.
    let file = plan_ref(&world, id);
    drop_file_at_the_server(&world, &file);

    world.round(&world.a);
    world.a.rename_route(id, "Unterwegs umbenannt").unwrap();
    world.round(&world.a);
    // The rename names the plan of the server's state, not the old one here.
    assert_eq!(plan_ref(&world, id).sha256, file.sha256);

    upload(
        &world,
        &sha_of(&encode_plan(&new_plan)),
        &encode_plan(&new_plan),
    );
    world.round(&world.a);
    world.round(&world.b);
    for (app, storage) in [(&world.a, world.a_storage()), (&world.b, world.b_storage())] {
        assert_eq!(plan_text(&storage, id).as_ref(), Some(&new_plan));
        assert_eq!(name_in(app, id).as_deref(), Some("Unterwegs umbenannt"));
    }
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn route_without_its_plan_is_not_listed() {
    let world = World::new("route-no-plan");
    let id = save_new(&world.b, &TWO, "Runde");
    let text = plan_text(&world.b_storage(), id).unwrap();
    world.round(&world.b);
    drop_file_at_the_server(&world, &plan_ref(&world, id));

    world.round(&world.a);
    assert_eq!(world.a.saved_routes().unwrap(), vec![]);
    assert_eq!(world.a_storage().sync_backlog().unwrap().elsewhere, 1);
    assert_eq!(world.a.sync_states().unwrap()[&id], SyncState::Incomplete);

    let bytes = encode_plan(&text);
    upload(&world, &sha_of(&bytes), &bytes);
    world.round(&world.a);
    assert_eq!(world.a.saved_routes().unwrap()[0].id, id);
    assert_eq!(plan_text(&world.a_storage(), id), Some(text));
    assert_eq!(world.a.sync_states().unwrap()[&id], SyncState::Synced);
}

#[test]
fn old_plan_stays_until_the_new_one_arrives() {
    let world = World::new("route-old-plan");
    let id = synced_route(&world);
    let old = plan_text(&world.a_storage(), id).unwrap();
    replan(&world.b, id, &THREE);
    let new = plan_text(&world.b_storage(), id).unwrap();
    world.round(&world.b);
    drop_file_at_the_server(&world, &plan_ref(&world, id));

    world.round(&world.a);
    assert_eq!(plan_text(&world.a_storage(), id).as_ref(), Some(&old));
    assert_eq!(world.a.saved_route(id).unwrap().request, request(&TWO));

    let bytes = encode_plan(&new);
    upload(&world, &sha_of(&bytes), &bytes);
    world.round(&world.a);
    assert_eq!(plan_text(&world.a_storage(), id), Some(new));
    assert_eq!(world.a.saved_route(id).unwrap().request, request(&THREE));
}

/// An unreadable plan file: `a` marks it failed, fetches it no more until
/// "Jetzt abgleichen", and keeps what it has.
fn assert_unreadable_plan_fails_once(world: &World, id: Uuid) {
    let backlog = world.a_storage().sync_backlog().unwrap();
    assert_eq!(backlog.problems, 1, "{backlog:?}");
    assert_eq!(world.a.sync_states().unwrap()[&id], SyncState::Error);

    let start = world.server.log_lines().len();
    let again = world.round(&world.a);
    assert_eq!(again, quiet());
    assert_eq!(fetched_files(world, start), 0);

    world.a.sync_now();
    let start = world.server.log_lines().len();
    let retried = world.round(&world.a);
    assert_eq!(retried.failed_files, 0);
    assert_eq!(fetched_files(world, start), 1);
    assert_eq!(world.a_storage().sync_backlog().unwrap().problems, 1);
}

#[test]
fn unreadable_plan_is_a_problem_not_a_loop() {
    // Not a plan file: the route keeps its old plan.
    let world = World::new("route-unreadable");
    let id = synced_route(&world);
    let old = plan_text(&world.a_storage(), id).unwrap();
    let bytes = b"not a plan file".to_vec();
    upload(&world, &sha_of(&bytes), &bytes);
    name_plan_at_the_server(&world, id, &bytes);
    world.round(&world.a);
    assert_eq!(plan_text(&world.a_storage(), id).as_ref(), Some(&old));
    assert_unreadable_plan_fails_once(&world, id);
    assert_eq!(plan_text(&world.a_storage(), id), Some(old));

    // A plan file whose text is no plan the planner can work on: the route
    // does not appear.
    let world = World::new("route-unplannable");
    let bytes =
        encode_plan(&json!({ "route": { "profile": "manual", "waypoints": [] } }).to_string());
    upload(&world, &sha_of(&bytes), &bytes);
    let id = new_route_at_the_server(&world, "Kaputt", &bytes);
    world.round(&world.a);
    assert_eq!(world.a.saved_routes().unwrap(), vec![]);
    assert_unreadable_plan_fails_once(&world, id);
    assert_eq!(world.a.saved_routes().unwrap(), vec![]);
}

#[test]
fn an_oversized_plan_file_is_not_fetched_and_counts_as_a_problem() {
    let world = World::new("route-plan-too-large");
    let id = synced_route(&world);
    let old = plan_text(&world.a_storage(), id).unwrap();
    // The server has a file under this name; the entry says it is larger
    // than any plan may be.
    let bytes = encode_plan(
        &plan_text(&world.b_storage(), id)
            .unwrap()
            .replace("Runde", "R"),
    );
    let bytes = [bytes, vec![0]].concat();
    upload(&world, &sha_of(&bytes), &bytes);
    let mut item = world.server_item(id).unwrap();
    item.files = vec![FileRef {
        role: ROLE_PLAN.into(),
        sha256: sha_hex(&sha_of(&bytes)),
        size: (64 << 20) + (2 << 20),
        present: false,
    }];
    item.updated_at_ms = now_ms();
    push(&world, item);
    assert!(plan_ref(&world, id).present);

    let start = world.server.log_lines().len();
    world.round(&world.a);
    assert_eq!(fetched_files(&world, start), 0);
    assert_eq!(plan_text(&world.a_storage(), id).as_ref(), Some(&old));
    let backlog = world.a_storage().sync_backlog().unwrap();
    assert_eq!(backlog.problems, 1, "{backlog:?}");
    assert_eq!(world.a.sync_states().unwrap()[&id], SyncState::Error);

    // Not wanted again each round, nor after "Jetzt abgleichen".
    let start = world.server.log_lines().len();
    world.round(&world.a);
    world.a.sync_now();
    world.round(&world.a);
    assert_eq!(fetched_files(&world, start), 0);
    assert_eq!(world.a_storage().sync_backlog().unwrap().problems, 1);
    assert_eq!(plan_text(&world.a_storage(), id), Some(old));
}

#[test]
fn newer_format_is_left_alone() {
    let world = World::new("route-newer-format");
    let id = synced_route(&world);
    world.round(&world.b);

    world.a.rename_route(id, "Hier geändert").unwrap();
    let at = world
        .a_storage()
        .sync_mark(SyncKind::Route, id)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    // A newer app wrote the route at the same time in a format this one cannot read.
    let mut route = world.server_item(id).unwrap();
    route.updated_at_ms = at;
    route.format = 2;
    route.data["name"] = json!("Von einer neueren App");
    push(&world, route);

    let first = world.round(&world.a);
    assert_eq!(first.stale, 1);
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(name_in(&world.a, id).as_deref(), Some("Hier geändert"));
    assert_eq!(world.server_item(id).unwrap().format, 2);

    // A route this version cannot read, unknown here: nothing is written.
    let bytes = encode_plan("{}");
    let mut other = world.server_item(id).unwrap();
    other.id = Uuid::now_v7();
    other.files = vec![FileRef {
        role: ROLE_PLAN.into(),
        sha256: sha_hex(&sha_of(&bytes)),
        size: bytes.len() as u64,
        present: false,
    }];
    other.updated_at_ms = now_ms();
    push(&world, other.clone());
    assert_eq!(world.round(&world.a), quiet());
    assert!(world.a_storage().sync_route(other.id).is_err());
}

#[test]
fn deleted_here_renamed_there_comes_back() {
    let world = World::new("route-revive");
    let id = synced_route(&world);
    let text = plan_text(&world.a_storage(), id).unwrap();
    world.a.delete_route(id).unwrap();
    std::thread::sleep(Duration::from_millis(5));
    world.b.rename_route(id, "Doch behalten").unwrap();

    world.round(&world.a);
    world.round(&world.b);
    world.round(&world.a);
    world.round(&world.b);
    for (app, storage) in [(&world.a, world.a_storage()), (&world.b, world.b_storage())] {
        assert_eq!(name_in(app, id).as_deref(), Some("Doch behalten"));
        assert_eq!(plan_text(&storage, id).as_ref(), Some(&text));
        assert_eq!(app.sync_states().unwrap()[&id], SyncState::Synced);
    }
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

/// Writes what `b` shares into `share`, as the Heimnetz-Freigabe does.
fn write_share(b: &App, share: &Path) {
    let _ = std::fs::remove_dir_all(share.join("routes"));
    std::fs::create_dir_all(share.join("routes")).unwrap();
    let list = b.shared_routes().unwrap();
    std::fs::write(
        share.join("routes.json"),
        serde_json::to_string(&list).unwrap(),
    )
    .unwrap();
    for info in list {
        let route = b.shared_route(info.id).unwrap();
        std::fs::write(
            share.join(format!("routes/{}.json", info.id)),
            serde_json::to_string(&route).unwrap(),
        )
        .unwrap();
    }
}

/// `a` takes route `id` over from what `b` shares.
fn take_over(a: &App, b: &App, share: &Path, id: Uuid) {
    write_share(b, share);
    a.set_catalog_source(share.to_str().unwrap()).unwrap();
    a.import_route(id).unwrap();
}

fn same_route_before_the_first_sync(name: &str, differ: bool) {
    let unsigned = Unsigned::new(name);
    let id = save_new(&unsigned.b, &TWO, "Runde");
    take_over(&unsigned.a, &unsigned.b, &unsigned.dir.join("share"), id);
    if differ {
        std::thread::sleep(Duration::from_millis(5));
        replan(&unsigned.a, id, &THREE);
    } else {
        // Taking over writes the plan's JSON anew (its keys in order): Base
        // gets the very text the phone holds, as a device with the same plan.
        let text = unowned_plan(&unsigned.dir.join("a"), id);
        let conn = rusqlite::Connection::open(unsigned.b_dir.join("app.sqlite")).unwrap();
        let set = conn
            .execute(
                "UPDATE routes SET plan_json = ?2 WHERE id = ?1",
                rusqlite::params![id, text],
            )
            .unwrap();
        assert_eq!(set, 1);
    }
    let world = unsigned.sign_in();
    // The phone took it over later: its version wins either way.
    let wanted = plan_text(&world.a_storage(), id).unwrap();

    // The phone first: Base takes its state and keeps its own plan, if it is the same.
    let mut downloaded = 0;
    for app in [&world.a, &world.b, &world.a, &world.b] {
        downloaded += world.round(app).downloaded;
    }
    assert_eq!(downloaded, u32::from(differ));
    let routes: Vec<Item> = world
        .server_items()
        .into_iter()
        .map(|i| i.item)
        .filter(|item| item.kind == KIND_ROUTE)
        .collect();
    assert_eq!(routes.len(), 1);
    for (app, storage) in [(&world.a, world.a_storage()), (&world.b, world.b_storage())] {
        assert_eq!(plan_text(&storage, id).as_ref(), Some(&wanted));
        assert_eq!(app.saved_routes().unwrap().len(), 1);
        assert_eq!(app.sync_states().unwrap()[&id], SyncState::Synced);
    }
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

/// The plan text of route `id` in the database of `dir`, before anyone signed in.
fn unowned_plan(dir: &Path, id: Uuid) -> String {
    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.set_scope(core_storage::Scope::Unowned);
    storage.route_plan(id).unwrap()
}

#[test]
fn same_route_on_both_before_the_first_sync() {
    same_route_before_the_first_sync("route-same", false);
    same_route_before_the_first_sync("route-same-differ", true);
}

#[test]
fn takeover_from_the_desktop_with_an_account_goes_up() {
    let world = World::new("route-takeover");
    let id = save_new(&world.b, &TWO, "Vom Desktop");
    core_app::testing::take_sync_asked(&world.a);
    take_over(&world.a, &world.b, &world.dir.join("share"), id);
    assert!(core_app::testing::take_sync_asked(&world.a));
    let report = world.round(&world.a);
    assert_eq!(report.pushed, 1);
    assert_eq!(report.uploaded, 1);
    let item = world.server_item(id).unwrap();
    assert_eq!(item.kind, KIND_ROUTE);
    assert!(plan_ref(&world, id).present);
}

#[test]
fn store_ignores_who_is_signed_in() {
    let world = World::new("route-who");
    let code = world
        .server
        .accounts()
        .unwrap()
        .add_user("kim", "Kim", now_ms())
        .unwrap();
    world.b.lock().unwrap();
    let way = SignIn::Invite {
        code,
        password: PASSWORD.into(),
    };
    let kim = world.b.sign_in(way, "Base", true).unwrap().user_id;
    let id = save_new(&world.a, &TWO, "Alex' Runde");
    let text = plan_text(&world.a_storage(), id).unwrap();
    world.round(&world.a);

    // Kim is signed in on Base; the round is alex's.
    let report = world.round(&world.b);
    assert_eq!((report.taken, report.downloaded), (1, 1));
    assert_eq!(world.b.saved_routes().unwrap(), vec![]);
    let kims = World::storage(&world.b_dir, kim).list_routes().unwrap();
    assert_eq!(kims, vec![]);
    assert_eq!(plan_text(&world.b_storage(), id), Some(text));
    world.b.lock().unwrap();
    world.b.unlock(world.user, PASSWORD).unwrap();
    assert_eq!(world.b.saved_routes().unwrap()[0].id, id);
}

#[test]
fn removing_the_account_counts_and_takes_the_routes() {
    let world = World::new("route-remove");
    let sent = save_new(&world.a, &TWO, "Gesendet");
    world.round(&world.a);
    let unsent = save_new(&world.a, &THREE, "Nicht gesendet");
    assert_eq!(world.a.account_unsynced().unwrap().routes, 1);

    world.a.remove_account_from_device().unwrap();
    assert_eq!(world.a.saved_routes().unwrap(), vec![]);
    let conn = rusqlite::Connection::open(world.a_dir().join("app.sqlite")).unwrap();
    for table in ["routes", "sync_files"] {
        let column = if table == "routes" { "id" } else { "item_id" };
        let left: i64 = conn
            .query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE {column} IN (?1, ?2)"),
                rusqlite::params![sent, unsent],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(left, 0, "{table}");
    }
}

// --- the sync level ---------------------------------------------------------

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Imported</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// The account `user` in the database of `dir` as a version that did not
/// synchronise routes left it: level 1, its first round over, its cursor at
/// `cursor`.
fn as_before_routes(dir: &Path, user: Uuid, cursor: i64) {
    let mut storage = World::storage(dir, user);
    let mut row = storage.account(user).unwrap().unwrap();
    row.sync_level = 1;
    row.cursor = cursor;
    row.last_sync_at.get_or_insert(now_ms());
    storage.save_account(&row).unwrap();
}

fn old_deletion(name: &str, a_first: bool) {
    let unsigned = Unsigned::new(name);
    let id = save_new(&unsigned.b, &TWO, "Runde");
    take_over(&unsigned.a, &unsigned.b, &unsigned.dir.join("share"), id);
    let world = unsigned.sign_in();
    as_before_routes(&world.a_dir(), world.user, 0);
    as_before_routes(&world.b_dir, world.user, 0);
    // Deleted while routes were not synchronised yet.
    world.a.delete_route(id).unwrap();

    let order = match a_first {
        true => [&world.a, &world.b, &world.a, &world.b],
        false => [&world.b, &world.a, &world.b, &world.a],
    };
    for app in order {
        world.round(app);
    }
    assert_eq!(name_in(&world.b, id).as_deref(), Some("Runde"), "{name}");
    assert_eq!(name_in(&world.a, id).as_deref(), Some("Runde"), "{name}");
    assert!(plan_text(&world.a_storage(), id).is_some(), "{name}");
    assert!(!world.server_item(id).unwrap().deleted, "{name}");
}

#[test]
fn old_deletion_does_not_reach_the_other_device() {
    old_deletion("route-old-deletion-a", true);
    old_deletion("route-old-deletion-b", false);
}

/// `b` saved two routes after `a`, at level 1, had read past them; `a` has
/// a tour at the server.
fn learns_later(name: &str) -> (World, [Uuid; 2]) {
    let world = World::new(name);
    world.a.import_gpx(GPX, None).unwrap();
    world.round(&world.a);
    world.round(&world.b);
    let routes = [
        save_new(&world.b, &TWO, "Erste"),
        save_new(&world.b, &THREE, "Zweite"),
    ];
    world.round(&world.b);
    let last = world.server_items().iter().map(|i| i.seq).max().unwrap();
    as_before_routes(&world.a_dir(), world.user, last);
    (world, routes)
}

#[test]
fn a_device_that_learns_routes_later_gets_them() {
    let (world, routes) = learns_later("route-learns-later");
    let report = world.round(&world.a);

    let mut listed: Vec<Uuid> = world
        .a
        .saved_routes()
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    listed.sort_unstable();
    let mut wanted = routes.to_vec();
    wanted.sort_unstable();
    assert_eq!(listed, wanted);
    let account = world.a_storage().account(world.user).unwrap().unwrap();
    assert_eq!(account.sync_level, 6);
    // Fetched anew, but nothing of the tour of `a` went up or came again.
    assert_eq!((report.pushed, report.uploaded), (0, 0), "{report:?}");
    assert_eq!(report.downloaded, 2, "{report:?}");
}

#[test]
fn raising_the_level_happens_once() {
    let (world, _) = learns_later("route-level-once");
    let start = world.server.log_lines().len();
    world.round(&world.a);
    let from_start = |start| {
        let requests = world.requests_since(start);
        requests
            .iter()
            .filter(|l| l.contains("GET /api/v1/sync/changes?since=0 "))
            .count()
    };
    assert_eq!(from_start(start), 1);
    let cursor = world
        .a_storage()
        .account(world.user)
        .unwrap()
        .unwrap()
        .cursor;
    assert!(cursor > 0);

    let start = world.server.log_lines().len();
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(from_start(start), 0);
    let account = world.a_storage().account(world.user).unwrap().unwrap();
    assert_eq!((account.cursor, account.sync_level), (cursor, 6));
}

// --- the route loaded in the planner ----------------------------------------

/// The plan of route `id` as stored in `storage`.
fn stored_plan(storage: &Storage, id: Uuid) -> RoutePlan {
    serde_json::from_str(&plan_text(storage, id).unwrap()).unwrap()
}

#[test]
fn unedited_loaded_route_follows() {
    let world = World::new("route-follows");
    let id = synced_route(&world);
    world.a.saved_route(id).unwrap();
    replan(&world.b, id, &THREE);
    world.round(&world.b);
    world.round(&world.a);

    let planned = world.a.planned_route().unwrap();
    assert_eq!(planned.request, request(&THREE));
    assert_eq!(planned, stored_plan(&world.a_storage(), id));
    assert_eq!(world.a.loaded_route(), Some(id));
}

/// Route `id`, loaded in `a`, gets the plan through `THREE` from `b`, and
/// `a`'s round follows it; the app of `a` has not read the planned route yet.
fn followed_unseen(name: &str) -> (World, Uuid) {
    let world = World::new(name);
    let id = synced_route(&world);
    world.a.saved_route(id).unwrap();
    replan(&world.b, id, &THREE);
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(world.a.loaded_route(), Some(id));
    (world, id)
}

#[test]
fn a_request_from_a_screen_that_has_not_seen_the_follow_detaches() {
    let (world, id) = followed_unseen("route-follow-unseen");
    // The screen still shows `TWO`; the user adds a point to it.
    world.a.plan_route(&request(&FOUR)).unwrap();

    assert_eq!(world.a.loaded_route(), None);
    let copy = world.a.save_planned_route("x", &request(&FOUR));
    let copy = copy.unwrap().id;
    assert_ne!(copy, id);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&THREE));
    assert_eq!(
        stored_plan(&world.a_storage(), copy).request,
        request(&FOUR)
    );
}

#[test]
fn clearing_from_a_screen_that_has_not_seen_the_follow_detaches() {
    let (world, id) = followed_unseen("route-follow-unseen-clear");
    world.a.clear_planned_route();

    assert_eq!(world.a.loaded_route(), None);
    world.a.plan_route(&request(&FOUR)).unwrap();
    let copy = world.a.save_planned_route("x", &request(&FOUR));
    let copy = copy.unwrap().id;
    assert_ne!(copy, id);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&THREE));
}

#[test]
fn reading_the_planned_route_acknowledges_the_follow() {
    let (world, id) = followed_unseen("route-follow-read");
    assert_eq!(world.a.planned_route().unwrap().request, request(&THREE));
    world.a.plan_route(&request(&FOUR)).unwrap();

    assert_eq!(world.a.loaded_route(), Some(id));
    let saved = world.a.save_planned_route("x", &request(&FOUR)).unwrap();
    assert_eq!(saved.id, id);
    assert_eq!(world.a.saved_routes().unwrap().len(), 1);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&FOUR));
}

#[test]
fn a_save_after_an_unseen_follow_keeps_the_mark() {
    let (world, id) = followed_unseen("route-follow-save");
    let name = name_in(&world.a, id).unwrap();
    let rev = world.a_storage().route_sync(id).unwrap().unwrap().rev;

    // The screen still shows `TWO`: nothing is written.
    let old = world.a.save_planned_route(&name, &request(&TWO));
    assert!(matches!(old, Err(AppError::PlanNotShown)), "{old:?}");
    let old = world.a.save_planned_route_as_new(&name, &request(&TWO));
    assert!(matches!(old, Err(AppError::PlanNotShown)), "{old:?}");
    assert_eq!(world.a.saved_routes().unwrap().len(), 1);
    assert_eq!(world.a.loaded_route(), Some(id));
    assert_eq!(world.a_storage().route_sync(id).unwrap().unwrap().rev, rev);

    // A screen with the synced plan saves it unchanged.
    let saved = world.a.save_planned_route(&name, &request(&THREE)).unwrap();
    assert_eq!(saved.id, id);
    assert_eq!(world.a.saved_routes().unwrap().len(), 1);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&THREE));

    // The save did not acknowledge the follow: a change from the screen
    // that has not seen it still lets the route go.
    world.a.plan_route(&request(&FOUR)).unwrap();
    assert_eq!(world.a.loaded_route(), None);
    let copy = world.a.save_planned_route("x", &request(&FOUR)).unwrap().id;
    assert_ne!(copy, id);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&THREE));
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(stored_plan(&world.b_storage(), id).request, request(&THREE));
}

#[test]
fn two_follows_without_a_read_still_detach_a_request() {
    let (world, id) = followed_unseen("route-follow-twice");
    replan(&world.b, id, &TWO);
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(world.a.loaded_route(), Some(id));
    world.a.plan_route(&request(&FOUR)).unwrap();

    assert_eq!(world.a.loaded_route(), None);
    let copy = world.a.save_planned_route("x", &request(&FOUR)).unwrap();
    assert_ne!(copy.id, id);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&TWO));
}

#[test]
fn edited_loaded_route_is_detached() {
    let world = World::new("route-edited");
    let id = synced_route(&world);
    world.a.saved_route(id).unwrap();
    world.a.plan_route(&request(&THREE)).unwrap();
    replan(&world.b, id, &FOUR);
    world.round(&world.b);
    world.round(&world.a);

    assert_eq!(world.a.planned_route().unwrap().request, request(&THREE));
    assert_eq!(world.a.loaded_route(), None);
    let copy = world.a.save_planned_route("x", &request(&THREE));
    let copy = copy.unwrap().id;
    assert_ne!(copy, id);
    assert_eq!(world.a.saved_routes().unwrap().len(), 2);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&FOUR));
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(stored_plan(&world.b_storage(), id).request, request(&FOUR));
    assert_eq!(
        stored_plan(&world.b_storage(), copy).request,
        request(&THREE)
    );
}

#[test]
fn guided_route_is_detached() {
    let world = World::new("route-guided");
    let id = synced_route(&world);
    world.a.saved_route(id).unwrap();
    let status = world.a.start_guidance().unwrap();
    replan(&world.b, id, &THREE);
    world.round(&world.b);
    world.round(&world.a);

    assert_eq!(world.a.planned_route().unwrap().request, request(&TWO));
    assert_eq!(world.a.guidance_status(), Some(status));
    assert_eq!(world.a.loaded_route(), None);
    assert_eq!(stored_plan(&world.a_storage(), id).request, request(&THREE));
}

#[test]
fn loaded_route_deleted_elsewhere() {
    let world = World::new("route-loaded-deleted");
    let id = synced_route(&world);
    world.a.saved_route(id).unwrap();
    world.b.delete_route(id).unwrap();
    world.round(&world.b);
    world.round(&world.a);

    assert_eq!(world.a.saved_routes().unwrap(), vec![]);
    assert_eq!(world.a.loaded_route(), None);
    assert_eq!(world.a.planned_route().unwrap().request, request(&TWO));
}

#[test]
fn rename_elsewhere_leaves_the_planner_alone() {
    let world = World::new("route-renamed-loaded");
    let id = synced_route(&world);
    world.a.saved_route(id).unwrap();
    world.b.rename_route(id, "Anderer Name").unwrap();
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(name_in(&world.a, id).as_deref(), Some("Anderer Name"));
    assert_eq!(world.a.loaded_route(), Some(id));
    assert_eq!(world.a.planned_route().unwrap().request, request(&TWO));

    // Also while the planner holds a change not saved yet.
    world.a.plan_route(&request(&THREE)).unwrap();
    world.b.rename_route(id, "Noch ein Name").unwrap();
    world.round(&world.b);
    world.round(&world.a);
    assert_eq!(name_in(&world.a, id).as_deref(), Some("Noch ein Name"));
    assert_eq!(world.a.loaded_route(), Some(id));
    assert_eq!(world.a.planned_route().unwrap().request, request(&THREE));
}

#[test]
fn planner_of_another_account_is_left_alone() {
    let world = World::new("route-planner-other");
    let id = synced_route(&world);
    world.b.saved_route(id).unwrap();
    let code = world
        .server
        .accounts()
        .unwrap()
        .add_user("kim", "Kim", now_ms())
        .unwrap();
    world.b.lock().unwrap();
    let way = SignIn::Invite {
        code,
        password: PASSWORD.into(),
    };
    world.b.sign_in(way, "Base", true).unwrap();
    replan(&world.a, id, &THREE);
    world.round(&world.a);

    // Kim is signed in on Base; the round is alex's.
    world.round(&world.b);
    assert_eq!(stored_plan(&world.b_storage(), id).request, request(&THREE));
    assert_eq!(world.b.planned_route().unwrap().request, request(&TWO));
    assert_eq!(world.b.loaded_route(), Some(id));
}
