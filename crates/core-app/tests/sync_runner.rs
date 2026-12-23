//! The synchronisation running by itself: the runner's thread, its status
//! and listener calls, what starts and stops a round, and removing an
//! account from a device. Real test servers in throw-away folders; every
//! wait has a deadline.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Condvar, Mutex, PoisonError, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use common::{install_mini, open_with, position, temp_dir};
use core_app::testing::{SyncTiming, set_clock_offset_ms, set_sync_timing};
use core_app::{
    AccountsOverview, App, AppError, AppKind, AppListener, FileState, LegSpec, MediaInput,
    PlanRequest, RecordingStatus, RegionState, SessionState, SignIn, SyncPhase, SyncProblem,
    SyncState, SyncStatus,
};
use core_location::{Fix, SourceStatus};
use core_pack::{Category, GearInput};
use core_routing::{Profile, RouteOptions};
use core_storage::{MediaKind, MediaSource, Scope, Storage, TrackState};
use core_sync::client::AccountClient;
use core_sync::items::{Item, sha_hex};
use core_sync::sync_client::SyncClient;
use core_sync::wire::{AppKind as WireApp, NewDevice, RedeemInvite};
use core_track::{Activity, BodyFields, Sex};
use sha2::{Digest, Sha256};
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn, spawn_at_port};

const PASSWORD: &str = "correct horse";
const WAIT: Duration = Duration::from_secs(10);
const DAY_MS: i64 = 86_400_000;
/// A photo that takes five pieces to upload.
const LARGE: usize = 20 << 20;

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Imported</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2026-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2026-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

/// Every test holds this shared; the one that moves the clock of the whole
/// process holds it alone.
static CLOCK: RwLock<()> = RwLock::new(());

fn now_ms() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_millis()).unwrap()
}

/// Waits until `done` holds, at most `WAIT`.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < WAIT, "waited in vain for: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

// --- the listener ---------------------------------------------------------

type StopAt = Box<dyn Fn(&SyncStatus) -> bool + Send>;

#[derive(Default)]
struct Heard {
    state: Mutex<HeardState>,
    changed: Condvar,
}

#[derive(Default)]
struct HeardState {
    statuses: Vec<SyncStatus>,
    tours: Vec<Uuid>,
    /// Each call of `on_sync_routes`.
    routes: Vec<Vec<Uuid>>,
    /// How often `on_sync_pack` was called.
    pack: usize,
    /// How often `on_body_changed` was called.
    body: usize,
    /// `on_sync` stops (and with it the round) at the first status this holds for.
    stop_at: Option<StopAt>,
    stopped: bool,
    open: bool,
}

impl Heard {
    fn state(&self) -> std::sync::MutexGuard<'_, HeardState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn count(&self) -> usize {
        self.state().statuses.len()
    }

    /// The statuses told after the first `from`.
    fn since(&self, from: usize) -> Vec<SyncStatus> {
        self.state().statuses[from..].to_vec()
    }

    fn tours(&self) -> Vec<Uuid> {
        self.state().tours.clone()
    }

    fn clear_tours(&self) {
        self.state().tours.clear();
    }

    fn routes(&self) -> Vec<Vec<Uuid>> {
        self.state().routes.clone()
    }

    fn pack(&self) -> usize {
        self.state().pack
    }

    fn body(&self) -> usize {
        self.state().body
    }

    fn stop_when(&self, at: impl Fn(&SyncStatus) -> bool + Send + 'static) {
        let mut state = self.state();
        state.stop_at = Some(Box::new(at));
        state.stopped = false;
        state.open = false;
    }

    fn wait_stopped(&self) {
        let state = self.state();
        let waited = self
            .changed
            .wait_timeout_while(state, Duration::from_secs(30), |s| !s.stopped);
        assert!(waited.unwrap().0.stopped, "the round never got there");
    }

    fn is_stopped(&self) -> bool {
        let state = self.state();
        state.stopped && !state.open
    }

    fn open(&self) {
        self.state().open = true;
        self.changed.notify_all();
    }
}

impl AppListener for Heard {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}

    fn on_sync(&self, status: &SyncStatus) {
        let mut state = self.state();
        state.statuses.push(status.clone());
        if state.stop_at.as_ref().is_some_and(|at| at(status)) {
            state.stop_at = None;
            state.stopped = true;
            self.changed.notify_all();
            let waited = self
                .changed
                .wait_timeout_while(state, Duration::from_secs(30), |s| !s.open);
            drop(waited);
        }
    }

    fn on_sync_tours(&self, tracks: &[Uuid]) {
        self.state().tours.extend_from_slice(tracks);
    }

    fn on_sync_routes(&self, routes: &[Uuid]) {
        self.state().routes.push(routes.to_vec());
    }

    fn on_sync_pack(&self) {
        self.state().pack += 1;
    }

    fn on_body_changed(&self) {
        self.state().body += 1;
    }
}

// --- the world ------------------------------------------------------------

struct World {
    dir: PathBuf,
    upload_key: String,
    server: Option<Arc<RunningServer>>,
    /// A session of each user on a device of the test, by login.
    probes: Mutex<HashMap<String, String>>,
    _clock: Clock,
}

enum Clock {
    Shared(#[allow(dead_code)] RwLockReadGuard<'static, ()>),
    Alone,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl World {
    fn new(name: &str) -> World {
        let clock = Clock::Shared(CLOCK.read().unwrap_or_else(PoisonError::into_inner));
        World::with_clock(name, clock)
    }

    fn with_clock(name: &str, clock: Clock) -> World {
        let dir = temp_dir(&format!("sync-runner-{name}"));
        let upload_key = zerogrid_server::new_key().unwrap();
        let mut world = World {
            dir,
            upload_key,
            server: None,
            probes: Mutex::default(),
            _clock: clock,
        };
        world.server = Some(Arc::new(spawn(world.config()).unwrap()));
        world
    }

    fn config(&self) -> Config {
        Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: self.dir.join("server/library"),
            upload_key: self.upload_key.clone(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(self.dir.join("server/data")),
            public_url: None,
            apple: None,
            calls: None,
        }
    }

    fn server(&self) -> &Arc<RunningServer> {
        self.server.as_ref().unwrap()
    }

    fn url(&self) -> String {
        self.server().url.clone()
    }

    fn log(&self) -> Vec<String> {
        self.server().log_lines()
    }

    /// A new user whose password is `PASSWORD`; returns its id.
    fn add_user(&self, login: &str) -> Uuid {
        let code = self
            .server()
            .accounts()
            .unwrap()
            .add_user(login, login, now_ms())
            .unwrap();
        let session = AccountClient::new(&self.url())
            .unwrap()
            .redeem_invite(&RedeemInvite {
                code,
                password: PASSWORD.into(),
                device: NewDevice {
                    name: "probe".into(),
                    app: WireApp::Base,
                },
            })
            .unwrap();
        self.probes
            .lock()
            .unwrap()
            .insert(login.to_owned(), session.token);
        session.user.id
    }

    fn probe_token(&self, login: &str) -> String {
        self.probes.lock().unwrap()[login].clone()
    }

    /// Everything the server has of `login`.
    fn items(&self, login: &str) -> Vec<Item> {
        let client = SyncClient::new(&self.url(), &self.probe_token(login)).unwrap();
        let changes = client.changes(0).unwrap();
        changes.items.into_iter().map(|i| i.item).collect()
    }

    fn item(&self, login: &str, id: Uuid) -> Option<Item> {
        self.items(login).into_iter().find(|i| i.id == id)
    }

    fn device_names(&self, login: &str) -> Vec<String> {
        let client = AccountClient::new(&self.url()).unwrap();
        let devices = client.devices(&self.probe_token(login)).unwrap();
        devices.into_iter().map(|d| d.name).collect()
    }

    /// An app in its own folder that tells `heard`, set to the server.
    fn app(&self, name: &str, kind: AppKind, heard: &Arc<Heard>) -> App {
        let dir = self.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let app = open_with(&dir, heard.clone());
        app.set_app_kind(kind);
        app.set_account_server(&self.url()).unwrap();
        app
    }

    fn app_dir(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// Another server with accounts, in a folder of its own.
    fn second_server(&self) -> RunningServer {
        let config = Config {
            library: self.dir.join("second/library"),
            data: Some(self.dir.join("second/data")),
            ..self.config()
        };
        spawn(config).unwrap()
    }
}

fn sign_in(app: &App, login: &str, device: &str) -> Uuid {
    let way = SignIn::Password {
        login: login.into(),
        password: PASSWORD.into(),
    };
    app.sign_in(way, device, true).unwrap().user_id
}

fn heard() -> Arc<Heard> {
    Arc::new(Heard::default())
}

fn status(app: &App) -> SyncStatus {
    app.sync_status().unwrap()
}

fn idle(app: &App) -> bool {
    let status = status(app);
    status.phase == SyncPhase::Idle && status.problem.is_none()
}

fn state_of(app: &App, tour: Uuid) -> Option<SyncState> {
    app.sync_states().unwrap().get(&tour).copied()
}

fn import(app: &App) -> Uuid {
    app.import_gpx(GPX, None).unwrap()[0].id
}

fn photo(app: &App, track: Uuid, bytes: &[u8]) -> Uuid {
    let name = format!("{}.jpg", Uuid::now_v7());
    std::fs::write(app.media_dir().join(&name), bytes).unwrap();
    let input = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Library,
        file: Some(format!("media/{name}")),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    app.add_track_media(track, None, input).unwrap().record.id
}

fn note(app: &App, track: Uuid, text: &str) -> Uuid {
    let input = MediaInput {
        kind: MediaKind::Text,
        source: MediaSource::Typed,
        file: None,
        text: Some(text.into()),
        time_ms: None,
        lat: None,
        lon: None,
    };
    app.add_track_media(track, None, input).unwrap().record.id
}

fn file_state(app: &App, track: Uuid, media: Uuid) -> FileState {
    let detail = app.track_detail(track).unwrap();
    let found = detail.media.into_iter().find(|m| m.record.id == media);
    found.unwrap().file_state
}

fn large_bytes() -> Vec<u8> {
    (0..LARGE).map(|i| (i * 31 % 251) as u8).collect()
}

/// Whether the first piece of the file `hex` reached the server.
fn first_piece_in(server: &RunningServer, hex: &str) -> bool {
    let first = format!(" PUT /api/v1/files/{hex}?offset=0 200 ");
    server.log_lines().iter().any(|l| l.contains(&first))
}

/// Shorter waits than the app's, for tests that would otherwise wait minutes.
fn quick(app: &App) {
    set_sync_timing(
        app,
        SyncTiming {
            after_change: Duration::from_millis(50),
            progress_every: Duration::ZERO,
            watch_wait: Duration::ZERO,
            ..SyncTiming::default()
        },
    );
}

fn tracks(app: &App) -> Vec<Uuid> {
    let mut ids: Vec<Uuid> = app.list_tracks().unwrap().iter().map(|t| t.id).collect();
    ids.sort();
    ids
}

fn overview(app: &App) -> AccountsOverview {
    app.accounts().unwrap()
}

// --- the tests --------------------------------------------------------------

#[test]
fn finished_tour_goes_up_by_itself() {
    let world = World::new("finished");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("trail", AppKind::Trail, &heard);
    app.sync_resume();
    sign_in(&app, "alex", "Trail");

    app.start_recording(Activity::Hike).unwrap();
    let start = now_ms() - 600_000;
    for i in 0..5 {
        app.handle_fix(Fix {
            lat: 47.0 + i as f64 * 0.001,
            lon: 11.0,
            ele: Some(500.0),
            time_ms: start + i * 10_000,
            h_accuracy_m: Some(4.0),
            speed_mps: Some(1.2),
            course_deg: None,
        });
    }
    let begun = Instant::now();
    let tour = app.stop_recording().unwrap().unwrap().id;
    wait_until("the tour at the server", || {
        world.item("alex", tour).is_some()
            && idle(&app)
            && state_of(&app, tour) == Some(SyncState::Synced)
    });
    assert!(begun.elapsed() < WAIT);
    let status = status(&app);
    assert_eq!(status.phase, SyncPhase::Idle);
    assert!(status.last_ok_ms.is_some());
    assert_eq!(status.backlog.entries, 0);
    assert!(heard.count() > 0);
}

#[test]
fn change_on_the_other_device_is_announced() {
    let world = World::new("announced");
    world.add_user("alex");
    let (heard_a, heard_b) = (heard(), heard());
    let a = world.app("a", AppKind::Base, &heard_a);
    let b = world.app("b", AppKind::Base, &heard_b);
    sign_in(&a, "alex", "Base A");
    sign_in(&b, "alex", "Base B");
    let tour = import(&a);
    wait_until("the tour at the server", || {
        world.item("alex", tour).is_some()
    });
    b.sync_now();
    wait_until("the tour in B", || tracks(&b) == vec![tour]);
    // The listener hears of the tour only after it is stored.
    wait_until("B told of the tour", || heard_b.tours().contains(&tour));

    heard_a.clear_tours();
    b.rename_track(tour, "Renamed in B").unwrap();
    b.sync_now();
    wait_until("the name at the server", || {
        world.item("alex", tour).unwrap().data["name"] == "Renamed in B"
    });
    a.sync_now();
    wait_until("A told of the tour", || heard_a.tours().contains(&tour));
    assert_eq!(heard_a.tours(), vec![tour]);
    let name = a.track_detail(tour).unwrap().record.name;
    assert_eq!(name.as_deref(), Some("Renamed in B"));
}

#[test]
fn no_round_without_account_or_when_locked() {
    let world = World::new("off");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    import(&app);
    let before = heard.count();
    app.sync_now();
    wait_until("a round considered", || heard.count() > before);
    assert_eq!(status(&app).phase, SyncPhase::Off);
    let asked: Vec<String> = world
        .log()
        .into_iter()
        .filter(|l| !l.contains("/invites/redeem"))
        .collect();
    assert!(asked.is_empty(), "{asked:#?}");

    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));
    app.lock().unwrap();
    wait_until("off once locked", || {
        heard
            .since(0)
            .last()
            .is_some_and(|s| s.phase == SyncPhase::Off)
    });
    assert_eq!(status(&app).phase, SyncPhase::Off);
    let (requests, told) = (world.log().len(), heard.count());
    app.sync_now();
    wait_until("a round considered", || heard.count() > told);
    assert_eq!(world.log().len(), requests, "{:#?}", world.log());
}

#[test]
fn other_server_address_gets_no_token() {
    let world = World::new("other-address");
    world.add_user("alex");
    let other = world.second_server();
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));

    app.set_account_server(&other.url).unwrap();
    app.sync_now();
    wait_until("the other server told", || {
        status(&app).problem == Some(SyncProblem::OtherServer)
    });
    // Counted before the change: the status may be told before `sync_now` returns.
    let told = heard.count();
    import(&app);
    app.sync_now();
    wait_until("a round considered", || heard.count() > told);
    let sent: Vec<String> = other
        .log_lines()
        .into_iter()
        .filter(|l| l.contains("/api/v1/sync") || l.contains("/api/v1/files"))
        .collect();
    assert!(sent.is_empty(), "{sent:#?}");
    assert_eq!(status(&app).phase, SyncPhase::Off);
}

#[test]
fn unreachable_server_retries_and_recovers() {
    let mut world = World::new("unreachable");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));

    let url = world.url();
    let port: u16 = url
        .trim_end_matches('/')
        .rsplit(':')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    let server = world.server.take().unwrap();
    Arc::try_unwrap(server).ok().unwrap().stop();
    let tour = import(&app);
    app.sync_now();
    wait_until("the server missed", || {
        let status = status(&app);
        status.phase == SyncPhase::Retrying && status.problem == Some(SyncProblem::Unreachable)
    });

    world.server = Some(Arc::new(spawn_at_port(world.config(), port).unwrap()));
    assert_eq!(world.url(), url);
    app.sync_now();
    wait_until("the tour at the server", || {
        idle(&app) && world.item("alex", tour).is_some()
    });
}

#[test]
fn signed_out_at_the_server() {
    let world = World::new("signed-out");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));

    let client = AccountClient::new(&world.url()).unwrap();
    let token = world.probe_token("alex");
    let devices = client.devices(&token).unwrap();
    let base = devices.iter().find(|d| d.name == "Base").unwrap();
    client.remove_device(&token, base.id).unwrap();

    app.sync_now();
    wait_until("signed out", || {
        status(&app).problem == Some(SyncProblem::SignedOut)
    });
    assert_eq!(status(&app).phase, SyncPhase::Off);
    assert!(!overview(&app).current.unwrap().connected);

    let (requests, told) = (world.log().len(), heard.count());
    import(&app);
    app.sync_now();
    wait_until("a round considered", || heard.count() > told);
    assert_eq!(world.log().len(), requests, "{:#?}", world.log());
}

#[test]
fn lock_stops_a_running_round() {
    let world = World::new("lock");
    let alex = world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    quick(&app);
    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));

    let bytes = large_bytes();
    let hex = sha_hex(&Sha256::digest(&bytes).into());
    let server = Arc::clone(world.server());
    let piece = hex.clone();
    heard.stop_when(move |s| s.phase == SyncPhase::Running && first_piece_in(&server, &piece));
    let tour = import(&app);
    let photo = photo(&app, tour, &bytes);
    heard.wait_stopped();
    let at_stop = heard.count();

    let took = std::thread::scope(|scope| {
        scope.spawn(|| {
            wait_until("locked", || overview(&app).state == SessionState::SignedOut);
            heard.open();
        });
        let start = Instant::now();
        app.lock().unwrap();
        start.elapsed()
    });
    assert!(took < Duration::from_secs(6), "{took:?}");
    wait_until("the end of the round told", || {
        heard
            .since(at_stop)
            .iter()
            .any(|s| s.phase != SyncPhase::Running)
    });
    let pieces = |log: &[String]| -> Vec<String> {
        let put = format!(" PUT /api/v1/files/{hex}?offset=");
        log.iter().filter(|l| l.contains(&put)).cloned().collect()
    };
    let log = world.log();
    assert_eq!(pieces(&log).len(), 1, "{log:#?}");
    assert!(!log.iter().any(|l| l.contains(&format!("{hex}/commit"))));
    assert_eq!(status(&app).phase, SyncPhase::Off);

    // Nothing of the round lies under nobody or another account.
    let conn = rusqlite::Connection::open(world.app_dir("base").join("app.sqlite")).unwrap();
    let foreign: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM tracks WHERE owner IS NULL OR owner <> ?1",
            [alex],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(foreign, 0);

    let from = world.log().len();
    app.unlock(alex, PASSWORD).unwrap();
    wait_until("the photo at the server", || {
        world
            .item("alex", photo)
            .is_some_and(|item| item.files.iter().all(|f| f.present))
    });
    let rest = pieces(&world.log()[from..]);
    assert!(!rest.is_empty());
    assert!(
        rest[0].contains(&format!("?offset={} ", 4 << 20)),
        "{rest:#?}"
    );
    assert!(!rest.iter().any(|l| l.contains("?offset=0 ")), "{rest:#?}");
}

#[test]
fn shutdown_stops_a_running_round_and_stays_down() {
    let world = World::new("shutdown");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    quick(&app);
    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));

    let bytes = large_bytes();
    let hex = sha_hex(&Sha256::digest(&bytes).into());
    let server = Arc::clone(world.server());
    let piece = hex.clone();
    heard.stop_when(move |s| s.phase == SyncPhase::Running && first_piece_in(&server, &piece));
    let tour = import(&app);
    photo(&app, tour, &bytes);
    heard.wait_stopped();

    let took = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_millis(300));
            heard.open();
        });
        let start = Instant::now();
        app.sync_shutdown();
        start.elapsed()
    });
    assert!(took < Duration::from_secs(6), "{took:?}");
    let log = world.log();
    assert!(!log.iter().any(|l| l.contains(&format!("{hex}/commit"))));

    // Nothing starts again: not by a request, nor by a local change.
    let quiet = world.log().len();
    app.sync_now();
    note(&app, tour, "after the shutdown");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(world.log().len(), quiet, "{:#?}", world.log());

    // Again, and with the drop of the app, nothing hangs.
    let start = Instant::now();
    app.sync_shutdown();
    drop(app);
    assert!(start.elapsed() < Duration::from_secs(6));
}

#[test]
fn pause_and_resume() {
    let world = World::new("pause");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("trail", AppKind::Trail, &heard);
    quick(&app);
    sign_in(&app, "alex", "Trail");
    // Not in the foreground yet: nothing runs.
    let tour = import(&app);
    app.sync_resume();
    wait_until("the tour at the server", || {
        idle(&app) && world.item("alex", tour).is_some()
    });

    app.sync_pause();
    let requests = world.log().len();
    app.rename_track(tour, "While paused").unwrap();
    app.sync_now();
    // Nothing to wait for: the absence of a request.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(world.log().len(), requests, "{:#?}", world.log());
    assert_eq!(state_of(&app, tour), Some(SyncState::Waiting));

    app.sync_resume();
    wait_until("the name at the server", || {
        world.item("alex", tour).unwrap().data["name"] == "While paused"
    });
}

#[test]
fn photos_wait_for_wifi() {
    let world = World::new("wifi");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("trail", AppKind::Trail, &heard);
    quick(&app);
    app.sync_set_unmetered(false);
    app.sync_resume();
    sign_in(&app, "alex", "Trail");

    let tour = import(&app);
    let photo = photo(&app, tour, b"a photo for later");
    let note = note(&app, tour, "At the hut");
    wait_until("tour and note at the server", || {
        let status = status(&app);
        status.phase == SyncPhase::Idle
            && status.held_back == 1
            && world.item("alex", tour).is_some()
            && world.item("alex", note).is_some()
            && world.item("alex", photo).is_some()
    });
    let item = world.item("alex", photo).unwrap();
    assert_eq!(item.files.len(), 1);
    assert!(!item.files[0].present);
    assert_eq!(state_of(&app, tour), Some(SyncState::Waiting));

    app.set_sync_mobile_data(true).unwrap();
    assert!(app.sync_mobile_data().unwrap());
    wait_until("the photo at the server", || {
        world.item("alex", photo).unwrap().files[0].present
    });
    wait_until("all of it synced", || {
        state_of(&app, tour) == Some(SyncState::Synced) && status(&app).held_back == 0
    });
}

/// A tour with a photo made in Base, and a Trail that has its list but not the photo.
fn tour_from_base(world: &World, heard: &Arc<Heard>) -> (App, App, Uuid, Uuid) {
    world.add_user("alex");
    let base = world.app("base", AppKind::Base, &self::heard());
    quick(&base);
    sign_in(&base, "alex", "Base");
    let tour = import(&base);
    let photo = photo(&base, tour, b"a photo from Base");
    wait_until("the photo at the server", || {
        world
            .item("alex", photo)
            .is_some_and(|item| item.files.iter().all(|f| f.present))
    });
    let trail = world.app("trail", AppKind::Trail, heard);
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    wait_until("the tour in Trail", || {
        tracks(&trail) == vec![tour] && idle(&trail)
    });
    assert_eq!(file_state(&trail, tour, photo), FileState::OnDemand);
    (base, trail, tour, photo)
}

#[test]
fn fetch_track_brings_the_photos() {
    let world = World::new("fetch-track");
    let heard = heard();
    let (_base, trail, tour, photo) = tour_from_base(&world, &heard);
    heard.clear_tours();
    trail.sync_fetch_track(tour, false).unwrap();
    wait_until("the photo in Trail", || {
        file_state(&trail, tour, photo) == FileState::Here
    });
    let path = trail.media_path(photo).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"a photo from Base");
    // The round took no entry, only the file: the tour is told all the same,
    // so that a view showing it reads it again.
    wait_until("the tour told after its file arrived", || {
        heard.tours().contains(&tour)
    });
}

#[test]
fn fetch_media_forces_over_mobile_data() {
    let world = World::new("fetch-media");
    let heard = heard();
    let (_base, trail, tour, photo) = tour_from_base(&world, &heard);
    trail.sync_set_unmetered(false);
    let told = heard.count();
    trail.sync_fetch_track(tour, false).unwrap();
    wait_until("a round that held the photo back", || {
        heard
            .since(told)
            .iter()
            .any(|s| s.phase == SyncPhase::Idle && s.held_back == 1)
    });
    assert_ne!(file_state(&trail, tour, photo), FileState::Here);

    trail.sync_fetch_media(photo).unwrap();
    wait_until("the photo in Trail", || {
        file_state(&trail, tour, photo) == FileState::Here
    });
}

/// Puts the clock of the process back when dropped.
struct ClockBack;

impl Drop for ClockBack {
    fn drop(&mut self) {
        set_clock_offset_ms(0);
    }
}

#[test]
fn wrong_clock_is_told() {
    let alone = CLOCK.write().unwrap_or_else(PoisonError::into_inner);
    let world = World::with_clock("clock", Clock::Alone);
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    quick(&app);
    sign_in(&app, "alex", "Base");
    let tour = import(&app);
    wait_until("the tour synced", || {
        idle(&app) && state_of(&app, tour) == Some(SyncState::Synced)
    });

    let back = ClockBack;
    set_clock_offset_ms(2 * DAY_MS);
    app.rename_track(tour, "Two days ahead").unwrap();
    wait_until("the clock told", || {
        status(&app).problem == Some(SyncProblem::Clock)
    });
    assert_eq!(state_of(&app, tour), Some(SyncState::Error));
    let name = app.track_detail(tour).unwrap().record.name;
    assert_eq!(name.as_deref(), Some("Two days ahead"));
    assert_eq!(world.item("alex", tour).unwrap().data["name"], "Imported");

    drop(back);
    app.sync_now();
    wait_until("the tour at the server", || {
        idle(&app)
            && state_of(&app, tour) == Some(SyncState::Synced)
            && world.item("alex", tour).unwrap().data["name"] == "Two days ahead"
    });
    drop(app);
    drop(world);
    drop(alone);
}

/// The database of the app in `dir`, seeing the entries of `user`.
fn storage_of(dir: &Path, user: Uuid) -> Storage {
    let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
    storage.set_scope(Scope::Owner(user));
    storage
}

#[test]
fn remove_account_names_and_removes() {
    let world = World::new("remove");
    let kim = world.add_user("kim");
    let alex = world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    quick(&app);
    sign_in(&app, "kim", "Base");
    let kims = import(&app);
    app.lock().unwrap();

    sign_in(&app, "alex", "Base");
    let synced = import(&app);
    let photo = photo(&app, synced, b"alex's photo");
    wait_until("alex's tour synced", || {
        idle(&app) && state_of(&app, synced) == Some(SyncState::Synced)
    });
    let file = app.media_path(photo).unwrap();
    assert!(file.exists());
    // Not at the server: a tour made while no round runs, a route and a flight.
    app.sync_pause();
    let unsent = import(&app);
    {
        let mut storage = storage_of(&world.app_dir("base"), alex);
        storage
            .save_route("Route", "hike", 1000.0, None, "{}", 1)
            .unwrap();
        storage
            .create_track(
                Some("Flight"),
                Activity::Flight,
                TrackState::Finished,
                now_ms(),
            )
            .unwrap();
    }
    let unsynced = app.account_unsynced().unwrap();
    assert_eq!(
        (unsynced.tours, unsynced.routes, unsynced.flights),
        (1, 1, 1),
        "{unsynced:?}"
    );
    assert!(tracks(&app).contains(&unsent));
    assert!(world.device_names("alex").contains(&"Base".to_owned()));

    app.remove_account_from_device().unwrap();
    let overview = overview(&app);
    assert_eq!(overview.state, SessionState::SignedOut);
    assert_eq!(overview.accounts.len(), 1);
    assert_eq!(overview.accounts[0].user_id, kim);
    assert!(tracks(&app).is_empty());
    assert!(!file.exists());
    assert!(!world.device_names("alex").contains(&"Base".to_owned()));
    let mut gone = storage_of(&world.app_dir("base"), alex);
    assert!(gone.list_tracks().unwrap().is_empty());
    gone.set_scope(Scope::Unowned);
    assert!(gone.list_tracks().unwrap().is_empty());

    // Kim's tour is untouched.
    app.unlock(kim, PASSWORD).unwrap();
    assert_eq!(tracks(&app), vec![kims]);
    app.remove_account_from_device().unwrap();
    assert_eq!(overview_state(&app), SessionState::NoAccounts);
    assert!(tracks(&app).is_empty());
}

fn overview_state(app: &App) -> SessionState {
    overview(app).state
}

#[test]
fn trail_can_switch_accounts_after_removal() {
    let world = World::new("switch");
    world.add_user("alex");
    world.add_user("kim");
    let base = world.app("base", AppKind::Base, &heard());
    quick(&base);
    sign_in(&base, "kim", "Base");
    let kims = import(&base);
    wait_until("kim's tour at the server", || {
        world.item("kim", kims).is_some()
    });

    let heard = heard();
    let trail = world.app("trail", AppKind::Trail, &heard);
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    let alexs = import(&trail);
    wait_until("alex's tour at the server", || {
        world.item("alex", alexs).is_some()
    });

    trail.sign_out_device(false).unwrap();
    assert_eq!(overview_state(&trail), SessionState::NoAccounts);
    assert!(tracks(&trail).is_empty());
    assert!(!world.device_names("alex").contains(&"Trail".to_owned()));

    sign_in(&trail, "kim", "Trail");
    wait_until("kim's tour in Trail", || tracks(&trail) == vec![kims]);
    wait_until("the round done", || idle(&trail));
    assert_eq!(tracks(&trail), vec![kims]);
}

#[test]
fn sign_out_keeping_entries_still_refuses_another_account() {
    let world = World::new("keep");
    world.add_user("alex");
    world.add_user("kim");
    let heard = heard();
    let trail = world.app("trail", AppKind::Trail, &heard);
    sign_in(&trail, "alex", "Trail");
    let tour = import(&trail);

    trail.sign_out_device(true).unwrap();
    let current = overview(&trail).current.unwrap();
    assert!(!current.connected);
    assert_eq!(tracks(&trail), vec![tour]);
    assert_eq!(status(&trail).phase, SyncPhase::Off);
    assert!(!world.device_names("alex").contains(&"Trail".to_owned()));

    let way = SignIn::Password {
        login: "kim".into(),
        password: PASSWORD.into(),
    };
    let refused = trail.sign_in(way, "Trail", true).unwrap_err();
    assert!(
        matches!(refused, AppError::OtherAccountOnDevice),
        "{refused:?}"
    );
    assert_eq!(tracks(&trail), vec![tour]);
}

#[test]
fn maps_download_runs_during_a_round() {
    let world = World::new("maps");
    world.add_user("alex");
    let publisher_dir = world.app_dir("publisher");
    std::fs::create_dir_all(&publisher_dir).unwrap();
    let publisher = common::open(&publisher_dir);
    install_mini(&publisher, &publisher_dir, |manifest| {
        manifest["id"] = "mini-server".into();
    });
    publisher
        .set_publish_target(&world.url(), &world.upload_key)
        .unwrap();
    publisher
        .publish_region("mini-server", false, &mut |_| {}, &AtomicBool::new(false))
        .unwrap();

    let heard = heard();
    let trail = world.app("trail", AppKind::Trail, &heard);
    let fixtures = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/regions");
    trail
        .set_catalog_source(&fixtures.to_string_lossy())
        .unwrap();
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    wait_until("the first round", || idle(&trail));

    let bytes = large_bytes();
    let hex = sha_hex(&Sha256::digest(&bytes).into());
    let server = Arc::clone(world.server());
    heard.stop_when(move |s| s.phase == SyncPhase::Running && first_piece_in(&server, &hex));
    let tour = import(&trail);
    let photo = photo(&trail, tour, &bytes);
    heard.wait_stopped();

    // The round stands in the middle of the upload meanwhile.
    let installed = trail.install_region("mini-server").unwrap();
    assert_eq!(installed.manifest.id, "mini-server");
    let regions = trail.regions().unwrap().regions;
    let region = regions.iter().find(|r| r.id == "mini-server").unwrap();
    assert_eq!(region.state, RegionState::Installed);
    assert!(heard.is_stopped());
    assert_eq!(status(&trail).phase, SyncPhase::Running);

    heard.open();
    wait_until("the photo at the server", || {
        world
            .item("alex", photo)
            .is_some_and(|item| item.files.iter().all(|f| f.present))
    });
    wait_until("the round done", || idle(&trail));
}

#[test]
fn another_account_does_not_see_the_last_ones_problem() {
    let mut world = World::new("switch-problem");
    let kim = world.add_user("kim");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    sign_in(&app, "kim", "Base");
    app.lock().unwrap();
    sign_in(&app, "alex", "Base");
    wait_until("the first round", || idle(&app));

    let server = world.server.take().unwrap();
    Arc::try_unwrap(server).ok().unwrap().stop();
    app.sync_now();
    wait_until("the server missed", || {
        status(&app).problem == Some(SyncProblem::Unreachable)
    });
    // No round of kim's runs: what is shown is what the switch left.
    core_app::testing::set_sync_manual(&app, true);
    app.lock().unwrap();
    app.unlock(kim, PASSWORD).unwrap();
    let shown = status(&app);
    assert_eq!(shown.problem, None, "{shown:?}");
    assert_ne!(shown.phase, SyncPhase::Retrying, "{shown:?}");
    assert_eq!(shown.held_back, 0);
}

#[test]
fn tours_of_a_round_are_not_told_to_another_account() {
    let world = World::new("switch-tours");
    let kim = world.add_user("kim");
    world.add_user("alex");
    let heard = heard();
    let base = world.app("base", AppKind::Base, &heard);
    quick(&base);
    sign_in(&base, "kim", "Base");
    base.lock().unwrap();
    sign_in(&base, "alex", "Base");
    wait_until("the first round", || idle(&base));

    let trail = world.app("trail", AppKind::Trail, &self::heard());
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    let tour = import(&trail);
    wait_until("the tour at the server", || {
        world.item("alex", tour).is_some()
    });

    // Base's round takes it; the listener hears of its end only after the switch.
    heard.clear_tours();
    heard.stop_when(|s| s.phase == SyncPhase::Idle);
    base.sync_now();
    heard.wait_stopped();
    assert_eq!(tracks(&base), vec![tour]);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            base.lock().unwrap();
            base.unlock(kim, PASSWORD).unwrap();
            heard.open();
        });
    });
    let told = heard.count();
    base.sync_now();
    wait_until("a round of kim's told", || {
        heard.count() > told && idle(&base)
    });
    assert_eq!(
        heard.tours(),
        Vec::<Uuid>::new(),
        "alex's tours told while kim is open"
    );
}

/// Plans and saves a new route through `points` with the profile `manual`.
fn save_route(app: &App, points: &[(f64, f64)]) -> Uuid {
    let legs = vec![
        LegSpec {
            profile: Profile::Manual,
            options: RouteOptions::default(),
        };
        points.len() - 1
    ];
    let request = PlanRequest {
        waypoints: points.iter().map(|&(c, r)| position(c, r)).collect(),
        legs,
        stage_ends: Vec::new(),
    };
    app.start_new_route();
    app.plan_route(&request).unwrap();
    app.save_planned_route_as_new("Runde", &request).unwrap().id
}

/// Whether the server holds the plan of route `id` of `login`.
fn plan_at_the_server(world: &World, login: &str, id: Uuid) -> bool {
    world
        .item(login, id)
        .is_some_and(|item| item.files.iter().all(|f| f.present))
}

/// Waits for a round of `app` begun after this call: what the listener was
/// told of the rounds before has been told by then.
fn next_round(app: &App, heard: &Heard) {
    let told = heard.count();
    app.sync_now();
    wait_until("the next round", || heard.count() > told && idle(app));
}

#[test]
fn routes_are_told_after_a_round() {
    let world = World::new("told-routes");
    let kim = world.add_user("kim");
    world.add_user("alex");
    let heard = heard();
    let base = world.app("base", AppKind::Base, &heard);
    quick(&base);
    sign_in(&base, "kim", "Base");
    base.lock().unwrap();
    sign_in(&base, "alex", "Base");
    wait_until("the first round", || idle(&base));

    let trail = world.app("trail", AppKind::Trail, &self::heard());
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    let route = save_route(&trail, &[(10.0, 32.0), (50.0, 32.0)]);
    wait_until("the route with its plan at the server", || {
        plan_at_the_server(&world, "alex", route)
    });

    // The route arrives with its plan: told once.
    next_round(&base, &heard);
    next_round(&base, &heard);
    assert!(base.saved_routes().unwrap().iter().any(|r| r.id == route));
    assert_eq!(heard.routes(), vec![vec![route]]);

    // A round with a tour and no route tells of no route.
    let tour = import(&trail);
    wait_until("the tour at the server", || {
        world.item("alex", tour).is_some()
    });
    next_round(&base, &heard);
    next_round(&base, &heard);
    assert_eq!(tracks(&base), vec![tour]);
    assert_eq!(heard.routes(), vec![vec![route]]);

    // Taken while alex is open, told only after kim was signed in: not told.
    trail.rename_route(route, "Umbenannt").unwrap();
    wait_until("the new name at the server", || {
        world.item("alex", route).unwrap().data["name"] == "Umbenannt"
    });
    heard.stop_when(|s| s.phase == SyncPhase::Idle);
    base.sync_now();
    heard.wait_stopped();
    let name = base.saved_routes().unwrap()[0].name.clone();
    assert_eq!(name, "Umbenannt");
    std::thread::scope(|scope| {
        scope.spawn(|| {
            base.lock().unwrap();
            base.unlock(kim, PASSWORD).unwrap();
            heard.open();
        });
    });
    next_round(&base, &heard);
    assert_eq!(
        heard.routes(),
        vec![vec![route]],
        "alex's routes told while kim is open"
    );
}

#[test]
fn the_listener_hears_of_taken_pack_entries() {
    let world = World::new("told-pack");
    world.add_user("alex");
    let heard = heard();
    let base = world.app("base", AppKind::Base, &heard);
    quick(&base);
    sign_in(&base, "alex", "Base");
    wait_until("the first round", || idle(&base));

    let trail = world.app("trail", AppKind::Trail, &self::heard());
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    let mut jacket = GearInput {
        name: "Regenjacke".into(),
        category: Category::Clothing,
        weight_g: Some(310),
        worn: false,
    };
    let gear = trail.add_gear(jacket.clone()).unwrap();
    wait_until("the gear at the server", || {
        world.item("alex", gear).is_some()
    });

    // Taken: told once.
    next_round(&base, &heard);
    wait_until("told of the gear", || heard.pack() == 1);
    assert_eq!(base.pack_overview().unwrap().gear[0].gear.id, gear);
    // A round that takes nothing tells nothing.
    next_round(&base, &heard);
    next_round(&base, &heard);
    assert_eq!(heard.pack(), 1);

    jacket.weight_g = Some(420);
    trail.update_gear(gear, jacket).unwrap();
    wait_until("the new weight at the server", || {
        world.item("alex", gear).unwrap().data["weight_g"] == 420
    });
    next_round(&base, &heard);
    wait_until("told of the change", || heard.pack() == 2);
    next_round(&base, &heard);
    assert_eq!(heard.pack(), 2);
    assert!(heard.routes().is_empty());
}

#[test]
fn the_listener_hears_of_taken_body_data() {
    let world = World::new("told-body");
    let alex = world.add_user("alex");
    let heard = heard();
    let base = world.app("base", AppKind::Base, &heard);
    quick(&base);
    sign_in(&base, "alex", "Base");
    wait_until("the first round", || idle(&base));

    let trail = world.app("trail", AppKind::Trail, &self::heard());
    quick(&trail);
    trail.sync_resume();
    sign_in(&trail, "alex", "Trail");
    let fields = BodyFields {
        sex: Sex::Female,
        birth_year: Some(1987),
        height_cm: Some(168.0),
        bike_kg: 14.0,
        weight_kg: Some(63.0),
    };
    trail.save_body(&fields, 1_700_000_000_000).unwrap();
    wait_until("the body data at the server", || {
        world.item("alex", alex).is_some()
    });

    // Taken: told once, so that open tours show their energy anew.
    next_round(&base, &heard);
    wait_until("told of the body data", || heard.body() == 1);
    assert_eq!(base.body_state().unwrap().fields, Some(fields));
    next_round(&base, &heard);
    assert_eq!(heard.body(), 1);
    assert_eq!(heard.pack(), 0);
}

#[test]
fn a_change_of_a_route_asks_for_a_round() {
    let world = World::new("route-asks");
    world.add_user("alex");
    let app = world.app("base", AppKind::Base, &heard());
    sign_in(&app, "alex", "Base");
    core_app::testing::set_sync_manual(&app, true);
    core_app::testing::take_sync_asked(&app);

    let id = save_route(&app, &[(10.0, 32.0), (50.0, 32.0)]);
    assert!(core_app::testing::take_sync_asked(&app), "save");
    let loaded = app.saved_route(id).unwrap();
    assert!(!core_app::testing::take_sync_asked(&app), "load");
    let saved = app.save_planned_route("Runde", &loaded.request).unwrap();
    assert_eq!(saved.id, id);
    assert!(core_app::testing::take_sync_asked(&app), "save over");
    app.rename_route(id, "Anders").unwrap();
    assert!(core_app::testing::take_sync_asked(&app), "rename");
    app.delete_route(id).unwrap();
    assert!(core_app::testing::take_sync_asked(&app), "delete");
}

#[test]
fn kept_points_go_up_without_waiting_for_the_regular_round() {
    let world = World::new("kept-points");
    world.add_user("alex");
    let (heard_a, heard_b) = (heard(), heard());
    let phone = world.app("trail", AppKind::Trail, &heard_a);
    let base = world.app("base", AppKind::Base, &heard_b);
    quick(&phone);

    // Recorded on the phone and sent to Base directly before signing in.
    phone.start_recording(Activity::Hike).unwrap();
    let start = now_ms() - 600_000;
    for i in 0..5 {
        phone.handle_fix(Fix {
            lat: 47.0 + i as f64 * 0.001,
            lon: 11.0,
            ele: Some(500.0),
            time_ms: start + i * 10_000,
            h_accuracy_m: Some(4.0),
            speed_mps: Some(1.2),
            course_deg: None,
        });
    }
    let tour = phone.stop_recording().unwrap().unwrap().id;
    let package = world.dir.join("tour.zip");
    phone.export_tour(tour, &package, 60).unwrap();
    // Later by the clock than the recording.
    std::thread::sleep(Duration::from_millis(5));
    base.import_tour(&package, core_app::ImportMode::Default)
        .unwrap();
    let original = {
        let mut storage = Storage::open(&world.app_dir("trail").join("app.sqlite")).unwrap();
        storage.set_scope(Scope::Unowned);
        let track = storage.load_track(tour).unwrap();
        let sections: Vec<&[core_track::TrackPoint]> =
            track.segments.iter().map(|s| s.points.as_slice()).collect();
        let bytes = core_sync::points::encode_points(&sections);
        sha_hex(&Sha256::digest(&bytes).into())
    };
    let points = |item: &Item| {
        let file = item.files.iter().find(|f| f.role == "points").cloned();
        file.map(|f| (f.sha256, f.present))
    };

    // Base goes first: the server names its rounded copy.
    sign_in(&base, "alex", "Base");
    wait_until("Base's copy at the server", || {
        world
            .item("alex", tour)
            .and_then(|item| points(&item))
            .is_some_and(|(sha, present)| sha != original && present)
            && idle(&base)
    });

    // Signing in starts one round of the phone: it keeps its points, and
    // they go up by themselves, without another request.
    phone.sync_resume();
    sign_in(&phone, "alex", "Trail");
    wait_until("the phone's points at the server", || {
        world
            .item("alex", tour)
            .and_then(|item| points(&item))
            .is_some_and(|(sha, present)| sha == original && present)
    });
}

#[test]
fn an_arrived_recording_is_told_as_its_flight() {
    let world = World::new("recording-told");
    world.add_user("alex");
    let heard = heard();
    let base = world.app("base", AppKind::Base, &heard);
    quick(&base);
    sign_in(&base, "alex", "Base");
    wait_until("the first round", || idle(&base));

    // Sent as Sky sends it: the entry, then its file.
    let igc = std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights/gaggle.igc"),
    )
    .unwrap();
    let sha: [u8; 32] = Sha256::digest(&igc).into();
    let id = core_app::recording_id(&sha);
    let client = SyncClient::new(&world.url(), &world.probe_token("alex")).unwrap();
    let data = serde_json::json!({"file_name": "flug.igc", "first_ms": 1, "last_ms": 2});
    let item = Item {
        kind: core_sync::items::KIND_RECORDING.into(),
        id,
        parent: None,
        updated_at_ms: 2,
        deleted: false,
        format: 1,
        data,
        files: vec![core_sync::items::FileRef {
            role: core_sync::items::ROLE_IGC.into(),
            sha256: sha_hex(&sha),
            size: igc.len() as u64,
            present: false,
        }],
    };
    client.push(&[item]).unwrap();
    let cancel = AtomicBool::new(false);
    let mut source = std::io::Cursor::new(&igc);
    client
        .upload(&sha, igc.len() as u64, &mut source, &cancel, &mut |_, _| {})
        .unwrap();

    heard.clear_tours();
    base.sync_now();
    let flight = core_app::flight_id_of(id);
    wait_until("the flight told", || heard.tours().contains(&flight));
    assert_eq!(tracks(&base), vec![flight]);
}

#[test]
fn values_written_before_a_failing_tour_still_go_up() {
    let world = World::new("values-failing");
    world.add_user("alex");
    let heard = heard();
    let app = world.app("base", AppKind::Base, &heard);
    quick(&app);
    sign_in(&app, "alex", "Base");
    let tours = [import(&app), import(&app)];
    wait_until("both tours at the server", || {
        idle(&app)
            && tours
                .iter()
                .all(|t| state_of(&app, *t) == Some(SyncState::Synced))
    });
    // A round now, so that none is still due from the imports.
    next_round(&app, &heard);
    // Values to compute anew for both; storing them (not a round taking the
    // server's state) fails for the tour the pass takes last.
    let conn = rusqlite::Connection::open(world.app_dir("base").join("app.sqlite")).unwrap();
    conn.execute_batch(
        "UPDATE tracks SET sections_json = NULL;
         CREATE TRIGGER staged_failure BEFORE UPDATE OF stats_json ON tracks
         WHEN NEW.sections_checked IS NOT NULL
             AND NEW.id = (SELECT id FROM tracks ORDER BY created_at DESC, id DESC LIMIT 1)
         BEGIN SELECT RAISE(ABORT, 'staged failure'); END;",
    )
    .unwrap();
    let (first, last): (Uuid, Uuid) = (
        conn.query_row(
            "SELECT id FROM tracks ORDER BY created_at, id LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap(),
        conn.query_row(
            "SELECT id FROM tracks ORDER BY created_at DESC, id DESC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .unwrap(),
    );
    let revs = |id: Uuid| {
        conn.query_row(
            "SELECT rev, synced_rev FROM tracks WHERE id = ?1",
            [id],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, Option<i64>>(1)?)),
        )
        .unwrap()
    };
    let (rev, _) = revs(first);

    assert!(app.refresh_tour_values().is_err());

    // The first tour got its values and goes up by itself.
    wait_until("the first tour's values at the server", || {
        let (now, synced) = revs(first);
        now > rev && synced == Some(now) && idle(&app)
    });
    assert_eq!(state_of(&app, last), Some(SyncState::Synced));
}
