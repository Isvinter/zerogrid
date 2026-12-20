//! Body data per account, the key of its encryption, extra load of a tour.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_storage::{AccountRow, Scope, Storage, StorageError, SyncKind, TrackState};
use core_track::{Activity, BodyProfile, Sex, WeightEntry};
use uuid::Uuid;

fn alex() -> Uuid {
    Uuid::from_u128(0xa1)
}

fn kim() -> Uuid {
    Uuid::from_u128(0xb2)
}

fn account(user: Uuid) -> AccountRow {
    AccountRow {
        user_id: user,
        login: format!("user{}", user.as_u128()),
        display: "Name".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(user.as_u128() + 100),
        token: Some("token-secret".into()),
        verifier: Some("verifier-secret".into()),
        cursor: 0,
        added_at: 1,
        last_login_at: None,
        last_sync_at: None,
        sync_level: 7,
    }
}

fn profile(kg: f64) -> BodyProfile {
    let mut p = BodyProfile::new();
    p.sex = Sex::Female;
    p.birth_year = Some(1985);
    p.height_cm = Some(168.0);
    p.fields_changed_ms = 5;
    p.weights = vec![WeightEntry {
        from_ms: 1_000,
        kg,
        changed_ms: 5,
    }];
    p
}

fn weight(row: &core_storage::BodyRow) -> f64 {
    row.profile.weights.last().unwrap().kg
}

fn two_accounts() -> Storage {
    let mut db = Storage::open_in_memory().unwrap();
    db.save_account(&account(alex())).unwrap();
    db.save_account(&account(kim())).unwrap();
    db
}

#[test]
fn body_is_per_account() {
    let mut db = Storage::open_in_memory().unwrap();
    db.save_body(&profile(80.0), 10).unwrap();
    db.save_account(&account(alex())).unwrap();
    db.save_account(&account(kim())).unwrap();

    db.set_scope(Scope::Owner(alex()));
    assert!(db.body().unwrap().is_none());
    db.save_body(&profile(64.0), 20).unwrap();
    db.set_scope(Scope::Owner(kim()));
    assert!(db.body().unwrap().is_none());
    db.save_body(&profile(70.0), 30).unwrap();

    db.set_scope(Scope::Owner(alex()));
    assert_eq!(weight(&db.body().unwrap().unwrap()), 64.0);
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(weight(&db.body().unwrap().unwrap()), 70.0);
    db.set_scope(Scope::Nobody);
    assert!(db.body().unwrap().is_none());
    db.set_scope(Scope::Unowned);
    assert_eq!(weight(&db.body().unwrap().unwrap()), 80.0);
}

#[test]
fn save_body_counts_as_change() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(row.changed);
    assert_eq!(row.updated_at_ms, 10);
    assert_eq!(row.profile, profile(64.0));
    assert_eq!(
        db.sync_changed(10, &Default::default()).unwrap(),
        [(SyncKind::Profile, alex())]
    );

    let mark = db.sync_mark(SyncKind::Profile, alex()).unwrap().unwrap();
    db.mark_body_sent(mark.rev, "m1").unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(!row.changed);
    assert_eq!(row.server_mark.as_deref(), Some("m1"));
    assert!(db.sync_changed(10, &Default::default()).unwrap().is_empty());

    // A change after the send is changed again; sending an older rev leaves it so.
    db.save_body(&profile(63.0), 20).unwrap();
    assert!(db.body().unwrap().unwrap().changed);
    db.mark_body_sent(mark.rev, "m2").unwrap();
    assert!(db.body().unwrap().unwrap().changed);
}

#[test]
fn put_server_body_does_not() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.put_server_body(&profile(64.0), 50, "m1", false).unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(!row.changed);
    assert_eq!(row.updated_at_ms, 50);
    assert!(db.sync_changed(10, &Default::default()).unwrap().is_empty());

    db.save_body(&profile(63.0), 60).unwrap();
    db.put_server_body(&profile(62.0), 70, "m2", false).unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(!row.changed);
    assert_eq!(weight(&row), 62.0);

    // A merged result stays to be uploaded, also on an unchanged row.
    db.put_server_body(&profile(61.0), 80, "m3", true).unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(row.changed);
    assert_eq!(row.server_mark.as_deref(), Some("m3"));
    // Without a row it is made changed too.
    db.set_scope(Scope::Owner(kim()));
    db.put_server_body(&profile(55.0), 80, "k1", true).unwrap();
    assert!(db.body().unwrap().unwrap().changed);
}

#[test]
fn held_entry_is_kept_until_sent_or_replaced() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    db.hold_server_body("{\"x\":1}", "h1").unwrap();
    let row = db.body().unwrap().unwrap();
    assert_eq!(row.held_json.as_deref(), Some("{\"x\":1}"));
    assert_eq!(row.server_mark.as_deref(), Some("h1"));
    assert!(row.changed);
    assert_eq!(weight(&row), 64.0);

    db.put_server_body(&profile(64.0), 20, "h2", true).unwrap();
    assert_eq!(db.body().unwrap().unwrap().held_json, None);
    db.hold_server_body("{}", "h3").unwrap();
    let rev = db
        .sync_mark(SyncKind::Profile, alex())
        .unwrap()
        .unwrap()
        .rev;
    db.mark_body_sent(rev, "h4").unwrap();
    assert_eq!(db.body().unwrap().unwrap().held_json, None);

    // Without a row an empty one holds it and is not to be sent.
    db.set_scope(Scope::Owner(kim()));
    db.hold_server_body("{}", "k").unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(!row.changed && row.held_json.is_some());
}

#[test]
fn stored_weights_are_normalised_and_damage_is_an_error() {
    let dir = std::env::temp_dir().join(format!("core-storage-body-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("test.sqlite");
    let mut db = Storage::open(&path).unwrap();
    db.save_account(&account(alex())).unwrap();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();

    let conn = rusqlite::Connection::open(&path).unwrap();
    let json = r#"{"sex":"female","birth_year":1985,"height_cm":168.0,"bike_kg":14.0,
        "fields_changed_ms":5,"weights":[
        {"from_ms":2000,"kg":60.0,"changed_ms":1},
        {"from_ms":1000,"kg":64.0,"changed_ms":1},
        {"from_ms":2000,"kg":61.0,"changed_ms":9}]}"#;
    conn.execute("UPDATE body_profiles SET json = ?1", [json])
        .unwrap();
    let weights = db.body().unwrap().unwrap().profile.weights;
    let got: Vec<(i64, f64)> = weights.iter().map(|w| (w.from_ms, w.kg)).collect();
    assert_eq!(got, [(1000, 64.0), (2000, 61.0)]);

    conn.execute("UPDATE body_profiles SET json = 'not json 77.5'", [])
        .unwrap();
    let err = db.body().unwrap_err();
    assert!(err.is_damage(), "{err}");
    assert!(!err.to_string().contains("77.5"));
    // Removing the account would lose them as well: the warning says so.
    assert!(db.unsynced(None).unwrap().body);
    let _ = std::fs::remove_dir_all(&dir);
}

fn finished(db: &mut Storage) -> Uuid {
    db.create_track(Some("Tour"), Activity::Bike, TrackState::Finished, 5)
        .unwrap()
}

#[test]
fn extra_load_is_a_change_of_the_tour() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    let track = finished(&mut db);
    let before = db.track(track).unwrap();
    assert_eq!(before.extra_load_g, None);

    db.set_extra_load(track, Some(7_500), 100).unwrap();
    let after = db.track(track).unwrap();
    assert_eq!(after.extra_load_g, Some(7_500));
    assert_eq!(after.rev, before.rev + 1);
    assert!(after.updated_at_ms >= 100);

    db.set_extra_load(track, None, 200).unwrap();
    let cleared = db.track(track).unwrap();
    assert_eq!(cleared.extra_load_g, None);
    assert_eq!(cleared.rev, before.rev + 2);

    assert!(matches!(
        db.set_extra_load(track, Some(100_001), 300),
        Err(StorageError::Invalid(_))
    ));
    assert_eq!(db.track(track).unwrap().rev, before.rev + 2);
}

#[test]
fn extra_load_of_another_account_is_not_found() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    let track = finished(&mut db);
    db.set_scope(Scope::Owner(kim()));
    assert!(matches!(
        db.set_extra_load(track, Some(1_000), 10),
        Err(StorageError::NotFound(id)) if id == track
    ));
    db.set_scope(Scope::Owner(alex()));
    assert_eq!(db.track(track).unwrap().extra_load_g, None);
}

#[test]
fn adoption_moves_the_unowned_body_once() {
    let mut db = Storage::open_in_memory().unwrap();
    db.save_body(&profile(80.0), 10).unwrap();
    db.save_account(&account(alex())).unwrap();
    db.save_account(&account(kim())).unwrap();

    db.claim_unowned(alex()).unwrap();
    db.set_scope(Scope::Owner(alex()));
    let row = db.body().unwrap().unwrap();
    assert_eq!(weight(&row), 80.0);
    assert!(row.changed);
    assert_eq!(
        db.sync_changed(10, &Default::default()).unwrap(),
        [(SyncKind::Profile, alex())]
    );
    db.set_scope(Scope::Unowned);
    assert!(db.body().unwrap().is_none());

    // A second account gets nothing of it; one that has data keeps its own.
    db.save_body(&profile(55.0), 20).unwrap_err();
    db.set_scope(Scope::Owner(kim()));
    db.save_body(&profile(70.0), 30).unwrap();
    db.claim_unowned(kim()).unwrap();
    assert_eq!(weight(&db.body().unwrap().unwrap()), 70.0);
}

#[test]
fn unowned_body_stays_when_the_account_has_one() {
    let mut db = Storage::open_in_memory().unwrap();
    db.save_body(&profile(80.0), 10).unwrap();
    db.save_account(&account(alex())).unwrap();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 20).unwrap();
    db.claim_unowned(alex()).unwrap();
    assert_eq!(weight(&db.body().unwrap().unwrap()), 64.0);
    db.set_scope(Scope::Unowned);
    assert_eq!(weight(&db.body().unwrap().unwrap()), 80.0);
}

#[test]
fn profile_key_round_trips_and_survives_save_account() {
    let mut db = two_accounts();
    assert_eq!(db.profile_key(alex()).unwrap(), None);
    db.set_profile_key(alex(), &[7; 32], true).unwrap();
    assert_eq!(db.profile_key(alex()).unwrap(), Some((vec![7; 32], true)));
    assert_eq!(db.profile_key(kim()).unwrap(), None);
    db.settle_profile_key(alex()).unwrap();
    assert_eq!(db.profile_key(alex()).unwrap(), Some((vec![7; 32], false)));

    let mut row = db.account(alex()).unwrap().unwrap();
    row.cursor = 9;
    db.save_account(&row).unwrap();
    assert_eq!(db.profile_key(alex()).unwrap(), Some((vec![7; 32], false)));
    assert_eq!(db.account(alex()).unwrap().unwrap().cursor, 9);

    let nobody = Uuid::from_u128(0xff);
    assert!(matches!(
        db.set_profile_key(nobody, &[1], false),
        Err(StorageError::NotFound(_))
    ));
    assert!(matches!(
        db.settle_profile_key(nobody),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn account_row_debug_hides_the_key() {
    let mut db = two_accounts();
    db.set_profile_key(alex(), &[171; 32], true).unwrap();
    let row = db.account(alex()).unwrap().unwrap();
    let text = format!("{row:?}");
    assert!(!text.contains("171") && !text.contains("0xab") && !text.contains("profile_key"));
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.25), 10).unwrap();
    let body = format!("{:?}", db.body().unwrap().unwrap());
    assert!(!body.contains("64.25") && !body.contains("168"));
}

#[test]
fn removing_an_account_removes_its_body() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    db.set_scope(Scope::Owner(kim()));
    db.save_body(&profile(70.0), 10).unwrap();
    db.purge_owner(alex()).unwrap();
    db.set_scope(Scope::Owner(alex()));
    assert!(db.body().unwrap().is_none());
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(weight(&db.body().unwrap().unwrap()), 70.0);
}

#[test]
fn an_old_answer_does_not_lower_what_the_server_has() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    let old = db
        .sync_mark(SyncKind::Profile, alex())
        .unwrap()
        .unwrap()
        .rev;
    db.save_body(&profile(63.0), 20).unwrap();
    db.put_server_body(&profile(63.0), 30, "m2", false).unwrap();
    assert!(!db.body().unwrap().unwrap().changed);

    db.mark_body_sent(old, "m1").unwrap();
    assert!(!db.body().unwrap().unwrap().changed);
}

#[test]
fn a_body_held_back_is_not_waiting() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    // No key: it waits for the password, not for a round.
    assert_eq!(db.sync_backlog().unwrap().entries, 0);
    db.set_profile_key(alex(), &[7; 32], false).unwrap();
    assert_eq!(db.sync_backlog().unwrap().entries, 1);
    // The server holds an entry of another key: it waits for the password too.
    db.hold_server_body("{}", "other").unwrap();
    assert_eq!(db.sync_backlog().unwrap().entries, 0);
    // A key just made from the password replaces that entry.
    db.set_profile_key(alex(), &[7; 32], true).unwrap();
    assert_eq!(db.sync_backlog().unwrap().entries, 1);
}

#[test]
fn a_refused_body_is_a_problem() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    db.set_profile_key(alex(), &[7; 32], false).unwrap();
    let rev = db
        .sync_mark(SyncKind::Profile, alex())
        .unwrap()
        .unwrap()
        .rev;
    db.set_sync_problem(alex(), rev, "invalid").unwrap();
    let backlog = db.sync_backlog().unwrap();
    assert_eq!((backlog.entries, backlog.problems), (0, 1));
    assert!(db.sync_changed(10, &Default::default()).unwrap().is_empty());
}

#[test]
fn a_new_password_stores_check_value_key_and_change_together() {
    let mut db = two_accounts();
    db.set_profile_key(alex(), &[7; 32], false).unwrap();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    let rev = db
        .sync_mark(SyncKind::Profile, alex())
        .unwrap()
        .unwrap()
        .rev;
    db.mark_body_sent(rev, "m1").unwrap();
    db.set_scope(Scope::Owner(kim()));
    db.save_body(&profile(70.0), 10).unwrap();

    db.store_new_password(alex(), "new-verifier", &[8; 32], 50)
        .unwrap();
    let row = db.account(alex()).unwrap().unwrap();
    assert_eq!(row.verifier.as_deref(), Some("new-verifier"));
    assert_eq!(db.profile_key(alex()).unwrap(), Some((vec![8; 32], true)));
    db.set_scope(Scope::Owner(alex()));
    let body = db.body().unwrap().unwrap();
    assert!(body.changed);
    assert!(body.updated_at_ms >= 50);
    // Another account's body data stay as they were.
    db.set_scope(Scope::Owner(kim()));
    assert_eq!(db.body().unwrap().unwrap().updated_at_ms, 10);

    // Without the account nothing is stored.
    let nobody = Uuid::from_u128(0xff);
    assert!(matches!(
        db.store_new_password(nobody, "x", &[9; 32], 60),
        Err(StorageError::NotFound(_))
    ));
}

#[test]
fn a_noted_server_body_keeps_the_local_change() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.save_body(&profile(64.0), 10).unwrap();
    db.hold_server_body("{}", "other").unwrap();
    db.note_server_body(None).unwrap();
    let row = db.body().unwrap().unwrap();
    assert!(row.changed);
    assert_eq!((row.server_mark, row.held_json), (None, None));
    db.note_server_body(Some("own")).unwrap();
    assert_eq!(
        db.body().unwrap().unwrap().server_mark.as_deref(),
        Some("own")
    );
    // Without a row nothing is made.
    db.set_scope(Scope::Owner(kim()));
    db.note_server_body(None).unwrap();
    assert!(db.body().unwrap().is_none());
}

/// Alex with body data that the server has under `mark`, sealed with the key
/// here (whose mark the caller passes to `unsynced`), nothing changed.
fn body_at_server(mark: &str) -> Storage {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.set_profile_key(alex(), &[7; 32], false).unwrap();
    db.put_server_body(&profile(64.0), 10, mark, false).unwrap();
    db
}

#[test]
fn body_safely_at_the_server_is_no_warning() {
    let db = body_at_server("own");
    let unsynced = db.unsynced(Some("own")).unwrap();
    assert!(!unsynced.body);
    assert_eq!(unsynced, core_storage::Unsynced::default());
    // No body data at all, or a row that only holds an entry of the server: nothing to lose.
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(kim()));
    assert!(!db.unsynced(None).unwrap().body);
    db.hold_server_body("{}", "other").unwrap();
    assert!(!db.unsynced(None).unwrap().body);
}

#[test]
fn changed_body_is_a_warning() {
    let mut db = body_at_server("own");
    db.save_body(&profile(65.0), 20).unwrap();
    assert!(db.unsynced(Some("own")).unwrap().body);
}

#[test]
fn body_without_a_key_is_a_warning() {
    let mut db = two_accounts();
    db.set_scope(Scope::Owner(alex()));
    db.put_server_body(&profile(64.0), 10, "own", false)
        .unwrap();
    assert!(db.body().unwrap().is_some_and(|row| !row.changed));
    assert!(db.unsynced(Some("own")).unwrap().body);
}

#[test]
fn body_with_a_held_entry_is_a_warning() {
    let mut db = body_at_server("own");
    db.hold_server_body("{}", "own").unwrap();
    assert!(db.unsynced(Some("own")).unwrap().body);
}

#[test]
fn body_whose_server_entry_is_of_another_key_is_a_warning() {
    let db = body_at_server("other");
    assert!(db.unsynced(Some("own")).unwrap().body);
    let mut db = body_at_server("own");
    db.note_server_body(None).unwrap();
    assert!(db.unsynced(Some("own")).unwrap().body);
    // Without a usable key the server's mark cannot be its own.
    let db = body_at_server("own");
    assert!(db.unsynced(None).unwrap().body);
}

#[test]
fn body_of_another_account_is_no_warning() {
    let mut db = body_at_server("other");
    db.set_scope(Scope::Owner(kim()));
    assert!(!db.unsynced(Some("own")).unwrap().body);
    db.set_scope(Scope::Nobody);
    assert!(!db.unsynced(None).unwrap().body);
}
