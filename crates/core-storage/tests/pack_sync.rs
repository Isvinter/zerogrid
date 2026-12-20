//! What the synchronisation of gear, packing modules and packing lists reads
//! and writes: changed entries, the server's state taken over without
//! counting as a change, a route's list deleted with it and raising the level
//! of an account to 4.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::HashSet;
use std::path::PathBuf;

use core_storage::{
    AccountRow, GearFields, PutSynced, Scope, Storage, StorageError, SyncGear, SyncKind,
    SyncPackList, SyncPackModule, SyncRoute, pack_list_id,
};
use rusqlite::OptionalExtension;
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// A storage in a throw-away folder that sees the entries of `alex`, and its file.
fn file_db(name: &str) -> (Storage, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-pack-sync-{}-{name}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    db.set_scope(Scope::Owner(alex()));
    (db, path)
}

fn remove(path: PathBuf) {
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// `rev`, `server_rev` and `deleted_at` of row `id` of `table`, read past the storage.
fn row(path: &PathBuf, table: &str, id: Uuid) -> Option<(i64, i64, Option<i64>)> {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.query_row(
        &format!("SELECT rev, server_rev, deleted_at FROM {table} WHERE id = ?1"),
        [id],
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )
    .optional()
    .unwrap()
}

/// Runs `sql` with `id` as `?1` past the storage.
fn execute(path: &PathBuf, sql: &str, id: Uuid) {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.execute(sql, [id]).unwrap();
}

fn changed(db: &Storage) -> Vec<(SyncKind, Uuid)> {
    db.sync_changed(100, &HashSet::new()).unwrap()
}

fn jacket() -> GearFields<'static> {
    GearFields {
        name: "Regenjacke",
        category: "clothing",
        weight_g: Some(310),
        worn: true,
    }
}

fn route(db: &mut Storage, now: i64) -> Uuid {
    db.save_route("Runde", "hike", 1000.0, None, "{\"v\":1}", now)
        .unwrap()
}

/// Takes the entry as synchronised at its present `rev`.
fn accept(db: &mut Storage, kind: SyncKind, id: Uuid) {
    let rev = db.sync_mark(kind, id).unwrap().unwrap().rev;
    db.set_synced(kind, id, rev).unwrap();
}

fn account(user: Uuid, level: u32) -> AccountRow {
    AccountRow {
        user_id: user,
        login: "alex".into(),
        display: "Alex".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(0xd1),
        token: None,
        verifier: None,
        cursor: 40,
        added_at: 1,
        last_login_at: None,
        last_sync_at: None,
        sync_level: level,
    }
}

fn server_gear(id: Uuid, name: &str, updated: i64, deleted: bool) -> SyncGear {
    SyncGear {
        id,
        name: name.into(),
        category: "shelter".into(),
        weight_g: Some(1200),
        worn: false,
        created_at_ms: 500,
        updated_at_ms: updated,
        deleted,
    }
}

fn server_module(id: Uuid, data: &str, updated: i64, deleted: bool) -> SyncPackModule {
    SyncPackModule {
        id,
        name: "Regen".into(),
        data_json: data.into(),
        created_at_ms: 500,
        updated_at_ms: updated,
        deleted,
    }
}

fn server_list(route: Uuid, data: &str, updated: i64, deleted: bool) -> SyncPackList {
    SyncPackList {
        id: pack_list_id(route),
        route,
        data_json: data.into(),
        created_at_ms: 500,
        updated_at_ms: updated,
        deleted,
    }
}

fn server_route(id: Uuid, updated: i64, deleted: bool) -> SyncRoute {
    SyncRoute {
        id,
        name: "Runde".into(),
        profile: "hike".into(),
        distance_m: 1000.0,
        ascent_m: None,
        created_at_ms: 500,
        updated_at_ms: updated,
        deleted,
        has_plan: false,
        taken_from: None,
    }
}

#[test]
fn marks_and_changed_cover_the_three_kinds() {
    let (mut db, path) = file_db("marks");
    let route = route(&mut db, 1_000);
    let gear = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let list = pack_list_id(route);

    // The list goes once its route is at the server.
    assert_eq!(
        changed(&db),
        [
            (SyncKind::Route, route),
            (SyncKind::Gear, gear),
            (SyncKind::PackModule, module),
        ]
    );
    accept(&mut db, SyncKind::Route, route);
    assert_eq!(
        changed(&db),
        [
            (SyncKind::Gear, gear),
            (SyncKind::PackModule, module),
            (SyncKind::PackList, list),
        ]
    );
    let mark = db.sync_mark(SyncKind::PackList, list).unwrap().unwrap();
    assert_eq!((mark.rev, mark.synced_rev, mark.deleted), (1, 0, false));
    assert_eq!(mark.updated_at_ms, 1_000);

    for (kind, id) in [
        (SyncKind::Route, route),
        (SyncKind::Gear, gear),
        (SyncKind::PackModule, module),
        (SyncKind::PackList, list),
    ] {
        accept(&mut db, kind, id);
    }
    assert!(changed(&db).is_empty());
    assert_eq!(row(&path, "gear", gear), Some((1, 1, None)));

    // Entries of no account are never synchronised.
    let mut unowned = Storage::open_in_memory().unwrap();
    let route = unowned
        .save_route("Runde", "hike", 1.0, None, "{}", 1_000)
        .unwrap();
    let gear = unowned.save_gear(&jacket(), 1_000).unwrap();
    unowned.save_module("Regen", "{}", 1_000).unwrap();
    unowned.put_pack_list(route, "{}", 1_000).unwrap();
    assert!(changed(&unowned).is_empty());
    assert_eq!(unowned.sync_mark(SyncKind::Gear, gear).unwrap(), None);
    remove(path);
}

#[test]
fn a_list_waits_for_a_live_route() {
    let (mut db, path) = file_db("waits");
    let route = route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, route);
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let list = pack_list_id(route);
    assert_eq!(changed(&db), [(SyncKind::PackList, list)]);
    assert_eq!(db.unsynced(None).unwrap().lists, 1);

    // A live list of a deleted route (left by an older version) is not sent.
    execute(
        &path,
        "UPDATE routes SET deleted_at = 2000 WHERE id = ?1",
        route,
    );
    assert!(changed(&db).is_empty());
    assert_eq!(db.unsynced(None).unwrap().lists, 0);

    // A deleted list the server had goes up.
    execute(
        &path,
        "UPDATE routes SET deleted_at = NULL WHERE id = ?1",
        route,
    );
    accept(&mut db, SyncKind::PackList, list);
    db.delete_route(route, 3_000).unwrap();
    assert_eq!(
        changed(&db),
        [(SyncKind::Route, route), (SyncKind::PackList, list)]
    );

    // One the server never had does not, and is not counted.
    let other = self::route(&mut db, 4_000);
    db.put_pack_list(other, "{}", 4_000).unwrap();
    db.delete_route(other, 5_000).unwrap();
    let (rev, server_rev, deleted) = row(&path, "pack_lists", pack_list_id(other)).unwrap();
    assert_eq!((rev, server_rev, deleted.is_some()), (2, 0, true));
    assert!(!changed(&db).contains(&(SyncKind::PackList, pack_list_id(other))));
    assert_eq!(db.unsynced(None).unwrap().lists, 0);
    remove(path);
}

#[test]
fn a_list_waits_until_its_route_is_at_the_server() {
    let (mut db, path) = file_db("route-at-server");
    let route = route(&mut db, 1_000);
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let list = pack_list_id(route);

    // Its route is not at the server yet: the list is not sent, not counted
    // as to be sent, and still counted as not at the server.
    assert_eq!(changed(&db), [(SyncKind::Route, route)]);
    assert_eq!(db.sync_backlog().unwrap().entries, 1);
    assert_eq!(db.unsynced(None).unwrap().lists, 1);

    accept(&mut db, SyncKind::Route, route);
    assert_eq!(changed(&db), [(SyncKind::PackList, list)]);
    assert_eq!(db.sync_backlog().unwrap().entries, 1);
    assert_eq!(db.unsynced(None).unwrap().lists, 1);

    // A deletion of a list the server had goes up whatever its route.
    accept(&mut db, SyncKind::PackList, list);
    execute(
        &path,
        "UPDATE routes SET server_rev = 0 WHERE id = ?1",
        route,
    );
    db.delete_pack_list(route, 2_000).unwrap();
    assert_eq!(
        changed(&db),
        [(SyncKind::Route, route), (SyncKind::PackList, list)]
    );
    remove(path);
}

#[test]
fn server_state_is_taken_only_at_the_seen_rev() {
    let (mut db, path) = file_db("seen");

    // Gear.
    let id = Uuid::from_u128(0x61);
    let put = db
        .put_server_gear(&server_gear(id, "Zelt", 1_000, false), None)
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    assert_eq!(row(&path, "gear", id), Some((1, 1, None)));
    assert_eq!(
        db.sync_gear(id).unwrap(),
        server_gear(id, "Zelt", 1_000, false)
    );
    assert!(changed(&db).is_empty());
    let mut later = server_gear(id, "Tarp", 2_000, false);
    later.created_at_ms = 900;
    later.weight_g = None;
    later.worn = true;
    assert_eq!(
        db.put_server_gear(&later, Some(1)).unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "gear", id), Some((2, 2, None)));
    // The earlier time of creation stays.
    assert_eq!(
        db.sync_gear(id).unwrap(),
        SyncGear {
            created_at_ms: 500,
            ..later.clone()
        }
    );
    assert_eq!(db.list_gear().unwrap()[0].name, "Tarp");
    db.update_gear(id, &jacket(), 2_500).unwrap();
    assert_eq!(
        db.put_server_gear(&server_gear(id, "Zelt", 2_600, false), Some(2))
            .unwrap(),
        PutSynced::Changed
    );
    assert_eq!(db.sync_gear(id).unwrap().name, "Regenjacke");
    assert_eq!(row(&path, "gear", id), Some((3, 2, None)));
    assert_eq!(
        db.put_server_gear(&server_gear(id, "Zelt", 3_000, true), Some(3))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "gear", id), Some((4, 4, Some(3_000))));
    assert!(db.list_gear().unwrap().is_empty());
    assert_eq!(
        db.put_server_gear(&server_gear(id, "Zelt", 4_000, false), Some(4))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "gear", id), Some((5, 5, None)));
    assert_eq!(db.list_gear().unwrap().len(), 1);

    // Modules.
    let id = Uuid::from_u128(0x62);
    let put = db
        .put_server_module_case(id, r#"{"a":1}"#, 1_000, false, None)
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    assert_eq!(row(&path, "pack_modules", id), Some((1, 1, None)));
    assert_eq!(
        db.sync_pack_module(id).unwrap(),
        server_module(id, r#"{"a":1}"#, 1_000, false)
    );
    assert_eq!(
        db.put_server_module_case(id, r#"{"a":2}"#, 2_000, false, Some(1))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_modules", id), Some((2, 2, None)));
    assert_eq!(db.list_modules().unwrap()[0].data_json, r#"{"a":2}"#);
    db.update_module(id, "Kälte", "{}", 2_500).unwrap();
    assert_eq!(
        db.put_server_module_case(id, r#"{"a":3}"#, 2_600, false, Some(2))
            .unwrap(),
        PutSynced::Changed
    );
    assert_eq!(db.sync_pack_module(id).unwrap().name, "Kälte");
    assert_eq!(
        db.put_server_module_case(id, "{}", 3_000, true, Some(3))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_modules", id), Some((4, 4, Some(3_000))));
    assert_eq!(
        db.put_server_module_case(id, "{}", 4_000, false, Some(4))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_modules", id), Some((5, 5, None)));

    // Lists.
    let route = route(&mut db, 1_000);
    let id = pack_list_id(route);
    assert_eq!(
        db.put_server_pack_list(&server_list(route, r#"{"x":1}"#, 1_000, false), None)
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_lists", id), Some((1, 1, None)));
    assert_eq!(
        db.sync_pack_list(id).unwrap(),
        server_list(route, r#"{"x":1}"#, 1_000, false)
    );
    assert_eq!(
        db.pack_list(route).unwrap().unwrap().data_json,
        r#"{"x":1}"#
    );
    assert_eq!(
        db.put_server_pack_list(&server_list(route, r#"{"x":2}"#, 2_000, false), Some(1))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_lists", id), Some((2, 2, None)));
    db.put_pack_list(route, r#"{"x":9}"#, 2_500).unwrap();
    assert_eq!(
        db.put_server_pack_list(&server_list(route, r#"{"x":3}"#, 2_600, false), Some(2))
            .unwrap(),
        PutSynced::Changed
    );
    assert_eq!(
        db.pack_list(route).unwrap().unwrap().data_json,
        r#"{"x":9}"#
    );
    assert_eq!(
        db.put_server_pack_list(&server_list(route, "{}", 3_000, true), Some(3))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_lists", id), Some((4, 4, Some(3_000))));
    assert_eq!(db.pack_list(route).unwrap(), None);
    assert_eq!(
        db.put_server_pack_list(&server_list(route, "{}", 4_000, false), Some(4))
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_lists", id), Some((5, 5, None)));
    assert!(db.pack_list(route).unwrap().is_some());

    // An entry unknown here, seen as present: changed.
    let unknown = Uuid::from_u128(0x63);
    assert_eq!(
        db.put_server_gear(&server_gear(unknown, "Zelt", 1_000, false), Some(1))
            .unwrap(),
        PutSynced::Changed
    );
    assert_eq!(row(&path, "gear", unknown), None);
    remove(path);
}

/// Shortens the module cases of the test above.
trait PutModule {
    fn put_server_module_case(
        &mut self,
        id: Uuid,
        data: &str,
        updated: i64,
        deleted: bool,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError>;
}

impl PutModule for Storage {
    fn put_server_module_case(
        &mut self,
        id: Uuid,
        data: &str,
        updated: i64,
        deleted: bool,
        seen: Option<i64>,
    ) -> Result<PutSynced, StorageError> {
        self.put_server_pack_module(&server_module(id, data, updated, deleted), seen)
    }
}

#[test]
fn a_list_is_stored_before_its_route() {
    let (mut db, path) = file_db("before");
    let route = Uuid::from_u128(0x71);
    let list = pack_list_id(route);
    assert_eq!(
        db.put_server_pack_list(&server_list(route, r#"{"x":1}"#, 1_000, false), None)
            .unwrap(),
        PutSynced::Done
    );
    assert_eq!(row(&path, "pack_lists", list), Some((1, 1, None)));
    assert_eq!(db.pack_list(route).unwrap(), None);
    assert!(db.sync_mark(SyncKind::PackList, list).unwrap().is_some());

    db.put_server_route(&server_route(route, 1_000, false), None)
        .unwrap();
    assert_eq!(
        db.pack_list(route).unwrap().unwrap().data_json,
        r#"{"x":1}"#
    );

    // Another list id under the same route is refused.
    let mut wrong = server_list(route, "{}", 1_000, false);
    wrong.id = Uuid::from_u128(0x72);
    let refused = db.put_server_pack_list(&wrong, None);
    assert!(
        matches!(refused, Err(StorageError::Invalid(_))),
        "{refused:?}"
    );
    assert_eq!(row(&path, "pack_lists", wrong.id), None);
    remove(path);
}

#[test]
fn another_owners_id_is_refused() {
    let (mut db, path) = file_db("foreign");
    db.set_scope(Scope::Owner(kim()));
    let gear = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    let route = route(&mut db, 1_000);
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let list = pack_list_id(route);

    db.set_scope(Scope::Owner(alex()));
    let refused = [
        db.put_server_gear(&server_gear(gear, "Zelt", 2_000, false), None),
        db.put_server_pack_module(&server_module(module, "{}", 2_000, false), None),
        db.put_server_pack_list(&server_list(route, "{}", 2_000, false), None),
    ];
    for result in refused {
        assert!(
            matches!(result, Err(StorageError::OtherOwner)),
            "{result:?}"
        );
    }
    assert_eq!(row(&path, "gear", gear), Some((1, 0, None)));
    assert_eq!(row(&path, "pack_modules", module), Some((1, 0, None)));
    assert_eq!(row(&path, "pack_lists", list), Some((1, 0, None)));
    for (kind, id) in [
        (SyncKind::Gear, gear),
        (SyncKind::PackModule, module),
        (SyncKind::PackList, list),
    ] {
        assert_eq!(db.sync_mark(kind, id).unwrap(), None);
    }
    assert!(matches!(db.sync_gear(gear), Err(StorageError::NotFound(_))));
    assert!(matches!(
        db.sync_pack_module(module),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        db.sync_pack_list(list),
        Err(StorageError::NotFound(_))
    ));

    // Without an account nothing is taken.
    db.set_scope(Scope::Unowned);
    let result = db.put_server_gear(&server_gear(Uuid::from_u128(0x64), "Zelt", 1, false), None);
    assert!(matches!(result, Err(StorageError::NoOwner)), "{result:?}");
    remove(path);
}

#[test]
fn a_route_deleted_by_the_server_deletes_its_list() {
    let (mut db, path) = file_db("route-deleted");
    let route = route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, route);
    db.put_pack_list(route, "{}", 1_500).unwrap();
    let list = pack_list_id(route);
    accept(&mut db, SyncKind::PackList, list);
    // A check not sent yet.
    db.put_pack_list(route, r#"{"x":1}"#, 1_600).unwrap();
    assert_eq!(row(&path, "pack_lists", list), Some((2, 1, None)));

    let put = db
        .put_server_route(&server_route(route, 2_000, true), Some(1))
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    let (rev, server_rev, deleted) = row(&path, "pack_lists", list).unwrap();
    assert_eq!((rev, server_rev), (3, 1));
    assert_eq!(deleted, Some(2_000));
    assert_eq!(changed(&db), [(SyncKind::PackList, list)]);

    // Revived, the route leaves its list deleted.
    let put = db
        .put_server_route(&server_route(route, 3_000, false), Some(2))
        .unwrap();
    assert_eq!(put, PutSynced::Revived);
    assert_eq!(row(&path, "pack_lists", list).unwrap().0, 3);
    assert_eq!(db.pack_list(route).unwrap(), None);

    // A list that came before its route, which arrives deleted.
    let late = Uuid::from_u128(0x73);
    db.put_server_pack_list(&server_list(late, "{}", 1_000, false), None)
        .unwrap();
    db.put_server_route(&server_route(late, 2_000, true), None)
        .unwrap();
    let (rev, server_rev, deleted) = row(&path, "pack_lists", pack_list_id(late)).unwrap();
    assert_eq!((rev, server_rev, deleted), (2, 1, Some(2_000)));

    // A route without a list.
    let other = self::route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, other);
    let put = db
        .put_server_route(&server_route(other, 2_000, true), Some(1))
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    remove(path);
}

#[test]
fn a_list_taken_for_a_route_deleted_here_goes_with_it() {
    let (mut db, path) = file_db("route-deleted-here");
    let route = route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, route);
    db.delete_route(route, 2_000).unwrap();
    accept(&mut db, SyncKind::Route, route);
    let list = pack_list_id(route);

    // New here: written and deleted in one, a change of this device.
    let put = db
        .put_server_pack_list(&server_list(route, r#"{"x":1}"#, 1_500, false), None)
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    assert_eq!(row(&path, "pack_lists", list), Some((2, 1, Some(2_000))));
    assert_eq!(db.pack_list(route).unwrap(), None);
    assert_eq!(changed(&db), [(SyncKind::PackList, list)]);

    // Known here, at a time after the route's deletion.
    accept(&mut db, SyncKind::PackList, list);
    let put = db
        .put_server_pack_list(&server_list(route, r#"{"x":2}"#, 3_000, false), Some(2))
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    assert_eq!(row(&path, "pack_lists", list), Some((4, 3, Some(3_001))));
    assert_eq!(changed(&db), [(SyncKind::PackList, list)]);

    // A deletion is taken as it is.
    accept(&mut db, SyncKind::PackList, list);
    let put = db
        .put_server_pack_list(&server_list(route, "{}", 4_000, true), Some(4))
        .unwrap();
    assert_eq!(put, PutSynced::Done);
    assert_eq!(row(&path, "pack_lists", list), Some((5, 5, Some(4_000))));
    assert_eq!(changed(&db), []);

    // A live route keeps the list it takes.
    let live = self::route(&mut db, 1_000);
    db.put_server_pack_list(&server_list(live, "{}", 1_500, false), None)
        .unwrap();
    assert_eq!(
        row(&path, "pack_lists", pack_list_id(live)),
        Some((1, 1, None))
    );
    assert!(db.pack_list(live).unwrap().is_some());
    remove(path);
}

#[test]
fn level_four_forgets_unsent_deletions_and_sweeps_orphans() {
    let (mut db, path) = file_db("level-four");
    // Gear and a list of a deleted route without owner, from before the account.
    db.set_scope(Scope::Unowned);
    let unowned_gear = db.save_gear(&jacket(), 1_000).unwrap();
    db.delete_gear(unowned_gear, 2_000).unwrap();
    let unowned_route = self::route(&mut db, 1_000);
    db.put_pack_list(unowned_route, "{}", 1_000).unwrap();
    let unowned_list = pack_list_id(unowned_route);
    execute(
        &path,
        "UPDATE routes SET deleted_at = 3000 WHERE id = ?1",
        unowned_route,
    );
    db.save_account(&account(alex(), 3)).unwrap();
    db.set_scope(Scope::Owner(kim()));
    let theirs = db.save_gear(&jacket(), 1_000).unwrap();
    db.delete_gear(theirs, 2_000).unwrap();
    db.set_scope(Scope::Owner(alex()));
    let gone = db.save_gear(&jacket(), 1_000).unwrap();
    db.delete_gear(gone, 2_000).unwrap();
    let kept = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    db.delete_module(module, 2_000).unwrap();
    // A live list of a route deleted before lists went with their route.
    let route = route(&mut db, 1_000);
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let orphan = pack_list_id(route);
    execute(
        &path,
        "UPDATE routes SET deleted_at = 3000 WHERE id = ?1",
        route,
    );
    // A live list of a live route.
    let live_route = self::route(&mut db, 1_000);
    db.put_pack_list(live_route, "{}", 1_000).unwrap();
    let live = pack_list_id(live_route);
    // A list whose route is not on this device.
    let away = Uuid::from_u128(0x81);
    db.put_server_pack_list(&server_list(away, "{}", 1_000, false), None)
        .unwrap();
    execute(
        &path,
        "UPDATE pack_lists SET server_rev = 0 WHERE id = ?1",
        pack_list_id(away),
    );

    assert!(db.raise_sync_level(alex(), 4).unwrap());
    let account = db.account(alex()).unwrap().unwrap();
    assert_eq!((account.cursor, account.sync_level), (0, 4));
    assert_eq!(row(&path, "gear", gone), Some((2, 2, Some(2_000))));
    assert_eq!(row(&path, "gear", kept), Some((1, 0, None)));
    assert_eq!(
        row(&path, "pack_modules", module),
        Some((2, 2, Some(2_000)))
    );
    // Swept as a change, and as never sent forgotten.
    let (rev, server_rev, deleted) = row(&path, "pack_lists", orphan).unwrap();
    assert_eq!((rev, server_rev, deleted), (2, 2, Some(3_000)));
    assert_eq!(
        row(&path, "pack_lists", pack_list_id(away)),
        Some((1, 0, None))
    );
    assert_eq!(row(&path, "pack_lists", live), Some((1, 0, None)));
    // The live list goes once its route is at the server.
    assert_eq!(
        changed(&db),
        [(SyncKind::Route, live_route), (SyncKind::Gear, kept)]
    );
    accept(&mut db, SyncKind::Route, live_route);
    assert_eq!(
        changed(&db),
        [(SyncKind::Gear, kept), (SyncKind::PackList, live)]
    );

    let before: Vec<_> = [
        row(&path, "gear", gone),
        row(&path, "gear", kept),
        row(&path, "pack_lists", orphan),
        row(&path, "pack_lists", pack_list_id(away)),
    ]
    .into();
    assert!(!db.raise_sync_level(alex(), 4).unwrap());
    let after: Vec<_> = [
        row(&path, "gear", gone),
        row(&path, "gear", kept),
        row(&path, "pack_lists", orphan),
        row(&path, "pack_lists", pack_list_id(away)),
    ]
    .into();
    assert_eq!(before, after);

    // Another account's entries and those without owner were left alone.
    assert_eq!(row(&path, "gear", theirs), Some((2, 0, Some(2_000))));
    assert_eq!(row(&path, "gear", unowned_gear), Some((2, 0, Some(2_000))));
    assert_eq!(row(&path, "pack_lists", unowned_list), Some((1, 0, None)));
    remove(path);
}

#[test]
fn unsent_deletions_before_the_first_round_count_as_synced() {
    let (mut db, path) = file_db("first-round");
    let gear = db.save_gear(&jacket(), 1_000).unwrap();
    db.delete_gear(gear, 2_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    db.delete_module(module, 2_000).unwrap();
    let route = route(&mut db, 1_000);
    db.put_pack_list(route, "{}", 1_000).unwrap();
    db.delete_pack_list(route, 2_000).unwrap();
    db.mark_unsent_deletions_synced().unwrap();
    assert_eq!(row(&path, "gear", gear), Some((2, 2, Some(2_000))));
    assert_eq!(
        row(&path, "pack_modules", module),
        Some((2, 2, Some(2_000)))
    );
    assert_eq!(
        row(&path, "pack_lists", pack_list_id(route)),
        Some((2, 2, Some(2_000)))
    );
    remove(path);
}

#[test]
fn entries_from_the_future_are_restamped() {
    let (mut db, path) = file_db("future");
    let day = 86_400_000;
    let gear = db.save_gear(&jacket(), 10 * day).unwrap();
    let module = db.save_module("Regen", "{}", 10 * day).unwrap();
    db.delete_module(module, 10 * day + 1).unwrap();
    let route = route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, route);
    db.put_pack_list(route, "{}", 10 * day).unwrap();
    let synced = db.save_gear(&jacket(), 10 * day).unwrap();
    accept(&mut db, SyncKind::Gear, synced);

    assert_eq!(db.restamp_future(1_000).unwrap(), 3);
    assert_eq!(row(&path, "gear", gear), Some((2, 0, None)));
    assert_eq!(db.sync_gear(gear).unwrap().updated_at_ms, 1_000);
    assert_eq!(
        row(&path, "pack_modules", module),
        Some((3, 0, Some(1_000)))
    );
    assert_eq!(
        db.sync_pack_list(pack_list_id(route))
            .unwrap()
            .updated_at_ms,
        1_000
    );
    assert_eq!(row(&path, "gear", synced), Some((1, 1, None)));
    remove(path);
}

#[test]
fn unsynced_counts_changed_entries_only() {
    let (mut db, path) = file_db("unsynced");
    let route = route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, route);
    let gear = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let list = pack_list_id(route);
    let unsynced = db.unsynced(None).unwrap();
    assert_eq!((unsynced.gear, unsynced.modules, unsynced.lists), (1, 1, 1));

    accept(&mut db, SyncKind::Gear, gear);
    accept(&mut db, SyncKind::PackModule, module);
    accept(&mut db, SyncKind::PackList, list);
    let unsynced = db.unsynced(None).unwrap();
    assert_eq!((unsynced.gear, unsynced.modules, unsynced.lists), (0, 0, 0));

    db.update_gear(gear, &jacket(), 2_000).unwrap();
    db.update_module(module, "Kälte", "{}", 2_000).unwrap();
    db.put_pack_list(route, r#"{"x":1}"#, 2_000).unwrap();
    let unsynced = db.unsynced(None).unwrap();
    assert_eq!((unsynced.gear, unsynced.modules, unsynced.lists), (1, 1, 1));
    assert_eq!(db.sync_backlog().unwrap().entries, 3);
    remove(path);
}

#[test]
fn problems_of_the_three_kinds_are_stored_and_counted() {
    let (mut db, path) = file_db("problems");
    let route = route(&mut db, 1_000);
    accept(&mut db, SyncKind::Route, route);
    let gear = db.save_gear(&jacket(), 1_000).unwrap();
    let module = db.save_module("Regen", "{}", 1_000).unwrap();
    db.put_pack_list(route, "{}", 1_000).unwrap();
    let list = pack_list_id(route);

    for id in [gear, module, list] {
        db.set_sync_problem(id, 1, "invalid").unwrap();
    }
    assert!(changed(&db).is_empty());
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.entries, backlog.problems), (0, 3));

    db.update_gear(gear, &jacket(), 2_000).unwrap();
    db.update_module(module, "Kälte", "{}", 2_000).unwrap();
    db.put_pack_list(route, r#"{"x":1}"#, 2_000).unwrap();
    assert_eq!(
        changed(&db),
        [
            (SyncKind::Gear, gear),
            (SyncKind::PackModule, module),
            (SyncKind::PackList, list),
        ]
    );
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.entries, backlog.problems), (3, 0));

    // Not for another account.
    db.set_scope(Scope::Owner(kim()));
    let refused = db.set_sync_problem(gear, 2, "invalid");
    assert!(
        matches!(refused, Err(StorageError::NotFound(_))),
        "{refused:?}"
    );
    remove(path);
}
