//! Sending tours through the FFI, against a real Base (a second app with a
//! receiver and a server on 127.0.0.1) and with folders of its own.
//!
//! Nothing here waits for a time to pass. Where two things must happen in a
//! fixed order, gates (channels) say so, and every wait has a limit, so that a
//! deadlock fails a test instead of holding it up.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver as Inbox};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use core_app::TransferError;
use core_app::{App, AppError, AppListener, Receiver, ReceiverOptions, RecordingStatus};
use core_location::{Fix, SourceStatus};
use core_share::{ShareContent, ShareOptions, ShareServer};
use outdoor_core::{
    CoreApp, CoreError, CoreListener, FixInput, GuidanceInfo, MediaInput, RecordingInfo,
    SendObserver, SendProgressInfo, SendSummaryInfo, TourToSendInput,
};
use uuid::Uuid;

const MIB: usize = 1 << 20;
/// Far longer than anything here takes.
const LONG: Duration = Duration::from_secs(60);

struct Quiet;

impl CoreListener for Quiet {
    fn on_error(&self, _message: String) {}
    fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
    fn on_recording(&self, _status: RecordingInfo) {}
    fn on_guidance(&self, _status: Option<GuidanceInfo>) {}
    fn on_sync(&self, _status: outdoor_core::SyncInfo) {}
    fn on_tours_changed(&self, _tracks: Vec<String>) {}
    fn on_routes_changed(&self, _routes: Vec<String>) {}
    fn on_pack_changed(&self) {}
    fn on_messages_changed(&self) {}
    fn on_live(&self, _status: Option<outdoor_core::LiveInfo>, _ended: String) {}
    fn on_live_positions(&self) {}
    fn on_body_changed(&self) {}
}

struct BaseListener;

impl AppListener for BaseListener {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

fn now() -> i64 {
    let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
    i64::try_from(since.unwrap().as_millis()).unwrap()
}

fn code_of<T>(result: Result<T, CoreError>) -> String {
    match result {
        Ok(_) => "ok".into(),
        Err(error) => error.code().to_owned(),
    }
}

/// A Base with its own folder, and Trail (the FFI) with another.
struct World {
    dir: PathBuf,
    phone: Arc<CoreApp>,
    base: Arc<App>,
    receiver: Arc<Receiver>,
    server: Option<ShareServer>,
    /// What the free space of Base is.
    free: Arc<Mutex<u64>>,
}

impl Drop for World {
    fn drop(&mut self) {
        self.server = None;
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("core-ffi-transfer-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn open_phone(dir: &Path) -> Arc<CoreApp> {
    fs::create_dir_all(dir).unwrap();
    CoreApp::open(dir.display().to_string(), Arc::new(Quiet)).unwrap()
}

impl World {
    fn new(name: &str) -> World {
        let dir = folder(name);
        let base = Arc::new(App::open(&dir.join("base.sqlite"), Arc::new(BaseListener)).unwrap());
        let free = Arc::new(Mutex::new(1u64 << 40));
        let asked = Arc::clone(&free);
        let options = ReceiverOptions {
            free_space: Arc::new(move |_| Ok(*asked.lock().unwrap())),
        };
        let receiver = base.receiver(options).unwrap();
        let server = ShareServer::start_with_transfer(
            "127.0.0.1:0".parse().unwrap(),
            Arc::clone(&base) as Arc<dyn ShareContent>,
            Arc::clone(&receiver),
            ShareOptions::default(),
        )
        .unwrap();
        World {
            phone: open_phone(&dir.join("phone")),
            dir,
            base,
            receiver,
            server: Some(server),
            free,
        }
    }

    fn paired(name: &str) -> World {
        let world = World::new(name);
        world
            .phone
            .pair_with_base(world.code(), "Telefon".into())
            .unwrap();
        world
    }

    fn address(&self) -> String {
        format!("http://{}/", self.server.as_ref().unwrap().local_addr())
    }

    /// The content of the QR code of Base; each call closes the earlier one.
    fn code(&self) -> String {
        let pairing = self.receiver.start_pairing(&self.address(), now());
        pairing.unwrap().code.to_url()
    }

    /// A finished tour with a photo of `size` bytes.
    fn tour(&self, size: usize) -> String {
        tour(&self.phone, size)
    }

    fn status(&self, tour: &str) -> (String, bool) {
        let all = self.phone.tour_transfers().unwrap();
        let found: Vec<_> = all.iter().filter(|t| t.track_id == tour).collect();
        assert_eq!(found.len(), 1);
        (found[0].status.clone(), found[0].in_batch)
    }

    /// The tours that Base has.
    fn base_tours(&self) -> usize {
        assert!(self.receiver.wait_idle(LONG));
        self.base.list_tracks().unwrap().len()
    }
}

fn fix(i: i64) -> FixInput {
    FixInput {
        lat: 47.572 + i as f64 * 0.0002,
        lon: 11.543 + i as f64 * 0.0002,
        ele: Some(800.0 + i as f64),
        time_ms: 1_700_000_000_000 + i * 4000,
        h_accuracy_m: Some(5.0),
        speed_mps: Some(1.4),
        course_deg: Some(45.0),
    }
}

/// Records a short tour and adds a photo of `size` bytes.
fn tour(core: &CoreApp, size: usize) -> String {
    core.start_recording("hike".into()).unwrap();
    for i in 0..10 {
        core.handle_fix(fix(i));
    }
    let id = core.stop_recording().unwrap().unwrap().id;
    let name = format!("{id}.jpg");
    let bytes: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
    fs::write(Path::new(&core.media_dir()).join(&name), bytes).unwrap();
    core.add_track_media(
        id.clone(),
        Some(0),
        MediaInput {
            kind: "photo".into(),
            source: "camera".into(),
            file: Some(format!("media/{name}")),
            text: None,
            time_ms: None,
            lat: None,
            lon: None,
        },
    )
    .unwrap();
    id
}

fn input(tour: &str) -> TourToSendInput {
    TourToSendInput {
        track_id: tour.into(),
        utc_offset_min: 60,
    }
}

// --- observers ----------------------------------------------------------------------

type Step = Box<dyn FnMut(&SendProgressInfo) + Send>;

/// Writes the progress down and does what the test says at each step.
#[derive(Default)]
struct Watch {
    seen: Mutex<Vec<SendProgressInfo>>,
    on_step: Mutex<Option<Step>>,
}

impl Watch {
    fn new() -> Arc<Watch> {
        Arc::new(Watch::default())
    }

    fn doing(step: impl FnMut(&SendProgressInfo) + Send + 'static) -> Arc<Watch> {
        let watch = Watch::new();
        *watch.on_step.lock().unwrap() = Some(Box::new(step));
        watch
    }

    fn seen(&self) -> Vec<SendProgressInfo> {
        self.seen.lock().unwrap().clone()
    }
}

impl SendObserver for Watch {
    fn on_progress(&self, progress: SendProgressInfo) {
        self.seen.lock().unwrap().push(progress.clone());
        // Not held while the step runs: a step may call anything.
        let step = self.on_step.lock().unwrap().take();
        if let Some(mut step) = step {
            step(&progress);
            *self.on_step.lock().unwrap() = Some(step);
        }
    }
}

/// Runs `send_tours` on a thread, so that a test can wait for it with a limit.
struct Running {
    done: Inbox<Result<SendSummaryInfo, CoreError>>,
}

impl Running {
    fn start(core: &Arc<CoreApp>, tours: &[&str], batch: bool, watch: Arc<Watch>) -> Running {
        let (tell, done) = mpsc::channel();
        let core = Arc::clone(core);
        let tours: Vec<TourToSendInput> = tours.iter().map(|t| input(t)).collect();
        std::thread::spawn(move || {
            let _ = tell.send(core.send_tours(tours, batch, watch));
        });
        Running { done }
    }

    fn finish(self) -> SendSummaryInfo {
        self.done
            .recv_timeout(LONG)
            .expect("send_tours did not return")
            .unwrap()
    }
}

fn send(core: &Arc<CoreApp>, tours: &[&str], watch: Arc<Watch>) -> SendSummaryInfo {
    Running::start(core, tours, false, watch).finish()
}

// --- tests --------------------------------------------------------------------------

#[test]
fn pair_and_send_through_ffi() {
    let world = World::new("send");
    let phone = &world.phone;
    let tour = world.tour(9 * MIB);
    assert_eq!(phone.paired_base().unwrap(), None);
    assert!(phone.tour_transfers().unwrap().is_empty());
    assert_eq!(
        code_of(phone.send_tours(vec![input(&tour)], false, Watch::new())),
        "transfer_not_paired"
    );

    let paired = phone
        .pair_with_base(world.code(), "Telefon von T".into())
        .unwrap();
    assert_eq!(paired.address, world.address());
    assert_eq!(paired.base_id.len(), 36);
    assert_eq!(phone.paired_base().unwrap(), Some(paired));
    assert_eq!(world.receiver.devices().unwrap()[0].name, "Telefon von T");
    assert_eq!(world.status(&tour), ("not_sent".into(), true));

    let watch = Watch::new();
    let summary = send(phone, &[&tour], Arc::clone(&watch));
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours.len(), 1);
    let sent = &summary.tours[0];
    assert_eq!(
        (sent.track_id.as_str(), sent.status.as_str(), sent.missing),
        (tour.as_str(), "sent", 0)
    );
    assert_eq!(sent.error, None);
    assert_eq!(world.status(&tour).0, "sent");
    assert_eq!(world.base_tours(), 1);

    let seen = watch.seen();
    assert!(!seen.is_empty());
    assert!(seen.iter().all(|p| p.track_id == tour && p.total == 1));
    let phases: Vec<&str> = seen.iter().map(|p| p.phase.as_str()).collect();
    for phase in ["comparing", "packing", "uploading"] {
        assert!(phases.contains(&phase), "{phases:?}");
    }
    let last = seen.iter().rfind(|p| p.phase == "uploading").unwrap();
    assert!(last.total_bytes > 9 * MIB as u64);
    assert_eq!(last.done_bytes, last.total_bytes);
    // Sent again, nothing is sent.
    let again = send(phone, &[&tour], Watch::new());
    assert_eq!(again.tours[0].status, "sent");

    // The packages are in the folder that is given out.
    assert!(Path::new(&phone.outbox_dir()).is_dir());

    phone.unpair_base().unwrap();
    assert_eq!(phone.paired_base().unwrap(), None);
    assert_eq!(
        code_of(phone.send_tours(vec![input(&tour)], false, Watch::new())),
        "transfer_not_paired"
    );
}

#[test]
fn invalid_ids_fail_before_anything_begins() {
    let world = World::paired("ids");
    let tour = world.tour(100);
    let tours = vec![input(&tour), input("not an id")];
    assert_eq!(
        code_of(world.phone.send_tours(tours, false, Watch::new())),
        "track_id"
    );
    // Nothing was begun, and nothing is left running.
    assert_eq!(world.status(&tour).0, "not_sent");
    assert_eq!(send(&world.phone, &[&tour], Watch::new()).stopped, None);
}

#[test]
fn cancel_from_observer() {
    let world = World::paired("cancel");
    let tour = world.tour(9 * MIB);
    let phone = Arc::clone(&world.phone);
    let watch = Watch::doing(move |p| {
        if p.phase == "uploading" {
            phone.cancel_sending();
        }
    });
    let summary = send(&world.phone, &[&tour], Arc::clone(&watch));
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(summary.tours[0].status, "not_sent");
    assert_eq!(summary.tours[0].error, None);
    assert_eq!(world.status(&tour).0, "not_sent");
    assert_eq!(world.base_tours(), 0);
    // The package is deleted.
    let left = fs::read_dir(world.phone.outbox_dir()).unwrap().count();
    assert_eq!(left, 0);
    // The next one is not cancelled.
    assert_eq!(send(&world.phone, &[&tour], Watch::new()).stopped, None);
    assert_eq!(world.status(&tour).0, "sent");
}

#[test]
fn cancel_before_send_has_no_effect() {
    let world = World::paired("before");
    let tour = world.tour(100);
    world.phone.cancel_sending();
    world.phone.pause_sending();
    world.phone.cancel_sending();
    let summary = send(&world.phone, &[&tour], Watch::new());
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours[0].status, "sent");
    // Nor does one after it have any effect on the next.
    world.phone.pause_sending();
    world.phone.cancel_sending();
    let second = world.tour(100);
    let summary = send(&world.phone, &[&second], Watch::new());
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours[0].status, "sent");
}

#[test]
fn pause_then_cancel_cancels_and_pause_alone_keeps_the_upload() {
    let world = World::paired("pause");
    let tour = world.tour(9 * MIB);

    // Only paused: what is needed to go on is kept.
    let phone = Arc::clone(&world.phone);
    let watch = Watch::doing(move |p| {
        if p.phase == "uploading" && p.done_bytes > 0 {
            phone.pause_sending();
        }
    });
    let summary = send(&world.phone, &[&tour], watch);
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    assert_eq!(summary.tours[0].status, "not_sent");
    assert_eq!(summary.tours[0].error, None);
    assert_eq!(world.base_tours(), 0);
    let kept = fs::read_dir(world.phone.outbox_dir()).unwrap().count();
    assert_eq!(kept, 1);

    // It goes on, and the next sending is not paused.
    let watch = Watch::new();
    assert_eq!(
        send(&world.phone, &[&tour], Arc::clone(&watch)).stopped,
        None
    );
    assert_eq!(world.status(&tour).0, "sent");
    assert_eq!(world.base_tours(), 1);

    // Paused, then cancelled: the cancel counts.
    let other = world.tour(9 * MIB);
    let phone = Arc::clone(&world.phone);
    let watch = Watch::doing(move |p| {
        if p.phase == "uploading" && p.done_bytes > 0 {
            phone.pause_sending();
            phone.cancel_sending();
        }
    });
    let summary = send(&world.phone, &[&other], watch);
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(world.status(&other).0, "not_sent");
    let left = fs::read_dir(world.phone.outbox_dir()).unwrap().count();
    assert_eq!(left, 0);
    assert_eq!(world.base_tours(), 1);
}

/// A second `send_tours` while one runs fails and leaves the first alone: the
/// pause afterwards still reaches the first, and a first that ended does not
/// take the control of anything newer with it.
#[test]
fn second_send_does_not_replace_the_first() {
    let world = World::paired("second");
    let tour = world.tour(9 * MIB);
    let other = world.tour(100);

    let (entered, wait_for_entered) = mpsc::channel::<()>();
    let (release, released) = mpsc::channel::<()>();
    let released = Mutex::new(released);
    let first = Arc::new(AtomicBool::new(true));
    let watch = Watch::doing(move |p| {
        if p.phase == "uploading" && first.swap(false, Ordering::SeqCst) {
            entered.send(()).unwrap();
            let _ = released.lock().unwrap().recv_timeout(LONG);
        }
    });
    let running = Running::start(&world.phone, &[&tour], false, watch);
    wait_for_entered.recv_timeout(LONG).unwrap();

    // The first one is inside `on_progress`. The others are refused at once.
    let phone = &world.phone;
    assert_eq!(
        code_of(phone.send_tours(vec![input(&other)], false, Watch::new())),
        "transfer_busy"
    );
    assert_eq!(
        code_of(phone.pair_with_base(world.code(), "X".into())),
        "transfer_busy"
    );
    assert_eq!(code_of(phone.unpair_base()), "transfer_busy");
    assert!(!phone.refresh_waiting().unwrap());
    assert!(phone.paired_base().unwrap().is_some());
    assert_eq!(phone.tour_transfers().unwrap().len(), 2);
    assert!(!phone.is_pair_code("nonsense".into()));
    // The refused calls did not take the first one's control away.
    phone.pause_sending();
    release.send(()).unwrap();
    let summary = running.finish();
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    assert_eq!(world.status(&other).0, "not_sent");

    // Now both can be sent, and the pause of before is not left over.
    let summary = send(phone, &[&tour, &other], Watch::new());
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours.len(), 2);
    assert!(summary.tours.iter().all(|t| t.status == "sent"));
}

/// The observer may call the methods that work during a sending, and those
/// that cannot fail at once instead of waiting for the sending.
#[test]
fn observer_may_call_the_core() {
    let world = World::paired("observer");
    let tour = world.tour(9 * MIB);
    let other = world.tour(100);
    let calls = Arc::new(Mutex::new(Vec::<String>::new()));
    let (phone, noted, other_id) = (Arc::clone(&world.phone), Arc::clone(&calls), other.clone());
    let code = world.code();
    let watch = Watch::doing(move |p| {
        if p.phase != "uploading" {
            return;
        }
        let mut note = noted.lock().unwrap();
        note.push(code_of(phone.send_tours(
            vec![input(&other_id)],
            false,
            Watch::new(),
        )));
        note.push(code_of(phone.pair_with_base(code.clone(), "X".into())));
        note.push(code_of(phone.unpair_base()));
        note.push(format!("{:?}", phone.refresh_waiting().unwrap()));
        note.push(format!("{}", phone.tour_transfers().unwrap().len()));
        note.push(format!("{}", phone.paired_base().unwrap().is_some()));
        note.push(phone.outbox_dir());
        phone.pause_sending();
    });
    let summary = send(&world.phone, &[&tour], watch);
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    let calls = calls.lock().unwrap();
    assert_eq!(
        calls[..6],
        [
            "transfer_busy",
            "transfer_busy",
            "transfer_busy",
            "false",
            "2",
            "true"
        ]
    );
}

/// A pause that comes in as the call begins takes effect before anything is
/// sent, whenever it comes in from the moment the call has been let through.
/// Nothing tells from outside when that is, so another thread pauses all the
/// time and the test looks for an attempt in which the pause came first. That
/// needs a second processor; on one, the pauser may never run in between.
#[test]
fn pause_that_arrives_as_the_call_begins_takes_effect() {
    if std::thread::available_parallelism().map_or(1, |n| n.get()) < 2 {
        return;
    }
    let world = World::paired("early");
    let phone = &world.phone;
    let mut early = false;
    for _ in 0..50 {
        let tour = world.tour(100);
        let stop = Arc::new(AtomicBool::new(false));
        let (gate, go) = mpsc::channel::<()>();
        let pauser = {
            let (phone, stop) = (Arc::clone(phone), Arc::clone(&stop));
            std::thread::spawn(move || {
                let _ = go.recv_timeout(LONG);
                while !stop.load(Ordering::SeqCst) {
                    phone.pause_sending();
                    std::thread::yield_now();
                }
            })
        };
        let watch = Watch::new();
        gate.send(()).unwrap();
        let summary = send(phone, &[&tour], Arc::clone(&watch));
        stop.store(true, Ordering::SeqCst);
        pauser.join().unwrap();
        if summary.stopped.as_deref() == Some("paused") && watch.seen().is_empty() {
            early = true;
            // Nothing was done for the tour.
            assert_eq!(world.status(&tour).0, "not_sent");
            break;
        }
    }
    assert!(early, "a pause never took effect before the first progress");
}

#[test]
fn pair_code_address_reads_only_the_address() {
    let world = World::new("code-address");
    let phone = &world.phone;
    let code = world.code();
    assert_eq!(phone.pair_code_address(code.clone()), Some(world.address()));
    // Any address in a well-formed code, as a Base on the home network has.
    let own = code.replace(&world.address(), "http://192.0.2.1:8080/");
    assert_ne!(own, code);
    assert_eq!(
        phone.pair_code_address(own),
        Some("http://192.0.2.1:8080/".to_string())
    );
    for text in [
        "zerogrid://pair",
        "zerogrid://pair?v=2&a=http://192.0.2.1:1/&b=x&d=y&k=z",
        "http://192.0.2.1/",
        "",
    ] {
        assert_eq!(phone.pair_code_address(text.into()), None, "{text}");
    }
    assert_eq!(phone.pair_code_address(format!("{code}&k=00")), None);
    // Reading the address pairs nothing.
    assert_eq!(phone.paired_base().unwrap(), None);
}

#[test]
fn pair_code_is_recognised() {
    let world = World::new("code");
    let phone = &world.phone;
    let code = world.code();
    assert!(phone.is_pair_code(code.clone()));
    // The address of the maps is not one.
    for text in [
        "http://192.0.2.1:8765/",
        "192.0.2.1:8765",
        "",
        "zerogrid://pair",
        "zerogrid://pair?v=2&a=http://192.0.2.1:1/&b=x&d=y&k=z",
    ] {
        assert!(!phone.is_pair_code(text.into()), "{text}");
    }
    // Each field once, and no other.
    assert!(!phone.is_pair_code(format!("{code}&k=00")));
    assert!(!phone.is_pair_code(format!("{code}&x=1")));
    // A pairing code only names the key where the pairing is done, never in
    // what the FFI says back.
    let error = phone.pair_with_base("zerogrid://pair?k=abc".into(), "T".into());
    assert_eq!(code_of(error), "transfer_pair_code");
    let key = code.rsplit("k=").next().unwrap().to_owned();
    let paired = phone.pair_with_base(code, "T".into()).unwrap();
    assert!(!format!("{paired:?}").contains(&key));
}

#[test]
fn error_codes_are_stable() {
    // What the core can say, and what Trail shows a text for.
    for (error, code) in [
        (TransferError::Unreachable, "transfer_unreachable"),
        (TransferError::Interrupted, "transfer_interrupted"),
        (TransferError::NotPaired, "transfer_not_paired"),
        (TransferError::WrongBase, "transfer_wrong_base"),
        (TransferError::Version, "transfer_version"),
        (TransferError::BaseFull, "transfer_base_full"),
        (TransferError::Rejected, "transfer_rejected"),
        (TransferError::Busy, "transfer_busy"),
        (TransferError::PairCode, "transfer_pair_code"),
        (TransferError::PairExpired, "transfer_pair_expired"),
        (TransferError::PairUsed, "transfer_pair_used"),
        (TransferError::Internal, "transfer_internal"),
    ] {
        assert_eq!(CoreError::from(AppError::Transfer(error)).code(), code);
    }
    for (error, code) in [
        (AppError::ExportNoSpace, "export_no_space"),
        (AppError::Export("x".into()), "export_failed"),
        (AppError::RecordingActive, "recording_active"),
        (AppError::TourPackage("x".into()), "tour_package"),
        (
            AppError::Maps(core_maps::MapsError::Elevation("x".into())),
            "region_elevation",
        ),
        (
            AppError::Storage(core_storage::StorageError::NotFound(Uuid::nil())),
            "storage",
        ),
    ] {
        assert_eq!(CoreError::from(error).code(), code);
    }

    // And the ones that really come out, through the FFI.
    let mut world = World::new("codes");
    let phone = &Arc::clone(&world.phone);
    let tour = world.tour(9 * MIB);
    let send_code = |watch: Arc<Watch>| code_of(phone.send_tours(vec![input(&tour)], false, watch));
    assert_eq!(send_code(Watch::new()), "transfer_not_paired");
    assert_eq!(
        code_of(phone.pair_with_base("http://x/".into(), "T".into())),
        "transfer_pair_code"
    );

    // A code that ran out, and one that another device used.
    let old = world
        .receiver
        .start_pairing(&world.address(), now() - 11 * 60_000);
    let old = old.unwrap().code.to_url();
    assert_eq!(
        code_of(phone.pair_with_base(old, "T".into())),
        "transfer_pair_expired"
    );
    let code = world.code();
    let second = open_phone(&world.dir.join("second"));
    second.pair_with_base(code.clone(), "A".into()).unwrap();
    assert_eq!(
        code_of(phone.pair_with_base(code, "B".into())),
        "transfer_pair_used"
    );
    assert_eq!(phone.paired_base().unwrap(), None);

    // A Base that nobody listens at.
    let nobody = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        format!("http://{}/", listener.local_addr().unwrap())
    };
    let lost = world.receiver.start_pairing(&nobody, now()).unwrap();
    assert_eq!(
        code_of(phone.pair_with_base(lost.code.to_url(), "T".into())),
        "transfer_unreachable"
    );
    assert_eq!(phone.paired_base().unwrap(), None);

    phone.pair_with_base(world.code(), "T".into()).unwrap();

    // Base has no room: said by the tour, and it stops the others.
    *world.free.lock().unwrap() = 0;
    let summary = phone
        .send_tours(vec![input(&tour)], false, Watch::new())
        .unwrap();
    assert_eq!(
        summary.tours[0].error.as_deref(),
        Some("transfer_base_full")
    );
    assert_eq!(summary.stopped.as_deref(), Some("transfer_base_full"));
    *world.free.lock().unwrap() = 1 << 40;

    // Stopped, with the two words that are no errors.
    let paused = phone.clone();
    let watch = Watch::doing(move |_| paused.pause_sending());
    let summary = send(phone, &[&tour], watch);
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    let cancelled = phone.clone();
    let watch = Watch::doing(move |_| {
        cancelled.pause_sending();
        cancelled.cancel_sending();
    });
    let summary = send(phone, &[&tour], watch);
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(summary.tours[0].error, None);

    // Base is gone while the tour is sent.
    world.server = None;
    let summary = phone
        .send_tours(vec![input(&tour)], false, Watch::new())
        .unwrap();
    assert_eq!(
        summary.tours[0].error.as_deref(),
        Some("transfer_unreachable")
    );
    assert_eq!(summary.stopped.as_deref(), Some("transfer_unreachable"));
}
