//! The photo folders whose photos are always outdoors (`App::outdoor_folders`).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;

use common::rides::{add_account, alex, kim, set_setting, setting, switch, two_accounts};
use common::{open, temp_dir};
use core_app::AppError;
use core_storage::StorageError;
use uuid::Uuid;

const KEY: &str = "outdoor_folders";
const WALKS: Uuid = Uuid::from_u128(1);
const RIDES: Uuid = Uuid::from_u128(2);

fn own_key(user: Uuid) -> String {
    format!("{KEY}:{}", user.simple())
}

fn folders<const N: usize>(ids: [Uuid; N]) -> BTreeSet<Uuid> {
    ids.into()
}

#[test]
fn a_folder_is_ticked_and_unticked() {
    let dir = temp_dir("outdoor-ticks");
    let app = open(&dir);
    assert_eq!(app.outdoor_folders().unwrap(), folders([]));
    app.set_outdoor_folder(WALKS, true).unwrap();
    app.set_outdoor_folder(RIDES, true).unwrap();
    app.set_outdoor_folder(RIDES, true).unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([WALKS, RIDES]));

    drop(app);
    let app = open(&dir);
    app.set_outdoor_folder(WALKS, false).unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([RIDES]));
    app.set_outdoor_folder(RIDES, false).unwrap();
    // Nothing is left of it.
    assert_eq!(setting(&dir, KEY), None);
}

#[test]
fn each_account_has_its_own() {
    let (app, dir) = two_accounts("outdoor-accounts");
    app.set_outdoor_folder(WALKS, true).unwrap();
    switch(&app, kim());
    assert_eq!(app.outdoor_folders().unwrap(), folders([]));
    app.set_outdoor_folder(RIDES, true).unwrap();
    switch(&app, alex());
    assert_eq!(app.outdoor_folders().unwrap(), folders([WALKS]));

    app.lock().unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([]));
    let refused = app.set_outdoor_folder(WALKS, true);
    assert!(matches!(
        refused,
        Err(AppError::Storage(StorageError::NoOwner))
    ));

    switch(&app, kim());
    app.remove_account_from_device().unwrap();
    assert_eq!(setting(&dir, &own_key(kim())), None);
    assert!(setting(&dir, &own_key(alex())).is_some());
}

#[test]
fn an_account_takes_over_the_ticks_of_the_folders_it_got() {
    let dir = temp_dir("outdoor-takeover");
    let app = open(&dir);
    app.set_outdoor_folder(WALKS, true).unwrap();
    app.set_outdoor_folder(RIDES, true).unwrap();
    add_account(&dir, alex());
    switch(&app, alex());
    app.take_outdoor_folders(&folders([])).unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([]));

    // The other folder is still nobody's.
    app.take_outdoor_folders(&folders([WALKS])).unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([WALKS]));
    let left = setting(&dir, KEY).unwrap();
    assert!(left.contains(&RIDES.to_string()) && !left.contains(&WALKS.to_string()));

    // A tick taken away since does not come back.
    app.set_outdoor_folder(WALKS, false).unwrap();
    app.take_outdoor_folders(&folders([WALKS, RIDES])).unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([RIDES]));
    assert_eq!(setting(&dir, KEY), None);
}

#[test]
fn what_cannot_be_read_ticks_nothing() {
    let dir = temp_dir("outdoor-damaged");
    let app = open(&dir);
    set_setting(&dir, KEY, "[\"");
    assert_eq!(app.outdoor_folders().unwrap(), folders([]));
    app.set_outdoor_folder(WALKS, true).unwrap();
    assert_eq!(app.outdoor_folders().unwrap(), folders([WALKS]));
}
