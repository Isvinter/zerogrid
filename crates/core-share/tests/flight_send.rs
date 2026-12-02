//! Sending flights from Sky: a real Base, an `App` with its own folder behind
//! a `ShareServer`, and Sky's `FlightOutbox` in another folder, over real
//! connections. Between them is a proxy that can lose or hold up what passes.
//! All flights are invented, over the Atlantic at 45.5° N, 20° W.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use common::{Action, FakeBase, Head, Proxy, Seen};
use core_app::{
    App, AppListener, FLIGHTS_DIR, FlightImport, FlightMode, Receiver, ReceiverOptions,
    RecordingStatus, SendStatus, TourToSend,
};
use core_location::{Fix, SourceStatus};
use core_share::{ShareContent, ShareOptions, ShareServer};
use core_storage::Storage;
use core_transfer::TransferError;
use core_transfer::client::{PROOF_AGE, SendControl};
use core_transfer::flight_out::{
    FlightFile, FlightOutbox, FlightPhase, FlightProgress, FlightSendStatus, FlightSummary,
    SentFlight,
};
use core_transfer::recording_id;
use core_transfer::wire::{MAX_CHUNK, PairCode, sha256};
use uuid::Uuid;

const LONG: Duration = Duration::from_secs(60);
const SKY: &str = "Testphone (Sky)";

struct Quiet;

impl AppListener for Quiet {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    i64::try_from(since.unwrap().as_millis()).unwrap()
}

fn open_app(dir: &Path) -> App {
    std::fs::create_dir_all(dir).unwrap();
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    app.set_transfer_retry_delays(vec![Duration::from_millis(5); 3]);
    app.set_transfer_poll_interval(Duration::from_millis(5));
    app
}

fn open_sky(dir: &Path) -> FlightOutbox {
    let outbox = FlightOutbox::open(dir);
    outbox.set_timing(
        vec![Duration::from_millis(5); 3],
        Duration::from_millis(5),
        PROOF_AGE,
    );
    outbox
}

/// A running Base. The server ends before the receiver.
struct Base {
    server: ShareServer,
    receiver: Arc<Receiver>,
    app: Arc<App>,
    dir: PathBuf,
}

impl Base {
    /// Without imports it stores what arrives, as if it ended right after.
    fn start(dir: &Path, imports: bool) -> Base {
        let app = Arc::new(open_app(dir));
        let options = ReceiverOptions {
            free_space: Arc::new(|_| Ok(1 << 40)),
        };
        let receiver = if imports {
            app.receiver(options)
        } else {
            app.receiver_without_imports(options)
        };
        let receiver = receiver.unwrap();
        let server = ShareServer::start_with_transfer(
            "127.0.0.1:0".parse().unwrap(),
            Arc::clone(&app) as Arc<dyn ShareContent>,
            Arc::clone(&receiver),
            ShareOptions::default(),
        )
        .unwrap();
        Base {
            server,
            receiver,
            app,
            dir: dir.to_path_buf(),
        }
    }

    fn url(&self) -> String {
        format!("http://{}/", self.server.local_addr())
    }

    fn code_at(&self, address: &str) -> String {
        let pairing = self.receiver.start_pairing(address, now()).unwrap();
        pairing.code.to_url()
    }

    fn idle(&self) {
        assert!(self.receiver.wait_idle(LONG), "still importing");
    }

    fn flights(&self) -> Vec<Uuid> {
        self.idle();
        let flights = self.app.tours_overview().unwrap().flights;
        flights.into_iter().map(|flight| flight.id).collect()
    }

    fn uploads(&self) -> usize {
        let storage = Storage::open(&self.dir.join("app.sqlite")).unwrap();
        storage.list_transfer_uploads().unwrap().len()
    }

    fn original(&self, igc: &[u8]) -> PathBuf {
        self.dir
            .join(FLIGHTS_DIR)
            .join(format!("{}.igc", id_of(igc)))
    }

    fn answer(&self, yes: bool) {
        let questions = self.receiver.questions().unwrap();
        assert_eq!(questions.len(), 1);
        self.receiver
            .answer_question(questions[0].upload_id, yes)
            .unwrap();
        self.idle();
    }
}

struct World {
    sky: Option<FlightOutbox>,
    base: Mutex<Option<Base>>,
    proxy: Proxy,
    dir: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        self.sky = None;
        *self.base.lock().unwrap() = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl World {
    /// Sky and Base, not paired.
    fn new(name: &str) -> World {
        World::with_imports(name, true)
    }

    fn with_imports(name: &str, imports: bool) -> World {
        let name = format!("core-share-flight-send-{}-{name}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sky/flights")).unwrap();
        let world = World {
            sky: Some(open_sky(&dir.join("sky/transfer"))),
            base: Mutex::new(None),
            proxy: Proxy::new(),
            dir,
        };
        world.start_base(imports);
        world
    }

    fn paired(name: &str) -> World {
        let world = World::new(name);
        world.pair();
        world.proxy.seen();
        world
    }

    fn start_base(&self, imports: bool) {
        let base = Base::start(&self.dir.join("base"), imports);
        self.proxy.connect_to(Some(base.server.local_addr()));
        *self.base.lock().unwrap() = Some(base);
    }

    fn stop_base(&self) {
        self.proxy.connect_to(None);
        *self.base.lock().unwrap() = None;
    }

    fn restart_base(&self, imports: bool) {
        self.stop_base();
        self.start_base(imports);
    }

    fn restart_sky(&mut self) {
        self.sky = None;
        self.sky = Some(open_sky(&self.dir.join("sky/transfer")));
    }

    fn sky(&self) -> &FlightOutbox {
        self.sky.as_ref().unwrap()
    }

    fn base<T>(&self, then: impl FnOnce(&Base) -> T) -> T {
        then(self.base.lock().unwrap().as_ref().unwrap())
    }

    fn receiver(&self) -> Arc<Receiver> {
        self.base(|base| Arc::clone(&base.receiver))
    }

    fn code(&self) -> String {
        self.base(|base| base.code_at(&self.proxy.url()))
    }

    fn pair(&self) {
        let control = SendControl::new();
        self.sky().pair(&self.code(), SKY, &control).unwrap();
    }

    fn flights_in_base(&self) -> usize {
        self.base(|base| base.flights().len())
    }

    // --- Sky ------------------------------------------------------------------

    fn file(&self, name: &str, igc: &[u8], takeoff: bool) -> FlightFile {
        let path = self.dir.join("sky/flights").join(name);
        std::fs::write(&path, igc).unwrap();
        FlightFile {
            path,
            takeoff_detected: takeoff,
            readable: true,
        }
    }

    fn send_with(
        &self,
        files: &[FlightFile],
        batch: bool,
        control: &SendControl,
        progress: &mut dyn FnMut(FlightProgress),
    ) -> FlightSummary {
        self.sky()
            .send(files, batch, None, control, progress)
            .unwrap()
    }

    fn send_all(&self, files: &[FlightFile], batch: bool) -> FlightSummary {
        self.send_with(files, batch, &SendControl::new(), &mut |_| {})
    }

    /// Sends one file. Nothing may go wrong.
    fn send(&self, file: &FlightFile) -> FlightSendStatus {
        let mut summary = self.send_all(std::slice::from_ref(file), false);
        assert_eq!(summary.stopped, None);
        assert_eq!(summary.flights.len(), 1);
        let sent = summary.flights.remove(0);
        assert_eq!(sent.error, None);
        assert_eq!(sent.status, self.status(file));
        sent.status
    }

    fn status(&self, file: &FlightFile) -> FlightSendStatus {
        self.sky().statuses(std::slice::from_ref(file))[0].status
    }
}

/// A recording that does not move, on this day of November 2026, with a
/// point every 10 s for 10 minutes from 13:00 UTC.
fn igc(day: u32) -> Vec<u8> {
    let mut igc = format!("HFDTE{day:02}1126\r\n");
    for s in (0..=600).step_by(10) {
        let (m, s) = (s / 60, s % 60);
        igc += &format!("B13{m:02}{s:02}4530000N02000000WA0000001480\r\n");
    }
    igc.into_bytes()
}

/// A long recording, filled up with comments to more than `bytes`.
fn long_igc(day: u32, bytes: usize) -> Vec<u8> {
    let mut igc = igc(day);
    let line = format!("LXZG {}\r\n", "x".repeat(70));
    while igc.len() <= bytes {
        igc.extend_from_slice(line.as_bytes());
    }
    igc
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&sha256(igc))
}

/// The methods and the ends of the targets, without ids.
fn steps(seen: &[Seen]) -> Vec<String> {
    let step = |seen: &Seen| {
        let path = seen.target.strip_prefix("/transfer/v1/").unwrap();
        let path = path.split('?').next().unwrap();
        let parts: Vec<&str> = path
            .split('/')
            .map(|part| {
                if Uuid::parse_str(part).is_ok() {
                    "*"
                } else {
                    part
                }
            })
            .collect();
        format!("{} {}", seen.method, parts.join("/"))
    };
    seen.iter().map(step).collect()
}

fn sent_bytes(seen: &[Seen]) -> u64 {
    let pieces = seen.iter().filter(|s| s.method == "PUT");
    pieces.map(|s| s.sent as u64).sum()
}

fn begun(seen: &[Seen]) -> usize {
    steps(seen).iter().filter(|s| *s == "POST uploads").count()
}

// --- tests ----------------------------------------------------------------------

#[test]
fn pairs_and_sends_one_flight() {
    let world = World::new("pair");
    let file = world.file("a.igc", &igc(1), true);
    let unpaired = world.sky().send(
        std::slice::from_ref(&file),
        false,
        None,
        &SendControl::new(),
        &mut |_| {},
    );
    assert_eq!(unpaired.unwrap_err(), TransferError::NotPaired);

    let paired = world
        .sky()
        .pair(&world.code(), SKY, &SendControl::new())
        .unwrap();
    assert_eq!(world.sky().paired(), Some(paired.clone()));
    assert_eq!(paired.address, world.proxy.url());
    let devices = world.receiver().devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, SKY);

    world.proxy.seen();
    let mut told = Vec::new();
    let summary = world.send_with(
        std::slice::from_ref(&file),
        false,
        &SendControl::new(),
        &mut |p| told.push(p),
    );
    assert_eq!(
        summary,
        FlightSummary {
            flights: vec![SentFlight {
                file_name: "a.igc".into(),
                status: FlightSendStatus::Sent,
                error: None,
            }],
            stopped: None,
        }
    );
    assert_eq!(world.status(&file), FlightSendStatus::Sent);
    assert_eq!(world.flights_in_base(), 1);
    let seen = world.proxy.seen();
    let begin = [
        "POST hello",
        "GET flights/*",
        "POST uploads",
        "PUT uploads/*",
        "POST uploads/*/finish",
    ];
    assert_eq!(steps(&seen)[..5], begin);
    assert!(steps(&seen)[5..].iter().all(|step| step == "GET uploads/*"));

    let mut phases: Vec<FlightPhase> = told.iter().map(|p| p.phase).collect();
    phases.dedup();
    assert_eq!(
        phases,
        [
            FlightPhase::Comparing,
            FlightPhase::Uploading,
            FlightPhase::Importing
        ]
    );
    assert!(
        told.iter()
            .all(|p| (&p.file_name[..], p.index, p.total) == ("a.igc", 0, 1))
    );
    let size = igc(1).len() as u64;
    let uploading: Vec<(u64, u64)> = told
        .iter()
        .filter(|p| p.phase == FlightPhase::Uploading)
        .map(|p| (p.done_bytes, p.total_bytes))
        .collect();
    assert_eq!(uploading, [(0, size), (size, size)]);

    // Sending it again only compares.
    assert_eq!(world.send(&file), FlightSendStatus::Sent);
    assert_eq!(steps(&world.proxy.seen()), ["POST hello", "GET flights/*"]);
}

#[test]
fn batch_skips_sent_unconfirmed_and_deleted() {
    let world = World::paired("batch");
    let sent = world.file("sent.igc", &igc(1), true);
    let no_takeoff = world.file("no-takeoff.igc", &igc(2), false);
    let deleted = world.file("deleted.igc", &igc(3), true);
    let new = world.file("new.igc", &igc(4), true);
    assert_eq!(world.send(&sent), FlightSendStatus::Sent);
    // Imported into Base as a file, and deleted there.
    world.base(|base| {
        let imported = base
            .app
            .import_flight_bytes(&igc(3), "deleted.igc", FlightMode::Default)
            .unwrap();
        let FlightImport::Imported { flight } = imported else {
            panic!("{imported:?}");
        };
        base.app.delete_track(flight).unwrap();
    });
    assert_eq!(world.flights_in_base(), 1);
    world.proxy.seen();

    let files = [
        sent.clone(),
        no_takeoff.clone(),
        deleted.clone(),
        new.clone(),
    ];
    let summary = world.send_all(&files, true);
    assert_eq!(summary.stopped, None);
    let statuses: Vec<_> = summary.flights.iter().map(|f| f.status).collect();
    assert_eq!(
        statuses,
        [
            FlightSendStatus::Sent,
            FlightSendStatus::NotSent,
            FlightSendStatus::DeletedInBase,
            FlightSendStatus::Sent,
        ]
    );
    assert!(summary.flights.iter().all(|f| f.error.is_none()));
    assert_eq!(world.status(&deleted), FlightSendStatus::DeletedInBase);
    assert_eq!(world.status(&no_takeoff), FlightSendStatus::NotSent);
    assert_eq!(begun(&world.proxy.seen()), 1);
    assert!(world.receiver().questions().unwrap().is_empty());
    assert_eq!(world.flights_in_base(), 2);
}

#[test]
fn single_send_of_a_deleted_flight_asks_in_base() {
    let world = World::paired("deleted");
    let file = world.file("a.igc", &igc(1), true);
    let control = SendControl::new();
    for yes in [true, false] {
        assert_eq!(world.send(&file), FlightSendStatus::Sent);
        let [flight] = world.base(Base::flights)[..] else {
            panic!("one flight");
        };
        world.base(|base| base.app.delete_track(flight).unwrap());
        assert_eq!(world.send(&file), FlightSendStatus::ConfirmInBase);
        assert_eq!(world.receiver().questions().unwrap().len(), 1);
        // Nothing is answered yet.
        assert!(!world.sky().refresh_waiting(None, &control).unwrap());
        assert_eq!(world.status(&file), FlightSendStatus::ConfirmInBase);

        world.base(|base| base.answer(yes));
        assert!(world.sky().refresh_waiting(None, &control).unwrap());
        let expected = match yes {
            true => FlightSendStatus::Sent,
            false => FlightSendStatus::DeletedInBase,
        };
        assert_eq!(world.status(&file), expected);
        assert_eq!(world.flights_in_base(), usize::from(yes));
        // Nothing waits any more.
        world.proxy.seen();
        assert!(!world.sky().refresh_waiting(None, &control).unwrap());
        assert!(world.proxy.seen().is_empty());
    }
    // A batch does not bring it back.
    let summary = world.send_all(std::slice::from_ref(&file), true);
    assert_eq!(summary.flights[0].status, FlightSendStatus::DeletedInBase);
    assert_eq!(world.flights_in_base(), 0);
}

#[test]
fn single_send_repairs_a_lost_flight() {
    let world = World::paired("lost-flight");
    let file = world.file("a.igc", &igc(1), true);
    assert_eq!(world.send(&file), FlightSendStatus::Sent);
    let original = world.base(|base| base.original(&igc(1)));
    std::fs::remove_file(&original).unwrap();
    world.proxy.seen();

    // A batch leaves what was sent.
    let summary = world.send_all(std::slice::from_ref(&file), true);
    assert_eq!(summary.flights[0].status, FlightSendStatus::Sent);
    assert!(world.proxy.seen().is_empty());

    assert_eq!(world.send(&file), FlightSendStatus::Sent);
    assert_eq!(begun(&world.proxy.seen()), 1);
    assert_eq!(std::fs::read(&original).unwrap(), igc(1));
    assert_eq!(world.flights_in_base(), 1);
}

#[test]
fn a_copy_is_not_sent_twice() {
    let world = World::paired("copy");
    let files = [
        world.file("a.igc", &igc(1), true),
        world.file("copy of a.igc", &igc(1), true),
    ];
    for batch in [false, true] {
        let summary = world.send_all(&files, batch);
        assert_eq!(summary.stopped, None);
        assert!(
            summary
                .flights
                .iter()
                .all(|f| f.status == FlightSendStatus::Sent && f.error.is_none())
        );
    }
    assert_eq!(begun(&world.proxy.seen()), 1);
    assert_eq!(world.flights_in_base(), 1);
}

#[test]
fn a_lost_answer_after_storing_does_not_duplicate() {
    let world = World::paired("lost-answer");
    let file = world.file("a.igc", &igc(1), true);
    let losing = Arc::new(AtomicBool::new(true));
    let lose = Arc::clone(&losing);
    world.proxy.set_rule(move |head: &Head| {
        if head.is("POST", "finish") && lose.load(Ordering::SeqCst) {
            return Action::Lose;
        }
        Action::Pass
    });
    let summary = world.send_all(std::slice::from_ref(&file), false);
    assert_eq!(summary.stopped.as_deref(), Some("transfer_interrupted"));
    assert_eq!(world.status(&file), FlightSendStatus::NotSent);

    losing.store(false, Ordering::SeqCst);
    world.proxy.seen();
    assert_eq!(world.send(&file), FlightSendStatus::Sent);
    let requests = world.proxy.seen();
    assert_eq!(steps(&requests)[..2], ["POST hello", "GET uploads/*"]);
    assert_eq!(begun(&requests), 0);
    assert_eq!(world.base(Base::uploads), 1);
    assert_eq!(world.flights_in_base(), 1);
}

#[test]
fn resumes_after_pause_and_restart() {
    let mut world = World::paired("resume");
    let long = long_igc(1, 5 << 20);
    let file = world.file("long.igc", &long, true);
    let control = SendControl::new();
    let summary = world.send_with(std::slice::from_ref(&file), false, &control, &mut |p| {
        if p.phase == FlightPhase::Uploading && p.done_bytes >= MAX_CHUNK {
            control.pause();
        }
    });
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    assert_eq!(summary.flights[0].error, None);
    assert_eq!(summary.flights[0].status, FlightSendStatus::NotSent);
    assert_eq!(sent_bytes(&world.proxy.seen()), MAX_CHUNK);

    world.restart_sky();
    assert_eq!(world.send(&file), FlightSendStatus::Sent);
    let seen = world.proxy.seen();
    assert_eq!(sent_bytes(&seen), long.len() as u64 - MAX_CHUNK);
    assert_eq!(begun(&seen), 0);
    assert_eq!(world.flights_in_base(), 1);
    assert_eq!(
        std::fs::read(world.base(|base| base.original(&long))).unwrap(),
        long
    );
}

#[test]
fn cancel_deletes_the_upload_in_base() {
    let world = World::paired("cancel");
    let long = long_igc(1, 5 << 20);
    let files = [
        world.file("long.igc", &long, true),
        world.file("short.igc", &igc(2), true),
    ];
    let control = SendControl::new();
    let summary = world.send_with(&files, true, &control, &mut |p| {
        if p.phase == FlightPhase::Uploading && p.done_bytes > 0 {
            assert_eq!(world.base(Base::uploads), 1);
            control.cancel();
        }
    });
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(summary.flights.len(), 1);
    assert_eq!(summary.flights[0].error, None);
    assert_eq!(summary.flights[0].status, FlightSendStatus::NotSent);
    assert_eq!(world.base(Base::uploads), 0);
    let seen = steps(&world.proxy.seen());
    assert_eq!(seen.last().unwrap(), "DELETE uploads/*");

    // Nothing is left to go on with.
    let summary = world.send_all(&files, true);
    assert_eq!(summary.stopped, None);
    let seen = steps(&world.proxy.seen());
    assert_eq!(seen[..3], ["POST hello", "GET flights/*", "POST uploads"]);
    assert_eq!(world.flights_in_base(), 2);
}

/// A Base whose database came back from an older backup: the original of the
/// flight is in its folder, but the database does not know the flight.
#[test]
fn a_restored_database_takes_the_flight_again() {
    let world = World::paired("restored");
    let original = world.base(|base| base.original(&igc(1)));
    std::fs::create_dir_all(original.parent().unwrap()).unwrap();
    std::fs::write(&original, igc(1)).unwrap();
    assert_eq!(world.flights_in_base(), 0);

    let file = world.file("a.igc", &igc(1), true);
    assert_eq!(world.send(&file), FlightSendStatus::Sent);
    assert_eq!(world.flights_in_base(), 1);
    assert_eq!(std::fs::read(&original).unwrap(), igc(1));
    assert!(world.receiver().questions().unwrap().is_empty());
}

#[test]
fn base_restart_during_import() {
    let world = World::with_imports("restart", false);
    world.pair();
    let file = world.file("a.igc", &igc(1), true);
    let mut restarted = false;
    let summary = world.send_with(
        std::slice::from_ref(&file),
        false,
        &SendControl::new(),
        &mut |p| {
            if p.phase == FlightPhase::Importing && !restarted {
                restarted = true;
                world.restart_base(true);
            }
        },
    );
    assert!(restarted);
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.flights[0].status, FlightSendStatus::Sent);
    assert_eq!(world.flights_in_base(), 1);
}

#[test]
fn an_older_base_asks_for_an_update() {
    let world = World::paired("older");
    let files = [
        world.file("a.igc", &igc(1), true),
        world.file("b.igc", &igc(2), true),
    ];
    world.receiver().set_flights_refused(true);
    let code = TransferError::BaseOutdated.code();
    for batch in [false, true] {
        let summary = world.send_all(&files, batch);
        assert_eq!(summary.stopped.as_deref(), Some(code));
        assert_eq!(summary.flights.len(), 1);
        assert_eq!(summary.flights[0].error.as_deref(), Some(code));
        assert_eq!(world.status(&files[0]), FlightSendStatus::NotSent);
    }
    assert_eq!(begun(&world.proxy.seen()), 0);

    world.receiver().set_flights_refused(false);
    assert_eq!(world.send_all(&files, true).stopped, None);
    assert_eq!(world.flights_in_base(), 2);
}

#[test]
fn content_errors_go_on_with_the_next() {
    let world = World::paired("content");
    let no_date = b"B1300004530000N02000000WA0000001480\r\n".to_vec();
    let mut unreadable = world.file("unreadable.igc", b"?", true);
    unreadable.readable = false;
    let files = [
        world.file("no-date.igc", &no_date, true),
        unreadable,
        world.file("good.igc", &igc(1), true),
    ];
    let summary = world.send_all(&files, false);
    assert_eq!(summary.stopped, None);
    let found: Vec<_> = summary
        .flights
        .iter()
        .map(|f| (f.status, f.error.as_deref()))
        .collect();
    assert_eq!(
        found,
        [
            (FlightSendStatus::NotSent, Some("flight_no_date")),
            (FlightSendStatus::NotSent, Some("flight_file")),
            (FlightSendStatus::Sent, None),
        ]
    );
    assert_eq!(world.flights_in_base(), 1);
}

/// The first connection of an iPhone does not always get through: Sky tries
/// twice more before Base counts as unreachable, and the log says why.
#[test]
fn pairing_tries_again_before_base_counts_as_unreachable() {
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let sink = Arc::clone(&lines);
    core_transfer::log::set_sink(Some(Box::new(move |line| {
        sink.lock().unwrap().push(line.to_owned());
    })));
    let hellos = |world: &World| {
        let seen = world.proxy.seen();
        seen.iter().filter(|s| s.target.ends_with("/hello")).count()
    };

    // Two hellos get no answer, the third does.
    let world = World::new("first-contact");
    let lost = AtomicUsize::new(0);
    world.proxy.set_rule(move |head| {
        if head.is("POST", "hello") && lost.fetch_add(1, Ordering::SeqCst) < 2 {
            Action::Lose
        } else {
            Action::Pass
        }
    });
    world.pair();
    assert_eq!(hellos(&world), 3);
    assert!(world.sky().paired().is_some());

    // Three do not: unreachable, and nothing more is tried.
    let world = World::new("first-contact-gone");
    world.proxy.set_rule(|head| match head.is("POST", "hello") {
        true => Action::Lose,
        false => Action::Pass,
    });
    let paired = world.sky().pair(&world.code(), SKY, &SendControl::new());
    assert_eq!(paired.err(), Some(TransferError::Unreachable));
    assert_eq!(hellos(&world), 3);
    assert!(world.sky().paired().is_none());

    core_transfer::log::set_sink(None);
    let lines = lines.lock().unwrap();
    let has = |part: &str| lines.iter().any(|line| line.contains(part));
    assert!(has("POST http://127.0.0.1:"), "{lines:?}");
    assert!(has("/transfer/v1/hello: "), "{lines:?}");
    assert!(has("Base not reached yet, trying again"), "{lines:?}");
    assert!(has("POST /transfer/v1/pair: Base not reached"), "{lines:?}");
}

#[test]
fn connection_errors_stop() {
    let world = World::paired("connection");
    let files = [
        world.file("a.igc", &igc(1), true),
        world.file("b.igc", &igc(2), true),
    ];
    world.stop_base();
    let summary = world.send_all(&files, true);
    assert_eq!(summary.stopped.as_deref(), Some("transfer_unreachable"));
    assert_eq!(summary.flights.len(), 1);
    assert_eq!(
        summary.flights[0].error.as_deref(),
        Some("transfer_unreachable")
    );
    assert_eq!(world.status(&files[0]), FlightSendStatus::NotSent);
}

#[test]
fn falls_back_to_the_map_address() {
    let world = World::paired("map-address");
    let file = world.file("a.igc", &igc(1), true);
    let old = world.sky().paired().unwrap().address;
    let new = Proxy::new();
    new.connect_to(Some(world.base(|base| base.server.local_addr())));
    world.proxy.connect_to(None);
    let source = format!("{}some/catalog.json", new.url());
    let summary = world
        .sky()
        .send(
            std::slice::from_ref(&file),
            false,
            Some(&source),
            &SendControl::new(),
            &mut |_| {},
        )
        .unwrap();
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.flights[0].status, FlightSendStatus::Sent);
    let address = world.sky().paired().unwrap().address;
    assert_ne!(address, old);
    assert_eq!(address, new.url());
    assert_eq!(world.flights_in_base(), 1);
}

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Zugspitze</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

#[test]
fn trail_and_sky_paired_together() {
    let world = World::new("together");
    let trail = open_app(&world.dir.join("trail"));
    trail.pair_with_base(&world.code(), "Testphone").unwrap();
    world.pair();
    let devices = world.receiver().devices().unwrap();
    let names: Vec<&str> = devices.iter().map(|d| &d.name[..]).collect();
    assert_eq!(names, ["Testphone", SKY]);

    let tour = trail.import_gpx(GPX, None).unwrap()[0].id;
    let tours = [TourToSend {
        track_id: tour,
        utc_offset_min: 60,
    }];
    let file = world.file("a.igc", &igc(1), true);
    let summary = trail
        .send_tours(&tours, false, &SendControl::new(), &mut |_| {})
        .unwrap();
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    assert_eq!(world.send(&file), FlightSendStatus::Sent);

    world.base(|base| {
        base.idle();
        let overview = base.app.tours_overview().unwrap();
        assert_eq!(overview.flights.len(), 1);
        assert_eq!(base.app.list_tracks().unwrap().len(), 2);
        assert!(base.app.tour_marks(tour).is_ok());
    });
}

#[test]
fn wrong_base_is_refused() {
    let world = World::paired("wrong");
    let file = world.file("a.igc", &igc(1), true);
    // Another Base, which speaks the protocol with any device.
    let other = FakeBase::new(|method, target, _| panic!("{method} {target}"));
    let address = other.code.address.trim_start_matches("http://");
    let address = address.trim_end_matches('/').parse().unwrap();
    world.proxy.connect_to(Some(address));
    world.proxy.seen();
    let summary = world.send_all(std::slice::from_ref(&file), false);
    assert_eq!(summary.stopped.as_deref(), Some("transfer_wrong_base"));
    assert_eq!(
        summary.flights[0].error.as_deref(),
        Some("transfer_wrong_base")
    );
    assert_eq!(world.status(&file), FlightSendStatus::NotSent);
    let seen = steps(&world.proxy.seen());
    assert!(seen.iter().all(|step| step == "POST hello"), "{seen:?}");
    assert!(other.seen().iter().all(|seen| seen.ends_with("/hello")));
    assert_eq!(world.flights_in_base(), 0);
}

#[test]
fn a_failed_pairing_keeps_the_old_one() {
    let world = World::paired("failed-pairing");
    let before = world.sky().paired().unwrap();
    let other = Base::start(&world.dir.join("other"), true);
    let code = other.code_at(&other.url());
    let other_id = PairCode::parse(&code).unwrap().base_id;
    other.receiver.close_pairing();
    let paired = world.sky().pair(&code, SKY, &SendControl::new());
    assert_eq!(paired.unwrap_err(), TransferError::PairExpired);
    assert_ne!(before.base_id, other_id);
    assert_eq!(world.sky().paired(), Some(before));
    // It still sends there.
    let file = world.file("a.igc", &igc(1), true);
    assert_eq!(world.send(&file), FlightSendStatus::Sent);
}

#[test]
fn only_one_sends_at_a_time() {
    let world = World::paired("busy");
    let long = long_igc(1, 5 << 20);
    let file = world.file("long.igc", &long, true);
    let control = SendControl::new();
    let mut checked = false;
    let summary = world.send_with(std::slice::from_ref(&file), false, &control, &mut |p| {
        if p.phase == FlightPhase::Uploading && !checked {
            checked = true;
            let other = world
                .sky()
                .send(&[], false, None, &SendControl::new(), &mut |_| {});
            assert_eq!(other.unwrap_err(), TransferError::Busy);
            assert_eq!(world.sky().unpair(), Err(TransferError::Busy));
            let refreshed = world.sky().refresh_waiting(None, &SendControl::new());
            assert_eq!(refreshed, Ok(false));
            control.pause();
        }
    });
    assert!(checked);
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    world.sky().unpair().unwrap();
    assert_eq!(world.sky().paired(), None);
}
