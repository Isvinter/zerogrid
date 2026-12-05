//! Accounts kept on the device.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_storage::{AccountRow, Scope, Storage};
use uuid::Uuid;

fn account(n: u128, added_at: i64) -> AccountRow {
    AccountRow {
        user_id: Uuid::from_u128(n),
        login: format!("alex{n}"),
        display: "Alex".into(),
        server: "http://192.0.2.1:8080".into(),
        device_id: Uuid::from_u128(n + 100),
        token: Some(format!("token-secret-{n}")),
        verifier: Some(format!("verifier-secret-{n}")),
        cursor: 0,
        added_at,
        last_login_at: None,
        last_sync_at: None,
        sync_level: 1,
    }
}

#[test]
fn save_list_replace() {
    let mut db = Storage::open_in_memory().unwrap();
    assert!(db.list_accounts().unwrap().is_empty());
    let (later, first) = (account(1, 20), account(2, 10));
    db.save_account(&later).unwrap();
    db.save_account(&first).unwrap();
    assert_eq!(db.list_accounts().unwrap(), [first.clone(), later.clone()]);
    assert_eq!(db.account(later.user_id).unwrap(), Some(later.clone()));
    assert_eq!(db.account(Uuid::from_u128(9)).unwrap(), None);

    let changed = AccountRow {
        display: "Kim".into(),
        token: None,
        verifier: None,
        cursor: 42,
        last_login_at: Some(30),
        ..later.clone()
    };
    db.save_account(&changed).unwrap();
    assert_eq!(db.list_accounts().unwrap(), [first, changed.clone()]);
    assert_eq!(db.account(later.user_id).unwrap(), Some(changed));
}

#[test]
fn accounts_ignore_the_scope() {
    let mut db = Storage::open_in_memory().unwrap();
    let row = account(1, 10);
    db.set_scope(Scope::Nobody);
    db.save_account(&row).unwrap();
    db.set_scope(Scope::Owner(Uuid::from_u128(5)));
    assert_eq!(db.list_accounts().unwrap(), std::slice::from_ref(&row));
    assert_eq!(db.account(row.user_id).unwrap(), Some(row));
}

#[test]
fn debug_hides_token_and_verifier() {
    let row = account(1, 10);
    let shown = format!("{row:?} {row:#?}");
    assert!(!shown.contains("token-secret"), "{shown}");
    assert!(!shown.contains("verifier-secret"), "{shown}");
    assert!(
        shown.contains("alex1") && shown.contains("redacted"),
        "{shown}"
    );
}

#[test]
fn saving_an_account_keeps_its_level() {
    let mut db = Storage::open_in_memory().unwrap();
    let row = account(1, 10);
    db.save_account(&row).unwrap();
    assert_eq!(db.account(row.user_id).unwrap().unwrap().sync_level, 1);
    assert!(db.raise_sync_level(row.user_id, 2).unwrap());
    let raised = db.account(row.user_id).unwrap().unwrap();
    assert_eq!(raised.sync_level, 2);

    let changed = AccountRow {
        token: Some("token-secret-new".into()),
        ..raised
    };
    db.save_account(&changed).unwrap();
    let stored = db.account(row.user_id).unwrap().unwrap();
    assert_eq!(stored.sync_level, 2);
    assert_eq!(stored, changed);
}
