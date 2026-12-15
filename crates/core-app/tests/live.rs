//! The live position: alex sends it from a Trail, kim sees it. Two accounts
//! at a real test server; the devices reach it over a line that notes what
//! they ask for and can be cut. Every wait has a deadline.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::ops::Deref;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::thread::sleep;
use std::time::{Duration, Instant};

use common::chat::{chat as two_accounts, kim_dir};
use common::sync::{Account, PASSWORD, World, now_ms};
use common::{open_with, temp_dir};
use core_app::testing::{LiveTiming, set_clock_offset_ms, set_live_timing, set_sync_manual};
use core_app::{
    App, AppError, AppKind, AppListener, AttachmentView, LiveEnd, LivePosition, LiveStatus,
    MessageView, RecordingStatus, SignIn, SyncProblem,
};
use core_location::{Fix, SourceStatus};
use core_sync::sync_client::SyncClient;
use core_sync::wire::{LiveReport, LiveSeen};
use core_track::Activity;
use uuid::Uuid;

const MOVING: Duration = Duration::from_millis(300);
const STILL: Duration = Duration::from_millis(1200);
/// Between two looks at the positions of others; without any it is the usual
/// time, far longer than a test.
const LOOK: Duration = Duration::from_millis(300);
/// Longer than any wait between two reports here.
const A_WHILE: Duration = Duration::from_millis(1600);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Waits until `done` holds, at most 20 s.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "waited in vain for: {what}"
        );
        sleep(Duration::from_millis(10));
    }
}

/// The clock of this process, which every app and the server read: taken for
/// writing while it is moved, for reading by every other test.
static CLOCK: RwLock<()> = RwLock::new(());

/// The world of a test that needs the clock to stay as it is.
struct Timed {
    world: World,
    _clock: RwLockReadGuard<'static, ()>,
}

impl Deref for Timed {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

fn chat(name: &str) -> (Timed, Account) {
    let clock = CLOCK.read().unwrap_or_else(PoisonError::into_inner);
    let (world, kim) = two_accounts(name);
    let world = Timed {
        world,
        _clock: clock,
    };
    (world, kim)
}

/// The world of a test that moves the clock; it is right again afterwards.
struct Alone {
    world: World,
    _clock: ClockMoved,
}

struct ClockMoved(#[allow(dead_code)] RwLockWriteGuard<'static, ()>);

impl Drop for ClockMoved {
    fn drop(&mut self) {
        set_clock_offset_ms(0);
    }
}

impl Deref for Alone {
    type Target = World;

    fn deref(&self) -> &World {
        &self.world
    }
}

fn alone(name: &str) -> (Alone, Account) {
    let clock = CLOCK.write().unwrap_or_else(PoisonError::into_inner);
    let (world, kim) = two_accounts(name);
    let world = Alone {
        world,
        _clock: ClockMoved(clock),
    };
    (world, kim)
}

/// What the app told of its live position, how often of those of others, and
/// how often without a state or an end: the server knows of every end.
#[derive(Default)]
struct Heard(
    Mutex<Vec<(Option<LiveStatus>, Option<LiveEnd>)>>,
    AtomicUsize,
    AtomicUsize,
);

impl Heard {
    fn all(&self) -> Vec<(Option<LiveStatus>, Option<LiveEnd>)> {
        lock(&self.0).clone()
    }

    fn ends(&self) -> Vec<LiveEnd> {
        self.all().into_iter().filter_map(|(_, end)| end).collect()
    }

    /// The last thing told was this end.
    fn ended(&self, how: LiveEnd) -> bool {
        self.all().last() == Some(&(None, Some(how)))
    }

    fn looks(&self) -> usize {
        self.1.load(Ordering::SeqCst)
    }

    fn through(&self) -> usize {
        self.2.load(Ordering::SeqCst)
    }
}

impl AppListener for Heard {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}

    fn on_live(&self, status: Option<&LiveStatus>, ended: Option<LiveEnd>) {
        if status.is_none() && ended.is_none() {
            self.2.fetch_add(1, Ordering::SeqCst);
            return;
        }
        lock(&self.0).push((status.cloned(), ended));
    }

    fn on_live_positions(&self) {
        self.1.fetch_add(1, Ordering::SeqCst);
    }
}

/// How a [`Line`] treats what comes over it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Open,
    /// Nothing gets through.
    Cut,
    /// Requests of the live position wait until the mode changes.
    Hold,
    /// Asking for the status of the server waits until the mode changes.
    HoldStatus,
    /// Like `Open`, but what `HoldStatus` holds stays held.
    KeepStatus,
    /// The server says nothing of the live position and knows no request of it.
    OldServer,
}

/// A request that came over the line.
#[derive(Debug, Clone)]
struct Asked {
    at: Instant,
    /// Method and path.
    what: String,
    body: Vec<u8>,
}

/// The way to the server at `target`, one request per connection.
struct Line {
    url: String,
    mode: Arc<Mutex<Mode>>,
    asked: Arc<Mutex<Vec<Asked>>>,
}

impl Line {
    fn new(target: &str) -> Line {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let target = target.trim_start_matches("http://").trim_end_matches('/');
        let target = target.to_owned();
        let mode = Arc::new(Mutex::new(Mode::Open));
        let asked = Arc::new(Mutex::new(Vec::new()));
        let (modes, notes) = (Arc::clone(&mode), Arc::clone(&asked));
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (target, mode, asked) = (target.clone(), modes.clone(), notes.clone());
                std::thread::spawn(move || pass_on(stream, &target, &mode, &asked));
            }
        });
        Line { url, mode, asked }
    }

    fn set(&self, mode: Mode) {
        *lock(&self.mode) = mode;
    }

    /// The requests that start with `what`, in their order.
    fn asked(&self, what: &str) -> Vec<Asked> {
        let asked = lock(&self.asked);
        let asked = asked.iter().filter(|asked| asked.what.starts_with(what));
        asked.cloned().collect()
    }

    /// When the reports came and what they said.
    fn reports(&self) -> Vec<(Instant, LiveReport)> {
        let reports = self.asked("PUT /api/v1/live").into_iter();
        reports
            .map(|asked| (asked.at, serde_json::from_slice(&asked.body).unwrap()))
            .collect()
    }
}

fn pass_on(
    mut client: TcpStream,
    target: &str,
    mode: &Mutex<Mode>,
    asked: &Mutex<Vec<Asked>>,
) -> Option<()> {
    let is = |wanted: Mode| *lock(mode) == wanted;
    if is(Mode::Cut) {
        return None;
    }
    let mut request = Vec::new();
    let mut buffer = [0u8; 4096];
    let (head, body) = loop {
        let end = request.windows(4).position(|w| w == b"\r\n\r\n");
        if let Some(end) = end {
            let head = String::from_utf8_lossy(&request[..end]).into_owned();
            let length = head.lines().find_map(|line| {
                let (name, value) = line.split_once(':')?;
                let length = name.eq_ignore_ascii_case("content-length");
                length.then(|| value.trim().parse::<usize>().unwrap())
            });
            if request.len() >= end + 4 + length.unwrap_or(0) {
                break (head, request[end + 4..].to_vec());
            }
        }
        match client.read(&mut buffer).ok()? {
            0 => return None,
            n => request.extend_from_slice(&buffer[..n]),
        }
    };
    let mut words = head.split(' ');
    let what = format!("{} {}", words.next()?, words.next()?);
    let live = what.contains("/api/v1/live");
    let status = what == "GET /api/v1/status";
    lock(asked).push(Asked {
        at: Instant::now(),
        what,
        body: body.clone(),
    });
    let held = status && is(Mode::HoldStatus);
    while live && is(Mode::Hold) || held && (is(Mode::HoldStatus) || is(Mode::KeepStatus)) {
        sleep(Duration::from_millis(10));
    }
    if is(Mode::Cut) {
        return None;
    }
    if live && is(Mode::OldServer) {
        let body = r#"{"error":"not_found"}"#;
        let head = "HTTP/1.1 404 Not Found\r\nContent-Type: application/json";
        let length = body.len();
        let answer =
            format!("{head}\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}");
        return client.write_all(answer.as_bytes()).ok();
    }
    let mut server = TcpStream::connect(target).ok()?;
    let head = format!("{head}\r\nConnection: close\r\n\r\n");
    server.write_all(head.as_bytes()).ok()?;
    server.write_all(&body).ok()?;
    let mut answer = Vec::new();
    server.read_to_end(&mut answer).ok()?;
    if is(Mode::OldServer) {
        let text = String::from_utf8(answer).unwrap();
        answer = text.replace("\"live\":", "\"evil\":").into_bytes();
    }
    client.write_all(&answer).ok()
}

/// A device of alex or kim that goes over a line of its own.
struct Device {
    app: App,
    heard: Arc<Heard>,
    line: Line,
    dir: PathBuf,
    kind: AppKind,
}

fn open_device(dir: &Path, kind: AppKind) -> (App, Arc<Heard>) {
    let heard = Arc::new(Heard::default());
    let app = open_with(dir, heard.clone());
    set_sync_manual(&app, true);
    set_live_timing(
        &app,
        LiveTiming {
            moving: MOVING,
            still: STILL,
            look: LOOK,
            ..LiveTiming::default()
        },
    );
    app.set_app_kind(kind);
    (app, heard)
}

impl Device {
    /// Signed in as alex, with kim among the contacts.
    fn new(world: &World, name: &str, kind: AppKind) -> Device {
        Device::of(world, name, kind, "alex", world.user)
    }

    /// Signed in as `login`, whose id is `user`, after a first round.
    fn of(world: &World, name: &str, kind: AppKind, login: &str, user: Uuid) -> Device {
        let dir = world.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let (app, heard) = open_device(&dir, kind);
        let line = Line::new(&world.server.url);
        app.set_account_server(&line.url).unwrap();
        let device = Device {
            app,
            heard,
            line,
            dir,
            kind,
        };
        device.sign_in(login);
        world.round_of(&device.app, user);
        device
    }

    fn sign_in(&self, login: &str) {
        let way = SignIn::Password {
            login: login.into(),
            password: PASSWORD.into(),
        };
        self.app.sign_in(way, "Device", true).unwrap();
    }

    /// Closes the app; it is opened again by [`Closed::open`].
    fn close(self) -> Closed {
        drop(self.app);
        Closed {
            line: self.line,
            dir: self.dir,
            kind: self.kind,
        }
    }

    fn status(&self) -> Option<LiveStatus> {
        self.app.live_status().unwrap()
    }

    fn positions(&self) -> Vec<LivePosition> {
        self.app.live_positions().unwrap()
    }

    /// How often it asked for the positions of others.
    fn looked(&self) -> usize {
        self.line.asked("GET /api/v1/live").len()
    }

    fn problem(&self) -> Option<SyncProblem> {
        self.status().and_then(|status| status.problem)
    }
}

struct Closed {
    line: Line,
    dir: PathBuf,
    kind: AppKind,
}

impl Closed {
    /// Nobody is signed in yet.
    fn open(self) -> Device {
        let (app, heard) = open_device(&self.dir, self.kind);
        Device {
            app,
            heard,
            line: self.line,
            dir: self.dir,
            kind: self.kind,
        }
    }
}

fn trail(world: &World) -> Device {
    Device::new(world, "phone", AppKind::Trail)
}

/// A Base of kim.
fn map(world: &World, kim: &Account) -> Device {
    Device::of(world, "map", AppKind::Base, "kim", kim.user)
}

/// A fix taken now, `metres` north of the start.
fn fix(metres: f64) -> Fix {
    Fix {
        lat: 47.0 + metres / 111_195.08,
        lon: 11.0,
        ele: Some(700.0),
        time_ms: now_ms(),
        h_accuracy_m: Some(8.0),
        speed_mps: None,
        course_deg: Some(90.0),
    }
}

/// What the server shows kim.
fn seen(world: &World, kim: &Account) -> Vec<LiveSeen> {
    let storage = World::storage(&kim_dir(world, "one"), kim.user);
    let row = storage.account(kim.user).unwrap().unwrap();
    let client = SyncClient::new(&row.server, row.token.as_deref().unwrap()).unwrap();
    client.live_seen().unwrap()
}

/// The conversation as kim has it after a round of `from`.
fn kims_messages(world: &World, kim: &Account, from: &App) -> Vec<MessageView> {
    world.round(from);
    world.round_of(&kim.one, kim.user);
    kim.one.chat_messages(world.user).unwrap()
}

/// Of each live message: whether it begins and whether it runs.
fn lives(messages: &[MessageView]) -> Vec<(bool, bool)> {
    let lives = messages.iter().filter_map(|m| match m.attachment {
        Some(AttachmentView::Live {
            begins, running, ..
        }) => Some((begins, running)),
        _ => None,
    });
    lives.collect()
}

const HOUR: Option<Duration> = Some(Duration::from_secs(3600));

#[test]
fn a_contact_sees_where_one_is() {
    let (world, kim) = chat("live-sees");
    let phone = trail(&world);
    // Known before it starts, two seconds old when it arrived.
    let mut here = fix(0.0);
    here.time_ms -= 2000;
    phone.app.handle_fix(here);
    let status = phone.app.live_start(&[kim.user, kim.user], HOUR).unwrap();
    assert_eq!(status.recipients, [kim.user]);
    assert_eq!(status.until_ms, Some(status.began_at_ms + 3_600_000));
    assert_eq!((status.last_sent_ms, status.problem), (None, None));

    wait_until("the position", || !seen(&world, &kim).is_empty());
    let seen = seen(&world, &kim);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].user, world.user);
    assert_eq!((seen[0].lat, seen[0].lon), (here.lat, here.lon));
    assert_eq!(seen[0].accuracy_m, Some(8.0));
    assert_eq!(seen[0].course_deg, Some(90.0));
    assert!((2000..12_000).contains(&seen[0].age_ms), "{seen:?}");
    assert!((3580..=3600).contains(&seen[0].ends_in_s.unwrap()));

    wait_until("the status", || {
        phone.status().unwrap().last_sent_ms.is_some()
    });
    wait_until("the news", || {
        let all = phone.heard.all();
        let sent = |(status, _): &(Option<LiveStatus>, _)| {
            status.as_ref().is_some_and(|s| s.last_sent_ms.is_some())
        };
        all.first() == Some(&(Some(status.clone()), None)) && all.iter().any(sent)
    });
}

#[test]
fn starting_and_stopping_write_messages() {
    let (world, kim) = chat("live-messages");
    let phone = trail(&world);
    let status = phone.app.live_start(&[kim.user], HOUR).unwrap();
    let messages = kims_messages(&world, &kim, &phone.app);
    assert_eq!(lives(&messages), [(true, true)]);
    let Some(AttachmentView::Live {
        until_ms: Some(until_ms),
        ..
    }) = messages[0].attachment
    else {
        panic!("{messages:?}");
    };
    assert_about(until_ms, status.until_ms.unwrap());
    let chats = kim.one.chats().unwrap();
    assert_eq!(chats[0].last_attachment.as_deref(), Some("live"));

    phone.app.live_stop().unwrap();
    assert_eq!(phone.status(), None);
    assert!(phone.heard.ended(LiveEnd::Stopped));
    let messages = kims_messages(&world, &kim, &phone.app);
    assert_eq!(lives(&messages), [(true, false), (false, false)]);
    let chats = kim.one.chats().unwrap();
    assert_eq!(chats[0].last_attachment.as_deref(), Some("live_end"));

    // Nothing runs: nothing more is written or told.
    phone.app.live_stop().unwrap();
    assert_eq!(phone.heard.ends(), [LiveEnd::Stopped]);
    assert_eq!(kims_messages(&world, &kim, &phone.app).len(), 2);

    // A second start ends the first as if stopped; kim stays and only reads
    // that it begins anew.
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    phone.app.live_start(&[kim.user], None).unwrap();
    assert_eq!(phone.heard.ends(), [LiveEnd::Stopped; 2]);
    let lives = lives(&kims_messages(&world, &kim, &phone.app));
    assert_eq!(
        lives,
        [(true, false), (false, false), (true, false), (true, true)]
    );
}

#[test]
fn a_new_start_tells_only_those_left_out_that_it_ended() {
    let (world, kim) = chat("live-replaced");
    let lea = world.second_account("lea", "Lea");
    world.round(&world.a);
    world.round_of(&lea.one, lea.user);
    let phone = trail(&world);
    phone.app.live_start(&[kim.user, lea.user], HOUR).unwrap();
    phone.app.live_start(&[kim.user], HOUR).unwrap();

    let kims = lives(&kims_messages(&world, &kim, &phone.app));
    assert_eq!(kims, [(true, false), (true, true)]);
    world.round_of(&lea.one, lea.user);
    let leas = lives(&lea.one.chat_messages(world.user).unwrap());
    assert_eq!(leas, [(true, false), (false, false)]);
}

#[test]
fn a_share_without_a_right_recipient_does_not_begin() {
    let (world, kim) = chat("live-recipients");
    let phone = trail(&world);
    for to in [vec![], vec![Uuid::now_v7()], vec![kim.user, world.user]] {
        let refused = phone.app.live_start(&to, HOUR);
        assert!(
            matches!(refused, Err(AppError::NoSuchContact)),
            "{refused:?}"
        );
    }
    phone.line.set(Mode::Cut);
    let refused = phone.app.live_start(&[kim.user], HOUR);
    assert!(matches!(refused, Err(AppError::Sync(_))), "{refused:?}");
    phone.line.set(Mode::Open);
    phone.app.sign_out_device(true).unwrap();
    let refused = phone.app.live_start(&[kim.user], HOUR);
    assert!(matches!(refused, Err(AppError::NotSignedIn)), "{refused:?}");
    assert_eq!(phone.status(), None);
    assert!(phone.heard.all().is_empty());
    assert!(phone.app.chat_messages(kim.user).unwrap().is_empty());
}

/// Hands over a fix every 50 ms for `span`, each `step` metres on.
fn move_on(app: &App, step: f64, span: Duration) {
    let start = Instant::now();
    let mut n = 0.0;
    while start.elapsed() < span {
        app.handle_fix(fix(n * step));
        n += 1.0;
        sleep(Duration::from_millis(50));
    }
}

/// The reports came `at_least` apart. Looked at over all of them: on a busy
/// machine one may take long to arrive, and the next one seems to come soon.
fn assert_pauses(reports: &[(Instant, LiveReport)], at_least: Duration) {
    let pauses = u32::try_from(reports.len() - 1).unwrap();
    let took = reports[reports.len() - 1].0 - reports[0].0;
    let slack = Duration::from_millis(700);
    assert!(took + slack >= at_least * pauses, "{pauses} in {took:?}");
}

#[test]
fn standing_still_reports_less() {
    let (world, kim) = chat("live-still");
    let phone = trail(&world);
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    // Fixes that wander by less than 15 m.
    move_on(&phone.app, 0.1, STILL * 2 + STILL / 2);
    let reports = phone.line.reports();
    assert!((2..=3).contains(&reports.len()), "{}", reports.len());
    assert_pauses(&reports, STILL);

    // The receiver says nothing more: the last fix goes again, older.
    let before = reports.len();
    wait_until("two more", || phone.line.reports().len() >= before + 2);
    let reports = phone.line.reports();
    assert_pauses(&reports, STILL);
    let [.., (_, one), (_, two)] = &reports[..] else {
        panic!("too few");
    };
    assert_eq!((one.lat, one.lon), (two.lat, two.lon));
    assert!(two.age_ms > one.age_ms, "{} {}", one.age_ms, two.age_ms);
}

#[test]
fn walking_reports_more() {
    let (world, kim) = chat("live-walking");
    let phone = trail(&world);
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    move_on(&phone.app, 20.0, STILL * 4);
    let reports = phone.line.reports();
    // 16 fit in, 5 when standing still; a busy machine makes fewer of them.
    assert!(reports.len() >= 7, "{}", reports.len());
    assert_pauses(&reports, MOVING);
    let mut places: Vec<f64> = reports.iter().map(|(_, report)| report.lat).collect();
    places.dedup();
    assert_eq!(places.len(), reports.len());
}

#[test]
fn offline_positions_are_not_made_up_for() {
    let (world, kim) = chat("live-offline");
    let phone = trail(&world);
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    phone.line.set(Mode::Cut);
    for n in 0..10 {
        phone.app.handle_fix(fix(f64::from(n) * 20.0));
        sleep(Duration::from_millis(60));
    }
    wait_until("the problem", || {
        phone.problem() == Some(SyncProblem::Unreachable)
    });
    assert!(phone.line.reports().is_empty());

    let newest = fix(500.0);
    phone.app.handle_fix(newest);
    // A report of the one before may be on its way to the line just now.
    sleep(MOVING);
    phone.line.set(Mode::Open);
    wait_until("the position", || !seen(&world, &kim).is_empty());
    assert_eq!(seen(&world, &kim)[0].lat, newest.lat);
    wait_until("the status", || phone.problem().is_none());
    sleep(A_WHILE);
    let reports = phone.line.reports();
    assert!(reports.iter().all(|(_, report)| report.lat == newest.lat));
    assert!(reports.len() <= 3, "{}", reports.len());
    assert!(phone.heard.ends().is_empty());
}

#[test]
fn stopping_offline_is_made_up_for() {
    let (world, kim) = chat("live-stop-offline");
    let phone = trail(&world);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    assert!(!phone.app.live_ending());

    phone.line.set(Mode::Cut);
    phone.app.live_stop().unwrap();
    assert_eq!(phone.status(), None);
    assert!(phone.heard.ended(LiveEnd::Stopped));
    assert!(phone.app.live_ending());
    let phone = phone.close().open();
    assert!(!phone.app.live_ending(), "nobody is signed in yet");
    phone.app.resume_account().unwrap();
    sleep(Duration::from_millis(500));
    assert_eq!(seen(&world, &kim).len(), 1);
    assert!(phone.app.live_ending());
    assert_eq!(phone.heard.through(), 0);

    phone.line.set(Mode::Open);
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    wait_until("the news", || phone.heard.through() == 1);
    assert!(!phone.app.live_ending());
    wait_until("the answer", || {
        let storage = World::storage(&phone.dir, world.user);
        storage.setting("live.share").unwrap().is_none()
    });
    assert_eq!(phone.status(), None);
    assert!(phone.heard.all().is_empty());
    let messages = kims_messages(&world, &kim, &phone.app);
    assert_eq!(lives(&messages), [(true, false), (false, false)]);
}

/// The app was away, or the device asleep: whoever looks at it again does
/// not wait for the next try.
#[test]
fn an_end_is_tried_again_when_the_map_comes_back() {
    let (world, kim) = chat("live-stop-map");
    let phone = trail(&world);
    phone.app.live_watch(true);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    phone.line.set(Mode::Cut);
    phone.app.live_stop().unwrap();
    // The tries follow after five, ten and twenty seconds.
    sleep(Duration::from_secs(6));
    phone.app.live_watch(false);
    phone.line.set(Mode::Open);
    let begun = Instant::now();
    phone.app.live_watch(true);
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    assert!(begun.elapsed() < Duration::from_secs(4));
    wait_until("the news", || !phone.app.live_ending());
}

const HOUR_MS: i64 = 3_600_000;

/// One that sends to kim and whose first position the server took.
fn reporting(world: &World, kim: &Account, lasts: Option<Duration>) -> Device {
    let phone = trail(world);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], lasts).unwrap();
    wait_until("the position", || {
        let status = phone.status();
        status.is_some_and(|status| status.last_sent_ms.is_some())
    });
    phone
}

#[test]
fn twelve_hours_of_silence_end_it() {
    for lasts in [None, Some(Duration::from_secs(20 * 3600))] {
        let (world, kim) = alone(&format!("live-silent-{}", lasts.is_some()));
        let phone = reporting(&world, &kim, lasts);
        phone.line.set(Mode::Cut);
        set_clock_offset_ms(12 * HOUR_MS - 60_000);
        phone.app.handle_fix(fix(50.0));
        wait_until("the problem", || phone.problem().is_some());
        assert!(phone.heard.ends().is_empty());

        set_clock_offset_ms(12 * HOUR_MS);
        wait_until("the end", || phone.heard.ended(LiveEnd::Silent));
        assert_eq!(phone.status(), None);
        // The server forgets it by itself: the sender waits for nothing.
        assert!(!phone.app.live_ending());
        let messages = phone.app.chat_messages(kim.user).unwrap();
        assert_eq!(lives(&messages).len(), 1);
        // It is told all the same, as the clock may have been wrong.
        phone.line.set(Mode::Open);
        wait_until("the end at the server", || seen(&world, &kim).is_empty());
        let reports = phone.line.reports().len();
        phone.app.handle_fix(fix(100.0));
        sleep(MOVING * 2);
        assert_eq!(phone.line.reports().len(), reports);
    }
}

#[test]
fn a_silent_share_does_not_come_back_after_a_restart() {
    let (world, kim) = alone("live-silent-restart");
    let phone = reporting(&world, &kim, None);
    let storage = World::storage(&phone.dir, world.user);
    wait_until("the report to be stored", || {
        let stored = storage.setting("live.share").unwrap().unwrap();
        let stored: serde_json::Value = serde_json::from_str(&stored).unwrap();
        stored["running"]["last_taken_ms"].is_i64()
    });
    let phone = phone.close();
    set_clock_offset_ms(11 * HOUR_MS);
    let phone = phone.open();
    phone.app.resume_account().unwrap();
    assert!(phone.status().is_some());

    let phone = phone.close();
    set_clock_offset_ms(12 * HOUR_MS);
    let before = phone.line.reports().len();
    let phone = phone.open();
    phone.app.resume_account().unwrap();
    phone.app.handle_fix(fix(0.0));
    assert_eq!(phone.status(), None);
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    sleep(MOVING * 2);
    assert_eq!(phone.line.reports().len(), before);
    assert!(phone.heard.all().is_empty());
    let messages = phone.app.chat_messages(kim.user).unwrap();
    assert_eq!(lives(&messages).len(), 1);
}

/// The server counts from a moment earlier, and may be the first to end it.
#[test]
fn a_refusal_after_nearly_twelve_hours_is_silence() {
    let (world, kim) = alone("live-silent-refused");
    let phone = reporting(&world, &kim, None);
    let share = phone.line.reports()[0].1.share;
    let storage = World::storage(&phone.dir, world.user);
    let row = storage.account(world.user).unwrap().unwrap();
    phone.line.set(Mode::Hold);
    set_clock_offset_ms(12 * HOUR_MS - 60_000);
    let client = SyncClient::new(&world.server.url, row.token.as_deref().unwrap()).unwrap();
    client.live_end(share).unwrap();
    phone.app.handle_fix(fix(50.0));
    phone.line.set(Mode::Open);
    wait_until("the end", || !phone.heard.ends().is_empty());
    assert_eq!(phone.heard.ends(), [LiveEnd::Silent]);
}

#[test]
fn nobody_sends_for_more_than_a_day() {
    let (world, kim) = chat("live-too-long");
    let phone = trail(&world);
    let day = Duration::from_secs(24 * 3600);
    let refused = phone
        .app
        .live_start(&[kim.user], Some(day + Duration::from_secs(1)));
    assert!(matches!(refused, Err(AppError::Storage(_))), "{refused:?}");
    assert_eq!(phone.status(), None);
    phone.app.live_start(&[kim.user], Some(day)).unwrap();
    phone.app.handle_fix(fix(0.0));
    wait_until("the position", || !seen(&world, &kim).is_empty());
}

#[test]
fn it_ends_without_a_fix() {
    let (world, kim) = chat("live-no-fix");
    let phone = trail(&world);
    let lasts = Some(Duration::from_secs(1));
    let begun = Instant::now();
    phone.app.live_start(&[kim.user], lasts).unwrap();
    wait_until("the end", || phone.heard.ended(LiveEnd::Over));
    assert!(begun.elapsed() >= Duration::from_secs(1));
    assert!(begun.elapsed() < Duration::from_secs(5));
    assert_eq!(phone.status(), None);
    // Everybody knew the time: no message. It counts from when the server
    // took the message of the begin.
    let messages = || lives(&kims_messages(&world, &kim, &phone.app));
    assert_eq!(messages().len(), 1);
    wait_until("the end for kim", || messages() == [(true, false)]);
    phone.app.handle_fix(fix(0.0));
    sleep(MOVING * 2);
    assert!(phone.line.reports().is_empty());
}

#[test]
fn it_ends_while_a_report_is_on_its_way() {
    let (world, kim) = chat("live-over-held");
    let phone = trail(&world);
    phone.line.set(Mode::Hold);
    phone.app.handle_fix(fix(0.0));
    let begun = Instant::now();
    let lasts = Some(Duration::from_secs(2));
    phone.app.live_start(&[kim.user], lasts).unwrap();
    wait_until("the report", || !phone.line.reports().is_empty());
    wait_until("the end", || phone.heard.ended(LiveEnd::Over));
    assert!(begun.elapsed() < Duration::from_secs(5));
}

#[test]
fn it_goes_on_after_a_restart() {
    let (world, kim) = chat("live-restart");
    let phone = trail(&world);
    let begun = phone.app.live_start(&[kim.user], HOUR).unwrap();
    let phone = phone.close().open();
    assert_eq!(phone.status(), None);
    phone.app.resume_account().unwrap();
    assert_eq!(phone.status(), Some(begun.clone()));
    assert_eq!(phone.heard.all(), [(Some(begun), None)]);

    let here = fix(100.0);
    phone.app.handle_fix(here);
    wait_until("the position", || !seen(&world, &kim).is_empty());
    assert_eq!(seen(&world, &kim)[0].lat, here.lat);
    assert!(seen(&world, &kim)[0].ends_in_s.unwrap() <= 3600);
    phone.app.live_stop().unwrap();
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    let messages = kims_messages(&world, &kim, &phone.app);
    assert_eq!(lives(&messages), [(true, false), (false, false)]);
}

#[test]
fn a_share_that_is_over_does_not_come_back() {
    let (world, kim) = chat("live-over");
    let phone = trail(&world);
    let lasts = Some(Duration::from_secs(1));
    phone.app.live_start(&[kim.user], lasts).unwrap();
    let phone = phone.close();
    sleep(Duration::from_millis(1100));
    let phone = phone.open();
    phone.app.resume_account().unwrap();
    phone.app.handle_fix(fix(0.0));
    sleep(MOVING * 2);
    assert_eq!(phone.status(), None);
    assert!(phone.heard.all().is_empty());
    assert!(phone.line.reports().is_empty());
    let storage = World::storage(&phone.dir, world.user);
    assert_eq!(storage.setting("live.share").unwrap(), None);
    let messages = || lives(&kims_messages(&world, &kim, &phone.app));
    assert_eq!(messages().len(), 1);
    wait_until("the end for kim", || messages() == [(true, false)]);
}

#[test]
fn the_second_device_takes_over() {
    let (world, kim) = chat("live-takeover");
    let first = trail(&world);
    let second = Device::new(&world, "second", AppKind::Trail);
    first.app.handle_fix(fix(0.0));
    first.app.live_start(&[kim.user], HOUR).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    world.round(&first.app);

    let there = fix(1000.0);
    second.app.handle_fix(there);
    second.app.live_start(&[kim.user], HOUR).unwrap();
    wait_until("the other position", || {
        seen(&world, &kim)[0].lat == there.lat
    });
    first.app.handle_fix(fix(50.0));
    wait_until("the end", || first.heard.ended(LiveEnd::Elsewhere));
    assert_eq!(first.status(), None);

    sleep(MOVING * 2);
    assert_eq!(seen(&world, &kim)[0].lat, there.lat);
    assert!(second.heard.ends().is_empty());
    // The first one told the end of its own share, not of the new one.
    world.round(&second.app);
    let messages = kims_messages(&world, &kim, &first.app);
    assert_eq!(
        lives(&messages),
        [(true, false), (true, true), (false, false)]
    );
}

#[test]
fn nobody_left_ends_it() {
    let (world, kim) = chat("live-nobody");
    let phone = trail(&world);
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    world
        .server
        .accounts()
        .unwrap()
        .set_disabled("kim", true)
        .unwrap();
    phone.app.handle_fix(fix(0.0));
    wait_until("the end", || phone.heard.ended(LiveEnd::NoRecipient));
    assert_eq!(phone.status(), None);
    let messages = phone.app.chat_messages(kim.user).unwrap();
    assert_eq!(lives(&messages).len(), 1);
}

#[test]
fn signing_out_ends_it() {
    let (world, kim) = chat("live-sign-out");
    let running = |name: &str, kind: AppKind| {
        let device = Device::new(&world, name, kind);
        device.app.handle_fix(fix(0.0));
        device.app.live_start(&[kim.user], None).unwrap();
        wait_until("the position", || !seen(&world, &kim).is_empty());
        device
    };
    // The entries stay, or they go, or the account is only locked.
    let kept = running("kept", AppKind::Trail);
    kept.app.sign_out_device(true).unwrap();
    assert!(seen(&world, &kim).is_empty());
    assert!(!kept.line.asked("DELETE /api/v1/live").is_empty());
    let messages = kept.app.chat_messages(kim.user).unwrap();
    assert_eq!(lives(&messages), [(true, false), (false, false)]);

    let removed = running("removed", AppKind::Trail);
    removed.app.remove_account_from_device().unwrap();
    assert!(seen(&world, &kim).is_empty());
    assert!(!removed.line.asked("DELETE /api/v1/live").is_empty());
    let storage = World::storage(&removed.dir, world.user);
    assert_eq!(storage.setting("live.share").unwrap(), None);

    let locked = running("locked", AppKind::Base);
    locked.app.lock().unwrap();
    wait_until("the end at the server", || seen(&world, &kim).is_empty());

    for device in [&kept, &removed, &locked] {
        assert!(device.heard.ended(LiveEnd::SignedOut));
        assert_eq!(device.heard.ends().len(), 1);
        assert_eq!(device.status(), None);
        let reports = device.line.reports().len();
        device.app.handle_fix(fix(100.0));
        sleep(MOVING * 2);
        assert_eq!(device.line.reports().len(), reports);
    }
}

/// The server shows nothing of a device that is gone, and the end can never
/// get through: nobody is told to wait for it.
#[test]
fn a_device_signed_out_elsewhere_waits_for_no_end() {
    let (world, kim) = chat("live-removed-ending");
    let phone = reporting(&world, &kim, None);
    let storage = World::storage(&phone.dir, world.user);
    let device = storage.account(world.user).unwrap().unwrap().device_id;
    phone.line.set(Mode::Cut);
    phone.app.live_stop().unwrap();
    // The first try fails; the next comes only after five seconds.
    sleep(Duration::from_millis(500));
    assert!(phone.app.live_ending());

    world.b.remove_account_device(device).unwrap();
    assert!(seen(&world, &kim).is_empty());
    phone.line.set(Mode::Open);
    // Another call than the end hears of it first.
    assert!(phone.app.account_devices().is_err());
    assert!(!phone.app.live_ending());
    wait_until("the news", || phone.heard.through() == 1);
    let phone = phone.close().open();
    phone.app.resume_account().unwrap();
    assert!(!phone.app.live_ending());
}

#[test]
fn a_device_signed_out_elsewhere_stops() {
    let (world, kim) = chat("live-removed-elsewhere");
    let phone = trail(&world);
    phone.app.live_start(&[kim.user], None).unwrap();
    let storage = World::storage(&phone.dir, world.user);
    let device = storage.account(world.user).unwrap().unwrap().device_id;
    world.b.remove_account_device(device).unwrap();
    phone.app.handle_fix(fix(0.0));
    wait_until("the end", || phone.heard.ended(LiveEnd::SignedOut));
    assert_eq!(phone.status(), None);
    assert!(seen(&world, &kim).is_empty());
}

#[test]
fn another_account_does_not_inherit_it() {
    let (world, kim) = chat("live-inherit");
    let base = Device::new(&world, "shared", AppKind::Base);
    base.sign_in("kim");
    base.app.unlock(world.user, PASSWORD).unwrap();
    let start = || {
        base.app.handle_fix(fix(0.0));
        base.app.live_start(&[kim.user], None).unwrap();
        wait_until("the position", || !seen(&world, &kim).is_empty());
    };
    start();
    base.app.unlock(kim.user, PASSWORD).unwrap();
    assert_eq!(base.status(), None);
    assert!(base.heard.ended(LiveEnd::SignedOut));
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    // Written as alex, not as kim.
    assert!(base.app.chat_messages(world.user).unwrap().is_empty());
    base.app.unlock(world.user, PASSWORD).unwrap();
    assert_eq!(base.status(), None);
    let messages = base.app.chat_messages(kim.user).unwrap();
    assert_eq!(lives(&messages), [(true, false), (false, false)]);

    // Also if the app was closed meanwhile.
    start();
    let base = base.close().open();
    base.app.unlock(kim.user, PASSWORD).unwrap();
    assert_eq!(base.status(), None);
    assert!(base.heard.all().is_empty());
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    let reports = base.line.reports().len();
    base.app.handle_fix(fix(100.0));
    sleep(MOVING * 2);
    assert_eq!(base.line.reports().len(), reports);
    base.app.unlock(world.user, PASSWORD).unwrap();
    assert_eq!(base.status(), None);
    let messages = base.app.chat_messages(kim.user).unwrap();
    assert_eq!(lives(&messages).len(), 4);
}

#[test]
fn an_old_server_is_refused() {
    let (world, kim) = chat("live-old-server");
    let phone = trail(&world);
    phone.line.set(Mode::OldServer);
    phone.app.handle_fix(fix(0.0));
    let refused = phone.app.live_start(&[kim.user], HOUR).unwrap_err();
    assert!(matches!(refused, AppError::LiveUnsupported));
    assert_eq!(refused.code(), "live_unsupported");
    assert_eq!(phone.status(), None);
    assert!(phone.heard.all().is_empty());
    assert!(phone.app.chat_messages(kim.user).unwrap().is_empty());
    let storage = World::storage(&phone.dir, world.user);
    assert_eq!(storage.setting("live.share").unwrap(), None);
}

#[test]
fn a_recording_is_untouched() {
    let (world, kim) = chat("live-recording");
    let phone = trail(&world);
    let plain = open_with(
        &temp_dir("live-recording-plain"),
        Arc::new(Heard::default()),
    );
    let start = now_ms();
    phone.app.start_recording(Activity::Hike).unwrap();
    plain.start_recording(Activity::Hike).unwrap();
    for n in 0..60 {
        match n {
            20 => drop(phone.app.live_start(&[kim.user], None).unwrap()),
            40 => phone.app.live_stop().unwrap(),
            _ => {}
        }
        let mut fix = fix(f64::from(n) * 10.0);
        fix.time_ms = start + i64::from(n) * 5000;
        phone.app.handle_fix(fix);
        plain.handle_fix(fix);
        sleep(Duration::from_millis(10));
    }
    assert!(!phone.line.reports().is_empty());
    let line = plain.recording_line();
    assert!(line[0].len() > 40);
    assert_eq!(phone.app.recording_line(), line);
    let stopped = |app: &App| {
        let track = app.stop_recording().unwrap().unwrap();
        let detail = app.track_detail(track.id).unwrap();
        (detail.line, detail.record.stats)
    };
    assert_eq!(stopped(&phone.app), stopped(&plain));
}

#[test]
fn closing_does_not_wait_for_a_request() {
    let (world, kim) = chat("live-closing");
    let phone = trail(&world);
    phone.line.set(Mode::Hold);
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    phone.app.handle_fix(fix(0.0));
    wait_until("the request", || !phone.line.reports().is_empty());
    let begun = Instant::now();
    let phone = phone.close();
    assert!(begun.elapsed() < Duration::from_secs(1));
    // It goes on when the app is opened again.
    phone.line.set(Mode::Open);
    let phone = phone.open();
    phone.app.resume_account().unwrap();
    assert!(phone.status().is_some());
}

#[test]
fn an_answer_after_the_end_is_dropped() {
    let (world, kim) = chat("live-late");
    let phone = trail(&world);
    phone.line.set(Mode::Hold);
    phone.app.live_start(&[kim.user], HOUR).unwrap();
    phone.app.handle_fix(fix(0.0));
    wait_until("the request", || !phone.line.reports().is_empty());

    // Neither a fix nor the end waits for it.
    let begun = Instant::now();
    phone.app.handle_fix(fix(100.0));
    phone.app.live_stop().unwrap();
    assert!(begun.elapsed() < Duration::from_secs(1));
    assert!(phone.heard.ended(LiveEnd::Stopped));
    let told = phone.heard.all().len();

    phone.line.set(Mode::Open);
    wait_until("the end at the server", || {
        !phone.line.asked("DELETE /api/v1/live").is_empty() && seen(&world, &kim).is_empty()
    });
    sleep(MOVING * 2);
    assert!(seen(&world, &kim).is_empty());
    assert_eq!(phone.heard.all().len(), told);
    assert_eq!(phone.line.reports().len(), 1);
    assert_eq!(phone.status(), None);
}

#[test]
fn an_end_the_server_forgot_by_itself_is_dropped() {
    let (world, kim) = chat("live-forgotten");
    let phone = trail(&world);
    phone.app.live_start(&[kim.user], None).unwrap();
    phone.line.set(Mode::Cut);
    phone.app.live_stop().unwrap();
    let phone = phone.close();
    // The app stays closed until the server has given the share up; only
    // then is one try enough, whether it gets through or not.
    let mut storage = World::storage(&phone.dir, world.user);
    let stored = storage.setting("live.share").unwrap().unwrap();
    let mut kept: serde_json::Value = serde_json::from_str(&stored).unwrap();
    let gone = &mut kept["ending"][0]["gone_at_ms"];
    let twelve_hours = now_ms() + 12 * 3_600_000;
    assert!(gone.as_i64().unwrap() >= twelve_hours - 60_000);
    *gone = (now_ms() - 1).into();
    storage
        .set_setting("live.share", &kept.to_string(), now_ms())
        .unwrap();

    let phone = phone.open();
    phone.app.resume_account().unwrap();
    wait_until("the end to be dropped", || {
        storage.setting("live.share").unwrap().is_none()
    });
    phone.line.set(Mode::Open);
    sleep(Duration::from_secs(6));
    assert!(phone.line.asked("DELETE /api/v1/live").is_empty());
}

#[test]
fn a_sign_out_while_the_server_is_asked_begins_nothing() {
    let (world, kim) = chat("live-start-race");
    // `leave` happens while the status request of the start is open.
    let start_and = |device: &Device, leave: &dyn Fn(&App)| {
        device.app.handle_fix(fix(0.0));
        let asked = || device.line.asked("GET /api/v1/status").len();
        let before = asked();
        device.line.set(Mode::HoldStatus);
        std::thread::scope(|scope| {
            let starting = scope.spawn(|| device.app.live_start(&[kim.user], None));
            wait_until("the status request", || asked() > before);
            leave(&device.app);
            assert!(!starting.is_finished());
            device.line.set(Mode::Open);
            let refused = starting.join().unwrap();
            assert!(matches!(refused, Err(AppError::NotSignedIn)), "{refused:?}");
        });
        assert_eq!(device.status(), None);
        assert!(device.heard.all().is_empty());
        let storage = World::storage(&device.dir, world.user);
        assert_eq!(storage.setting("live.share").unwrap(), None);
        sleep(MOVING * 2);
        assert!(device.line.reports().is_empty());
        assert!(seen(&world, &kim).is_empty());
        // What alex has, whoever is signed in now.
        assert!(storage.chats().unwrap().is_empty());
    };
    let phone = trail(&world);
    start_and(&phone, &|app| app.sign_out_device(true).unwrap());
    // The same account is open again with the same access: still another session.
    let base = Device::new(&world, "base", AppKind::Base);
    start_and(&base, &|app| {
        app.lock().unwrap();
        app.unlock(world.user, PASSWORD).unwrap();
    });
}

#[test]
fn it_ends_even_if_nothing_can_be_stored() {
    let (world, kim) = chat("live-storage");
    let phone = trail(&world);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    let conn = rusqlite::Connection::open(phone.dir.join("app.sqlite")).unwrap();
    for (name, what) in [
        ("a", "INSERT ON messages"),
        ("b", "INSERT ON settings"),
        ("c", "UPDATE ON settings"),
        ("d", "DELETE ON settings"),
    ] {
        conn.execute_batch(&format!(
            "CREATE TRIGGER {name} BEFORE {what} BEGIN SELECT RAISE(ABORT, 'full'); END"
        ))
        .unwrap();
    }

    let failed = phone.app.live_stop();
    assert!(matches!(failed, Err(AppError::Storage(_))), "{failed:?}");
    assert_eq!(phone.status(), None);
    assert!(phone.heard.ended(LiveEnd::Stopped));
    wait_until("the end at the server", || seen(&world, &kim).is_empty());
    let reports = phone.line.reports().len();
    phone.app.handle_fix(fix(100.0));
    sleep(MOVING * 2);
    assert_eq!(phone.line.reports().len(), reports);

    // Stored as soon as there is room again, so it does not come back.
    let stored = || {
        let storage = World::storage(&phone.dir, world.user);
        storage.setting("live.share").unwrap()
    };
    assert!(stored().is_some());
    for name in ["a", "b", "c", "d"] {
        conn.execute_batch(&format!("DROP TRIGGER {name}")).unwrap();
    }
    wait_until("the end to be stored", || stored().is_none());
    let phone = phone.close().open();
    phone.app.resume_account().unwrap();
    assert_eq!(phone.status(), None);
}

#[test]
fn a_stop_while_the_server_is_asked_begins_nothing() {
    let (world, kim) = chat("live-stop-race");
    let phone = trail(&world);
    let asked = || phone.line.asked("GET /api/v1/status").len();
    let before = asked();
    phone.line.set(Mode::HoldStatus);
    std::thread::scope(|scope| {
        let starting = scope.spawn(|| phone.app.live_start(&[kim.user], None));
        wait_until("the status request", || asked() > before);
        phone.app.live_stop().unwrap();
        phone.line.set(Mode::Open);
        let refused = starting.join().unwrap().unwrap_err();
        assert!(matches!(refused, AppError::LiveCancelled), "{refused:?}");
        assert_eq!(refused.code(), "live_cancelled");
    });
    assert_eq!(phone.status(), None);
    assert!(phone.heard.all().is_empty());
    assert!(phone.app.chat_messages(kim.user).unwrap().is_empty());
}

#[test]
fn of_two_starts_the_later_one_counts() {
    let (world, kim) = chat("live-two-starts");
    let eva = world.second_account("eva", "Eva");
    let phone = trail(&world);
    let asked = || phone.line.asked("GET /api/v1/status").len();
    let before = asked();
    phone.line.set(Mode::HoldStatus);
    std::thread::scope(|scope| {
        let first = scope.spawn(|| phone.app.live_start(&[kim.user], None));
        wait_until("the first request", || asked() > before);
        // The requests held stay so; this one is answered before them.
        phone.line.set(Mode::KeepStatus);
        let second = phone.app.live_start(&[eva.user], None).unwrap();
        assert!(!first.is_finished());
        phone.line.set(Mode::Open);
        let refused = first.join().unwrap();
        assert!(
            matches!(refused, Err(AppError::LiveCancelled)),
            "{refused:?}"
        );
        assert_eq!(phone.status(), Some(second));
    });
    assert!(phone.heard.ends().is_empty());
    assert!(phone.app.chat_messages(kim.user).unwrap().is_empty());
    let messages = phone.app.chat_messages(eva.user).unwrap();
    assert_eq!(lives(&messages), [(true, true)]);
}

#[test]
fn a_refused_old_access_does_not_end_it_after_a_new_sign_in() {
    let (world, kim) = chat("live-new-access");
    let phone = trail(&world);
    phone.line.set(Mode::Hold);
    phone.app.live_start(&[kim.user], None).unwrap();
    phone.app.handle_fix(fix(0.0));
    wait_until("the report", || !phone.line.reports().is_empty());
    // The server forgets the device whose report is still on its way.
    phone.sign_in("alex");
    phone.line.set(Mode::Open);
    let there = fix(100.0);
    phone.app.handle_fix(there);
    wait_until("the position", || !seen(&world, &kim).is_empty());
    assert_eq!(seen(&world, &kim)[0].lat, there.lat);
    assert!(phone.heard.ends().is_empty());
    assert!(phone.status().is_some());
}

/// `at_ms` is `wanted`, or later by what the requests took on their way.
fn assert_about(at_ms: i64, wanted: i64) {
    let late = at_ms - wanted;
    assert!((-1000..5000).contains(&late), "{late}");
}

#[test]
fn positions_have_names_and_ages() {
    let (world, kim) = chat("live-names");
    let eva = world.second_account("eva", "Eva");
    world.round_of(&eva.two, eva.user);
    let base = map(&world, &kim);
    // Nobody of the contacts yet.
    let zoe = world.second_account("zoe", "Zoe");
    world.round_of(&zoe.two, zoe.user);
    let phone = trail(&world);
    let mut here = fix(0.0);
    here.time_ms -= 20_000;
    phone.app.handle_fix(here);
    let begun = phone.app.live_start(&[kim.user], HOUR).unwrap();
    for (app, metres) in [(&eva.two, 100.0), (&zoe.two, 200.0)] {
        app.handle_fix(fix(metres));
        app.live_start(&[kim.user], None).unwrap();
    }
    wait_until("the positions", || seen(&world, &kim).len() == 3);

    assert!(base.positions().is_empty());
    base.app.live_watch(true);
    wait_until("the news", || base.heard.looks() > 0);
    let positions = base.positions();
    let names: Vec<&str> = positions.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["", "Alex", "Eva"]);
    assert_eq!(positions[0].user, zoe.user);
    let alex = &positions[1];
    assert_eq!(alex.user, world.user);
    assert_eq!((alex.lat, alex.lon), (here.lat, here.lon));
    assert_eq!((alex.accuracy_m, alex.course_deg), (Some(8.0), Some(90.0)));
    assert_about(alex.at_ms, here.time_ms);
    assert_about(alex.until_ms.unwrap(), begun.until_ms.unwrap());
    assert_eq!(positions[2].until_ms, None);

    // Time passes, but nothing changed.
    let (told, looked) = (base.heard.looks(), base.looked());
    wait_until("more looks", || base.looked() >= looked + 3);
    assert_eq!(base.heard.looks(), told);
    let there = fix(500.0);
    phone.app.handle_fix(there);
    wait_until("the new place", || base.positions()[1].lat == there.lat);
    wait_until("the news", || base.heard.looks() > told);
    // No place of anybody gets into a log.
    let printed = format!("{:?}", base.positions());
    assert!(!printed.contains("47.0") && !printed.contains("11.0"));
}

#[test]
fn a_wrong_clock_changes_no_age() {
    const AHEAD_MS: i64 = 3 * 3_600_000;

    let (world, kim) = alone("live-wrong-clock");
    let phone = trail(&world);
    let base = map(&world, &kim);
    set_clock_offset_ms(AHEAD_MS);
    let mut here = fix(0.0);
    here.time_ms += AHEAD_MS;
    phone.app.handle_fix(here);
    let begun = phone.app.live_start(&[kim.user], HOUR).unwrap();
    assert!(begun.began_at_ms > now_ms() + AHEAD_MS / 2);
    wait_until("the position", || !seen(&world, &kim).is_empty());
    set_clock_offset_ms(0);

    base.app.live_watch(true);
    wait_until("the position", || !base.positions().is_empty());
    let position = &base.positions()[0];
    assert_about(position.at_ms, here.time_ms - AHEAD_MS);
    assert_about(
        position.until_ms.unwrap(),
        begun.until_ms.unwrap() - AHEAD_MS,
    );
}

/// How long it lasts counts from when the server took the message.
#[test]
fn a_senders_wrong_clock_changes_nothing_in_the_conversation() {
    const MINUTE_MS: i64 = 60_000;
    let (world, kim) = alone("live-senders-clock");
    let phone = trail(&world);
    for wrong_ms in [-180 * MINUTE_MS, 180 * MINUTE_MS] {
        for (lasts, lasts_ms) in [(HOUR, 60 * MINUTE_MS), (None, 720 * MINUTE_MS)] {
            set_clock_offset_ms(wrong_ms);
            let begun = phone.app.live_start(&[kim.user], lasts).unwrap();
            set_clock_offset_ms(0);
            let now = now_ms();
            assert!((begun.began_at_ms - now - wrong_ms).abs() < 20_000);
            let last = || kims_messages(&world, &kim, &phone.app).pop().unwrap();
            let Some(AttachmentView::Live {
                until_ms, running, ..
            }) = last().attachment
            else {
                panic!("not a live position");
            };
            assert!(running, "{wrong_ms} {lasts:?}");
            assert_eq!(until_ms.is_some(), lasts.is_some());
            if let Some(until_ms) = until_ms {
                assert_about(until_ms, now + lasts_ms);
            }
            let runs_at = |offset_ms| {
                set_clock_offset_ms(offset_ms);
                let last = kim.one.chat_messages(world.user).unwrap().pop().unwrap();
                set_clock_offset_ms(0);
                lives(&[last]) == [(true, true)]
            };
            assert!(runs_at(lasts_ms - MINUTE_MS), "{wrong_ms} {lasts:?}");
            assert!(!runs_at(lasts_ms + MINUTE_MS), "{wrong_ms} {lasts:?}");
        }
    }
}

#[test]
fn a_look_of_a_locked_account_shows_nobody() {
    let (world, kim) = chat("live-look-disabled");
    let phone = trail(&world);
    let base = map(&world, &kim);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    base.app.live_watch(true);
    world.round(&phone.app);
    world.round_of(&base.app, kim.user);
    wait_until("the position", || !base.positions().is_empty());
    let accounts = world.server.accounts().unwrap();
    accounts.set_disabled("kim", true).unwrap();
    wait_until("nobody", || base.positions().is_empty());
}

#[test]
fn offline_the_last_position_stays_and_ages() {
    let (world, kim) = chat("live-look-offline");
    let phone = trail(&world);
    let base = map(&world, &kim);
    let here = fix(0.0);
    phone.app.handle_fix(here);
    let lasts = Duration::from_secs(8);
    let begun = phone.app.live_start(&[kim.user], Some(lasts)).unwrap();
    base.app.live_watch(true);
    // It may have been asked before the position was there.
    world.round(&phone.app);
    world.round_of(&base.app, kim.user);
    wait_until("the position", || !base.positions().is_empty());
    base.line.set(Mode::Cut);
    sleep(LOOK * 2);

    let before = (base.positions(), base.heard.looks());
    assert_eq!(before.0.len(), 1);
    sleep(LOOK * 4);
    // The same time it was taken at, so it is older now.
    assert_eq!((base.positions(), base.heard.looks()), before);
    assert_about(before.0[0].at_ms, here.time_ms);

    let until_ms = before.0[0].until_ms.unwrap();
    assert_about(until_ms, begun.until_ms.unwrap());
    wait_until("the end", || base.positions().is_empty());
    assert!(now_ms() >= until_ms);
    wait_until("the news", || base.heard.looks() == before.1 + 1);
}

#[test]
fn it_goes_when_the_sender_stops() {
    let (world, kim) = chat("live-look-stop");
    let phone = trail(&world);
    let base = map(&world, &kim);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    base.app.live_watch(true);
    wait_until("the position", || !base.positions().is_empty());
    wait_until("the news", || base.heard.looks() == 1);
    phone.app.live_stop().unwrap();
    // Without its message: the next look shows it.
    wait_until("the end", || base.positions().is_empty());
    wait_until("the news", || base.heard.looks() == 2);
}

#[test]
fn nobody_asks_while_the_map_is_hidden() {
    let (world, kim) = chat("live-hidden");
    let phone = trail(&world);
    let base = map(&world, &kim);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    world.round(&phone.app);
    world.round_of(&base.app, kim.user);
    sleep(LOOK * 2);
    assert_eq!(base.looked(), 0);

    // Hidden again before the answer came: it is dropped.
    base.line.set(Mode::Hold);
    base.app.live_watch(true);
    wait_until("the request", || base.looked() == 1);
    base.app.live_watch(false);
    base.line.set(Mode::Open);
    sleep(LOOK * 3);
    assert_eq!((base.looked(), base.heard.looks()), (1, 0));
    assert!(base.positions().is_empty());

    base.app.live_watch(true);
    wait_until("the position", || !base.positions().is_empty());
    base.app.live_watch(false);
    sleep(LOOK);
    let looked = base.looked();
    sleep(LOOK * 3);
    assert_eq!(base.looked(), looked);
    // What was seen stays until it is over.
    assert_eq!(base.positions().len(), 1);
}

#[test]
fn a_message_wakes_the_watch() {
    let (world, kim) = chat("live-wakes");
    // A round by hand, and one of the app itself.
    for manual in [true, false] {
        let phone = Device::new(&world, &format!("phone-{manual}"), AppKind::Trail);
        let base = Device::of(
            &world,
            &format!("map-{manual}"),
            AppKind::Base,
            "kim",
            kim.user,
        );
        base.app.live_watch(true);
        wait_until("the first look", || base.looked() == 1);
        sleep(LOOK * 3);
        assert_eq!(base.looked(), 1);

        // A text is nothing to look for.
        phone.app.send_message(kim.user, "Hallo").unwrap();
        world.round(&phone.app);
        world.round_of(&base.app, kim.user);
        sleep(LOOK * 2);
        assert_eq!(base.looked(), 1);

        phone.app.live_start(&[kim.user], None).unwrap();
        world.round(&phone.app);
        match manual {
            true => drop(world.round_of(&base.app, kim.user)),
            false => {
                set_sync_manual(&base.app, false);
                base.app.sync_now();
            }
        }
        // It began, but where it is comes later: asked for until it is there.
        wait_until("more looks", || base.looked() >= 4);
        assert!(base.positions().is_empty());
        phone.app.handle_fix(fix(0.0));
        wait_until("the position", || base.positions().len() == 1);
        phone.app.live_stop().unwrap();
        world.round(&phone.app);
        wait_until("the end", || base.positions().is_empty());
    }
}

#[test]
fn an_old_server_is_asked_rarely() {
    let (world, kim) = chat("live-look-old");
    let phone = trail(&world);
    let base = map(&world, &kim);
    // Even though somebody is said to share.
    phone.app.live_start(&[kim.user], None).unwrap();
    world.round(&phone.app);
    world.round_of(&base.app, kim.user);
    base.line.set(Mode::OldServer);
    base.app.live_watch(true);
    wait_until("the request", || base.looked() == 1);
    sleep(LOOK * 5);
    assert_eq!((base.looked(), base.heard.looks()), (1, 0));
    assert!(base.positions().is_empty());
}

#[test]
fn a_late_answer_for_another_account_is_dropped() {
    let (world, kim) = chat("live-look-late");
    let phone = trail(&world);
    let base = Device::new(&world, "shared", AppKind::Base);
    base.sign_in("kim");
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    base.line.set(Mode::Hold);
    base.app.live_watch(true);
    wait_until("the request", || base.looked() == 1);
    base.app.unlock(world.user, PASSWORD).unwrap();
    base.line.set(Mode::Open);
    // alex's own look; nobody shares with alex.
    wait_until("the next request", || base.looked() == 2);
    sleep(LOOK * 2);
    assert!(base.positions().is_empty());
    assert_eq!(base.heard.looks(), 0);

    // What is shown goes with the account, and comes back with it.
    base.app.unlock(kim.user, PASSWORD).unwrap();
    wait_until("the position", || base.positions().len() == 1);
    wait_until("the news", || base.heard.looks() == 1);
    base.app.unlock(world.user, PASSWORD).unwrap();
    assert!(base.positions().is_empty());
    wait_until("the news", || base.heard.looks() == 2);
}

#[test]
fn signed_out_nobody_is_seen() {
    let (world, kim) = chat("live-look-signed-out");
    let phone = trail(&world);
    phone.app.handle_fix(fix(0.0));
    phone.app.live_start(&[kim.user], None).unwrap();
    wait_until("the position", || !seen(&world, &kim).is_empty());
    let other = Device::of(&world, "other", AppKind::Trail, "kim", kim.user);
    other.app.live_watch(true);
    wait_until("the position", || other.positions().len() == 1);
    wait_until("the news", || other.heard.looks() == 1);

    // Nor by an answer that is still on its way.
    other.line.set(Mode::Hold);
    let looked = other.looked();
    wait_until("a request", || other.looked() > looked);
    other.app.sign_out_device(true).unwrap();
    assert!(other.positions().is_empty());
    wait_until("the news", || other.heard.looks() == 2);
    other.line.set(Mode::Open);
    other.app.live_watch(false);
    other.app.live_watch(true);
    let looked = other.looked();
    sleep(LOOK * 3);
    assert!(other.positions().is_empty());
    assert_eq!((other.looked(), other.heard.looks()), (looked, 2));

    // It begins by itself once somebody signs in.
    other.sign_in("kim");
    wait_until("the position", || other.positions().len() == 1);

    // The server signed the device out, and no round has noticed it yet.
    let storage = World::storage(&other.dir, kim.user);
    let device = storage.account(kim.user).unwrap().unwrap().device_id;
    kim.one.remove_account_device(device).unwrap();
    wait_until("the end", || other.positions().is_empty());
}

#[test]
fn a_look_under_way_keeps_nobody_waiting() {
    let (world, kim) = chat("live-look-closing");
    let base = map(&world, &kim);
    base.line.set(Mode::Hold);
    base.app.live_watch(true);
    wait_until("the request", || base.looked() == 1);
    let begun = Instant::now();
    base.app.handle_fix(fix(0.0));
    assert!(base.positions().is_empty());
    base.app.live_watch(false);
    drop(base.close());
    assert!(begun.elapsed() < Duration::from_secs(1));
}
