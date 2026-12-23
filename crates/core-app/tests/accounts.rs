//! Accounts on the device: signing in, locking, unlocking and taking over the
//! entries without owner, against a real test server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use common::{open, temp_dir};
use core_app::{
    AccountInfo, AppError, AppKind, OwnedCounts, SessionState, SignIn, SyncError, Unlocked,
};
use core_pack::{Category, Conditions, GearInput, ModuleInput, ModuleItem};
use core_storage::{Scope, Storage};
use core_sync::client::AccountClient;
use core_sync::wire::{AppKind as WireApp, ChangePassword, Login, NewDevice, Session};
use core_track::Activity;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::accounts::Accounts;
use zerogrid_server::testing::{RunningServer, spawn};

const PASSWORD: &str = "correct horse";
const OTHER_PASSWORD: &str = "battery staple";

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Tour</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

fn now_ms() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_millis()).unwrap()
}

/// A server with accounts, in a throwaway folder.
struct Server {
    running: RunningServer,
}

impl Server {
    fn start(dir: &Path) -> Server {
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("data")),
            public_url: None,
            apple: None,
            calls: None,
        };
        Server {
            running: spawn(config).unwrap(),
        }
    }

    fn url(&self) -> String {
        self.running.url.clone()
    }

    fn accounts(&self) -> Arc<Accounts> {
        self.running.accounts().unwrap()
    }

    /// An invitation code for a new user.
    fn invite(&self, login: &str) -> String {
        let display = format!("{}{}", login[..1].to_uppercase(), &login[1..]);
        self.accounts().add_user(login, &display, now_ms()).unwrap()
    }

    fn client(&self) -> AccountClient {
        AccountClient::new(&self.running.url).unwrap()
    }

    /// A session of `login` on a second device.
    fn second_device(&self, login: &str, password: &str) -> Session {
        self.client()
            .login(&Login {
                login: login.into(),
                password: password.into(),
                device: NewDevice {
                    name: "second".into(),
                    app: WireApp::Base,
                },
            })
            .unwrap()
    }

    /// The names of the devices `session`'s user has.
    fn device_names(&self, session: &Session) -> Vec<String> {
        let devices = self.client().devices(&session.token).unwrap();
        devices.into_iter().map(|device| device.name).collect()
    }

    /// Requests to the account interface so far.
    fn account_requests(&self) -> Vec<String> {
        let lines = self.running.log_lines();
        lines.into_iter().filter(|l| l.contains("/api/")).collect()
    }
}

struct World {
    dir: PathBuf,
}

impl World {
    fn new(name: &str) -> World {
        let dir = temp_dir(&format!("accounts-{name}"));
        std::fs::create_dir_all(dir.join("app")).unwrap();
        World { dir }
    }

    fn server(&self, name: &str) -> Server {
        let dir = self.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        Server::start(&dir)
    }

    fn app_dir(&self) -> PathBuf {
        self.dir.join("app")
    }

    fn app(&self) -> core_app::App {
        open(&self.app_dir())
    }

    fn other_app(&self, name: &str) -> core_app::App {
        let dir = self.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        open(&dir)
    }
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn invite(code: &str, password: &str) -> SignIn {
    SignIn::Invite {
        code: code.into(),
        password: password.into(),
    }
}

fn password(login: &str, password: &str) -> SignIn {
    SignIn::Password {
        login: login.into(),
        password: password.into(),
    }
}

/// Signs `login` in with a new invitation and `PASSWORD`.
fn join(app: &core_app::App, server: &Server, login: &str) -> AccountInfo {
    let code = server.invite(login);
    app.sign_in(invite(&code, PASSWORD), "Base", true).unwrap()
}

fn tour(app: &core_app::App) -> Uuid {
    app.import_gpx(GPX, None).unwrap()[0].id
}

const T0: i64 = 1_800_000_000_000;

fn fix(i: i64) -> core_location::Fix {
    core_location::Fix {
        lat: 47.0 + i as f64 * 5.0 / 111_195.08,
        lon: 11.0,
        ele: Some(700.0),
        time_ms: T0 + i * 5000,
        h_accuracy_m: Some(4.0),
        speed_mps: None,
        course_deg: None,
    }
}

fn tours(app: &core_app::App) -> Vec<Uuid> {
    let tracks = app.list_tracks().unwrap();
    let mut ids: Vec<Uuid> = tracks.into_iter().map(|track| track.id).collect();
    ids.sort();
    ids
}

#[test]
fn first_sign_in_takes_over_after_asking() {
    let world = World::new("claim");
    let server = world.server("server");
    {
        let mut storage = Storage::open(&world.app_dir().join("app.sqlite")).unwrap();
        storage
            .save_route("Route", "hike", 1000.0, None, "{}", 1)
            .unwrap();
    }
    let app = world.app();
    let first = tour(&app);
    let second = tour(&app);
    assert_eq!(app.accounts().unwrap().state, SessionState::NoAccounts);
    let counts = OwnedCounts {
        tours: 2,
        routes: 1,
        flights: 0,
        ..OwnedCounts::default()
    };
    assert_eq!(app.accounts().unwrap().unowned, Some(counts));
    app.set_account_server(&server.url()).unwrap();
    let code = server.invite("alex");

    let refused = app.sign_in(invite(&code, PASSWORD), "Base", false);
    match refused {
        Err(AppError::ClaimNeeded(asked)) => assert_eq!(asked, counts),
        other => panic!("{other:?}"),
    }
    assert_eq!(refused.unwrap_err().code(), "account_claim_needed");
    // Nothing went to the server: no device came to be, the code is unused.
    assert_eq!(server.account_requests(), Vec::<String>::new());
    assert_eq!(app.accounts().unwrap().state, SessionState::NoAccounts);

    let info = app.sign_in(invite(&code, PASSWORD), "Base", true).unwrap();
    assert_eq!(
        (info.login.as_str(), info.display.as_str()),
        ("alex", "Alex")
    );
    assert!(info.connected);
    assert_eq!(info.server, server.url());
    let mut expected = vec![first, second];
    expected.sort();
    assert_eq!(tours(&app), expected);
    let overview = app.accounts().unwrap();
    assert_eq!(overview.state, SessionState::SignedIn);
    assert_eq!(overview.current, Some(info.clone()));
    assert_eq!(overview.accounts, vec![info]);
    assert_eq!(overview.unowned, None);
    let session = server.second_device("alex", PASSWORD);
    assert!(server.device_names(&session).contains(&"Base".to_owned()));
}

#[test]
fn first_sign_in_asks_for_gear_alone() {
    let world = World::new("claim-gear");
    let server = world.server("server");
    let app = world.app();
    let gear = app
        .add_gear(GearInput {
            name: "Regenjacke".into(),
            category: Category::Clothing,
            weight_g: Some(310),
            worn: false,
        })
        .unwrap();
    app.add_module(ModuleInput {
        name: "Regen".into(),
        conditions: Conditions::default(),
        items: vec![ModuleItem { gear, count: 1 }],
    })
    .unwrap();
    let counts = OwnedCounts {
        gear: 1,
        modules: 1,
        ..OwnedCounts::default()
    };
    assert_eq!(app.accounts().unwrap().unowned, Some(counts));
    app.set_account_server(&server.url()).unwrap();
    let code = server.invite("alex");

    match app.sign_in(invite(&code, PASSWORD), "Base", false) {
        Err(AppError::ClaimNeeded(asked)) => assert_eq!(asked, counts),
        other => panic!("{other:?}"),
    }
    assert_eq!(app.accounts().unwrap().state, SessionState::NoAccounts);

    app.sign_in(invite(&code, PASSWORD), "Base", true).unwrap();
    let overview = app.pack_overview().unwrap();
    assert_eq!((overview.gear.len(), overview.modules.len()), (1, 1));
    assert_eq!(app.accounts().unwrap().unowned, None);
}

#[test]
fn two_accounts_see_their_own() {
    let world = World::new("two");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    let alex_tour = tour(&app);
    app.lock().unwrap();
    join(&app, &server, "kim");
    assert_eq!(tours(&app), Vec::<Uuid>::new());
    let kim_tour = tour(&app);
    assert_eq!(tours(&app), vec![kim_tour]);
    app.lock().unwrap();
    assert_eq!(
        app.unlock(alex.user_id, PASSWORD).unwrap(),
        Unlocked::Online
    );
    assert_eq!(tours(&app), vec![alex_tour]);
    assert_eq!(
        app.accounts().unwrap().current.unwrap().user_id,
        alex.user_id
    );
}

#[test]
fn locked_shows_nothing() {
    let world = World::new("locked");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    join(&app, &server, "alex");
    tour(&app);
    app.lock().unwrap();
    join(&app, &server, "kim");
    tour(&app);
    app.lock().unwrap();

    assert_eq!(tours(&app), Vec::<Uuid>::new());
    let recording = app.start_recording(Activity::Hike).unwrap_err();
    assert_eq!(recording.code(), "account_not_signed_in", "{recording}");
    let import = app.import_gpx(GPX, None).unwrap_err();
    assert_eq!(import.code(), "account_not_signed_in", "{import}");
    let overview = app.accounts().unwrap();
    assert_eq!(overview.state, SessionState::SignedOut);
    assert_eq!(overview.current, None);
    let logins: Vec<&str> = overview.accounts.iter().map(|a| &a.login[..]).collect();
    assert_eq!(logins, ["alex", "kim"]);
}

#[test]
fn reopen_starts_signed_out() {
    let world = World::new("reopen");
    let server = world.server("server");
    let alex = {
        let app = world.app();
        app.set_account_server(&server.url()).unwrap();
        let alex = join(&app, &server, "alex");
        tour(&app);
        alex
    };
    let app = world.app();
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedOut);
    assert_eq!(tours(&app), Vec::<Uuid>::new());
    assert_eq!(
        app.unlock(alex.user_id, PASSWORD).unwrap(),
        Unlocked::Online
    );
    assert_eq!(tours(&app).len(), 1);
}

/// The time of the last sign-in of each account, as a reopened app reads it.
fn last_logins(world: &World) -> Vec<(String, i64)> {
    let app = world.app();
    let accounts = app.accounts().unwrap().accounts;
    accounts
        .into_iter()
        .map(|account| (account.login, account.last_login_at.unwrap()))
        .collect()
}

/// The login of the account signed in last, as a reopened app tells it.
fn newest(world: &World) -> String {
    let logins = last_logins(world);
    logins.into_iter().max_by_key(|(_, at)| *at).unwrap().0
}

/// Every way in counts as a sign-in: a new one, unlocking at the server,
/// offline and while the address names another server. The page picks by it.
#[test]
fn the_last_sign_in_is_known_after_reopening() {
    let world = World::new("last-login");
    let server = world.server("server");
    let other = world.server("other");
    let (alex, kim) = {
        let app = world.app();
        app.set_account_server(&server.url()).unwrap();
        let alex = join(&app, &server, "alex");
        app.lock().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let kim = join(&app, &server, "kim");
        app.lock().unwrap();
        (alex, kim)
    };
    assert!(alex.last_login_at.is_some());
    assert_eq!(newest(&world), "kim");

    let unlock = |user: Uuid, wanted: Unlocked| {
        std::thread::sleep(std::time::Duration::from_millis(5));
        let app = world.app();
        assert_eq!(app.unlock(user, PASSWORD).unwrap(), wanted);
        app.lock().unwrap();
    };
    unlock(alex.user_id, Unlocked::Online);
    assert_eq!(newest(&world), "alex");

    world.app().set_account_server(&other.url()).unwrap();
    unlock(kim.user_id, Unlocked::OtherServer);
    assert_eq!(newest(&world), "kim");

    world.app().set_account_server(&server.url()).unwrap();
    drop(server);
    unlock(alex.user_id, Unlocked::Offline);
    assert_eq!(newest(&world), "alex");
}

#[test]
fn resume_account_opens_the_one_account() {
    let world = World::new("resume");
    let server = world.server("server");
    let trail = |world: &World| {
        let app = world.app();
        app.set_app_kind(AppKind::Trail);
        app
    };
    let first = {
        let app = trail(&world);
        // Trail's address is that of its map server.
        app.set_server_source(&server.url()).unwrap();
        assert_eq!(app.account_server().unwrap(), server.url());
        let code = server.invite("alex");
        app.sign_in(invite(&code, PASSWORD), "iPhone", true)
            .unwrap();
        tour(&app)
    };
    let app = trail(&world);
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedOut);
    let overview = app.resume_account().unwrap();
    assert_eq!(overview.state, SessionState::SignedIn);
    assert!(overview.current.unwrap().connected);
    assert_eq!(tours(&app), vec![first]);

    app.sign_out_device(true).unwrap();
    let overview = app.accounts().unwrap();
    assert_eq!(overview.state, SessionState::SignedIn);
    assert!(!overview.current.unwrap().connected);
    assert_eq!(tours(&app), vec![first]);
    let session = server.second_device("alex", PASSWORD);
    assert!(!server.device_names(&session).contains(&"iPhone".to_owned()));
    drop(app);

    let app = trail(&world);
    let overview = app.resume_account().unwrap();
    assert_eq!(overview.state, SessionState::SignedIn);
    assert!(!overview.current.unwrap().connected);
    assert_eq!(tours(&app), vec![first]);
}

#[test]
fn resume_without_an_account_changes_nothing() {
    let world = World::new("resume-none");
    let app = world.app();
    app.set_app_kind(AppKind::Trail);
    let first = tour(&app);
    let overview = app.resume_account().unwrap();
    assert_eq!(overview.state, SessionState::NoAccounts);
    assert_eq!(tours(&app), vec![first]);
}

#[test]
fn unlock_online_offline_wrong() {
    let world = World::new("unlock");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    app.lock().unwrap();

    let wrong = app.unlock(alex.user_id, "not the password").unwrap_err();
    assert!(matches!(wrong, AppError::WrongPassword), "{wrong:?}");
    assert_eq!(wrong.code(), "account_wrong_password");
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedOut);
    assert_eq!(
        app.unlock(alex.user_id, PASSWORD).unwrap(),
        Unlocked::Online
    );
    app.lock().unwrap();

    // Changed on another device: the server decides, not the old local value.
    let session = server.second_device("alex", PASSWORD);
    let change = ChangePassword {
        old: PASSWORD.into(),
        new: OTHER_PASSWORD.into(),
    };
    server
        .client()
        .change_password(&session.token, &change)
        .unwrap();
    let old = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    assert!(matches!(old, AppError::WrongPassword), "{old:?}");
    let new = app.unlock(alex.user_id, OTHER_PASSWORD).unwrap();
    assert_eq!(new, Unlocked::Online);
    app.lock().unwrap();

    drop(server);
    let old = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    assert!(matches!(old, AppError::WrongPassword), "{old:?}");
    let offline = app.unlock(alex.user_id, OTHER_PASSWORD).unwrap();
    assert_eq!(offline, Unlocked::Offline);
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedIn);
}

#[test]
fn unicode_password_unlocks_offline() {
    let world = World::new("unicode");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let decomposed = "pa\u{0308}sswort lang";
    let composed = "p\u{00e4}sswort lang";
    let code = server.invite("alex");
    let alex = app
        .sign_in(invite(&code, decomposed), "Base", true)
        .unwrap();
    app.lock().unwrap();
    assert_eq!(
        app.unlock(alex.user_id, composed).unwrap(),
        Unlocked::Online
    );
    app.lock().unwrap();
    drop(server);
    assert_eq!(
        app.unlock(alex.user_id, composed).unwrap(),
        Unlocked::Offline
    );
}

#[test]
fn device_removed_at_the_server() {
    let world = World::new("removed");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    let first = tour(&app);
    app.lock().unwrap();

    let session = server.second_device("alex", PASSWORD);
    let client = server.client();
    let devices = client.devices(&session.token).unwrap();
    let base = devices.iter().find(|d| d.name == "Base").unwrap();
    client.remove_device(&session.token, base.id).unwrap();

    let gone = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    assert!(matches!(gone, AppError::AccountGone), "{gone:?}");
    let overview = app.accounts().unwrap();
    assert_eq!(overview.state, SessionState::SignedOut);
    assert!(!overview.accounts[0].connected);
    // Without access, nothing is sent and nothing is opened.
    let again = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    assert!(matches!(again, AppError::AccountGone), "{again:?}");

    let info = app
        .sign_in(password(" Alex ", PASSWORD), "Base", false)
        .unwrap();
    assert_eq!(info.user_id, alex.user_id);
    assert!(info.connected);
    assert_eq!(tours(&app), vec![first]);
    assert_eq!(app.accounts().unwrap().accounts.len(), 1);
}

#[test]
fn disabled_account() {
    let world = World::new("disabled");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    app.lock().unwrap();
    server.accounts().set_disabled("alex", true).unwrap();
    let disabled = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    assert!(
        matches!(disabled, AppError::AccountDisabled),
        "{disabled:?}"
    );
    assert_eq!(disabled.code(), "account_disabled");
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedOut);
}

#[test]
fn other_server_address() {
    let world = World::new("other-server");
    let server = world.server("server");
    let other = world.server("other");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    app.lock().unwrap();

    // The same address written otherwise is the same server.
    let port = server
        .url()
        .rsplit(':')
        .next()
        .unwrap()
        .trim_end_matches('/')
        .to_owned();
    let written = app
        .set_account_server(&format!(" HTTP://127.0.0.1:{port}"))
        .unwrap();
    assert_eq!(written, server.url());
    assert_eq!(
        app.unlock(alex.user_id, PASSWORD).unwrap(),
        Unlocked::Online
    );
    app.lock().unwrap();

    app.set_account_server(&other.url()).unwrap();
    let before = server.account_requests().len();
    assert_eq!(
        app.unlock(alex.user_id, PASSWORD).unwrap(),
        Unlocked::OtherServer
    );
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedIn);
    let wrong = app.unlock(alex.user_id, "not the password").unwrap_err();
    assert!(matches!(wrong, AppError::WrongPassword), "{wrong:?}");
    let sent = other.running.log_lines();
    assert!(
        !sent
            .iter()
            .any(|l| l.contains("/api/v1/password/check") || l.contains("/api/v1/me")),
        "{sent:?}"
    );
    assert_eq!(server.account_requests().len(), before);
}

#[test]
fn publish_and_accounts_normalise_alike() {
    let world = World::new("normalise");
    let app = world.app();
    let account_form = |input: &str| core_sync::text::normalize_address(input).unwrap();
    // The forms of Task 1 without a path: the same string.
    for input in [
        "10.8.0.1:8770",
        "http://10.8.0.1:8770",
        " http://10.8.0.1:8770/ ",
    ] {
        let publish = app.set_publish_target(input, "").unwrap().address;
        assert_eq!(publish, account_form(input), "{input:?}");
        assert_eq!(app.account_server().unwrap(), publish, "{input:?}");
        assert_eq!(app.set_account_server(input).unwrap(), publish, "{input:?}");
        assert_eq!(app.publish_target().unwrap().address, publish);
    }
    // With a path, accounts take scheme and host of what publishing stored.
    for input in [
        "http://10.8.0.1:8770/catalog.json",
        "https://maps.example/zerogrid//",
        "HTTPS://Example.ORG/Path",
    ] {
        let stored = app.set_publish_target(input, "").unwrap().address;
        assert_eq!(
            app.account_server().unwrap(),
            account_form(&stored),
            "{input:?}"
        );
    }

    // The same host for the accounts keeps the path of publishing.
    app.set_publish_target("https://maps.example/zerogrid/", "")
        .unwrap();
    let written = app.set_account_server(" HTTPS://maps.example").unwrap();
    assert_eq!(written, "https://maps.example/");
    assert_eq!(
        app.publish_target().unwrap().address,
        "https://maps.example/zerogrid/"
    );
    // Another one is stored the way publishing stores it.
    let written = app.set_account_server("10.8.0.2:8770").unwrap();
    assert_eq!(written, "http://10.8.0.2:8770/");
    assert_eq!(
        app.publish_target().unwrap().address,
        "http://10.8.0.2:8770/"
    );

    for blank in ["", "   "] {
        assert_eq!(app.set_account_server(blank).unwrap(), "");
        assert_eq!(app.publish_target().unwrap().address, "");
    }
    // Publishing takes what it took before; accounts do not use it.
    app.set_publish_target("ftp://host", "").unwrap();
    assert_eq!(app.publish_target().unwrap().address, "ftp://host/");
    assert_eq!(app.account_server().unwrap(), "");
    for refused in ["http://user@host:8770", "ftp://host"] {
        let error = app.set_account_server(refused).unwrap_err();
        assert!(matches!(error, AppError::Sync(SyncError::BadAddress)));
    }
    assert_eq!(app.publish_target().unwrap().address, "ftp://host/");
}

#[test]
fn scope_changes_keep_a_running_recording() {
    let world = World::new("recording");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    // The first sign-in takes the running recording over with the rest.
    app.start_recording(Activity::Hike).unwrap();
    app.handle_fix(fix(0));
    let alex = join(&app, &server, "alex");
    app.handle_fix(fix(1));
    app.handle_fix(fix(2));
    let first = app.stop_recording().unwrap().unwrap();
    assert_eq!(tours(&app), vec![first.id]);
    assert_eq!(app.track_detail(first.id).unwrap().line[0].len(), 3);

    // Any other change of scope waits until it ends.
    let kim = join(&app, &server, "kim");
    app.lock().unwrap();
    app.unlock(alex.user_id, PASSWORD).unwrap();
    app.start_recording(Activity::Hike).unwrap();
    app.handle_fix(fix(10));
    let refused = |result: Result<(), AppError>| {
        let error = result.unwrap_err();
        assert!(matches!(error, AppError::RecordingActive), "{error:?}");
    };
    refused(app.lock());
    refused(app.unlock(kim.user_id, PASSWORD).map(|_| ()));
    refused(
        app.sign_in(password("kim", PASSWORD), "Base", false)
            .map(|_| ()),
    );
    // The same account again is no change.
    app.unlock(alex.user_id, PASSWORD).unwrap();
    let current = app.accounts().unwrap().current.unwrap();
    assert_eq!(current.user_id, alex.user_id);
    app.handle_fix(fix(11));
    let second = app.stop_recording().unwrap().unwrap();
    assert_eq!(app.track_detail(second.id).unwrap().line[0].len(), 2);
    app.lock().unwrap();
}

#[test]
fn sharing_works_while_signed_out() {
    let (app, dir) = common::app_with_mini("accounts-sharing");
    let server = Server::start(&dir);
    app.set_account_server(&server.url()).unwrap();
    let catalog = serde_json::to_string(&app.shared_catalog()).unwrap();
    let region = app.shared_catalog().regions[0].id.clone();
    let file = app.shared_region_file(&region, "manifest.json");
    assert!(file.is_some());
    let overview = app.regions().unwrap();
    join(&app, &server, "alex");
    app.lock().unwrap();
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedOut);
    assert_eq!(
        serde_json::to_string(&app.shared_catalog()).unwrap(),
        catalog
    );
    assert_eq!(app.shared_region_file(&region, "manifest.json"), file);
    assert_eq!(app.regions().unwrap(), overview);
    // Routes are entries of an account, like tours.
    assert!(app.shared_routes().unwrap().is_empty());
}

/// The home network share has no sign-in: it hands out the routes of the
/// account signed in at Base, to any phone, and none while nobody is.
#[test]
fn sharing_hands_out_the_routes_of_the_signed_in_account() {
    let world = World::new("sharing-routes");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    app.lock().unwrap();
    let kim = join(&app, &server, "kim");
    app.lock().unwrap();
    let route = |user: Uuid, name: &str| {
        let mut storage = Storage::open(&world.app_dir().join("app.sqlite")).unwrap();
        storage.set_scope(Scope::Owner(user));
        storage
            .save_route(name, "hike", 1000.0, None, "{}", 1)
            .unwrap()
    };
    let alex_route = route(alex.user_id, "Alex");
    let kim_route = route(kim.user_id, "Kim");
    let shared = || -> Vec<Uuid> {
        let routes = app.shared_routes().unwrap();
        routes.into_iter().map(|route| route.id).collect()
    };
    assert_eq!(shared(), Vec::<Uuid>::new());

    app.unlock(alex.user_id, PASSWORD).unwrap();
    assert_eq!(shared(), vec![alex_route]);
    assert!(app.shared_route(kim_route).is_err());

    app.lock().unwrap();
    app.unlock(kim.user_id, PASSWORD).unwrap();
    assert_eq!(shared(), vec![kim_route]);
}

#[test]
fn sign_in_needs_an_address() {
    let world = World::new("no-address");
    let app = world.app();
    tour(&app);
    let error = app
        .sign_in(invite("ABCD-EFGH-2345", PASSWORD), "Base", false)
        .unwrap_err();
    assert!(matches!(error, AppError::NoServerAddress), "{error:?}");
}

#[test]
fn second_account_on_a_phone_is_refused() {
    let world = World::new("phone");
    let server = world.server("server");
    let app = world.app();
    app.set_app_kind(AppKind::Trail);
    app.set_account_server(&server.url()).unwrap();
    let code = server.invite("alex");
    let alex = app
        .sign_in(invite(&code, PASSWORD), "iPhone", true)
        .unwrap();

    let code = server.invite("kim");
    let refused = app
        .sign_in(invite(&code, PASSWORD), "iPhone", true)
        .unwrap_err();
    assert!(
        matches!(refused, AppError::OtherAccountOnDevice),
        "{refused:?}"
    );
    // The invitation was used, but the device it made is gone again.
    let kim = server.second_device("kim", PASSWORD);
    assert_eq!(server.device_names(&kim), ["second"]);

    let refused = app
        .sign_in(password("kim", PASSWORD), "iPhone", true)
        .unwrap_err();
    assert!(
        matches!(refused, AppError::OtherAccountOnDevice),
        "{refused:?}"
    );
    assert_eq!(server.device_names(&kim), ["second"]);

    let overview = app.accounts().unwrap();
    assert_eq!(overview.accounts.len(), 1);
    assert_eq!(overview.current.unwrap().user_id, alex.user_id);
}

#[test]
fn five_wrong_local_tries_wait() {
    let world = World::new("five");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");
    app.lock().unwrap();
    drop(server);
    for _ in 0..5 {
        let wrong = app.unlock(alex.user_id, "not the password").unwrap_err();
        assert!(matches!(wrong, AppError::WrongPassword), "{wrong:?}");
    }
    let waits = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    match waits {
        AppError::Sync(SyncError::TooManyAttempts { retry_after_s }) => {
            assert!((1..=30).contains(&retry_after_s), "{retry_after_s}");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(app.accounts().unwrap().state, SessionState::SignedOut);
}

#[test]
fn devices_link_and_password() {
    let world = World::new("devices");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let alex = join(&app, &server, "alex");

    let devices = app.account_devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert!(devices[0].current);
    assert_eq!(devices[0].name, "Base");

    let (link, valid_s) = app.device_login_link().unwrap();
    assert!(link.starts_with("zerogrid://login?v=1&server="), "{link}");
    assert!((1..=600).contains(&valid_s));
    let Some(core_sync::link::CodeLink::Login {
        server: address,
        code,
    }) = core_sync::link::parse_code_link(&link)
    else {
        panic!("{link}");
    };
    assert_eq!(address, server.url());
    let phone = world.other_app("phone");
    phone.set_app_kind(AppKind::Trail);
    phone.set_account_server(&address).unwrap();
    let on_phone = phone
        .sign_in(SignIn::DeviceCode { code }, "iPhone", true)
        .unwrap();
    assert_eq!(on_phone.user_id, alex.user_id);
    let names: Vec<String> = app
        .account_devices()
        .unwrap()
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(names, ["Base", "iPhone"]);

    let phone_id = app.account_devices().unwrap()[1].id;
    app.remove_account_device(phone_id).unwrap();
    assert_eq!(app.account_devices().unwrap().len(), 1);

    let wrong = app
        .change_account_password("not the password", OTHER_PASSWORD)
        .unwrap_err();
    assert!(matches!(wrong, AppError::WrongPassword), "{wrong:?}");
    app.change_account_password(PASSWORD, OTHER_PASSWORD)
        .unwrap();
    app.lock().unwrap();
    assert!(matches!(
        app.account_devices().unwrap_err(),
        AppError::NotSignedIn
    ));
    assert!(matches!(
        app.device_login_link().unwrap_err(),
        AppError::NotSignedIn
    ));
    drop(server);
    let old = app.unlock(alex.user_id, PASSWORD).unwrap_err();
    assert!(matches!(old, AppError::WrongPassword), "{old:?}");
    let new = app.unlock(alex.user_id, OTHER_PASSWORD).unwrap();
    assert_eq!(new, Unlocked::Offline);
}

#[test]
fn no_secret_in_errors_and_debug() {
    let world = World::new("secrets");
    let server = world.server("server");
    let app = world.app();
    app.set_account_server(&server.url()).unwrap();
    let secret_password = "SECRET-PASSWORD-1";
    let code = server.invite("alex");
    let ways = [
        password("alex", secret_password),
        invite(&code, secret_password),
        SignIn::DeviceCode { code: code.clone() },
    ];
    for way in &ways {
        let shown = format!("{way:?}");
        assert!(!shown.contains("SECRET"), "{shown}");
        assert!(!shown.contains(&code), "{shown}");
    }
    let mut outputs = Vec::new();
    // Wrong, then right: neither tells the secrets.
    let wrong = app
        .sign_in(password("alex", secret_password), "Base", true)
        .unwrap_err();
    outputs.push(format!("{wrong:?} {wrong}"));
    let alex = app
        .sign_in(invite(&code, secret_password), "Base", true)
        .unwrap();
    outputs.push(format!("{alex:?} {:?}", app.accounts().unwrap()));
    let used = app
        .sign_in(SignIn::DeviceCode { code: code.clone() }, "Base", true)
        .unwrap_err();
    outputs.push(format!("{used:?} {used}"));
    app.lock().unwrap();
    let wrong = app.unlock(alex.user_id, "SECRET-WRONG-1").unwrap_err();
    outputs.push(format!("{wrong:?} {wrong}"));
    let (link, _) = app
        .unlock(alex.user_id, secret_password)
        .and_then(|_| app.device_login_link())
        .unwrap();
    outputs.push(format!("{:?}", app.accounts().unwrap()));
    let (_, link_code) = link.split_once("code=").unwrap();
    let database = std::fs::read(world.app_dir().join("app.sqlite")).unwrap();
    let database = String::from_utf8_lossy(&database);
    assert!(!database.contains(secret_password));
    for out in outputs {
        assert!(!out.contains("SECRET"), "{out}");
        assert!(!out.contains(&code), "{out}");
        assert!(!out.contains(link_code), "{out}");
    }
}

/// Passes connections on to `target` (`http://…`) while `open`, else hangs up.
fn gate(target: &str, open: &Arc<AtomicBool>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let target = target
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();
    let open = Arc::clone(open);
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            if !open.load(Ordering::SeqCst) {
                continue;
            }
            let server = TcpStream::connect(&target).unwrap();
            for (mut from, mut to) in [
                (client.try_clone().unwrap(), server.try_clone().unwrap()),
                (server, client),
            ] {
                let open = Arc::clone(&open);
                std::thread::spawn(move || {
                    let mut buffer = [0; 4096];
                    while let Ok(n @ 1..) = from.read(&mut buffer) {
                        // Also a connection kept from before is cut.
                        if !open.load(Ordering::SeqCst) || to.write_all(&buffer[..n]).is_err() {
                            break;
                        }
                    }
                    let _ = from.shutdown(Shutdown::Both);
                    let _ = to.shutdown(Shutdown::Both);
                });
            }
        }
    });
    address
}

#[test]
fn signing_out_offline_reaches_the_server_later() {
    for keep_entries in [true, false] {
        let world = World::new(&format!("farewell-{keep_entries}"));
        let server = world.server("server");
        let online = Arc::new(AtomicBool::new(true));
        let address = gate(&server.url(), &online);
        let trail = || {
            let app = world.app();
            app.set_app_kind(AppKind::Trail);
            app
        };
        let app = trail();
        app.set_server_source(&address).unwrap();
        let code = server.invite("alex");
        app.sign_in(invite(&code, PASSWORD), "iPhone", true)
            .unwrap();
        let session = server.second_device("alex", PASSWORD);
        let known = || server.device_names(&session).contains(&"iPhone".to_owned());
        // Nothing open: nobody is asked.
        assert!(app.finish_sign_outs().unwrap());
        assert!(known());

        online.store(false, Ordering::SeqCst);
        app.sign_out_device(keep_entries).unwrap();
        assert!(!app.finish_sign_outs().unwrap());
        assert!(known());
        drop(app);

        // Kept over a restart, and told once the server can be reached.
        let app = trail();
        app.resume_account().unwrap();
        online.store(true, Ordering::SeqCst);
        assert!(app.finish_sign_outs().unwrap());
        assert!(!known());
        let asked = server.account_requests().len();
        assert!(app.finish_sign_outs().unwrap());
        assert_eq!(server.account_requests().len(), asked);
    }
}

#[test]
fn a_late_farewell_leaves_the_new_sign_in_alone() {
    let world = World::new("farewell-again");
    let server = world.server("server");
    let online = Arc::new(AtomicBool::new(true));
    let app = world.app();
    app.set_app_kind(AppKind::Trail);
    app.set_server_source(&gate(&server.url(), &online))
        .unwrap();
    let code = server.invite("alex");
    app.sign_in(invite(&code, PASSWORD), "iPhone", true)
        .unwrap();
    online.store(false, Ordering::SeqCst);
    app.sign_out_device(true).unwrap();
    online.store(true, Ordering::SeqCst);

    let way = SignIn::Password {
        login: "alex".into(),
        password: PASSWORD.into(),
    };
    app.sign_in(way, "iPhone neu", false).unwrap();
    assert!(app.finish_sign_outs().unwrap());
    let session = server.second_device("alex", PASSWORD);
    let names = server.device_names(&session);
    assert!(names.contains(&"iPhone neu".to_owned()));
    assert!(!names.contains(&"iPhone".to_owned()));
    assert!(app.accounts().unwrap().current.unwrap().connected);
    app.account_devices().unwrap();
}
