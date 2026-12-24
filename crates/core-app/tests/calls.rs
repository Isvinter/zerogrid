//! Voice calls between apps at a real test server. The sound of each app is
//! a stand-in that answers the orders of the core at once. Every device
//! reaches the server over a line of its own that can be cut.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak};
use std::thread::sleep;
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use common::proxy::Cable;
use common::sync::{PASSWORD, now_ms};
use common::{open, temp_dir};
use core_app::testing::{CallTiming, set_call_timing, set_sync_manual, sync_round};
use core_app::{
    App, AppError, AppKind, AttachmentView, CallEnd, CallObserver, CallPhase, CallView, MediaEvent,
    MediaOrder, SignIn,
};
use core_sync::content::CallOutcome;
use core_sync::round::Policy;
use core_sync::store::MAX_FILE_BYTES;
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use rusqlite::Connection;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::config::{ApnsHosts, Apple, Calls};
use zerogrid_server::testing::{RunningServer, spawn, spawn_at_port};

const TOPIC: &str = "de.zeibig.zerogrid.trail";
const TURN_URL: &str = "turn:192.0.2.1:3478?transport=udp";
/// Long enough for something that would come to have come.
const A_WHILE: Duration = Duration::from_millis(400);

fn lock<T>(value: &Mutex<T>) -> MutexGuard<'_, T> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

fn secs(s: u64) -> Duration {
    Duration::from_secs(s)
}

/// Waits until `done` holds, at most 20 s.
fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < secs(20), "waited in vain for: {what}");
        sleep(Duration::from_millis(5));
    }
}

/// What the app hears, and its sound: it answers from inside the callback.
#[derive(Default)]
struct Ear {
    app: OnceLock<Weak<App>>,
    views: Mutex<Vec<CallView>>,
    orders: Mutex<Vec<(Uuid, MediaOrder)>>,
    nothing_rings: Mutex<usize>,
    /// The sound does nothing by itself.
    still: Mutex<bool>,
    /// What to do once with the next call that rings.
    on_ring: Mutex<Option<OnRing>>,
}

type OnRing = Box<dyn FnOnce(&App, Uuid) + Send>;

impl Ear {
    fn sound(&self, call: Uuid, order: &MediaOrder) {
        let Some(app) = self.app.get().and_then(Weak::upgrade) else {
            return;
        };
        let sdp = format!("sdp {}", Uuid::now_v7());
        let candidate = MediaEvent::Candidate {
            sdp: "candidate".into(),
            mid: Some("0".into()),
            index: 0,
        };
        let events = match order {
            MediaOrder::Open { offer: true, .. } | MediaOrder::Restart { .. } => {
                vec![MediaEvent::Offer { sdp }, candidate]
            }
            MediaOrder::SetOffer { .. } => {
                vec![MediaEvent::Answer { sdp }, candidate, MediaEvent::Connected]
            }
            MediaOrder::SetAnswer { .. } => vec![MediaEvent::Connected],
            _ => return,
        };
        for event in events {
            app.call_media(call, event);
        }
    }
}

impl CallObserver for Ear {
    fn on_call(&self, view: CallView) {
        let call = view.call;
        let rings = view.phase == CallPhase::Incoming;
        lock(&self.views).push(view);
        if rings && let Some(then) = lock(&self.on_ring).take() {
            then(&self.app.get().unwrap().upgrade().unwrap(), call);
        }
    }

    fn on_call_media(&self, call: Uuid, order: MediaOrder) {
        lock(&self.orders).push((call, order.clone()));
        if !*lock(&self.still) {
            self.sound(call, &order);
        }
    }

    fn on_nothing_rings(&self) {
        *lock(&self.nothing_rings) += 1;
    }
}

/// An app of an account, in front.
struct Device {
    app: Arc<App>,
    user: Uuid,
    ear: Arc<Ear>,
    cable: Cable,
    dir: PathBuf,
}

impl Device {
    fn phase(&self) -> Option<CallPhase> {
        self.app.call_status().map(|view| view.phase)
    }

    fn views(&self) -> Vec<CallView> {
        lock(&self.ear.views).clone()
    }

    fn phases(&self) -> Vec<CallPhase> {
        self.views().iter().map(|view| view.phase).collect()
    }

    /// Everything of `call` the app was told.
    fn phases_of(&self, call: Uuid) -> Vec<CallPhase> {
        let views = self.views().into_iter();
        let of_call = views.filter(|view| view.call == call);
        of_call.map(|view| view.phase).collect()
    }

    /// Waits until the call is there and the app was told, which comes a
    /// moment later.
    fn wait_for(&self, phase: CallPhase) {
        wait_until(&format!("{phase:?}"), || {
            self.phase() == Some(phase) && self.phases().last() == Some(&phase)
        });
    }

    /// Waits until the app was told that a call is over, as the last thing.
    fn wait_for_end(&self, end: CallEnd) {
        wait_until(&format!("the end {end:?}"), || {
            self.phases().last() == Some(&CallPhase::Over(end))
        });
        assert_eq!(self.phase(), None);
    }

    /// Waits until a call rings here and returns it.
    fn rung(&self) -> Uuid {
        self.wait_for(CallPhase::Incoming);
        self.app.call_status().unwrap().call
    }

    fn orders(&self, is: impl Fn(&MediaOrder) -> bool) -> usize {
        let orders = lock(&self.ear.orders);
        orders.iter().filter(|(_, order)| is(order)).count()
    }

    fn restarts(&self) -> usize {
        self.orders(|order| matches!(order, MediaOrder::Restart { .. }))
    }

    fn closes(&self) -> usize {
        self.orders(|order| matches!(order, MediaOrder::Close))
    }

    fn nothing_rings(&self) -> usize {
        *lock(&self.ear.nothing_rings)
    }

    fn be_still(&self, on: bool) {
        *lock(&self.ear.still) = on;
    }

    /// The network goes and takes the sound with it.
    fn lose_network(&self, call: Uuid) {
        self.cable.cut();
        self.app.call_media(call, MediaEvent::Disconnected);
    }

    fn find_network(&self) {
        self.cable.mend();
        self.app.call_network_changed();
    }

    fn round(&self) {
        let policy = Policy { large_files: true };
        sync_round(&self.app, self.user, policy, MAX_FILE_BYTES).unwrap();
    }

    /// The lines of calls with `peer`, after a round.
    fn lines(&self, peer: &Device) -> Vec<(CallOutcome, bool)> {
        self.round();
        let messages = self.app.chat_messages(peer.user).unwrap();
        let line = |view| match view {
            Some(AttachmentView::Call {
                outcome,
                duration_s,
            }) => Some((outcome, duration_s.is_some())),
            _ => None,
        };
        messages
            .into_iter()
            .filter_map(|message| line(message.attachment))
            .collect()
    }

    fn wait_for_line(&self, peer: &Device, outcome: CallOutcome) {
        wait_until("the line of the call", || !self.lines(peer).is_empty());
        let lasted = outcome == CallOutcome::Answered;
        assert_eq!(self.lines(peer), [(outcome, lasted)]);
    }

    fn unread(&self) -> u32 {
        self.app.unread_messages().unwrap()
    }
}

struct World {
    server: Option<RunningServer>,
    config: Config,
    url: String,
    dir: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        drop(self.server.take());
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A fresh P-256 key in PKCS#8 PEM, as Apple hands one out.
fn key_file(dir: &Path) -> PathBuf {
    let random = SystemRandom::new();
    let key = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &random).unwrap();
    let key = STANDARD.encode(key.as_ref());
    let pem = format!("-----BEGIN PRIVATE KEY-----\n{key}\n-----END PRIVATE KEY-----\n");
    let path = dir.join("AuthKey_TEST.p8");
    std::fs::write(&path, pem).unwrap();
    path
}

impl World {
    fn new(name: &str) -> World {
        World::with(name, true, false)
    }

    /// `with_apple`: takes registrations; nobody is woken, as nobody listens
    /// at the address given for Apple.
    fn with(name: &str, with_calls: bool, with_apple: bool) -> World {
        let dir = temp_dir(&format!("calls-{name}"));
        let secret = dir.join("turn-secret");
        std::fs::write(&secret, "SECRET-TURN-0123456789abcdef0123456789\n").unwrap();
        let nowhere = common::closed_port();
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("data")),
            public_url: None,
            apple: with_apple.then(|| Apple {
                key_file: key_file(&dir),
                key_id: "KEYID12345".into(),
                team_id: "TEAMID6789".into(),
                topic: TOPIC.into(),
                hosts: ApnsHosts {
                    production: nowhere.clone(),
                    sandbox: nowhere,
                },
            }),
            calls: with_calls.then(|| Calls {
                turn_url: TURN_URL.into(),
                turn_secret_file: secret,
            }),
        };
        let server = spawn(config.clone()).unwrap();
        World {
            url: server.url.clone(),
            server: Some(server),
            config,
            dir,
        }
    }

    fn server(&self) -> &RunningServer {
        self.server.as_ref().unwrap()
    }

    fn sockets(&self) -> usize {
        self.server().call_sockets()
    }

    fn wait_for_sockets(&self, count: usize) {
        wait_until(&format!("{count} connections"), || self.sockets() == count);
    }

    fn device(&self, name: &str, way: SignIn) -> Device {
        let dir = self.dir.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        let app = Arc::new(open(&dir));
        set_sync_manual(&app, true);
        app.set_app_kind(AppKind::Trail);
        let cable = Cable::to(&self.url);
        app.set_account_server(&cable.address).unwrap();
        let ear = Arc::new(Ear::default());
        ear.app.set(Arc::downgrade(&app)).unwrap();
        app.set_call_observer(ear.clone());
        let user = app.sign_in(way, name, true).unwrap().user_id;
        app.call_listen(true);
        Device {
            app,
            user,
            ear,
            cable,
            dir,
        }
    }

    /// A new account named like `login`, but with a capital letter.
    fn user(&self, login: &str) -> Device {
        let display = login[..1].to_uppercase() + &login[1..];
        let accounts = self.server().accounts().unwrap();
        let code = accounts.add_user(login, &display, now_ms()).unwrap();
        let password = PASSWORD.into();
        self.device(login, SignIn::Invite { code, password })
    }

    /// Another device of `login`.
    fn another(&self, login: &str) -> Device {
        let way = SignIn::Password {
            login: login.into(),
            password: PASSWORD.into(),
        };
        self.device(&format!("{login}-2"), way)
    }

    /// Anna and Ben, connected and in each other's contacts.
    fn pair(&self) -> (Device, Device) {
        let (anna, ben) = (self.user("anna"), self.user("ben"));
        anna.round();
        ben.round();
        self.wait_for_sockets(2);
        (anna, ben)
    }

    /// The devices registered to be woken for calls.
    fn registered(&self) -> i64 {
        let db = Connection::open(self.dir.join("data/zerogrid.sqlite")).unwrap();
        let count = "SELECT COUNT(*) FROM voip_devices";
        db.query_row(count, [], |row| row.get(0)).unwrap()
    }
}

/// Anna calls Ben, who answers; returns once both talk.
fn talk(anna: &Device, ben: &Device) -> Uuid {
    let call = anna.app.call_start(ben.user).unwrap();
    assert_eq!(ben.rung(), call);
    ben.app.call_answer(call);
    anna.wait_for(CallPhase::Talking);
    ben.wait_for(CallPhase::Talking);
    call
}

/// Both are in the same call, once each has heard the other's sound.
fn wait_until_joined(anna: &Device, ben: &Device) -> Uuid {
    anna.wait_for(CallPhase::Talking);
    ben.wait_for(CallPhase::Talking);
    let (one, other) = (anna.app.call_status(), ben.app.call_status());
    let (one, other) = (one.unwrap(), other.unwrap());
    assert_eq!(one.call, other.call);
    assert_ne!(one.outgoing, other.outgoing);
    one.call
}

#[test]
fn a_call_from_start_to_line() {
    let world = World::new("start-to-line");
    let (anna, ben) = world.pair();
    assert!(anna.app.calls_available().unwrap());
    let call = talk(&anna, &ben);

    let view = ben.app.call_status().unwrap();
    assert_eq!((view.call, view.peer), (call, anna.user));
    assert_eq!((view.name.as_str(), view.outgoing), ("Anna", false));
    assert!(view.talking_for.is_some());
    let view = anna.app.call_status().unwrap();
    assert_eq!((view.name.as_str(), view.outgoing), ("Ben", true));

    // There is one call at a time.
    let second = anna.app.call_start(ben.user).unwrap_err();
    assert!(matches!(second, AppError::CallRunning), "{second:?}");
    // What is said of another call changes nothing.
    let other = Uuid::now_v7();
    anna.app.call_media(other, MediaEvent::Failed);
    anna.app.call_hangup(other);
    sleep(A_WHILE);
    assert_eq!(anna.phase(), Some(CallPhase::Talking));

    anna.app.call_hangup(call);
    assert_eq!(anna.phase(), None);
    anna.wait_for_end(CallEnd::Hangup);
    ben.wait_for_end(CallEnd::Hangup);
    use CallPhase::{Calling, Connecting, Incoming, Over, Ringing, Talking};
    let over = Over(CallEnd::Hangup);
    let expected = [Calling, Ringing, Connecting, Talking, over];
    assert_eq!(anna.phases(), expected);
    assert_eq!(ben.phases(), [Incoming, Connecting, Talking, over]);
    for device in [&anna, &ben] {
        assert_eq!(device.closes(), 1);
        let orders = lock(&device.ear.orders);
        assert!(orders.iter().all(|(id, _)| *id == call));
        let MediaOrder::Open { access, .. } = &orders[0].1 else {
            panic!("{orders:?}");
        };
        assert_eq!(access.urls, [TURN_URL]);
    }
    anna.wait_for_line(&ben, CallOutcome::Answered);
    ben.wait_for_line(&anna, CallOutcome::Answered);
    assert_eq!((anna.unread(), ben.unread()), (0, 0));
}

#[test]
fn nobody_answers() {
    let world = World::new("nobody");
    let (anna, ben) = world.pair();
    let timing = CallTiming {
        ring: secs(1),
        ..CallTiming::default()
    };
    set_call_timing(&anna.app, timing);
    anna.app.call_start(ben.user).unwrap();
    ben.rung();
    anna.wait_for_end(CallEnd::NoAnswer);
    ben.wait_for_end(CallEnd::Cancelled);
    ben.wait_for_line(&anna, CallOutcome::Cancelled);
    assert_eq!(ben.unread(), 1);
    anna.wait_for_line(&ben, CallOutcome::Cancelled);
    assert_eq!(anna.unread(), 0);
}

#[test]
fn declining() {
    let world = World::new("declining");
    let (anna, ben) = world.pair();
    anna.app.call_start(ben.user).unwrap();
    ben.app.call_decline(ben.rung());
    ben.wait_for_end(CallEnd::Declined);
    anna.wait_for_end(CallEnd::Declined);
    assert_eq!((anna.closes(), ben.closes()), (0, 0));
    ben.wait_for_line(&anna, CallOutcome::Declined);
    assert_eq!(ben.unread(), 0);
}

#[test]
fn busy() {
    let world = World::new("busy");
    let (anna, ben) = world.pair();
    let carl = world.user("carl");
    carl.round();
    talk(&anna, &ben);
    carl.app.call_start(ben.user).unwrap();
    carl.wait_for_end(CallEnd::Busy);
    assert_eq!(ben.phase(), Some(CallPhase::Talking));
    carl.wait_for_line(&ben, CallOutcome::Busy);
    ben.wait_for_line(&carl, CallOutcome::Busy);
    assert_eq!(ben.unread(), 1);
}

#[test]
fn two_devices_ring_one_answers() {
    let world = World::new("two-devices");
    let (anna, ben) = world.pair();
    let tablet = world.another("ben");
    world.wait_for_sockets(3);
    let call = anna.app.call_start(ben.user).unwrap();
    assert_eq!((ben.rung(), tablet.rung()), (call, call));
    tablet.app.call_answer(call);
    ben.wait_for_end(CallEnd::Elsewhere);
    wait_until_joined(&anna, &tablet);
    assert_eq!(ben.closes(), 0);
    // Whoever does not take part cannot end it.
    ben.app.call_hangup(call);
    sleep(A_WHILE);
    assert_eq!(tablet.phase(), Some(CallPhase::Talking));
    tablet.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
}

#[test]
fn the_line_is_cut_for_a_moment() {
    let world = World::new("cut");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    // The one who makes the offers, then the other one.
    for device in [&anna, &ben] {
        let restarts = anna.restarts();
        device.lose_network(call);
        device.wait_for(CallPhase::Reconnecting);
        sleep(A_WHILE);
        device.find_network();
        device.wait_for(CallPhase::Talking);
        wait_until("a restart", || anna.restarts() > restarts);
        assert_eq!(wait_until_joined(&anna, &ben), call);
    }
    // Without the app noticing, the sound does not suffer.
    let before = ben.phases();
    ben.cable.cut();
    ben.cable.mend();
    world.wait_for_sockets(1);
    world.wait_for_sockets(2);
    assert_eq!(ben.phases(), before);
    ben.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
}

#[test]
fn cut_while_it_rings() {
    let world = World::new("cut-ringing");
    let (anna, ben) = world.pair();
    let call = anna.app.call_start(ben.user).unwrap();
    ben.rung();
    anna.wait_for(CallPhase::Ringing);
    for device in [&anna, &ben] {
        device.cable.cut();
        world.wait_for_sockets(1);
        device.cable.mend();
        world.wait_for_sockets(2);
    }
    assert_eq!(anna.phase(), Some(CallPhase::Ringing));
    assert_eq!(ben.phases(), [CallPhase::Incoming]);
    // Answered while the caller is away, and before the answer gets through.
    anna.cable.cut();
    ben.cable.cut();
    world.wait_for_sockets(0);
    ben.app.call_answer(call);
    ben.cable.mend();
    world.wait_for_sockets(1);
    anna.cable.mend();
    assert_eq!(wait_until_joined(&anna, &ben), call);
}

#[test]
fn cut_while_it_connects() {
    for (index, cut_anna, cut_ben) in [(0, true, false), (1, false, true), (2, true, true)] {
        let world = World::new(&format!("cut-connecting-{index}"));
        let (anna, ben) = world.pair();
        anna.be_still(true);
        let call = anna.app.call_start(ben.user).unwrap();
        ben.app.call_answer(ben.rung());
        wait_until("the order to make an offer", || {
            anna.orders(|order| matches!(order, MediaOrder::Open { .. })) == 1
        });
        ben.wait_for(CallPhase::Connecting);
        for (device, cut) in [(&anna, cut_anna), (&ben, cut_ben)] {
            if cut {
                device.cable.cut();
            }
        }
        world.wait_for_sockets(2 - usize::from(cut_anna) - usize::from(cut_ben));
        // The offer is made while a line is down, and gets lost.
        anna.be_still(false);
        let sdp = "lost".into();
        anna.app.call_media(call, MediaEvent::Offer { sdp });
        sleep(A_WHILE);
        anna.cable.mend();
        ben.cable.mend();
        assert_eq!(wait_until_joined(&anna, &ben), call);
        assert!(anna.restarts() > 0);
    }
}

/// The line dies without a sign: nothing gets through any more, and nothing
/// says so. The app has to notice it by itself.
#[test]
fn a_line_that_dies_while_it_rings_is_replaced() {
    let world = World::new("silent-ringing");
    let (anna, ben) = world.pair();
    let call = anna.app.call_start(ben.user).unwrap();
    ben.rung();
    anna.wait_for(CallPhase::Ringing);
    anna.cable.silence();
    // The server would give up the caller after 10 s.
    sleep(secs(13));
    assert_eq!(anna.phase(), Some(CallPhase::Ringing));
    assert_eq!(ben.phases(), [CallPhase::Incoming]);
    ben.app.call_answer(call);
    assert_eq!(wait_until_joined(&anna, &ben), call);
}

#[test]
fn answering_on_a_line_that_has_died() {
    let world = World::new("silent-answer");
    let (anna, ben) = world.pair();
    let call = anna.app.call_start(ben.user).unwrap();
    ben.rung();
    ben.cable.silence();
    let answered = Instant::now();
    ben.app.call_answer(call);
    assert_eq!(wait_until_joined(&anna, &ben), call);
    assert!(answered.elapsed() < secs(9), "{:?}", answered.elapsed());

    // Hung up before the answer got through: nobody declined.
    ben.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    let world = World::new("silent-answer-hangup");
    let (anna, ben) = world.pair();
    let call = anna.app.call_start(ben.user).unwrap();
    ben.rung();
    ben.cable.silence();
    ben.app.call_answer(call);
    ben.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    anna.wait_for_line(&ben, CallOutcome::Failed);
    ben.wait_for_line(&anna, CallOutcome::Failed);
}

#[test]
fn calling_on_a_line_that_has_died() {
    let world = World::new("silent-start");
    let (anna, ben) = world.pair();
    anna.cable.silence();
    let call = anna.app.call_start(ben.user).unwrap();
    assert_eq!(ben.rung(), call);
    ben.app.call_answer(call);
    assert_eq!(wait_until_joined(&anna, &ben), call);
}

/// Each connection over which a call begins or is answered is given up at
/// once, though the server answers.
#[test]
fn needless_reconnects_change_nothing() {
    let world = World::new("needless");
    let (anna, ben) = world.pair();
    let timing = CallTiming {
        answer: Duration::ZERO,
        ..CallTiming::default()
    };
    set_call_timing(&anna.app, timing);
    set_call_timing(&ben.app, timing);
    for _ in 0..5 {
        let call = talk(&anna, &ben);
        ben.app.call_hangup(call);
        anna.wait_for_end(CallEnd::Hangup);
        // Both at the same time, or the slower one hears the other's call.
        let call_or_answer = |device: &Device, peer: &Device| {
            if device.app.call_start(peer.user).is_err() {
                device.app.call_answer(device.rung());
            }
        };
        std::thread::scope(|scope| {
            scope.spawn(|| call_or_answer(&anna, &ben));
            scope.spawn(|| call_or_answer(&ben, &anna));
        });
        let call = wait_until_joined(&anna, &ben);
        anna.app.call_hangup(call);
        ben.wait_for_end(CallEnd::Hangup);
    }
}

#[test]
fn a_hangup_without_a_line_arrives_later() {
    let world = World::new("offline-hangup");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    // Not even in front any more.
    anna.app.call_listen(false);
    anna.cable.cut();
    world.wait_for_sockets(1);
    anna.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    sleep(A_WHILE);
    assert_eq!(ben.phase(), Some(CallPhase::Talking));
    anna.cable.mend();
    let mended = Instant::now();
    ben.wait_for_end(CallEnd::Hangup);
    assert!(mended.elapsed() < secs(3), "{:?}", mended.elapsed());
    // Once the server has confirmed it, nothing needs a line.
    world.wait_for_sockets(1);
}

/// Anna's call is with the server, but Ben's device has not heard of it when
/// Ben calls Anna. `meanwhile` runs before Ben's device hears anything.
fn crossing(world: &World, meanwhile: impl FnOnce(&Device, &Device, Uuid)) -> (Device, Device) {
    let (anna, ben) = world.pair();
    ben.cable.hold(true);
    anna.app.call_start(ben.user).unwrap();
    wait_until("the call at Ben's line", || {
        ben.cable.holds_back(r#""type":"incoming""#)
    });
    let own = ben.app.call_start(anna.user).unwrap();
    meanwhile(&anna, &ben, own);
    (anna, ben)
}

#[test]
fn both_call_each_other() {
    let world = World::new("crossing");
    let (anna, ben) = crossing(&world, |_, ben, _| ben.cable.hold(false));
    let call = wait_until_joined(&anna, &ben);
    assert!(anna.app.call_status().unwrap().outgoing);
    assert_eq!(anna.phases_of(call).len(), anna.phases().len());
    assert!(!ben.phases().contains(&CallPhase::Incoming));
    ben.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    anna.wait_for_line(&ben, CallOutcome::Answered);
}

#[test]
fn calling_each_other_while_a_line_is_cut() {
    // Ben, whose call took the place of Anna's, never hears of it.
    let world = World::new("crossing-cut-ben");
    let (anna, ben) = crossing(&world, |anna, ben, _| {
        wait_until("the answer to Anna", || {
            anna.phases().contains(&CallPhase::Connecting)
        });
        ben.cable.cut();
        world.wait_for_sockets(1);
        ben.cable.mend();
    });
    wait_until_joined(&anna, &ben);

    // Anna does not hear that her call was taken.
    let world = World::new("crossing-cut-anna");
    let (anna, ben) = world.pair();
    ben.cable.hold(true);
    anna.app.call_start(ben.user).unwrap();
    wait_until("the call at Ben's line", || {
        ben.cable.holds_back(r#""type":"incoming""#)
    });
    anna.cable.hold(true);
    ben.app.call_start(anna.user).unwrap();
    wait_until("the answer at Anna's line", || {
        anna.cable.holds_back(r#""type":"accepted""#)
    });
    anna.cable.cut();
    ben.cable.hold(false);
    ben.wait_for(CallPhase::Connecting);
    assert_eq!(anna.phases(), [CallPhase::Calling]);
    anna.cable.mend();
    wait_until_joined(&anna, &ben);

    // The own call of Ben never got through before his line broke.
    let world = World::new("crossing-cut-before");
    let (anna, ben) = world.pair();
    ben.cable.cut();
    world.wait_for_sockets(1);
    anna.app.call_start(ben.user).unwrap();
    ben.app.call_start(anna.user).unwrap();
    sleep(A_WHILE);
    ben.cable.mend();
    wait_until_joined(&anna, &ben);
}

#[test]
fn hanging_up_at_once_leaves_no_ringing_behind() {
    let world = World::new("crossing-hangup");
    let (anna, ben) = crossing(&world, |anna, ben, own| {
        ben.app.call_hangup(own);
        anna.wait_for_end(CallEnd::Hangup);
        ben.cable.hold(false);
    });
    let call = anna.views()[0].call;
    wait_until("the end of the call that rang", || {
        ben.phases_of(call).len() == 2
    });
    let over = CallPhase::Over(CallEnd::Hangup);
    assert_eq!(ben.phases_of(call), [CallPhase::Incoming, over]);
    assert_eq!(ben.phase(), None);
}

/// A new server at the address of the old one, `between` the two.
fn restart_server(world: &mut World, between: impl FnOnce(&World)) {
    let port = world.url.trim_end_matches('/').rsplit(':').next().unwrap();
    let port = port.parse().unwrap();
    world.server.take().unwrap().stop();
    sleep(A_WHILE);
    between(world);
    world.server = Some(spawn_at_port(world.config.clone(), port).unwrap());
    world.wait_for_sockets(2);
    // Long enough to hear what the server knows of the call.
    sleep(A_WHILE);
}

#[test]
fn a_server_restart_keeps_the_talk() {
    let mut world = World::new("restart");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    let before = ben.phases();
    restart_server(&mut world, |_| {});
    assert_eq!(wait_until_joined(&anna, &ben), call);
    assert_eq!(ben.phases(), before);
    // Another network is still made up for.
    let restarts = anna.restarts();
    ben.lose_network(call);
    ben.wait_for(CallPhase::Reconnecting);
    ben.find_network();
    ben.wait_for(CallPhase::Talking);
    wait_until("a restart", || anna.restarts() > restarts);
    // The other side hears of the end, and the call has its line.
    anna.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    ben.wait_for_end(CallEnd::Hangup);
    anna.wait_for_line(&ben, CallOutcome::Answered);
    ben.wait_for_line(&anna, CallOutcome::Answered);
    talk(&ben, &anna);
}

#[test]
fn hanging_up_while_the_server_restarts_arrives_later() {
    let mut world = World::new("restart-hangup");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    restart_server(&mut world, |_| {
        anna.app.call_hangup(call);
        anna.wait_for_end(CallEnd::Hangup);
    });
    ben.wait_for_end(CallEnd::Hangup);
    ben.wait_for_line(&anna, CallOutcome::Answered);
}

#[test]
fn a_server_that_crashed_leaves_the_talk_alone() {
    let mut world = World::new("crash");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    restart_server(&mut world, |world| {
        std::fs::remove_file(world.dir.join("data/calls.json")).unwrap();
    });
    assert_eq!(wait_until_joined(&anna, &ben), call);
    // The other side learns of the end only by the silence.
    anna.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    let timing = CallTiming {
        sound: secs(1),
        ..CallTiming::default()
    };
    set_call_timing(&ben.app, timing);
    ben.app.call_media(call, MediaEvent::Disconnected);
    ben.wait_for_end(CallEnd::Failed);
    talk(&ben, &anna);
}

#[test]
fn a_woken_app_hears_who_calls() {
    let world = World::new("woken");
    let (anna, ben) = world.pair();
    ben.app.call_listen(false);
    world.wait_for_sockets(1);
    let call = anna.app.call_start(ben.user).unwrap();
    sleep(A_WHILE);
    assert!(ben.views().is_empty());
    ben.app.call_woken();
    assert_eq!(ben.rung(), call);
    let view = ben.app.call_status().unwrap();
    assert_eq!((view.name.as_str(), view.peer), ("Anna", anna.user));
    anna.wait_for(CallPhase::Ringing);
    assert_eq!(ben.nothing_rings(), 0);
    ben.app.call_answer(call);
    wait_until_joined(&anna, &ben);
    anna.app.call_hangup(call);
    ben.wait_for_end(CallEnd::Hangup);
    world.wait_for_sockets(1);

    // Too late: the call is over.
    ben.app.call_woken();
    wait_until("that nothing rings", || ben.nothing_rings() == 1);
    world.wait_for_sockets(1);

    // No server: it is said after a while.
    let timing = CallTiming {
        woken: secs(1),
        ..CallTiming::default()
    };
    set_call_timing(&ben.app, timing);
    ben.cable.cut();
    ben.app.call_woken();
    wait_until("that nothing rings", || ben.nothing_rings() == 2);
    assert_eq!(ben.phases_of(call).len(), 4);
}

#[test]
fn signing_out_while_talking() {
    let world = World::with("signing-out", true, true);
    let (anna, ben) = world.pair();
    let token = "ab12".repeat(16);
    let register = |device: &Device, topic: &str| {
        let (token, topic) = (token.clone(), topic.to_owned());
        device.app.call_push_register(token, true, topic)
    };
    register(&anna, "de.example.other").unwrap_err();
    register(&anna, TOPIC).unwrap();
    assert_eq!(world.registered(), 1);
    anna.app.call_push_unregister().unwrap();
    assert_eq!(world.registered(), 0);
    register(&anna, TOPIC).unwrap();

    talk(&anna, &ben);
    let began = Instant::now();
    anna.app.sign_out_device(true).unwrap();
    assert!(began.elapsed() < secs(5));
    anna.wait_for_end(CallEnd::SignedOut);
    assert_eq!(anna.closes(), 1);
    ben.wait_for_end(CallEnd::Hangup);
    world.wait_for_sockets(1);
    // The server forgot the registration with the device.
    assert_eq!(world.registered(), 0);
    let refused = anna.app.call_start(ben.user).unwrap_err();
    assert!(matches!(refused, AppError::NotSignedIn), "{refused:?}");
    let refused = register(&anna, TOPIC).unwrap_err();
    assert!(matches!(refused, AppError::NotSignedIn), "{refused:?}");
    anna.app.call_push_unregister().unwrap();
    assert!(!anna.app.calls_known().unwrap());

    // Signed in again, calls come without another word of the app.
    let way = SignIn::Password {
        login: "anna".into(),
        password: PASSWORD.into(),
    };
    anna.app.sign_in(way, "anna", true).unwrap();
    world.wait_for_sockets(2);
    talk(&ben, &anna);

    // Locking and removing the account end it as well.
    anna.app.lock().unwrap();
    anna.wait_for_end(CallEnd::SignedOut);
    ben.wait_for_end(CallEnd::Hangup);
    anna.app.resume_account().unwrap();
    world.wait_for_sockets(2);
    talk(&anna, &ben);
    ben.app.remove_account_from_device().unwrap();
    ben.wait_for_end(CallEnd::SignedOut);
    anna.wait_for_end(CallEnd::Hangup);
    world.wait_for_sockets(1);

    // Nobody is signed in: a wake-up is for nothing, which is said at once.
    let woken = Instant::now();
    ben.app.call_woken();
    wait_until("that nothing rings", || ben.nothing_rings() == 1);
    assert!(woken.elapsed() < secs(5), "{:?}", woken.elapsed());
}

#[test]
fn signing_out_leaves_a_ringing_call_to_the_other_devices() {
    let world = World::new("signing-out-ringing");
    let (anna, ben) = world.pair();
    let tablet = world.another("ben");
    world.wait_for_sockets(3);
    let call = anna.app.call_start(ben.user).unwrap();
    ben.rung();
    tablet.rung();
    ben.app.sign_out_device(true).unwrap();
    ben.wait_for_end(CallEnd::SignedOut);
    sleep(A_WHILE);
    assert_eq!(tablet.phase(), Some(CallPhase::Incoming));
    tablet.app.call_answer(call);
    wait_until_joined(&anna, &tablet);
}

#[test]
fn an_old_server_has_no_calls() {
    let world = World::with("old-server", false, false);
    let (anna, ben) = (world.user("anna"), world.user("ben"));
    anna.round();
    assert!(!anna.app.calls_known().unwrap());
    assert!(!anna.app.calls_available().unwrap());
    let refused = anna.app.call_start(ben.user).unwrap_err();
    assert!(matches!(refused, AppError::CallsUnsupported), "{refused:?}");
    let refused = anna.app.call_start(Uuid::now_v7()).unwrap_err();
    assert!(matches!(refused, AppError::NoSuchContact), "{refused:?}");
    assert!(anna.views().is_empty());
    sleep(A_WHILE);
    let asked = world.server().log_lines();
    let sockets = asked.iter().filter(|line| line.contains("calls/socket"));
    assert_eq!(sockets.count(), 0, "{asked:?}");
}

#[test]
fn what_the_server_said_is_known_without_it() {
    let world = World::new("known");
    let (anna, ben) = world.pair();
    assert!(anna.app.calls_known().unwrap());
    let Device { app, ear, dir, .. } = anna;
    drop((app, ear));
    ben.cable.cut();
    let app = open(&dir);
    app.set_app_kind(AppKind::Trail);
    assert!(!app.calls_known().unwrap());
    app.resume_account().unwrap();
    assert!(app.calls_known().unwrap());
    // Another address: the access does not belong to it.
    app.set_account_server("http://192.0.2.1:1").unwrap();
    assert!(!app.calls_known().unwrap());
}

#[test]
fn nothing_waits_for_a_silent_server() {
    let world = World::new("silent");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    // From here on connections are made, but nothing is answered.
    anna.cable.hold(true);
    let began = Instant::now();
    let app = &anna.app;
    app.call_network_changed();
    app.call_media(call, MediaEvent::Failed);
    app.call_hangup(call);
    app.call_listen(true);
    app.call_woken();
    app.call_answer(call);
    app.call_decline(call);
    let again = app.call_start(ben.user).unwrap();
    app.call_hangup(again);
    // Connecting alone may take 5 s.
    assert!(began.elapsed() < secs(4), "{:?}", began.elapsed());
    let left = app.call_status();
    assert!(left.is_none(), "{left:?}");
}

/// Queues more than the system takes over for a peer that reads no more:
/// one write blocks, and many wait behind it.
fn block_the_line(device: &Device, call: Uuid) {
    device.be_still(true);
    device.cable.stall();
    for _ in 0..400 {
        let long = MediaEvent::Candidate {
            sdp: "c".repeat(60_000),
            mid: None,
            index: 0,
        };
        device.app.call_media(call, long);
    }
    // Time to fill the buffers, far less than a write may take.
    sleep(secs(1));
}

/// How long the app waits to be told that the call it hangs up is over.
fn time_to_hang_up(device: &Device, call: Uuid) -> Duration {
    let began = Instant::now();
    device.app.call_hangup(call);
    device.wait_for_end(CallEnd::Hangup);
    began.elapsed()
}

#[test]
fn a_blocked_line_costs_one_write() {
    let world = World::new("blocked");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    block_the_line(&anna, call);
    let took = time_to_hang_up(&anna, call);
    // Without this, nothing was blocked and the test shows nothing.
    assert!(took > secs(2), "{took:?}");
    assert!(took < secs(7), "{took:?}");
}

#[test]
fn another_network_frees_a_blocked_line() {
    let world = World::new("blocked-network");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    block_the_line(&anna, call);
    anna.app.call_network_changed();
    let took = time_to_hang_up(&anna, call);
    assert!(took < secs(2), "{took:?}");
}

#[test]
fn closing_does_not_wait() {
    let world = World::new("closing");
    let (anna, ben) = world.pair();
    let carl = world.user("carl");
    let call = talk(&anna, &ben);
    let close = |device: Device| {
        let Device {
            app, ear, cable, ..
        } = device;
        let app = Arc::into_inner(app).unwrap();
        let began = Instant::now();
        drop(app);
        assert!(began.elapsed() < secs(1), "{:?}", began.elapsed());
        (ear, cable)
    };
    // While it connects and gets no answer.
    carl.cable.hold(true);
    carl.app.call_network_changed();
    wait_until("a request that waits", || {
        carl.cable.holds_back("HTTP/1.1 ")
    });
    let _carl = close(carl);
    // During a call, of which the other one hears at once.
    let (ear, _cable) = close(anna);
    ben.wait_for_end(CallEnd::Hangup);
    world.wait_for_sockets(1);
    assert!(lock(&ear.views).iter().all(|view| view.call == call));
}

#[test]
fn hidden_apps_hold_no_connection() {
    let world = World::new("hidden");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    anna.app.call_listen(false);
    ben.app.call_listen(false);
    sleep(A_WHILE);
    assert_eq!(world.sockets(), 2, "a call needs it");
    ben.app.call_hangup(call);
    anna.wait_for_end(CallEnd::Hangup);
    world.wait_for_sockets(0);
    anna.app.call_network_changed();
    sleep(A_WHILE);
    assert_eq!(world.sockets(), 0);
    // The own call connects by itself.
    anna.app.call_start(ben.user).unwrap();
    world.wait_for_sockets(1);
    anna.app.call_hangup(anna.app.call_status().unwrap().call);
    world.wait_for_sockets(0);
}

#[test]
fn messages_go_on_during_a_call() {
    let world = World::new("messages");
    let (anna, ben) = world.pair();
    let call = talk(&anna, &ben);
    anna.app.send_message(ben.user, "Hörst du mich?").unwrap();
    anna.round();
    ben.round();
    let messages = ben.app.chat_messages(anna.user).unwrap();
    assert_eq!(messages.len(), 1);
    assert_eq!(ben.unread(), 1);
    assert_eq!(wait_until_joined(&anna, &ben), call);
}

#[test]
fn the_observer_may_call_back() {
    let world = World::new("call-back");
    let (anna, ben) = world.pair();
    let decline: OnRing = Box::new(|app, call| {
        assert_eq!(app.call_status().unwrap().call, call);
        app.call_decline(call);
        assert!(app.call_status().is_none());
        // Asks the server nothing, as it is known.
        let peer = app.contacts().unwrap()[0].id;
        app.call_start(peer).unwrap();
    });
    *lock(&ben.ear.on_ring) = Some(decline);
    let first = anna.app.call_start(ben.user).unwrap();
    let second = {
        wait_until("the call back", || {
            anna.phase() == Some(CallPhase::Incoming)
        });
        anna.app.call_status().unwrap().call
    };
    assert_ne!(first, second);
    let over = CallPhase::Over(CallEnd::Declined);
    assert_eq!(ben.phases_of(first), [CallPhase::Incoming, over]);
    anna.app.call_answer(second);
    wait_until_joined(&anna, &ben);
}
