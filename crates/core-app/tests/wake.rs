//! A phone asks the server to wake it through Apple: the switch kept on the
//! device, whether the server wakes this app, and the registration itself.
//! The server talks to a stand-in for Apple, never to the real one.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::{ACCOUNT_PASSWORD, open, temp_dir};
use core_app::{App, AppError, SignIn, SyncError};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use rusqlite::Connection;
use zerogrid_server::Config;
use zerogrid_server::config::{ApnsHosts, Apple};
use zerogrid_server::testing::{FakeApple, RunningServer, spawn};

const TOPIC: &str = "de.zeibig.zerogrid.trail";
const TOKEN: &str = "ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12ab12";
const KEY: &str = "cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34cd34";

/// Fields drop in this order: the server before the stand-in it calls.
struct World {
    server: RunningServer,
    _apple: Option<FakeApple>,
    dir: std::path::PathBuf,
}

/// A server with accounts, that wakes `TOPIC` through a stand-in for Apple
/// if `with_apple`.
fn start(name: &str, with_apple: bool) -> World {
    let dir = temp_dir(&format!("wake-{name}"));
    let apple = with_apple.then(|| FakeApple::start().unwrap());
    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .unwrap();
    let key_file = dir.join("AuthKey_TEST.p8");
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        STANDARD.encode(pkcs8.as_ref())
    );
    std::fs::write(&key_file, pem).unwrap();
    let config = Config {
        listen: "127.0.0.1:0".parse().unwrap(),
        library: dir.join("library"),
        upload_key: zerogrid_server::new_key().unwrap(),
        keep_old_hours: 24,
        min_free_mb: 0,
        data: Some(dir.join("data")),
        public_url: None,
        apple: apple.as_ref().map(|fake| Apple {
            key_file,
            key_id: "KEYID12345".into(),
            team_id: "TEAMID6789".into(),
            topic: TOPIC.into(),
            hosts: ApnsHosts {
                production: fake.url.clone(),
                sandbox: fake.url.clone(),
            },
        }),
        calls: None,
    };
    World {
        server: spawn(config).unwrap(),
        _apple: apple,
        dir,
    }
}

impl World {
    /// A phone signed in as `login`, in its own folder.
    fn phone(&self, login: &str) -> (App, String) {
        let app = open(&self.dir.join(login));
        app.set_app_kind(core_app::AppKind::Trail);
        app.set_account_server(&self.server.url).unwrap();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap();
        let code = self
            .server
            .accounts()
            .unwrap()
            .add_user(login, login, i64::try_from(now.as_millis()).unwrap())
            .unwrap();
        let way = SignIn::Invite {
            code,
            password: ACCOUNT_PASSWORD.into(),
        };
        let info = app.sign_in(way, "Trail", true).unwrap();
        (app, info.server)
    }

    fn registrations(&self) -> i64 {
        let db = Connection::open(self.dir.join("data").join("zerogrid.sqlite")).unwrap();
        db.query_row("SELECT COUNT(*) FROM push_devices", [], |r| r.get(0))
            .unwrap()
    }

    fn requests(&self) -> usize {
        let lines = self.server.log_lines();
        lines.iter().filter(|l| l.contains("/api/")).count()
    }
}

#[test]
fn the_switch_is_on_until_turned_off() {
    let dir = temp_dir("wake-switch");
    let app = open(&dir);
    assert!(app.push_wanted().unwrap());
    app.push_set_wanted(false).unwrap();
    assert!(!app.push_wanted().unwrap());
    drop(app);
    let again = open(&dir);
    assert!(!again.push_wanted().unwrap());
    again.push_set_wanted(true).unwrap();
    assert!(again.push_wanted().unwrap());
    drop(again);
    assert!(open(&dir).push_wanted().unwrap());
}

#[test]
fn the_server_is_named_only_if_it_wakes_this_app() {
    let waking = start("names-yes", true);
    let (phone, address) = waking.phone("alex");
    assert_eq!(phone.push_server(TOPIC.into()).unwrap(), Some(address));
    // Another app id: the server would refuse the registration.
    let other = "de.zeibig.zerogrid.base";
    assert_eq!(phone.push_server(other.into()).unwrap(), None);

    let silent = start("names-no", false);
    let (phone, _) = silent.phone("alex");
    assert_eq!(phone.push_server(TOPIC.into()).unwrap(), None);
}

#[test]
fn the_last_answer_is_known_without_the_server() {
    let world = start("known", true);
    let (phone, address) = world.phone("alex");
    // Not asked yet.
    assert_eq!(phone.push_server_known().unwrap(), None);
    phone.push_server(TOPIC.into()).unwrap();
    let before = world.requests();
    assert_eq!(phone.push_server_known().unwrap(), Some(address.clone()));
    assert_eq!(world.requests(), before);

    // Kept over a start, and while the server is away.
    drop(phone);
    let World {
        server,
        _apple,
        dir,
    } = world;
    drop(server);
    let phone = open(&dir.join("alex"));
    phone.set_app_kind(core_app::AppKind::Trail);
    phone.resume_account().unwrap();
    assert!(phone.push_server(TOPIC.into()).is_err());
    assert_eq!(phone.push_server_known().unwrap(), Some(address));

    // It belongs to the account's server: nothing without an access.
    phone.sign_out_device(true).unwrap();
    assert_eq!(phone.push_server_known().unwrap(), None);
}

#[test]
fn a_server_that_stops_waking_is_forgotten() {
    let world = start("forgotten", true);
    let (phone, _) = world.phone("alex");
    phone.push_server(TOPIC.into()).unwrap();
    phone.push_server("de.example.other".into()).unwrap();
    assert_eq!(phone.push_server_known().unwrap(), None);
}

#[test]
fn register_and_unregister_reach_the_server() {
    let world = start("register", true);
    let (phone, _) = world.phone("alex");
    assert_eq!(world.registrations(), 0);
    phone
        .push_register(TOKEN.into(), true, TOPIC.into(), KEY.into())
        .unwrap();
    assert_eq!(world.registrations(), 1);
    // Again replaces, not adds.
    phone
        .push_register(TOKEN.into(), false, TOPIC.into(), KEY.into())
        .unwrap();
    assert_eq!(world.registrations(), 1);

    let error = phone
        .push_register(TOKEN.into(), true, "de.example.other".into(), KEY.into())
        .unwrap_err();
    assert!(matches!(error, AppError::Sync(SyncError::WrongTopic)));
    assert_eq!(world.registrations(), 1);

    phone.push_unregister().unwrap();
    assert_eq!(world.registrations(), 0);
    phone.push_unregister().unwrap();
}

#[test]
fn without_access_nothing_is_asked() {
    let world = start("no-access", true);
    // A phone that never signed in, with the server's address set.
    let unsigned = open(&world.dir.join("unsigned"));
    unsigned.set_account_server(&world.server.url).unwrap();
    let (signed_out, _) = world.phone("alex");
    signed_out.sign_out_device(true).unwrap();

    let before = world.requests();
    for phone in [&unsigned, &signed_out] {
        let error = phone.push_server(TOPIC.into()).unwrap_err();
        assert!(matches!(error, AppError::NotSignedIn), "{error:?}");
        let error = phone
            .push_register(TOKEN.into(), true, TOPIC.into(), KEY.into())
            .unwrap_err();
        assert!(matches!(error, AppError::NotSignedIn), "{error:?}");
        phone.push_unregister().unwrap();
    }
    assert_eq!(world.requests(), before);
    assert_eq!(world.registrations(), 0);
}
