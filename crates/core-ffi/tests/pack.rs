//! Gear, packing modules and packing lists over the FFI.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use outdoor_core::{
    CoreApp, CoreError, CoreListener, GuidanceInfo, LatLon, LegInput, PackGearInput, PackListInfo,
    PackModuleInput, PackModuleItem, RecordingInfo, plan_add_waypoint, plan_empty,
};

/// Counts what the core tells about gear, modules and lists.
#[derive(Default)]
struct PackWatch(AtomicU32);

impl CoreListener for PackWatch {
    fn on_error(&self, _message: String) {}
    fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
    fn on_recording(&self, _status: RecordingInfo) {}
    fn on_guidance(&self, _status: Option<GuidanceInfo>) {}
    fn on_sync(&self, _status: outdoor_core::SyncInfo) {}
    fn on_tours_changed(&self, _tracks: Vec<String>) {}
    fn on_routes_changed(&self, _routes: Vec<String>) {}
    fn on_pack_changed(&self) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
    fn on_messages_changed(&self) {}
    fn on_live(&self, _status: Option<outdoor_core::LiveInfo>, _ended: String) {}
    fn on_live_positions(&self) {}
    fn on_body_changed(&self) {}
}

fn base(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!("core-ffi-pack-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    base
}

fn open_with(data: &Path, listener: Arc<dyn CoreListener>) -> Arc<CoreApp> {
    fs::create_dir_all(data).unwrap();
    CoreApp::open(data.display().to_string(), listener).unwrap()
}

fn open(name: &str) -> Arc<CoreApp> {
    open_with(&base(name).join("data"), Arc::new(PackWatch::default()))
}

fn code(error: CoreError) -> String {
    error.code().to_owned()
}

fn gear(name: &str, category: &str, weight_g: Option<u32>, worn: bool) -> PackGearInput {
    PackGearInput {
        name: name.into(),
        category: category.into(),
        weight_g,
        worn,
    }
}

fn module(name: &str, sports: &[&str], items: Vec<PackModuleItem>) -> PackModuleInput {
    PackModuleInput {
        name: name.into(),
        sports: sports.iter().map(|s| (*s).to_owned()).collect(),
        duration: "any".into(),
        min_ele_m: None,
        manual_only: false,
        items,
    }
}

fn item(gear: &str, count: u32) -> PackModuleItem {
    PackModuleItem {
        gear: gear.into(),
        count,
    }
}

/// A saved route planned by hand, which brings no sport of its own.
fn saved_route(core: &CoreApp, name: &str) -> String {
    let leg = LegInput {
        profile: "manual".into(),
        options: Vec::new(),
    };
    let plan = [
        LatLon {
            lat: 47.572,
            lon: 11.543,
        },
        LatLon {
            lat: 47.578,
            lon: 11.55,
        },
    ]
    .into_iter()
    .fold(plan_empty(), |request, at| {
        plan_add_waypoint(request, at, leg.clone())
    });
    // A new route each time, not the one saved before.
    core.start_new_route();
    core.plan_route(plan.clone()).unwrap();
    core.save_route(name.into(), plan).unwrap().id
}

fn items_of(list: &PackListInfo) -> Vec<(String, u32, bool)> {
    list.groups
        .iter()
        .flat_map(|g| g.items.iter())
        .map(|i| (i.name.clone(), i.count, i.checked))
        .collect()
}

#[test]
fn gear_and_modules_cross_the_boundary() {
    let core = open("overview");
    let empty = core.pack_overview().unwrap();
    assert!(empty.gear.is_empty() && empty.modules.is_empty());

    let jacket = core
        .pack_add_gear(gear(" Jacke ", "clothing", Some(450), true))
        .unwrap();
    let lamp = core
        .pack_add_gear(gear("Stirnlampe", "tech", None, false))
        .unwrap();
    let stove = core
        .pack_add_gear(gear("Kocher", "overnight", Some(300), false))
        .unwrap();
    let hut = core
        .pack_add_module(PackModuleInput {
            duration: "multi_day".into(),
            min_ele_m: Some(1500),
            ..module(
                "Hütte",
                &["hike", "ski_tour"],
                vec![item(&jacket, 1), item(&lamp, 1), item(&stove, 2)],
            )
        })
        .unwrap();

    let overview = core.pack_overview().unwrap();
    let names: Vec<&str> = overview.gear.iter().map(|g| g.name.as_str()).collect();
    // By category, then by name.
    assert_eq!(names, ["Jacke", "Stirnlampe", "Kocher"]);
    let first = &overview.gear[0];
    assert_eq!(first.id, jacket);
    assert_eq!(first.category, "clothing");
    assert_eq!(first.weight_g, Some(450));
    assert!(first.worn);
    assert_eq!(first.modules, 1);
    assert_eq!(overview.modules.len(), 1);
    let m = &overview.modules[0];
    assert_eq!(m.id, hut);
    assert_eq!(m.name, "Hütte");
    assert_eq!(m.sports, ["hike", "ski_tour"]);
    assert_eq!(m.duration, "multi_day");
    assert_eq!(m.min_ele_m, Some(1500));
    assert!(!m.manual_only);
    assert_eq!(m.items.len(), 3);
    assert_eq!(m.items[2].gear, stove);
    assert_eq!(m.items[2].count, 2);
    assert_eq!(m.weight.total_g, 450 + 600);
    assert_eq!(m.weight.pack_g, 600);
    assert_eq!(m.weight.missing, ["Stirnlampe"]);
    assert_eq!(m.weight.gear_count, 3);

    core.pack_update_gear(lamp.clone(), gear("Stirnlampe", "tech", Some(80), false))
        .unwrap();
    core.pack_update_module(
        hut.clone(),
        PackModuleInput {
            manual_only: true,
            ..module("Hütte", &["hike"], vec![item(&lamp, 1)])
        },
    )
    .unwrap();
    let overview = core.pack_overview().unwrap();
    assert_eq!(overview.gear[1].weight_g, Some(80));
    let m = &overview.modules[0];
    // Manual only drops the conditions.
    assert!(m.manual_only);
    assert!(m.sports.is_empty());
    assert_eq!(m.duration, "any");
    assert_eq!(m.weight.total_g, 80);
    assert_eq!(overview.gear[0].modules, 0);

    core.pack_delete_gear(jacket).unwrap();
    core.pack_delete_module(hut).unwrap();
    let overview = core.pack_overview().unwrap();
    assert_eq!(overview.gear.len(), 2);
    assert!(overview.modules.is_empty());
}

#[test]
fn a_list_crosses_the_boundary_with_every_step() {
    let core = open("steps");
    let route = saved_route(&core, "Runde");
    let boots = core
        .pack_add_gear(gear("Schuhe", "shoes", Some(900), true))
        .unwrap();
    let tent = core
        .pack_add_gear(gear("Zelt", "overnight", None, false))
        .unwrap();
    let map = core
        .pack_add_gear(gear("Karte", "tools", Some(50), false))
        .unwrap();
    core.pack_add_module(module("Wandern", &["hike"], vec![item(&boots, 1)]))
        .unwrap();
    let camping = core
        .pack_add_module(PackModuleInput {
            manual_only: true,
            ..module("Zelten", &[], vec![item(&tent, 1)])
        })
        .unwrap();

    let list = core.pack_list(route.clone()).unwrap();
    assert_eq!(list.route_id, route);
    assert_eq!(list.route_name, "Runde");
    assert!(!list.exists);
    assert!(list.has_modules);
    assert_eq!(list.length, "day");
    assert_eq!(list.sports.len(), 6);
    assert!(list.sports.iter().all(|s| !s.on && !s.from_route));
    assert_eq!(list.total, 0);

    let list = core
        .pack_set_length(route.clone(), "multi_day_tent".into())
        .unwrap();
    assert!(list.exists);
    assert_eq!(list.length, "multi_day_tent");

    let list = core
        .pack_set_sport(route.clone(), "hike".into(), true)
        .unwrap();
    let hike = list.sports.iter().find(|s| s.sport == "hike").unwrap();
    assert!(hike.on && !hike.from_route);
    assert_eq!(items_of(&list), [("Schuhe".to_owned(), 1, false)]);
    assert_eq!(list.groups[0].category, "shoes");
    assert_eq!(list.groups[0].items[0].sources, ["Wandern"]);

    let list = core
        .pack_set_module(route.clone(), camping.clone(), true)
        .unwrap();
    let state = list.modules.iter().find(|m| m.id == camping).unwrap();
    assert_eq!(state.name, "Zelten");
    assert!(state.on && !state.automatic && state.manual_only);
    assert_eq!(list.total, 2);
    assert_eq!(list.weight.missing, ["Zelt"]);
    assert_eq!(list.weight.total_g, 900);
    assert_eq!(list.weight.pack_g, 0);

    let list = core
        .pack_set_checked(route.clone(), boots.clone(), true)
        .unwrap();
    assert_eq!((list.packed, list.total), (1, 2));

    let list = core.pack_reset_checks(route.clone()).unwrap();
    assert_eq!(list.packed, 0);

    let list = core.pack_remove_item(route.clone(), tent.clone()).unwrap();
    assert_eq!(list.removed.len(), 1);
    assert_eq!(list.removed[0].id, tent);
    assert_eq!(list.removed[0].name, "Zelt");
    assert_eq!(list.total, 1);

    let list = core.pack_restore_item(route.clone(), tent.clone()).unwrap();
    assert!(list.removed.is_empty());
    assert_eq!(list.total, 2);

    let list = core.pack_add_item(route.clone(), map.clone(), 2).unwrap();
    let added = list
        .groups
        .iter()
        .flat_map(|g| g.items.iter())
        .find(|i| i.id == map)
        .unwrap();
    assert!(added.by_hand);
    assert_eq!(added.count, 2);
    assert!(added.sources.is_empty());
    assert_eq!(list.total, 3);

    // Opening again shows what the steps left.
    assert_eq!(core.pack_list(route.clone()).unwrap(), list);

    let list = core.pack_delete_list(route.clone()).unwrap();
    assert!(!list.exists);
    assert_eq!(list.length, "day");
    assert_eq!(list.total, 0);
}

#[test]
fn lists_are_summarised() {
    let core = open("summaries");
    assert!(core.pack_lists().unwrap().is_empty());
    let berg = saved_route(&core, "Berg");
    let au = saved_route(&core, "Au");
    let boots = core
        .pack_add_gear(gear("Schuhe", "shoes", Some(900), true))
        .unwrap();
    core.pack_add_item(berg.clone(), boots.clone(), 1).unwrap();
    core.pack_set_checked(berg.clone(), boots, true).unwrap();
    core.pack_set_length(au.clone(), "multi_day".into())
        .unwrap();

    let lists = core.pack_lists().unwrap();
    assert_eq!(lists.len(), 2);
    assert_eq!(lists[0].route_id, au);
    assert_eq!(lists[0].route_name, "Au");
    assert_eq!((lists[0].packed, lists[0].total), (0, 0));
    assert_eq!(lists[1].route_id, berg);
    assert_eq!(lists[1].route_name, "Berg");
    assert_eq!((lists[1].packed, lists[1].total), (1, 1));
}

#[test]
fn input_errors_keep_their_codes() {
    let core = open("inputs");
    assert_eq!(
        code(
            core.pack_add_gear(gear("  ", "tech", None, false))
                .unwrap_err()
        ),
        "pack_name_empty"
    );
    assert_eq!(
        code(
            core.pack_add_gear(gear("Zelt", "overnight", Some(0), false))
                .unwrap_err()
        ),
        "pack_weight"
    );
    let lamp = core
        .pack_add_gear(gear("Lampe", "tech", None, false))
        .unwrap();
    assert_eq!(
        code(
            core.pack_add_module(module("Nacht", &[], vec![item(&lamp, 100)]))
                .unwrap_err()
        ),
        "pack_count"
    );
    let route = saved_route(&core, "Runde");
    assert_eq!(
        code(core.pack_add_item(route.clone(), lamp, 0).unwrap_err()),
        "pack_count"
    );
    assert_eq!(
        code(
            core.pack_set_checked(route, "no id".into(), true)
                .unwrap_err()
        ),
        "gear_id"
    );
    assert_eq!(
        code(core.pack_delete_module("no id".into()).unwrap_err()),
        "module_id"
    );
}

#[test]
fn unknown_words_are_refused() {
    let core = open("words");
    assert_eq!(
        code(
            core.pack_add_gear(gear("Zelt", "tent", None, false))
                .unwrap_err()
        ),
        "pack_unknown_value"
    );
    assert_eq!(
        code(
            core.pack_add_module(module("Rad", &["bike"], Vec::new()))
                .unwrap_err()
        ),
        "pack_unknown_value"
    );
    assert_eq!(
        code(
            core.pack_add_module(PackModuleInput {
                duration: "week".into(),
                ..module("Woche", &[], Vec::new())
            })
            .unwrap_err()
        ),
        "pack_unknown_value"
    );
    let route = saved_route(&core, "Runde");
    assert_eq!(
        code(
            core.pack_set_length(route.clone(), "Day".into())
                .unwrap_err()
        ),
        "pack_unknown_value"
    );
    assert_eq!(
        code(
            core.pack_set_sport(route.clone(), "fly".into(), true)
                .unwrap_err()
        ),
        "pack_unknown_value"
    );
    let overview = core.pack_overview().unwrap();
    assert!(overview.gear.is_empty() && overview.modules.is_empty());
    assert!(core.pack_lists().unwrap().is_empty());
    assert!(!core.pack_list(route).unwrap().exists);
}

#[test]
fn an_unknown_route_is_not_found() {
    let core = open("unknown");
    let unknown = uuid::Uuid::now_v7().to_string();
    assert_eq!(
        code(core.pack_list(unknown.clone()).unwrap_err()),
        "not_found"
    );
    assert_eq!(
        code(core.pack_reset_checks(unknown.clone()).unwrap_err()),
        "not_found"
    );
    assert_eq!(
        code(
            core.pack_update_gear(unknown, gear("Zelt", "overnight", None, false))
                .unwrap_err()
        ),
        "not_found"
    );
    assert_eq!(
        code(core.pack_list("no id".into()).unwrap_err()),
        "route_id"
    );
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = std::time::Instant::now();
    while !done() {
        assert!(
            start.elapsed() < std::time::Duration::from_secs(20),
            "waited in vain for: {what}"
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
}

fn test_server(dir: &Path) -> zerogrid_server::testing::RunningServer {
    zerogrid_server::testing::spawn(zerogrid_server::Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.join("data")),
        public_url: None,
        apple: None,
        calls: None,
    })
    .unwrap()
}

const PASSWORD: &str = "correct horse";

#[test]
fn the_listener_hears_of_synced_pack_entries() {
    let dir = base("sync");
    let server = test_server(&dir.join("server"));
    let phone = open_with(&dir.join("phone"), Arc::new(PackWatch::default()));
    let watch = Arc::new(PackWatch::default());
    let tablet = open_with(&dir.join("tablet"), watch.clone());
    for core in [&phone, &tablet] {
        core.set_server_source(server.url.clone()).unwrap();
    }
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let invite = server
        .accounts()
        .unwrap()
        .add_user("alex", "Alex", i64::try_from(now.as_millis()).unwrap())
        .unwrap();
    phone
        .account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
        .unwrap();
    tablet
        .account_sign_in("alex".into(), PASSWORD.into(), "Tablet".into(), false)
        .unwrap();

    let route = saved_route(&phone, "Runde");
    let lamp = phone
        .pack_add_gear(gear("Lampe", "tech", Some(80), false))
        .unwrap();
    phone.pack_add_item(route, lamp.clone(), 1).unwrap();
    let unsynced = phone.account_unsynced().unwrap();
    assert_eq!((unsynced.gear, unsynced.lists), (1, 1));
    phone.sync_resume(true);
    phone.sync_now();
    wait_until("the phone sent everything", || {
        let unsynced = phone.account_unsynced().unwrap();
        unsynced.gear == 0 && unsynced.lists == 0 && unsynced.routes == 0
    });

    assert_eq!(watch.0.load(Ordering::SeqCst), 0);
    tablet.sync_resume(true);
    tablet.sync_now();
    wait_until("the tablet heard of the gear", || {
        watch.0.load(Ordering::SeqCst) > 0
    });
    let overview = tablet.pack_overview().unwrap();
    assert_eq!(overview.gear.len(), 1);
    assert_eq!(overview.gear[0].id, lamp);
    let _ = fs::remove_dir_all(&dir);
}
