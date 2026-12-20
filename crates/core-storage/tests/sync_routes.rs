//! What the synchronisation of routes reads and writes: changed routes, the
//! server's state taken over without counting as a change, the plan fetched
//! later, the state of each route and raising the level of an account.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_storage::{
    AccountRow, PutSynced, Scope, Storage, StorageError, SyncBacklog, SyncFile, SyncKind,
    SyncRoute, SyncState, SyncedRoute, TrackState, Unsynced,
};
use core_track::Activity;
use rusqlite::OptionalExtension;
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

/// An empty storage that sees the entries of `alex`.
fn db() -> Storage {
    let mut db = Storage::open_in_memory().unwrap();
    db.set_scope(Scope::Owner(alex()));
    db
}

/// A storage in a throw-away folder that sees the entries of `alex`, and its file.
fn file_db(name: &str) -> (Storage, PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "core-storage-sync-routes-{}-{name}",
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

/// One value of the route `id`, read past the storage; `None` without the route.
fn column(path: &PathBuf, id: Uuid, column: &str) -> Option<i64> {
    let conn = rusqlite::Connection::open(path).unwrap();
    conn.query_row(
        &format!("SELECT {column} FROM routes WHERE id = ?1"),
        [id],
        |row| row.get(0),
    )
    .optional()
    .unwrap()
    .flatten()
}

fn changed(db: &Storage) -> Vec<(SyncKind, Uuid)> {
    db.sync_changed(100, &HashSet::new()).unwrap()
}

fn mark(db: &Storage, id: Uuid) -> core_storage::SyncMark {
    db.sync_mark(SyncKind::Route, id).unwrap().unwrap()
}

fn save(db: &mut Storage, name: &str, now: i64) -> Uuid {
    db.save_route(name, "hike", 1000.0, Some(10.0), "{\"v\":1}", now)
        .unwrap()
}

/// Takes the route as synchronised at its present `rev`.
fn accept(db: &mut Storage, id: Uuid) {
    let rev = mark(db, id).rev;
    db.set_synced(SyncKind::Route, id, rev).unwrap();
}

/// A route as the server hands it over.
fn remote(id: Uuid, updated_at_ms: i64) -> SyncRoute {
    SyncRoute {
        id,
        name: "From the server".into(),
        profile: "bike".into(),
        distance_m: 1234.0,
        ascent_m: Some(56.0),
        created_at_ms: 1_000,
        updated_at_ms,
        deleted: false,
        has_plan: false,
        taken_from: None,
    }
}

fn desktop(name: &str) -> SyncedRoute<'_> {
    SyncedRoute {
        name,
        profile: "hike",
        distance_m: 2000.0,
        ascent_m: None,
        plan_json: "{\"desktop\":1}",
        source_rev: 4,
    }
}

fn plan_row(item: Uuid, held: bool, at_server: bool) -> SyncFile {
    SyncFile {
        item,
        role: "plan".into(),
        sha256: [7; 32],
        size: 100,
        held,
        at_server,
        wanted: 1,
        failed: false,
    }
}

fn listed(db: &Storage) -> Vec<Uuid> {
    db.list_routes().unwrap().iter().map(|r| r.id).collect()
}

fn sorted(mut ids: Vec<Uuid>) -> Vec<Uuid> {
    ids.sort();
    ids
}

#[test]
fn new_route_is_changed_until_accepted() {
    let mut db = db();
    let id = save(&mut db, "Route", 10);
    assert_eq!(changed(&db), [(SyncKind::Route, id)]);
    accept(&mut db, id);
    assert!(changed(&db).is_empty());
    db.rename_route(id, "Other", 20).unwrap();
    assert_eq!(changed(&db), [(SyncKind::Route, id)]);

    // Tracks come first, then routes.
    let track = db
        .create_track(Some("Tour"), Activity::Hike, TrackState::Finished, 30)
        .unwrap();
    assert_eq!(
        changed(&db),
        [(SyncKind::Track, track), (SyncKind::Route, id)]
    );
    let skip = HashSet::from([track]);
    assert_eq!(
        db.sync_changed(100, &skip).unwrap(),
        [(SyncKind::Route, id)]
    );
    assert_eq!(
        db.sync_changed(1, &HashSet::new()).unwrap(),
        [(SyncKind::Track, track)]
    );
}

#[test]
fn takeover_from_the_desktop_goes_to_the_server() {
    let mut db = db();
    let id = Uuid::now_v7();
    db.put_synced_route(id, &desktop("Desktop"), 1_000).unwrap();
    let sync = db.route_sync(id).unwrap().unwrap();
    assert_eq!(sync.synced_rev, sync.rev);
    assert_eq!(changed(&db), [(SyncKind::Route, id)]);

    // Taken over again after it was at the server: again a change.
    accept(&mut db, id);
    db.put_synced_route(id, &desktop("Again"), 2_000).unwrap();
    let sync = db.route_sync(id).unwrap().unwrap();
    assert_eq!(sync.synced_rev, sync.rev);
    assert_eq!(changed(&db), [(SyncKind::Route, id)]);
}

#[test]
fn taking_is_no_change() {
    let mut db = db();
    let id = Uuid::now_v7();
    let put = db.put_server_route(&remote(id, 5_000), None).unwrap();
    assert_eq!(put, PutSynced::Done);
    assert!(changed(&db).is_empty());
    let taken = mark(&db, id);
    assert_eq!((taken.rev, taken.synced_rev), (1, 1));
    assert!(listed(&db).is_empty());
    assert!(matches!(db.route_plan(id), Err(StorageError::NotFound(_))));
    let route = db.sync_route(id).unwrap();
    assert_eq!(
        route,
        SyncRoute {
            has_plan: false,
            ..remote(id, 5_000)
        }
    );
    assert_eq!(db.sync_route_plan(id).unwrap(), None);

    assert!(db.set_server_plan(id, "{\"server\":1}", 1).unwrap());
    assert_eq!(listed(&db), [id]);
    assert_eq!(db.route_plan(id).unwrap(), "{\"server\":1}");
    assert_eq!(
        db.sync_route_plan(id).unwrap().as_deref(),
        Some("{\"server\":1}")
    );
    assert!(db.sync_route(id).unwrap().has_plan);
    assert!(changed(&db).is_empty());
    assert_eq!(mark(&db, id), taken);

    // A known route takes the server's state at rev + 1, still synchronised.
    let newer = SyncRoute {
        name: "Renamed there".into(),
        ..remote(id, 6_000)
    };
    let put = db.put_server_route(&newer, Some(1)).unwrap();
    assert_eq!(put, PutSynced::Done);
    let after = mark(&db, id);
    assert_eq!(
        (after.rev, after.synced_rev, after.updated_at_ms),
        (2, 2, 6_000)
    );
    assert!(changed(&db).is_empty());
    assert_eq!(db.list_routes().unwrap()[0].name, "Renamed there");
    // The plan stays as it was.
    assert_eq!(db.route_plan(id).unwrap(), "{\"server\":1}");
    // The takeover from the desktop is not touched.
    let desktop = db.route_sync(id).unwrap().unwrap();
    assert_eq!((desktop.synced_rev, desktop.source_rev), (0, None));
}

#[test]
fn seen_must_match() {
    let mut db = db();
    let id = Uuid::now_v7();
    db.put_server_route(&remote(id, 5_000), None).unwrap();
    db.rename_route(id, "Mine", 6_000).unwrap();
    let before = db.sync_route(id).unwrap();
    let before_mark = mark(&db, id);

    for seen in [Some(1), None] {
        let put = db.put_server_route(&remote(id, 9_000), seen).unwrap();
        assert_eq!(put, PutSynced::Changed, "{seen:?}");
    }
    assert_eq!(db.sync_route(id).unwrap(), before);
    assert_eq!(mark(&db, id), before_mark);
    assert!(!db.set_server_plan(id, "{\"late\":1}", 1).unwrap());
    assert_eq!(db.sync_route_plan(id).unwrap(), None);

    // Unknown here, but seen: changed meanwhile (gone).
    let unknown = Uuid::now_v7();
    let put = db.put_server_route(&remote(unknown, 1), Some(1)).unwrap();
    assert_eq!(put, PutSynced::Changed);
    assert!(db.sync_mark(SyncKind::Route, unknown).unwrap().is_none());
    assert!(matches!(
        db.set_server_plan(unknown, "{}", 1),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn server_deletion_and_revival() {
    let mut db = db();
    let id = save(&mut db, "Route", 1_000);
    accept(&mut db, id);
    let deleted = SyncRoute {
        deleted: true,
        ..remote(id, 2_000)
    };
    let put = db.put_server_route(&deleted, Some(1)).unwrap();
    assert_eq!(put, PutSynced::Done);
    assert!(listed(&db).is_empty());
    assert!(db.sync_route(id).unwrap().deleted);
    assert!(mark(&db, id).deleted);
    assert!(changed(&db).is_empty());

    let rev = mark(&db, id).rev;
    let put = db.put_server_route(&remote(id, 3_000), Some(rev)).unwrap();
    assert_eq!(put, PutSynced::Revived);
    let route = db.sync_route(id).unwrap();
    assert!(!route.deleted && !route.has_plan);
    assert!(listed(&db).is_empty());
    assert!(changed(&db).is_empty());
}

#[test]
fn taken_deletion_and_revival_drop_the_plan_row() {
    let mut db = db();
    let has_row = |db: &Storage, id: Uuid| db.sync_file(id, "plan").unwrap().is_some();
    // Deleted here before its plan was uploaded; the server still has it live.
    let id = save(&mut db, "Route", 1_000);
    db.put_sync_file(&plan_row(id, true, false)).unwrap();
    accept(&mut db, id);
    db.delete_route(id, 2_000).unwrap();
    assert!(has_row(&db, id));

    let rev = mark(&db, id).rev;
    let put = db.put_server_route(&remote(id, 3_000), Some(rev)).unwrap();
    assert_eq!(put, PutSynced::Revived);
    assert!(!has_row(&db, id));
    assert!(!db.sync_route(id).unwrap().has_plan);
    assert!(db.sync_uploads().unwrap().is_empty());
    assert_eq!(db.unsynced(None).unwrap().routes, 0);
    assert!(!db.sync_states().unwrap().contains_key(&id));

    // A deletion taken from the server drops the row as well.
    let other = save(&mut db, "Other", 1_000);
    db.put_sync_file(&plan_row(other, true, true)).unwrap();
    accept(&mut db, other);
    let deleted = SyncRoute {
        deleted: true,
        ..remote(other, 2_000)
    };
    let put = db.put_server_route(&deleted, Some(1)).unwrap();
    assert_eq!(put, PutSynced::Done);
    assert!(!has_row(&db, other));
}

#[test]
fn created_at_keeps_the_earlier() {
    let mut db = db();
    let early = save(&mut db, "Early", 500);
    accept(&mut db, early);
    db.put_server_route(&remote(early, 5_000), Some(1)).unwrap();
    assert_eq!(db.sync_route(early).unwrap().created_at_ms, 500);

    let late = save(&mut db, "Late", 2_000);
    accept(&mut db, late);
    db.put_server_route(&remote(late, 5_000), Some(1)).unwrap();
    assert_eq!(db.sync_route(late).unwrap().created_at_ms, 1_000);

    let new = Uuid::now_v7();
    db.put_server_route(&remote(new, 5_000), None).unwrap();
    assert_eq!(db.sync_route(new).unwrap().created_at_ms, 1_000);
}

#[test]
fn a_local_change_is_later_than_the_state_before() {
    let (mut db, path) = file_db("later");
    let id = Uuid::now_v7();
    db.put_server_route(&remote(id, 10_000), None).unwrap();
    assert!(db.set_server_plan(id, "{\"v\":1}", 1).unwrap());

    db.rename_route(id, "Renamed", 5_000).unwrap();
    assert_eq!(db.sync_route(id).unwrap().updated_at_ms, 10_001);
    assert_eq!(mark(&db, id).rev, 2);
    db.replace_route(id, "Replaced", "hike", 1.0, None, "{\"v\":2}", 5_000)
        .unwrap();
    assert_eq!(db.sync_route(id).unwrap().updated_at_ms, 10_002);
    assert_eq!(mark(&db, id).rev, 3);
    db.delete_route(id, 5_000).unwrap();
    let deleted = mark(&db, id);
    assert_eq!((deleted.updated_at_ms, deleted.rev), (10_003, 4));
    assert!(deleted.deleted);
    assert_eq!(column(&path, id, "deleted_at"), Some(10_003));

    // With a clock that is right, the change has its time.
    let other = save(&mut db, "Other", 1_000);
    db.delete_route(other, 50_000).unwrap();
    assert_eq!(mark(&db, other).updated_at_ms, 50_000);
    assert_eq!(column(&path, other, "deleted_at"), Some(50_000));

    // Taken over from the desktop onto a route known here: later as well.
    let taken = Uuid::now_v7();
    db.put_server_route(&remote(taken, 10_000), None).unwrap();
    db.put_synced_route(taken, &desktop("Desktop"), 5_000)
        .unwrap();
    assert_eq!(db.sync_route(taken).unwrap().updated_at_ms, 10_001);
    drop(db);
    remove(path);
}

#[test]
fn future_route_is_restamped() {
    let (mut db, path) = file_db("restamp");
    let now = 1_000_000_000;
    let hour = 3_600_000;
    let ahead = save(&mut db, "Ahead", now + 25 * hour);
    let near = save(&mut db, "Near", now + 23 * hour);
    let gone = save(&mut db, "Gone", now);
    db.delete_route(gone, now + 25 * hour).unwrap();
    // The server's state, not changed here: left as it is.
    let taken = Uuid::now_v7();
    db.put_server_route(&remote(taken, now + 25 * hour), None)
        .unwrap();

    assert_eq!(db.restamp_future(now).unwrap(), 2);
    let restamped = mark(&db, ahead);
    assert_eq!((restamped.updated_at_ms, restamped.rev), (now, 2));
    let deleted = mark(&db, gone);
    assert_eq!((deleted.updated_at_ms, deleted.rev), (now, 3));
    assert_eq!(column(&path, gone, "deleted_at"), Some(now));
    let kept = mark(&db, near);
    assert_eq!((kept.updated_at_ms, kept.rev), (now + 23 * hour, 1));
    let server = mark(&db, taken);
    assert_eq!((server.updated_at_ms, server.rev), (now + 25 * hour, 1));
    drop(db);
    remove(path);
}

#[test]
fn own_plan_drops_the_file_row() {
    let mut db = db();
    let id = save(&mut db, "Route", 1_000);
    let has_row = |db: &Storage| db.sync_file(id, "plan").unwrap().is_some();
    db.put_sync_file(&plan_row(id, true, true)).unwrap();

    db.rename_route(id, "Renamed", 2_000).unwrap();
    assert!(has_row(&db));
    db.replace_route(id, "Replaced", "hike", 1.0, None, "{\"v\":2}", 3_000)
        .unwrap();
    assert!(!has_row(&db));

    db.put_sync_file(&plan_row(id, true, true)).unwrap();
    db.put_synced_route(id, &desktop("Desktop"), 4_000).unwrap();
    assert!(!has_row(&db));

    db.put_sync_file(&plan_row(id, true, true)).unwrap();
    db.delete_route(id, 5_000).unwrap();
    assert!(has_row(&db));
}

#[test]
fn raising_the_level() {
    let mut db = db();
    db.save_account(&AccountRow {
        cursor: 40,
        ..account(alex())
    })
    .unwrap();
    // Deleted and never at the server.
    let never = save(&mut db, "Never", 1_000);
    db.delete_route(never, 2_000).unwrap();
    // Deleted after it was at the server (server_rev 2, rev 3).
    let sent = save(&mut db, "Sent", 1_000);
    accept(&mut db, sent);
    db.rename_route(sent, "Sent again", 2_000).unwrap();
    accept(&mut db, sent);
    db.delete_route(sent, 3_000).unwrap();
    let sent_mark = mark(&db, sent);
    assert_eq!((sent_mark.rev, sent_mark.synced_rev), (3, 2));
    // Live and changed.
    let live = save(&mut db, "Live", 1_000);

    assert!(db.raise_sync_level(alex(), 2).unwrap());
    let row = db.account(alex()).unwrap().unwrap();
    assert_eq!((row.cursor, row.sync_level), (0, 2));
    let never_mark = mark(&db, never);
    assert_eq!(never_mark.synced_rev, never_mark.rev);
    assert_eq!(mark(&db, sent), sent_mark);
    assert_eq!(
        sorted(changed(&db).iter().map(|c| c.1).collect()),
        sorted(vec![sent, live])
    );

    db.set_account_cursor(alex(), 7).unwrap();
    assert!(!db.raise_sync_level(alex(), 2).unwrap());
    assert!(!db.raise_sync_level(alex(), 1).unwrap());
    let row = db.account(alex()).unwrap().unwrap();
    assert_eq!((row.cursor, row.sync_level), (7, 2));

    let missing = db.raise_sync_level(kim(), 2);
    assert!(
        matches!(missing, Err(StorageError::NotFound(_))),
        "{missing:?}"
    );
}

#[test]
fn raising_the_level_leaves_the_routes_of_others() {
    let mut db = db();
    db.save_account(&account(alex())).unwrap();
    let of_kim = db.with_scope(Scope::Owner(kim()), |db| {
        let id = save(db, "Kim", 1_000);
        db.delete_route(id, 2_000).unwrap();
        id
    });
    assert!(db.raise_sync_level(alex(), 2).unwrap());
    db.set_scope(Scope::Owner(kim()));
    let kim_mark = mark(&db, of_kim);
    assert_eq!((kim_mark.rev, kim_mark.synced_rev), (2, 0));
}

#[test]
fn states_of_routes() {
    let mut db = db();
    // Sent, its plan at the server.
    let synced = save(&mut db, "Synced", 1_000);
    db.put_sync_file(&plan_row(synced, true, true)).unwrap();
    accept(&mut db, synced);
    // Changed here.
    let changed_here = save(&mut db, "Changed", 1_000);
    // Sent, its plan not yet uploaded.
    let unsent_plan = save(&mut db, "Plan unsent", 1_000);
    db.put_sync_file(&plan_row(unsent_plan, true, false))
        .unwrap();
    accept(&mut db, unsent_plan);
    // From the server, its plan still to be fetched.
    let incomplete = Uuid::now_v7();
    db.put_server_route(&remote(incomplete, 1_000), None)
        .unwrap();
    db.put_sync_file(&plan_row(incomplete, false, true))
        .unwrap();
    // Refused by the server at its rev.
    let refused = save(&mut db, "Refused", 1_000);
    db.put_sync_file(&plan_row(refused, true, true)).unwrap();
    accept(&mut db, refused);
    db.set_sync_problem(refused, 1, "invalid").unwrap();
    // Its plan could not be fetched.
    let failed = Uuid::now_v7();
    db.put_server_route(&remote(failed, 1_000), None).unwrap();
    db.put_sync_file(&SyncFile {
        failed: true,
        ..plan_row(failed, false, true)
    })
    .unwrap();
    // Neither plan nor row: not shown anywhere yet.
    let bare = Uuid::now_v7();
    db.put_server_route(&remote(bare, 1_000), None).unwrap();
    // Deleted: no state.
    let gone = save(&mut db, "Gone", 1_000);
    db.delete_route(gone, 2_000).unwrap();

    let expected = HashMap::from([
        (synced, SyncState::Synced),
        (changed_here, SyncState::Waiting),
        (unsent_plan, SyncState::Waiting),
        (incomplete, SyncState::Incomplete),
        (refused, SyncState::Error),
        (failed, SyncState::Error),
    ]);
    assert_eq!(db.sync_states().unwrap(), expected);
}

#[test]
fn unsynced_counts_only_unsent_routes() {
    let mut db = db();
    // At the server with its plan.
    let synced = save(&mut db, "Synced", 1_000);
    db.put_sync_file(&plan_row(synced, true, true)).unwrap();
    accept(&mut db, synced);
    // Never sent.
    save(&mut db, "New", 1_000);
    // Sent, its plan not uploaded.
    let unsent_plan = save(&mut db, "Plan unsent", 1_000);
    db.put_sync_file(&plan_row(unsent_plan, true, false))
        .unwrap();
    accept(&mut db, unsent_plan);
    // From the server, the plan still on its way.
    let taken = Uuid::now_v7();
    db.put_server_route(&remote(taken, 1_000), None).unwrap();
    db.put_sync_file(&plan_row(taken, false, true)).unwrap();
    // Deleted and never sent.
    let gone = save(&mut db, "Gone", 1_000);
    db.delete_route(gone, 2_000).unwrap();

    assert_eq!(
        db.unsynced(None).unwrap(),
        Unsynced {
            routes: 2,
            ..Unsynced::default()
        }
    );
    for scope in [Scope::Owner(kim()), Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert_eq!(db.unsynced(None).unwrap(), Unsynced::default(), "{scope:?}");
    }
}

#[test]
fn backlog_counts_routes() {
    let mut db = db();
    // An entry to send, its plan to upload.
    let new = save(&mut db, "New", 1_000);
    db.put_sync_file(&plan_row(new, true, false)).unwrap();
    // A plan to download.
    let down = Uuid::now_v7();
    db.put_server_route(&remote(down, 1_000), None).unwrap();
    db.put_sync_file(&plan_row(down, false, true)).unwrap();
    // A plan another device still has to upload.
    let elsewhere = Uuid::now_v7();
    db.put_server_route(&remote(elsewhere, 1_000), None)
        .unwrap();
    db.put_sync_file(&plan_row(elsewhere, false, false))
        .unwrap();
    // Refused at its rev, and a plan that failed.
    let refused = save(&mut db, "Refused", 1_000);
    db.put_sync_file(&plan_row(refused, true, true)).unwrap();
    accept(&mut db, refused);
    db.set_sync_problem(refused, 1, "invalid").unwrap();
    let failed = Uuid::now_v7();
    db.put_server_route(&remote(failed, 1_000), None).unwrap();
    db.put_sync_file(&SyncFile {
        failed: true,
        ..plan_row(failed, false, true)
    })
    .unwrap();
    // Deleted: its plan neither goes up nor comes down.
    let gone = save(&mut db, "Gone", 1_000);
    db.put_sync_file(&plan_row(gone, true, false)).unwrap();
    accept(&mut db, gone);
    db.delete_route(gone, 2_000).unwrap();
    accept(&mut db, gone);

    assert_eq!(
        db.sync_backlog().unwrap(),
        SyncBacklog {
            entries: 1,
            uploads: 1,
            downloads: 1,
            elsewhere: 1,
            problems: 2,
        }
    );
    assert_eq!(
        db.sync_uploads()
            .unwrap()
            .iter()
            .map(|f| f.item)
            .collect::<Vec<_>>(),
        [new]
    );
    assert_eq!(
        db.sync_downloads()
            .unwrap()
            .iter()
            .map(|f| f.item)
            .collect::<Vec<_>>(),
        [down]
    );
}

#[test]
fn purge_takes_the_rows_of_routes() {
    let (mut db, path) = file_db("purge");
    let own = save(&mut db, "Alex", 1_000);
    db.put_sync_file(&plan_row(own, true, false)).unwrap();
    db.set_sync_problem(own, 1, "invalid").unwrap();
    let other = db.with_scope(Scope::Owner(kim()), |db| {
        let id = save(db, "Kim", 1_000);
        db.put_sync_file(&plan_row(id, true, false)).unwrap();
        db.set_sync_problem(id, 1, "invalid").unwrap();
        id
    });

    db.purge_owner(alex()).unwrap();
    let conn = rusqlite::Connection::open(&path).unwrap();
    let rows = |table: &str, id: Uuid| -> i64 {
        conn.query_row(
            &format!("SELECT COUNT(*) FROM {table} WHERE item_id = ?1"),
            [id],
            |row| row.get(0),
        )
        .unwrap()
    };
    for table in ["sync_files", "sync_problems"] {
        assert_eq!(rows(table, own), 0, "{table}");
        assert_eq!(rows(table, other), 1, "{table}");
    }
    assert_eq!(column(&path, own, "rev"), None);
    assert_eq!(column(&path, other, "rev"), Some(1));
    drop(conn);
    drop(db);
    remove(path);
}

#[test]
fn nothing_without_an_account() {
    let mut db = Storage::open_in_memory().unwrap();
    let id = db.save_route("Route", "hike", 1.0, None, "{}", 1).unwrap();
    for scope in [Scope::Unowned, Scope::Nobody] {
        db.set_scope(scope);
        assert!(changed(&db).is_empty(), "{scope:?}");
        assert!(db.sync_mark(SyncKind::Route, id).unwrap().is_none());
        assert!(matches!(db.sync_route(id), Err(StorageError::NotFound(_))));
        assert!(matches!(
            db.sync_route_plan(id),
            Err(StorageError::NotFound(_))
        ));
        assert!(db.sync_states().unwrap().is_empty());
        let put = db.put_server_route(&remote(Uuid::now_v7(), 1), None);
        assert!(matches!(put, Err(StorageError::NoOwner)), "{put:?}");
        let plan = db.set_server_plan(id, "{}", 1);
        assert!(matches!(plan, Err(StorageError::NoOwner)), "{plan:?}");
        let synced = db.set_synced(SyncKind::Route, id, 1);
        assert!(matches!(synced, Err(StorageError::NotFound(_))));
    }
}

fn account(user: Uuid) -> AccountRow {
    AccountRow {
        user_id: user,
        login: "alex".into(),
        display: "Alex".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(0xd1),
        token: None,
        verifier: None,
        cursor: 0,
        added_at: 1,
        last_login_at: None,
        last_sync_at: None,
        sync_level: 1,
    }
}
