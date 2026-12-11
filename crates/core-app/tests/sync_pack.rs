//! Gear, packing modules and packing lists in the store of a sync round: a
//! Trail (`a`) and a Base (`b`) of the same user in throw-away folders, a
//! real test server, rounds run by hand. Routes are planned with the profile
//! `manual`, which needs no routing data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::time::Duration;

use common::position;
use common::sync::{PASSWORD, WIFI, World, now_ms, quiet};
use core_app::{App, LegSpec, PackListView, PlanRequest};
use core_pack::{Category, Conditions, GearInput, ModuleInput, ModuleItem};
use core_routing::{Profile, RouteOptions};
use core_storage::{StorageError, SyncKind, Unsynced, pack_list_id};
use core_sync::content::{GearData, PackListData, PackModuleData};
use core_sync::items::{Item, KIND_GEAR, KIND_PACK_LIST, KIND_PACK_MODULE, PushOutcome};
use core_sync::store::MAX_FILE_BYTES;
use serde_json::json;
use uuid::Uuid;

const TWO: [(f64, f64); 2] = [(10.0, 32.0), (50.0, 32.0)];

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
fn save_route(app: &App, name: &str) -> Uuid {
    app.start_new_route();
    app.plan_route(&request(&TWO)).unwrap();
    app.save_planned_route_as_new(name, &request(&TWO))
        .unwrap()
        .id
}

fn add_gear(app: &App, name: &str, category: Category, weight_g: u32) -> Uuid {
    app.add_gear(GearInput {
        name: name.into(),
        category,
        weight_g: Some(weight_g),
        worn: false,
    })
    .unwrap()
}

fn module_input(name: &str, items: &[Uuid]) -> ModuleInput {
    ModuleInput {
        name: name.into(),
        conditions: Conditions::default(),
        items: items
            .iter()
            .map(|&gear| ModuleItem { gear, count: 1 })
            .collect(),
    }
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

/// Rounds of `a` and `b` in turn, `a` first.
fn rounds(world: &World, times: usize) {
    for _ in 0..times {
        world.round(&world.a);
        world.round(&world.b);
    }
}

/// A clock tick, so that the next change is later than the last one.
fn later() {
    std::thread::sleep(Duration::from_millis(5));
}

/// Pushes `item` to the server as another device would.
fn push(world: &World, item: Item) {
    let outcomes = world.client().push(&[item]).unwrap();
    assert!(
        matches!(outcomes[..], [PushOutcome::Accepted { .. }]),
        "{outcomes:?}"
    );
}

fn assert_nothing_unsynced(app: &App) {
    assert_eq!(app.account_unsynced().unwrap(), Unsynced::default());
}

/// What `a` made: two pieces of gear in a module, a third, a route, and its
/// list with a check, a struck piece and one taken along by hand.
struct Made {
    jacket: Uuid,
    tent: Uuid,
    lamp: Uuid,
    module: Uuid,
    route: Uuid,
}

fn make(app: &App) -> Made {
    let jacket = add_gear(app, "Regenjacke", Category::Clothing, 310);
    let tent = add_gear(app, "Zelt", Category::Overnight, 1200);
    let module = app
        .add_module(module_input("Regen", &[jacket, tent]))
        .unwrap();
    let route = save_route(app, "Runde");
    app.set_pack_checked(route, jacket, true).unwrap();
    app.remove_pack_item(route, tent).unwrap();
    let lamp = add_gear(app, "Stirnlampe", Category::Tech, 80);
    app.add_pack_item(route, lamp, 1).unwrap();
    Made {
        jacket,
        tent,
        lamp,
        module,
        route,
    }
}

/// `make` in `a`, synchronised to `b`.
fn made_on_both(world: &World) -> Made {
    let made = make(&world.a);
    world.round(&world.a);
    world.round(&world.b);
    made
}

fn assert_same(world: &World, route: Uuid) {
    assert_eq!(
        world.a.pack_overview().unwrap(),
        world.b.pack_overview().unwrap()
    );
    assert_eq!(
        world.a.pack_list(route).unwrap(),
        world.b.pack_list(route).unwrap()
    );
}

#[test]
fn gear_modules_and_lists_reach_the_other_device() {
    let world = World::new("pack-arrive");
    let made = made_on_both(&world);

    let overview = world.b.pack_overview().unwrap();
    assert_eq!(overview.gear.len(), 3);
    assert_eq!(overview.modules.len(), 1);
    assert_same(&world, made.route);
    let view = world.b.pack_list(made.route).unwrap();
    assert!(view.exists);
    assert_eq!(items(&view), [(made.jacket, true), (made.lamp, false)]);
    assert_eq!(
        view.list.removed.iter().map(|r| r.id).collect::<Vec<_>>(),
        [made.tent]
    );
    assert_nothing_unsynced(&world.a);
    assert_nothing_unsynced(&world.b);
    for id in [made.jacket, made.module, pack_list_id(made.route)] {
        assert!(world.server_item(id).is_some());
    }
    // `a` takes back what it sent once, then nothing moves any more.
    assert_eq!(world.round(&world.a).pushed, 0);
    assert_eq!(world.round(&world.a), quiet());
    assert_eq!(world.round(&world.b), quiet());
}

#[test]
fn changes_and_deletions_travel() {
    let world = World::new("pack-changes");
    let made = made_on_both(&world);

    let mut jacket = world.b.pack_overview().unwrap().gear[0].gear.fields.clone();
    jacket.weight_g = Some(420);
    world.b.update_gear(made.jacket, jacket).unwrap();
    world.a.delete_module(made.module).unwrap();
    world.round(&world.b);
    rounds(&world, 1);

    assert_same(&world, made.route);
    let overview = world.a.pack_overview().unwrap();
    assert!(overview.modules.is_empty());
    let jacket = overview.gear.iter().find(|g| g.gear.id == made.jacket);
    assert_eq!(jacket.unwrap().gear.fields.weight_g, Some(420));
    // The list skips the deleted module and what only it brought.
    let view = world.a.pack_list(made.route).unwrap();
    assert!(view.list.modules.iter().all(|m| m.id != made.module));
    assert_eq!(items(&view), [(made.lamp, false)]);
    assert_nothing_unsynced(&world.a);
    assert_nothing_unsynced(&world.b);
}

#[test]
fn the_later_change_wins_whole() {
    let world = World::new("pack-later");
    let made = made_on_both(&world);

    world
        .a
        .update_module(made.module, module_input("Regen A", &[made.jacket]))
        .unwrap();
    later();
    world
        .b
        .update_module(made.module, module_input("Regen B", &[made.tent]))
        .unwrap();
    rounds(&world, 2);
    assert_same(&world, made.route);
    let module = &world.a.pack_overview().unwrap().modules[0].module;
    assert_eq!(module.fields, module_input("Regen B", &[made.tent]));

    // The same for the checks of a list: `b`'s list wins as a whole, the
    // check `a` made is gone too.
    world
        .a
        .set_pack_checked(made.route, made.lamp, true)
        .unwrap();
    later();
    world
        .b
        .set_pack_checked(made.route, made.jacket, false)
        .unwrap();
    rounds(&world, 2);
    assert_same(&world, made.route);
    let view = world.a.pack_list(made.route).unwrap();
    assert!(items(&view).iter().all(|(_, checked)| !checked), "{view:?}");
    assert_nothing_unsynced(&world.a);
    assert_nothing_unsynced(&world.b);
}

#[test]
fn both_devices_start_a_list_for_the_same_route() {
    let world = World::new("pack-same-list");
    let jacket = add_gear(&world.a, "Regenjacke", Category::Clothing, 310);
    let tent = add_gear(&world.a, "Zelt", Category::Overnight, 1200);
    world
        .a
        .add_module(module_input("Regen", &[jacket, tent]))
        .unwrap();
    let route = save_route(&world.a, "Runde");
    world.round(&world.a);
    world.round(&world.b);
    assert!(!world.b.pack_list(route).unwrap().exists);

    world.a.set_pack_checked(route, jacket, true).unwrap();
    later();
    world.b.set_pack_checked(route, tent, true).unwrap();
    rounds(&world, 2);

    assert_same(&world, route);
    let view = world.a.pack_list(route).unwrap();
    assert_eq!(items(&view), [(jacket, false), (tent, true)]);
    for storage in [world.a_storage(), world.b_storage()] {
        let backlog = storage.sync_backlog().unwrap();
        assert_eq!((backlog.entries, backlog.problems), (0, 0), "{backlog:?}");
    }
    let lists: Vec<Item> = world
        .server_items()
        .into_iter()
        .map(|i| i.item)
        .filter(|i| i.kind == KIND_PACK_LIST)
        .collect();
    assert_eq!(lists.len(), 1);
    assert_eq!(lists[0].id, pack_list_id(route));
}

#[test]
fn a_list_removed_before_it_was_sent_takes_the_other_devices_list() {
    let world = World::new("pack-removed-unsent");
    let jacket = add_gear(&world.a, "Regenjacke", Category::Clothing, 310);
    let tent = add_gear(&world.a, "Zelt", Category::Overnight, 1200);
    world
        .a
        .add_module(module_input("Regen", &[jacket, tent]))
        .unwrap();
    let route = save_route(&world.a, "Runde");
    world.round(&world.a);
    world.round(&world.b);

    // Both start the list without a round; `b` sends its list, `a` removes
    // its own before it was ever at the server.
    world.a.set_pack_checked(route, jacket, true).unwrap();
    world.b.set_pack_checked(route, tent, true).unwrap();
    world.round(&world.b);
    later();
    let view = world.a.delete_pack_list(route).unwrap();
    assert!(!view.exists);
    world.round(&world.a);

    assert_same(&world, route);
    let view = world.a.pack_list(route).unwrap();
    assert!(view.exists);
    assert_eq!(items(&view), [(jacket, false), (tent, true)]);
    for storage in [world.a_storage(), world.b_storage()] {
        let backlog = storage.sync_backlog().unwrap();
        assert_eq!((backlog.entries, backlog.problems), (0, 0), "{backlog:?}");
    }
    assert_nothing_unsynced(&world.a);
    assert_nothing_unsynced(&world.b);
    // Further rounds send nothing.
    for _ in 0..2 {
        assert_eq!(world.round(&world.a).pushed, 0);
        assert_eq!(world.round(&world.b).pushed, 0);
    }
    assert_same(&world, route);
}

#[test]
fn a_list_arrives_before_its_route() {
    let world = World::new("pack-list-first");
    let lamp = add_gear(&world.a, "Stirnlampe", Category::Tech, 80);
    let route = save_route(&world.a, "Runde");
    world.a.add_pack_item(route, lamp, 2).unwrap();
    world.round(&world.a);
    let list = pack_list_id(route);
    let route_item = world.server_item(route).unwrap();

    // A newer app wrote the route after the list, in a format this one
    // cannot read: `b` gets the list, not the route.
    let mut newer = route_item.clone();
    newer.format = 2;
    newer.updated_at_ms = now_ms();
    push(&world, newer);
    let changes = world.server_items();
    let seq = |id: Uuid| changes.iter().find(|i| i.item.id == id).unwrap().seq;
    assert!(seq(list) < seq(route));
    world.round(&world.b);
    let stored = world.b_storage().sync_pack_list(list).unwrap();
    assert_eq!(stored.route, route);
    assert!(!stored.deleted);
    assert_eq!(world.b_storage().pack_list(route).unwrap(), None);
    assert!(world.b.saved_routes().unwrap().is_empty());

    // The route as this version writes it, later still.
    later();
    let mut readable = route_item;
    readable.updated_at_ms = now_ms();
    push(&world, readable);
    world.round(&world.b);
    let view = world.b.pack_list(route).unwrap();
    assert!(view.exists);
    assert_eq!(items(&view), [(lamp, false)]);
    assert_eq!(view, world.a.pack_list(route).unwrap());
    assert_nothing_unsynced(&world.b);
}

#[test]
fn deleting_a_route_takes_its_list_everywhere() {
    let world = World::new("pack-route-deleted");
    let made = made_on_both(&world);
    let list = pack_list_id(made.route);

    // A check on `b` that has not gone up yet.
    world
        .b
        .set_pack_checked(made.route, made.lamp, true)
        .unwrap();
    later();
    world.a.delete_route(made.route).unwrap();
    rounds(&world, 2);

    for storage in [world.a_storage(), world.b_storage()] {
        assert!(storage.sync_pack_list(list).unwrap().deleted);
        assert_eq!(storage.pack_list(made.route).unwrap(), None);
        let backlog = storage.sync_backlog().unwrap();
        assert_eq!((backlog.entries, backlog.problems), (0, 0), "{backlog:?}");
    }
    assert!(world.server_item(list).unwrap().deleted);
    assert!(world.server_item(made.route).unwrap().deleted);
    for app in [&world.a, &world.b] {
        assert_eq!(world.round(app).pushed, 0);
        assert_nothing_unsynced(app);
    }
}

#[test]
fn what_existed_before_level_four_goes_up_once() {
    let world = World::new("pack-level-four");
    world.round(&world.b);
    world.round(&world.a);
    // `b` had gear while it synchronised as a version without packing kinds.
    let kept = add_gear(&world.b, "Regenjacke", Category::Clothing, 310);
    let gone = add_gear(&world.b, "Alte Jacke", Category::Clothing, 500);
    let module = world.b.add_module(module_input("Regen", &[kept])).unwrap();
    world.b.delete_gear(gone).unwrap();
    as_level_three(&world.b_dir, world.user, None);

    let report = world.round(&world.b);
    assert_eq!(report.pushed, 2, "{report:?}");
    let account = world.b_storage().account(world.user).unwrap().unwrap();
    assert_eq!(account.sync_level, 4);
    assert!(world.server_item(kept).is_some());
    assert!(world.server_item(module).is_some());
    assert_eq!(world.server_item(gone), None);
    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());
    assert_nothing_unsynced(&world.b);

    // `a`, as an older version, read past them; this one fetches them.
    let last = world.server_items().iter().map(|i| i.seq).max().unwrap();
    as_level_three(&world.a_dir(), world.user, Some(last));
    let report = world.round(&world.a);
    assert_eq!((report.taken, report.pushed), (2, 0), "{report:?}");
    let overview = world.a.pack_overview().unwrap();
    let gear: Vec<Uuid> = overview.gear.iter().map(|g| g.gear.id).collect();
    assert_eq!(gear, [kept]);
    assert_eq!(overview.modules.len(), 1);
    assert_eq!(world.round(&world.a), quiet());
}

/// The account `user` in the database of `dir` as a version that did not
/// synchronise packing kinds left it: level 3, its cursor at `cursor` if given.
fn as_level_three(dir: &Path, user: Uuid, cursor: Option<i64>) {
    let mut storage = World::storage(dir, user);
    let mut row = storage.account(user).unwrap().unwrap();
    row.sync_level = 3;
    if let Some(cursor) = cursor {
        row.cursor = cursor;
    }
    storage.save_account(&row).unwrap();
}

#[test]
fn accounts_stay_apart() {
    let world = World::new("pack-accounts");
    let made = make(&world.b);
    let code = world
        .server
        .accounts()
        .unwrap()
        .add_user("kim", "Kim", now_ms())
        .unwrap();
    world.b.lock().unwrap();
    let way = core_app::SignIn::Invite {
        code,
        password: PASSWORD.into(),
    };
    let kim = world.b.sign_in(way, "Base", true).unwrap().user_id;

    let overview = world.b.pack_overview().unwrap();
    assert!(overview.gear.is_empty() && overview.modules.is_empty());
    let kims = add_gear(&world.b, "Kims Jacke", Category::Clothing, 300);
    let report = core_app::testing::sync_round(&world.b, kim, WIFI, MAX_FILE_BYTES).unwrap();
    assert_eq!(report.pushed, 1, "{report:?}");

    // Alex's round, with kim signed in, sends alex's entries only.
    let report = world.round(&world.b);
    assert_eq!(report.pushed, 6, "{report:?}");
    assert_eq!(world.server_item(kims), None);
    assert!(world.server_item(pack_list_id(made.route)).is_some());

    world.b.lock().unwrap();
    world.b.unlock(world.user, PASSWORD).unwrap();
    let overview = world.b.pack_overview().unwrap();
    assert_eq!(overview.gear.len(), 3);
    assert!(overview.gear.iter().all(|g| g.gear.id != kims));
    assert!(world.b.pack_list(made.route).unwrap().exists);
}

/// An entry of `kind` made by hand for the server.
fn by_hand(
    kind: &str,
    id: Uuid,
    parent: Option<Uuid>,
    format: u32,
    data: serde_json::Value,
) -> Item {
    Item {
        kind: kind.into(),
        id,
        parent,
        updated_at_ms: now_ms(),
        deleted: false,
        format,
        data,
        files: Vec::new(),
    }
}

#[test]
fn unreadable_server_entries_are_left_alone() {
    let world = World::new("pack-unreadable");
    let made = made_on_both(&world);
    let before = (
        world.b.pack_overview().unwrap(),
        world.b.pack_list(made.route).unwrap(),
    );
    let gear = |category: &str| {
        serde_json::to_value(GearData {
            name: "Neu".into(),
            category: category.into(),
            weight_g: Some(100),
            worn: false,
            created_at_ms: now_ms(),
        })
        .unwrap()
    };
    let newer_gear = Uuid::now_v7();
    push(
        &world,
        by_hand(KIND_GEAR, newer_gear, None, 2, gear("clothing")),
    );
    let odd_gear = Uuid::now_v7();
    push(
        &world,
        by_hand(KIND_GEAR, odd_gear, None, 1, gear("jetpack")),
    );
    // The known module with a count this version refuses.
    let module = PackModuleData {
        name: "Regen".into(),
        created_at_ms: now_ms(),
        module: json!({
            "format": 1,
            "conditions": {},
            "items": [{ "gear": made.jacket, "count": 0 }],
        }),
    };
    let module = serde_json::to_value(module).unwrap();
    push(
        &world,
        by_hand(KIND_PACK_MODULE, made.module, None, 1, module),
    );
    // A list under an id that is not its route's.
    let list = PackListData {
        created_at_ms: now_ms(),
        list: json!({ "format": 1, "checked": [made.lamp] }),
    };
    let wrong_list = Uuid::now_v7();
    let list = serde_json::to_value(list).unwrap();
    push(
        &world,
        by_hand(KIND_PACK_LIST, wrong_list, Some(made.route), 1, list),
    );

    let report = world.round(&world.b);
    assert_eq!((report.taken, report.pushed), (0, 0), "{report:?}");
    let storage = world.b_storage();
    for id in [newer_gear, odd_gear] {
        assert!(matches!(
            storage.sync_gear(id),
            Err(StorageError::NotFound(_))
        ));
    }
    assert!(matches!(
        storage.sync_pack_list(wrong_list),
        Err(StorageError::NotFound(_))
    ));
    assert_eq!(
        (
            world.b.pack_overview().unwrap(),
            world.b.pack_list(made.route).unwrap()
        ),
        before
    );
    assert_eq!(world.round(&world.b), quiet());
    assert_eq!(world.b_storage().sync_backlog().unwrap().entries, 0);
}

#[test]
fn a_changed_module_the_server_holds_unreadable_counts_as_synchronised() {
    let world = World::new("pack-unreadable-changed");
    let made = made_on_both(&world);
    world
        .b
        .update_module(made.module, module_input("Hier", &[made.jacket]))
        .unwrap();
    let at = world
        .b_storage()
        .sync_mark(SyncKind::PackModule, made.module)
        .unwrap()
        .unwrap()
        .updated_at_ms;
    // A newer app wrote the module later, in a format this one cannot read.
    let mut newer = world.server_item(made.module).unwrap();
    newer.format = 2;
    newer.updated_at_ms = at + 1;
    push(&world, newer);

    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());
    let module = &world.b.pack_overview().unwrap().modules[0].module;
    assert_eq!(module.fields.name, "Hier");
    assert_eq!(world.server_item(made.module).unwrap().format, 2);
    assert_nothing_unsynced(&world.b);
}
