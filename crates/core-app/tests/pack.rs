//! Gear and packing modules of the current account (`App::pack_overview` and
//! the writing ways beside it).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};

use common::{open, temp_dir};
use core_app::{App, AppError, PackOverview};
use core_pack::{Category, Conditions, GearInput, ModuleInput, ModuleItem, PackError};
use core_storage::{AccountRow, GearFields, Storage, StorageError};
use uuid::Uuid;

fn gear(name: &str, category: Category, weight_g: Option<u32>) -> GearInput {
    GearInput {
        name: name.into(),
        category,
        weight_g,
        worn: false,
    }
}

fn module(name: &str, items: &[(Uuid, u32)]) -> ModuleInput {
    ModuleInput {
        name: name.into(),
        conditions: Conditions::default(),
        items: items
            .iter()
            .map(|&(gear, count)| ModuleItem { gear, count })
            .collect(),
    }
}

fn gear_names(overview: &PackOverview) -> Vec<&str> {
    overview
        .gear
        .iter()
        .map(|g| g.gear.fields.name.as_str())
        .collect()
}

fn module_names(overview: &PackOverview) -> Vec<&str> {
    overview
        .modules
        .iter()
        .map(|m| m.module.fields.name.as_str())
        .collect()
}

fn modules_of(overview: &PackOverview, id: Uuid) -> u32 {
    overview
        .gear
        .iter()
        .find(|g| g.gear.id == id)
        .unwrap()
        .modules
}

fn new_app(name: &str) -> (App, PathBuf) {
    let dir = temp_dir(&format!("pack-{name}"));
    let app = open(&dir);
    (app, dir)
}

/// The storage of the app in `dir`, without account, like the app's.
fn storage(dir: &Path) -> Storage {
    Storage::open(&dir.join("app.sqlite")).unwrap()
}

#[test]
fn overview_of_a_new_app_is_empty() {
    let (app, _dir) = new_app("empty");
    let overview = app.pack_overview().unwrap();
    assert!(overview.gear.is_empty());
    assert!(overview.modules.is_empty());
}

#[test]
fn gear_is_sorted_by_category_then_name() {
    let (app, _dir) = new_app("sorted");
    app.add_gear(gear("Zelt", Category::Overnight, None))
        .unwrap();
    app.add_gear(gear("regenjacke", Category::Clothing, None))
        .unwrap();
    app.add_gear(gear("Daunenjacke", Category::Clothing, None))
        .unwrap();

    let overview = app.pack_overview().unwrap();
    assert_eq!(gear_names(&overview), ["Daunenjacke", "regenjacke", "Zelt"]);
}

#[test]
fn modules_are_sorted_by_name() {
    let (app, _dir) = new_app("modules-sorted");
    app.add_module(module("Zelten", &[])).unwrap();
    app.add_module(module("bergtour", &[])).unwrap();
    app.add_module(module("Basis", &[])).unwrap();

    let overview = app.pack_overview().unwrap();
    assert_eq!(module_names(&overview), ["Basis", "bergtour", "Zelten"]);
}

#[test]
fn gear_counts_its_modules() {
    let (app, _dir) = new_app("counts");
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    let first = app.add_module(module("Basis", &[(jacket, 1)])).unwrap();
    app.add_module(module("Regen", &[(jacket, 1)])).unwrap();
    assert_eq!(modules_of(&app.pack_overview().unwrap(), jacket), 2);

    app.delete_module(first).unwrap();
    let overview = app.pack_overview().unwrap();
    assert_eq!(modules_of(&overview, jacket), 1);
    assert_eq!(module_names(&overview), ["Regen"]);
}

#[test]
fn module_view_has_weight_and_missing() {
    let (app, _dir) = new_app("weight");
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    let tube = app
        .add_gear(gear("Schlauch", Category::Tools, None))
        .unwrap();
    app.add_module(module("Rad", &[(jacket, 1), (tube, 2)]))
        .unwrap();

    let overview = app.pack_overview().unwrap();
    let weight = &overview.modules[0].weight;
    assert_eq!(weight.total_g, 310);
    assert_eq!(weight.missing, ["Schlauch"]);
    assert_eq!(weight.gear_count, 2);
}

#[test]
fn deleting_gear_drops_it_from_module_views() {
    let (app, dir) = new_app("delete-gear");
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    let tube = app
        .add_gear(gear("Schlauch", Category::Tools, None))
        .unwrap();
    let id = app
        .add_module(module("Rad", &[(jacket, 1), (tube, 2)]))
        .unwrap();

    app.delete_gear(tube).unwrap();
    let overview = app.pack_overview().unwrap();
    let view = &overview.modules[0];
    assert_eq!(view.module.fields.items.len(), 1);
    assert_eq!(view.weight.gear_count, 1);
    assert!(view.weight.missing.is_empty());

    // Saved again with what is shown, plus the deleted gear: it is not stored.
    let mut input = view.module.fields.clone();
    input.items.push(ModuleItem {
        gear: tube,
        count: 2,
    });
    app.update_module(id, input).unwrap();
    let stored = storage(&dir).list_modules().unwrap();
    assert!(!stored[0].data_json.contains(&tube.to_string()));
    assert!(stored[0].data_json.contains(&jacket.to_string()));
}

#[test]
fn unknown_gear_is_not_stored_in_a_new_module() {
    let (app, dir) = new_app("unknown-gear");
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    let unknown = Uuid::from_u128(0x5ee);
    app.add_module(module("Rad", &[(unknown, 1), (jacket, 1)]))
        .unwrap();

    let stored = storage(&dir).list_modules().unwrap();
    assert!(!stored[0].data_json.contains(&unknown.to_string()));
    let overview = app.pack_overview().unwrap();
    assert_eq!(overview.modules[0].module.fields.items.len(), 1);
}

#[test]
fn invalid_input_is_refused_and_writes_nothing() {
    let (app, _dir) = new_app("invalid");
    let error = app
        .add_gear(gear("  ", Category::Clothing, None))
        .unwrap_err();
    assert!(
        matches!(error, AppError::Pack(PackError::NameEmpty)),
        "{error:?}"
    );
    let error = app.add_module(module("", &[])).unwrap_err();
    assert!(
        matches!(error, AppError::Pack(PackError::NameEmpty)),
        "{error:?}"
    );

    let overview = app.pack_overview().unwrap();
    assert!(overview.gear.is_empty());
    assert!(overview.modules.is_empty());
}

#[test]
fn input_errors_have_their_own_codes() {
    // Trail gets these through core-ffi, which passes `AppError::code` on.
    for (error, code) in [
        (PackError::NameEmpty, "pack_name_empty"),
        (PackError::NameTooLong, "pack_name_long"),
        (PackError::Weight, "pack_weight"),
        (PackError::Count, "pack_count"),
        (PackError::Elevation, "pack_elevation"),
        (PackError::TooManyItems, "pack_too_many"),
    ] {
        assert_eq!(error.code(), code);
        assert_eq!(AppError::from(error).code(), code);
    }
}

#[test]
fn invalid_update_keeps_the_gear() {
    let (app, _dir) = new_app("invalid-update");
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    let error = app
        .update_gear(jacket, gear("Jacke", Category::Clothing, Some(0)))
        .unwrap_err();
    assert!(
        matches!(error, AppError::Pack(PackError::Weight)),
        "{error:?}"
    );

    app.update_gear(jacket, gear(" Regenjacke ", Category::Clothing, Some(300)))
        .unwrap();
    let overview = app.pack_overview().unwrap();
    assert_eq!(gear_names(&overview), ["Regenjacke"]);
    assert_eq!(overview.gear[0].gear.fields.weight_g, Some(300));
}

/// `rev` and time of change of every piece of gear and module, in the order made.
fn changes(dir: &Path) -> Vec<(Uuid, i64, i64)> {
    let storage = storage(dir);
    let gear = storage.list_gear().unwrap();
    let modules = storage.list_modules().unwrap();
    gear.iter()
        .map(|g| (g.id, g.rev, g.updated_at_ms))
        .chain(modules.iter().map(|m| (m.id, m.rev, m.updated_at_ms)))
        .collect()
}

#[test]
fn saving_without_a_change_writes_nothing() {
    let (app, dir) = new_app("unchanged");
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    let tube = app
        .add_gear(gear("Schlauch", Category::Tools, None))
        .unwrap();
    let bike = app
        .add_module(module("Rad", &[(jacket, 1), (tube, 2)]))
        .unwrap();
    let before = changes(&dir);

    // As the form sends it back: the name untrimmed, gear that is gone.
    app.update_gear(jacket, gear(" Jacke ", Category::Clothing, Some(310)))
        .unwrap();
    app.update_module(
        bike,
        module(" Rad ", &[(jacket, 1), (tube, 2), (Uuid::now_v7(), 1)]),
    )
    .unwrap();
    assert_eq!(changes(&dir), before);

    app.update_gear(jacket, gear("Jacke", Category::Clothing, Some(300)))
        .unwrap();
    app.update_module(bike, module("Rad", &[(jacket, 2), (tube, 2)]))
        .unwrap();
    let after = changes(&dir);
    let revs = |c: &[(Uuid, i64, i64)]| c.iter().map(|&(id, rev, _)| (id, rev)).collect::<Vec<_>>();
    assert_eq!(revs(&after), [(jacket, 2), (tube, 1), (bike, 2)]);
    assert!(after[0].2 > before[0].2 && after[2].2 > before[2].2);

    // Gone stays gone, also unchanged.
    app.delete_gear(tube).unwrap();
    let unknown = Uuid::now_v7();
    for id in [tube, unknown] {
        let error = app
            .update_gear(id, gear("Schlauch", Category::Tools, None))
            .unwrap_err();
        assert!(
            matches!(error, AppError::Storage(StorageError::NotFound(found)) if found == id),
            "{error:?}"
        );
    }
    app.delete_module(bike).unwrap();
    let error = app
        .update_module(bike, module("Rad", &[(jacket, 2)]))
        .unwrap_err();
    assert!(
        matches!(error, AppError::Storage(StorageError::NotFound(found)) if found == bike),
        "{error:?}"
    );
}

#[test]
fn duplicate_names_are_allowed() {
    let (app, _dir) = new_app("duplicates");
    let a = app
        .add_gear(gear("Socken", Category::Clothing, Some(50)))
        .unwrap();
    let b = app
        .add_gear(gear("Socken", Category::Clothing, Some(60)))
        .unwrap();
    assert_ne!(a, b);
    assert_eq!(
        gear_names(&app.pack_overview().unwrap()),
        ["Socken", "Socken"]
    );
}

#[test]
fn unreadable_module_is_left_out() {
    let (app, dir) = new_app("unreadable");
    app.add_module(module("Gut", &[])).unwrap();
    let mut storage = storage(&dir);
    storage.save_module("Kaputt", "{", 1).unwrap();
    storage
        .save_module("Neuer", r#"{"format":2,"conditions":{},"items":[]}"#, 1)
        .unwrap();
    drop(storage);

    let overview = app.pack_overview().unwrap();
    assert_eq!(module_names(&overview), ["Gut"]);
}

#[test]
fn unknown_category_reads_as_other() {
    let (app, dir) = new_app("unknown-category");
    storage(&dir)
        .save_gear(
            &GearFields {
                name: "Ding",
                category: "spaceship",
                weight_g: Some(5),
                worn: false,
            },
            1,
        )
        .unwrap();
    app.add_gear(gear("Apfel", Category::Food, None)).unwrap();

    let overview = app.pack_overview().unwrap();
    assert_eq!(gear_names(&overview), ["Apfel", "Ding"]);
    assert_eq!(overview.gear[1].gear.fields.category, Category::Other);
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
fn overview_is_per_account() {
    let (app, dir) = new_app("per-account");
    add_account(&dir, alex());
    add_account(&dir, kim());
    switch(&app, alex());
    let jacket = app
        .add_gear(gear("Jacke", Category::Clothing, Some(310)))
        .unwrap();
    app.add_module(module("Basis", &[(jacket, 1)])).unwrap();

    switch(&app, kim());
    let overview = app.pack_overview().unwrap();
    assert!(overview.gear.is_empty());
    assert!(overview.modules.is_empty());
    app.add_gear(gear("Mütze", Category::Clothing, None))
        .unwrap();
    assert_eq!(gear_names(&app.pack_overview().unwrap()), ["Mütze"]);

    switch(&app, alex());
    let overview = app.pack_overview().unwrap();
    assert_eq!(gear_names(&overview), ["Jacke"]);
    assert_eq!(module_names(&overview), ["Basis"]);

    app.lock().unwrap();
    let overview = app.pack_overview().unwrap();
    assert!(overview.gear.is_empty());
    assert!(overview.modules.is_empty());
}
