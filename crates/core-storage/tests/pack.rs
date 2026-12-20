//! Gear and packing modules: stored per owner, changes count up `rev`,
//! deletes leave a tombstone.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_storage::{GearFields, OwnedCounts, Scope, Storage, StorageError, Unsynced, pack_list_id};
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

fn temp_db(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("core-storage-pack-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.join("test.sqlite")
}

fn jacket() -> GearFields<'static> {
    GearFields {
        name: "Regenjacke",
        category: "clothing",
        weight_g: Some(310),
        worn: true,
    }
}

fn not_found<T: std::fmt::Debug>(result: Result<T, StorageError>, id: Uuid) {
    assert!(
        matches!(result, Err(StorageError::NotFound(found)) if found == id),
        "{result:?}"
    );
}

#[test]
fn schema_version_is_17() {
    let db = Storage::open_in_memory().unwrap();
    assert_eq!(db.schema_version().unwrap(), 17);
    assert_eq!(Storage::CURRENT_SCHEMA_VERSION, 17);
}

#[test]
fn new_database_has_no_gear_and_no_modules() {
    let db = Storage::open_in_memory().unwrap();
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());
}

#[test]
fn gear_round_trips() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db.save_gear(&jacket(), 1_000).unwrap();
    let second = db
        .save_gear(
            &GearFields {
                name: "Stirnlampe",
                category: "electronics",
                weight_g: None,
                worn: false,
            },
            1_000,
        )
        .unwrap();

    let gear = db.list_gear().unwrap();
    assert_eq!(gear.len(), 2);
    let row = &gear[0];
    assert_eq!(row.id, id);
    assert_eq!(row.name, "Regenjacke");
    assert_eq!(row.category, "clothing");
    assert_eq!(row.weight_g, Some(310));
    assert!(row.worn);
    assert_eq!(row.updated_at_ms, 1_000);
    assert_eq!(row.rev, 1);
    // In the order they were made.
    assert_eq!(gear[1].id, second);
    assert_eq!(gear[1].weight_g, None);
    assert!(!gear[1].worn);
}

#[test]
fn update_gear_raises_rev_and_time() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db.save_gear(&jacket(), 1_000).unwrap();
    let lighter = GearFields {
        name: "Leichte Regenjacke",
        weight_g: Some(180),
        worn: false,
        ..jacket()
    };
    db.update_gear(id, &lighter, 2_000).unwrap();
    let row = &db.list_gear().unwrap()[0];
    assert_eq!(row.name, "Leichte Regenjacke");
    assert_eq!(row.weight_g, Some(180));
    assert!(!row.worn);
    assert_eq!(row.rev, 2);
    assert_eq!(row.updated_at_ms, 2_000);

    // At the same time, the change still comes after the one before.
    db.update_gear(id, &jacket(), 2_000).unwrap();
    let row = &db.list_gear().unwrap()[0];
    assert_eq!(row.rev, 3);
    assert!(row.updated_at_ms > 2_000);
}

#[test]
fn delete_gear_leaves_a_tombstone() {
    let path = temp_db("tombstone");
    let mut db = Storage::open(&path).unwrap();
    let id = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    db.delete_gear(id, 2_000).unwrap();
    db.delete_module(module, 2_000).unwrap();
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());

    let conn = rusqlite::Connection::open(&path).unwrap();
    for table in ["gear", "pack_modules"] {
        let (deleted_at, rev): (Option<i64>, i64) = conn
            .query_row(&format!("SELECT deleted_at, rev FROM {table}"), [], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })
            .unwrap();
        assert_eq!(deleted_at, Some(2_000), "{table}");
        assert_eq!(rev, 2, "{table}");
    }

    not_found(db.delete_gear(id, 3_000), id);
    not_found(db.delete_module(module, 3_000), module);
    not_found(db.update_gear(id, &jacket(), 3_000), id);
    not_found(db.update_module(module, "Regen", "{}", 3_000), module);
    drop(conn);
    drop(db);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn update_and_delete_of_unknown_id_are_not_found() {
    let mut db = Storage::open_in_memory().unwrap();
    db.save_gear(&jacket(), 1_000).unwrap();
    db.save_module("Regen", "{}", 1_000).unwrap();
    let unknown = Uuid::now_v7();
    not_found(db.update_gear(unknown, &jacket(), 2_000), unknown);
    not_found(db.delete_gear(unknown, 2_000), unknown);
    not_found(db.update_module(unknown, "X", "{}", 2_000), unknown);
    not_found(db.delete_module(unknown, 2_000), unknown);
    assert_eq!(db.list_gear().unwrap()[0].rev, 1);
    assert_eq!(db.list_modules().unwrap()[0].rev, 1);
}

#[test]
fn gear_and_modules_are_per_owner() {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    let gear = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();

    db.set_scope(Scope::Owner(kim()));
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());
    not_found(db.update_gear(gear, &jacket(), 2_000), gear);
    not_found(db.delete_gear(gear, 2_000), gear);
    not_found(db.update_module(module, "X", "{}", 2_000), module);
    not_found(db.delete_module(module, 2_000), module);

    db.set_scope(Scope::Unowned);
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());

    db.set_scope(Scope::Nobody);
    assert!(db.list_gear().unwrap().is_empty());
    assert!(db.list_modules().unwrap().is_empty());
    let created = db.save_gear(&jacket(), 2_000);
    assert!(matches!(created, Err(StorageError::NoOwner)), "{created:?}");
    let created = db.save_module("X", "{}", 2_000);
    assert!(matches!(created, Err(StorageError::NoOwner)), "{created:?}");

    // Alex's entries are unchanged.
    db.set_scope(Scope::Owner(alex()));
    let rows = db.list_gear().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].id, rows[0].rev), (gear, 1));
    let rows = db.list_modules().unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].id, rows[0].rev), (module, 1));
}

#[test]
fn unsynced_counts_the_live_gear_and_modules_of_the_account() {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    db.save_gear(&jacket(), 1_000).unwrap();
    db.save_gear(&jacket(), 1_000).unwrap();
    let gone = db.save_gear(&jacket(), 1_000).unwrap();
    db.delete_gear(gone, 2_000).unwrap();
    db.save_module("Regen", "{}", 1_000).unwrap();
    let gone = db.save_module("Kälte", "{}", 1_000).unwrap();
    db.delete_module(gone, 2_000).unwrap();

    let expected = Unsynced {
        gear: 2,
        modules: 1,
        ..Unsynced::default()
    };
    assert_eq!(db.unsynced(None).unwrap(), expected);
    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(db.unsynced(None).unwrap(), Unsynced::default(), "{scope:?}");
    }
}

#[test]
fn unowned_counts_count_gear_and_modules() {
    let mut db = Storage::open_in_memory().unwrap();
    db.save_gear(&jacket(), 1_000).unwrap();
    let gone = db.save_gear(&jacket(), 1_000).unwrap();
    db.delete_gear(gone, 2_000).unwrap();
    db.save_module("Regen", "{}", 1_000).unwrap();
    db.save_module("Kälte", "{}", 1_000).unwrap();
    db.set_scope(Scope::Owner(kim()));
    db.save_gear(&jacket(), 1_000).unwrap();

    let expected = OwnedCounts {
        gear: 1,
        modules: 2,
        ..OwnedCounts::default()
    };
    assert_eq!(db.unowned_counts().unwrap(), expected);
    db.claim_unowned(alex()).unwrap();
    assert_eq!(db.unowned_counts().unwrap(), OwnedCounts::default());
}

#[test]
fn module_round_trips_and_keeps_json_as_given() {
    let mut db = Storage::open_in_memory().unwrap();
    let data = r#"{ "sports": ["hike"],  "gear": [ ] }"#;
    let id = db.save_module("Wandern Basis", data, 1_000).unwrap();
    let second = db.save_module("Regen", "{}", 1_000).unwrap();
    let modules = db.list_modules().unwrap();
    assert_eq!(modules.len(), 2);
    assert_eq!(modules[0].id, id);
    assert_eq!(modules[0].name, "Wandern Basis");
    assert_eq!(modules[0].data_json, data);
    assert_eq!(modules[0].updated_at_ms, 1_000);
    assert_eq!(modules[0].rev, 1);
    assert_eq!(modules[1].id, second);

    let changed = r#"{"sports":[],"gear":["x"]}"#;
    db.update_module(id, "Wandern", changed, 2_000).unwrap();
    let row = &db.list_modules().unwrap()[0];
    assert_eq!(row.name, "Wandern");
    assert_eq!(row.data_json, changed);
    assert_eq!(row.rev, 2);
    assert_eq!(row.updated_at_ms, 2_000);
}

fn route(db: &mut Storage) -> Uuid {
    db.save_route("Runde", "walking", 1_000.0, None, "{}", 1_000)
        .unwrap()
}

fn route_rev(path: &std::path::Path, id: Uuid) -> i64 {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.query_row("SELECT rev FROM routes WHERE id = ?1", [id], |row| {
        row.get(0)
    })
    .unwrap()
}

#[test]
fn pack_list_id_is_stable_and_differs_from_the_route() {
    let route = Uuid::from_u128(0x1234);
    let id = pack_list_id(route);
    assert_eq!(id, pack_list_id(route));
    assert_ne!(id, route);
    assert_eq!(id.get_version_num(), 5);
    assert_eq!(id.to_string(), "0dc834f6-bf08-53f9-9b1c-c82b0db60775");
}

#[test]
fn a_route_has_no_list_until_one_is_put() {
    let mut db = Storage::open_in_memory().unwrap();
    let route = route(&mut db);
    assert_eq!(db.pack_list(route).unwrap(), None);
}

#[test]
fn put_then_read_round_trips() {
    let mut db = Storage::open_in_memory().unwrap();
    let route = route(&mut db);
    db.put_pack_list(route, r#"{"a":1}"#, 2_000).unwrap();
    let row = db.pack_list(route).unwrap().unwrap();
    assert_eq!(row.id, pack_list_id(route));
    assert_eq!(row.route_id, route);
    assert_eq!(row.data_json, r#"{"a":1}"#);
    assert_eq!(row.updated_at_ms, 2_000);
    assert_eq!(row.rev, 1);
}

#[test]
fn second_put_raises_rev_and_keeps_the_id() {
    let mut db = Storage::open_in_memory().unwrap();
    let route = route(&mut db);
    db.put_pack_list(route, "{}", 2_000).unwrap();
    db.put_pack_list(route, r#"{"b":2}"#, 3_000).unwrap();
    let row = db.pack_list(route).unwrap().unwrap();
    assert_eq!(row.id, pack_list_id(route));
    assert_eq!(row.data_json, r#"{"b":2}"#);
    assert_eq!(row.updated_at_ms, 3_000);
    assert_eq!(row.rev, 2);
}

#[test]
fn put_for_an_unknown_or_deleted_route_is_not_found() {
    let mut db = Storage::open_in_memory().unwrap();
    let unknown = Uuid::from_u128(0x99);
    not_found(db.put_pack_list(unknown, "{}", 2_000), unknown);
    let route = route(&mut db);
    db.delete_route(route, 2_000).unwrap();
    not_found(db.put_pack_list(route, "{}", 3_000), route);
    assert_eq!(db.pack_list(route).unwrap(), None);
}

#[test]
fn delete_leaves_a_tombstone_and_put_revives_it_with_the_same_id() {
    let path = temp_db("list-tombstone");
    let mut db = Storage::open(&path).unwrap();
    let route = route(&mut db);
    db.put_pack_list(route, "{}", 2_000).unwrap();
    db.delete_pack_list(route, 3_000).unwrap();
    assert_eq!(db.pack_list(route).unwrap(), None);

    let conn = rusqlite::Connection::open(&path).unwrap();
    let (deleted_at, rev): (Option<i64>, i64) = conn
        .query_row("SELECT deleted_at, rev FROM pack_lists", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!((deleted_at, rev), (Some(3_000), 2));
    not_found(db.delete_pack_list(route, 4_000), pack_list_id(route));

    db.put_pack_list(route, r#"{"c":3}"#, 5_000).unwrap();
    let row = db.pack_list(route).unwrap().unwrap();
    assert_eq!(row.id, pack_list_id(route));
    assert_eq!(row.data_json, r#"{"c":3}"#);
    assert_eq!(row.rev, 3);
    let deleted_at: Option<i64> = conn
        .query_row("SELECT deleted_at FROM pack_lists", [], |row| row.get(0))
        .unwrap();
    assert_eq!(deleted_at, None);
    drop(conn);
    drop(db);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn deleting_the_route_deletes_its_list() {
    let path = temp_db("route-list");
    let mut db = Storage::open(&path).unwrap();
    let route = route(&mut db);
    db.put_pack_list(route, "{}", 2_000).unwrap();
    db.delete_route(route, 3_000).unwrap();
    assert_eq!(db.pack_list(route).unwrap(), None);

    let conn = rusqlite::Connection::open(&path).unwrap();
    let (deleted_at, rev): (Option<i64>, i64) = conn
        .query_row("SELECT deleted_at, rev FROM pack_lists", [], |row| {
            Ok((row.get(0)?, row.get(1)?))
        })
        .unwrap();
    assert_eq!((deleted_at, rev), (Some(3_000), 2));
    not_found(db.delete_route(route, 4_000), route);
    drop(conn);
    drop(db);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[test]
fn lists_are_per_owner() {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    let route = route(&mut db);
    db.put_pack_list(route, "{}", 2_000).unwrap();

    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.pack_list(route).unwrap(), None);
    not_found(db.put_pack_list(route, "{}", 3_000), route);
    not_found(db.delete_pack_list(route, 3_000), pack_list_id(route));

    db.set_scope(Scope::Unowned);
    assert_eq!(db.pack_list(route).unwrap(), None);
    not_found(db.put_pack_list(route, "{}", 3_000), route);

    db.set_scope(Scope::Nobody);
    assert_eq!(db.pack_list(route).unwrap(), None);
    not_found(db.put_pack_list(route, "{}", 3_000), route);

    db.set_scope(Scope::Owner(alex()));
    assert_eq!(db.pack_list(route).unwrap().unwrap().rev, 1);
}

#[test]
fn putting_a_list_does_not_touch_the_route() {
    let path = temp_db("list-route-rev");
    let mut db = Storage::open(&path).unwrap();
    let route = route(&mut db);
    let before = route_rev(&path, route);
    db.put_pack_list(route, "{}", 2_000).unwrap();
    db.put_pack_list(route, r#"{"a":1}"#, 3_000).unwrap();
    db.delete_pack_list(route, 4_000).unwrap();
    assert_eq!(route_rev(&path, route), before);
    drop(db);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
