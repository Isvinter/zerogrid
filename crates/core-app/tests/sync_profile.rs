//! Body data in the store of a sync round: a Trail (`a`) and a Base (`b`) of
//! the same user, more devices where needed, a real test server, rounds run
//! by hand. The server only ever holds them sealed with the key derived from
//! the password; devices with an old and a new key do not destroy each
//! other's data.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use common::open;
use common::sync::{PASSWORD, Unsigned, WIFI, World, now_ms, quiet};
use core_app::{App, AppError, AppKind, BodySync, SignIn};
use core_storage::{BodyRow, Storage};
use core_sync::content::ProfileData;
use core_sync::items::{Item, KIND_PROFILE};
use core_sync::link::{CodeLink, parse_code_link};
use core_sync::store::MAX_FILE_BYTES;
use core_track::{BodyFields, Sex};
use uuid::Uuid;

const NEW_PASSWORD: &str = "battery staple";
const DAY: i64 = 86_400_000;
/// Local midnight of two days in the past, so that no entry lies in the future.
const DAY_ONE: i64 = 1_700_000_000_000 - 1_700_000_000_000 % DAY;
const DAY_TWO: i64 = DAY_ONE + DAY;

fn fields(kg: f64) -> BodyFields {
    BodyFields {
        sex: Sex::Female,
        birth_year: Some(1987),
        height_cm: Some(168.0),
        bike_kg: 14.0,
        weight_kg: Some(kg),
    }
}

/// The weights of the history of `user` in the database of `dir`, by day.
fn history(dir: &std::path::Path, user: Uuid) -> Vec<(i64, f64)> {
    let row = body_row(&World::storage(dir, user)).unwrap();
    row.profile
        .weights
        .iter()
        .map(|w| (w.from_ms, w.kg))
        .collect()
}

fn body_row(storage: &Storage) -> Option<BodyRow> {
    storage.body().unwrap()
}

/// The entry of the body data at the server, if any.
fn server_body(world: &World) -> Option<Item> {
    world
        .server_item(world.user)
        .filter(|item| item.kind == KIND_PROFILE)
}

/// The mark of the key the server's entry is sealed with.
fn server_mark(world: &World) -> String {
    let data: ProfileData = serde_json::from_value(server_body(world).unwrap().data).unwrap();
    data.key
}

/// A clock tick, so that the next change is later than the last one.
fn later() {
    std::thread::sleep(std::time::Duration::from_millis(5));
}

/// A new Trail of alex in a folder of its own, signed in with `way`.
fn third_device(world: &World, name: &str, way: SignIn) -> (App, std::path::PathBuf) {
    let dir = world.dir.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    let app = open(&dir);
    core_app::testing::set_sync_manual(&app, true);
    app.set_app_kind(AppKind::Trail);
    app.set_account_server(&world.server.url).unwrap();
    app.sign_in(way, name, true).unwrap();
    (app, dir)
}

/// A new Trail of alex, added by a code from `b` ("Gerät hinzufügen").
fn added_by_code(world: &World, name: &str) -> (App, std::path::PathBuf) {
    let (link, _) = world.b.device_login_link().unwrap();
    let Some(CodeLink::Login { code, .. }) = parse_code_link(&link) else {
        panic!("{link}");
    };
    third_device(world, name, SignIn::DeviceCode { code })
}

/// `b` has body data at `DAY_ONE`, and `a` took them.
fn body_on_both(world: &World) {
    world.b.save_body(&fields(63.25), DAY_ONE).unwrap();
    world.round(&world.b);
    world.round(&world.a);
}

#[test]
fn body_travels_to_the_second_device() {
    let world = World::new("body-travels");
    let state = world.b.save_body(&fields(63.25), DAY_ONE).unwrap();
    assert_eq!(state.sync, BodySync::Ready);
    assert!(state.complete);
    assert_eq!(world.b.sync_status().unwrap().backlog.entries, 1);

    let report = world.round(&world.b);
    assert_eq!(report.pushed, 1, "{report:?}");
    assert_eq!(world.b.sync_status().unwrap().backlog.entries, 0);
    let report = world.round(&world.a);
    assert_eq!(report.taken, 1, "{report:?}");
    let state = world.a.body_state().unwrap();
    assert_eq!(state.fields, Some(fields(63.25)));
    assert!(state.complete);
    assert_eq!(state.sync, BodySync::Ready);
    assert_eq!(world.round(&world.a), quiet());
    // `b` takes back what it sent, as with every kind, and is quiet then.
    world.round(&world.b);
    assert_eq!(world.round(&world.b), quiet());

    // A change goes the same way.
    later();
    world.a.save_body(&fields(62.5), DAY_TWO).unwrap();
    world.round(&world.a);
    world.round(&world.b);
    assert_eq!(
        history(&world.b_dir, world.user),
        [(DAY_ONE, 63.25), (DAY_TWO, 62.5)]
    );
}

#[test]
fn server_holds_no_readable_body() {
    let world = World::new("body-sealed");
    body_on_both(&world);
    let item = server_body(&world).unwrap();
    assert_eq!(item.parent, None);
    let text = item.data.to_string();
    for shown in ["63.25", "1987", "168", "female"] {
        assert!(!text.contains(shown), "{shown} in {text}");
    }
    let data: ProfileData = serde_json::from_value(item.data).unwrap();
    assert_eq!(data.v, 1);
    assert_eq!(data.key.len(), 16);
}

#[test]
fn device_added_by_code_asks_for_the_password() {
    let world = World::new("body-by-code");
    body_on_both(&world);
    let (c, _dir) = added_by_code(&world, "c");
    assert_eq!(c.body_state().unwrap().sync, BodySync::NeedsPassword);
    let report = core_app::testing::sync_round(&c, world.user, WIFI, MAX_FILE_BYTES).unwrap();
    assert_eq!(report.pushed, 0, "{report:?}");
    let state = c.body_state().unwrap();
    assert_eq!(state.sync, BodySync::NeedsPassword);
    assert_eq!(state.fields, None);
    // Held, not waiting for a round.
    assert_eq!(c.sync_status().unwrap().backlog.entries, 0);

    let state = c.give_body_password(PASSWORD).unwrap();
    assert_eq!(state.sync, BodySync::Ready);
    assert_eq!(state.fields, Some(fields(63.25)));
    let report = core_app::testing::sync_round(&c, world.user, WIFI, MAX_FILE_BYTES).unwrap();
    assert_eq!(report.pushed, 0, "{report:?}");
}

#[test]
fn a_settled_key_is_no_longer_fresh() {
    let world = World::new("body-settled");
    let fresh = |dir: &std::path::Path| {
        let storage = World::storage(dir, world.user);
        storage.profile_key(world.user).unwrap().unwrap().1
    };
    // Made from the password at the sign-in.
    assert!(fresh(&world.b_dir) && fresh(&world.a_dir()));
    // The first round sees no entry at the server.
    world.round(&world.b);
    assert!(!fresh(&world.b_dir));
    world.b.save_body(&fields(63.25), DAY_ONE).unwrap();
    world.round(&world.b);
    // `a` sees an entry of its own key.
    world.round(&world.a);
    assert!(!fresh(&world.a_dir()));
}

#[test]
fn changing_the_password_reencrypts() {
    let world = World::new("body-new-password");
    body_on_both(&world);
    let before = server_mark(&world);
    world
        .a
        .change_account_password(PASSWORD, NEW_PASSWORD)
        .unwrap();
    let report = world.round(&world.a);
    assert_eq!(report.pushed, 1, "{report:?}");
    let after = server_mark(&world);
    assert_ne!(before, after);

    let report = world.round(&world.b);
    assert_eq!(report.pushed, 0, "{report:?}");
    let state = world.b.body_state().unwrap();
    assert_eq!(state.sync, BodySync::NeedsPassword);
    // Its own data stay and count.
    assert_eq!(state.fields, Some(fields(63.25)));
    assert_eq!(world.round(&world.b).pushed, 0);
    assert_eq!(server_mark(&world), after);

    let state = world.b.give_body_password(NEW_PASSWORD).unwrap();
    assert_eq!(state.sync, BodySync::Ready);
    assert_eq!(state.fields, Some(fields(63.25)));
    assert_eq!(world.round(&world.b).pushed, 0);
    assert_eq!(server_mark(&world), after);
}

#[test]
fn stale_device_with_a_change_does_not_overwrite() {
    let world = World::new("body-stale");
    body_on_both(&world);
    world
        .a
        .change_account_password(PASSWORD, NEW_PASSWORD)
        .unwrap();
    world.round(&world.a);
    let after = server_mark(&world);

    // `b` changes the weight before it fetched the new entry.
    later();
    world.b.save_body(&fields(64.0), DAY_TWO).unwrap();
    let report = world.round(&world.b);
    assert_eq!(report.pushed, 0, "{report:?}");
    assert_eq!(server_mark(&world), after);
    let state = world.b.body_state().unwrap();
    assert_eq!(state.sync, BodySync::NeedsPassword);
    assert_eq!(state.fields, Some(fields(64.0)));
    assert_eq!(world.b.sync_status().unwrap().backlog.entries, 0);

    world.b.give_body_password(NEW_PASSWORD).unwrap();
    let report = world.round(&world.b);
    assert_eq!(report.pushed, 1, "{report:?}");
    assert_eq!(server_mark(&world), after);
    world.round(&world.a);
    let both = [(DAY_ONE, 63.25), (DAY_TWO, 64.0)];
    assert_eq!(history(&world.b_dir, world.user), both);
    assert_eq!(history(&world.a_dir(), world.user), both);
}

/// The password forgotten: a new invitation, redeemed on a new Trail `c`.
fn reset(world: &World) -> (App, std::path::PathBuf) {
    let code = world
        .server
        .accounts()
        .unwrap()
        .invite("alex", now_ms())
        .unwrap();
    let way = SignIn::Invite {
        code,
        password: NEW_PASSWORD.into(),
    };
    third_device(world, "c", way)
}

#[test]
fn after_a_reset_a_fresh_device_says_unreadable() {
    let world = World::new("body-reset-new");
    body_on_both(&world);
    let before = server_mark(&world);
    let (c, _dir) = reset(&world);
    let report = core_app::testing::sync_round(&c, world.user, WIFI, MAX_FILE_BYTES).unwrap();
    assert_eq!(report.pushed, 0, "{report:?}");
    let state = c.body_state().unwrap();
    assert_eq!(state.sync, BodySync::Unreadable);
    assert_eq!(state.fields, None);
    assert_eq!(server_mark(&world), before);

    // Entered anew, they take the place of the unreadable entry.
    let state = c.save_body(&fields(70.0), DAY_TWO).unwrap();
    assert_eq!(state.sync, BodySync::Ready);
    let report = core_app::testing::sync_round(&c, world.user, WIFI, MAX_FILE_BYTES).unwrap();
    assert_eq!(report.pushed, 1, "{report:?}");
    assert_ne!(server_mark(&world), before);
}

#[test]
fn after_a_reset_the_old_device_keeps_its_history() {
    let world = World::new("body-reset-old");
    body_on_both(&world);
    let (c, c_dir) = reset(&world);
    let round_c = || core_app::testing::sync_round(&c, world.user, WIFI, MAX_FILE_BYTES).unwrap();
    round_c();
    later();
    c.save_body(&fields(70.0), DAY_TWO).unwrap();
    round_c();
    let new = server_mark(&world);

    // The old device cannot read the new entry and asks.
    let report = world.round(&world.b);
    assert_eq!(report.pushed, 0, "{report:?}");
    assert_eq!(world.b.body_state().unwrap().sync, BodySync::NeedsPassword);
    world.b.give_body_password(NEW_PASSWORD).unwrap();
    let report = world.round(&world.b);
    assert_eq!(report.pushed, 1, "{report:?}");
    assert_eq!(server_mark(&world), new);
    round_c();
    let both = [(DAY_ONE, 63.25), (DAY_TWO, 70.0)];
    assert_eq!(history(&world.b_dir, world.user), both);
    assert_eq!(history(&c_dir, world.user), both);
}

#[test]
fn wrong_password_is_refused_and_keeps_the_old_key() {
    let world = World::new("body-wrong-password");
    body_on_both(&world);
    let key = |dir: &std::path::Path| World::storage(dir, world.user).profile_key(world.user);
    let before = key(&world.b_dir).unwrap();
    let wrong = world.b.give_body_password("not the password").unwrap_err();
    assert!(matches!(wrong, AppError::WrongPassword), "{wrong:?}");
    assert_eq!(key(&world.b_dir).unwrap(), before);
    assert_eq!(world.b.body_state().unwrap().sync, BodySync::Ready);

    // Without a key it stays without one.
    let (c, c_dir) = added_by_code(&world, "c");
    let wrong = c.give_body_password("not the password").unwrap_err();
    assert!(matches!(wrong, AppError::WrongPassword), "{wrong:?}");
    assert_eq!(key(&c_dir).unwrap(), None);
    assert_eq!(c.body_state().unwrap().sync, BodySync::NeedsPassword);
}

#[test]
fn without_an_account_body_is_device_only() {
    let unsigned = Unsigned::new("body-no-account");
    let state = unsigned.a.save_body(&fields(63.25), DAY_ONE).unwrap();
    assert_eq!(state.sync, BodySync::DeviceOnly);
    assert_eq!(state.fields, Some(fields(63.25)));
    assert_eq!(unsigned.a.body_state().unwrap().sync, BodySync::DeviceOnly);

    // Taken over by the account at its sign-in, and sent.
    let world = unsigned.sign_in();
    let state = world.a.body_state().unwrap();
    assert_eq!(state.sync, BodySync::Ready);
    assert_eq!(state.fields, Some(fields(63.25)));
    let report = world.round(&world.a);
    assert_eq!(report.pushed, 1, "{report:?}");
    world.round(&world.b);
    assert_eq!(world.b.body_state().unwrap().fields, Some(fields(63.25)));
}

#[test]
fn second_account_in_base_sees_no_body() {
    let world = World::new("body-two-accounts");
    world.b.save_body(&fields(63.25), DAY_ONE).unwrap();
    world.round(&world.b);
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
    let state = world.b.body_state().unwrap();
    assert_eq!(state.fields, None);
    assert_eq!(state.sync, BodySync::Ready);
    let report = core_app::testing::sync_round(&world.b, kim, WIFI, MAX_FILE_BYTES).unwrap();
    assert_eq!(report.pushed, 0, "{report:?}");
    // Alex's round, with kim signed in, leaves kim's body data alone.
    world.round(&world.b);
    assert_eq!(world.b.body_state().unwrap().fields, None);

    world.b.save_body(&fields(55.0), DAY_ONE).unwrap();
    world.b.lock().unwrap();
    world.b.unlock(world.user, PASSWORD).unwrap();
    assert_eq!(world.b.body_state().unwrap().fields, Some(fields(63.25)));
}

#[test]
fn older_sync_level_fetches_anew() {
    let world = World::new("body-level");
    world.b.save_body(&fields(63.25), DAY_ONE).unwrap();
    world.round(&world.b);
    // `a`, as an older version, read past it.
    let last = world.server_items().iter().map(|i| i.seq).max().unwrap();
    let mut storage = world.a_storage();
    let mut row = storage.account(world.user).unwrap().unwrap();
    row.sync_level = 6;
    row.cursor = last;
    storage.save_account(&row).unwrap();

    let report = world.round(&world.a);
    assert_eq!(report.taken, 1, "{report:?}");
    assert_eq!(world.a.body_state().unwrap().fields, Some(fields(63.25)));
    let row = world.a_storage().account(world.user).unwrap().unwrap();
    assert_eq!(row.sync_level, 7);
}
