//! Sending tours: a real Trail and a real Base, each an `App` with its own
//! folder, over real connections. Between them is a proxy that can lose, forge
//! or hold up what passes. Where Base must say something that the real one
//! hardly ever says, there is one that says what the test wants.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant, SystemTime};

use common::{Action, FakeBase, Head, Proxy, Seen, answer};
use core_app::wire::{HELLO_TARGET, HelloReply, PairCode};
use core_app::{
    App, AppListener, ImportMode, MediaInput, Question, Receiver, ReceiverOptions, RecordingPhase,
    RecordingStatus, SendControl, SendPhase, SendProgress, SendStatus, SendSummary, SentTour,
    TourMarks, TourToSend, TourTransfer,
};
use core_location::{Fix, SourceStatus};
use core_share::{ShareContent, ShareOptions, ShareServer};
use core_storage::{MediaKind, MediaSource, SentRow, Storage};
use core_track::Activity;
use serde_json::{Value, json};
use uuid::Uuid;

const MIB: u64 = 1 << 20;
const UPLOADS: &str = "/transfer/v1/uploads";
/// Far longer than anything here takes.
const LONG: Duration = Duration::from_secs(60);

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

fn open(dir: &Path) -> App {
    std::fs::create_dir_all(dir).unwrap();
    let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
    app.set_transfer_retry_delays(vec![Duration::from_millis(5); 3]);
    app.set_transfer_poll_interval(Duration::from_millis(5));
    app
}

type OnceHook = Box<dyn FnOnce() + Send>;

/// A running Base. The server ends before the receiver.
struct Base {
    server: ShareServer,
    receiver: Arc<Receiver>,
    app: Arc<App>,
}

struct World {
    phone: Option<App>,
    base: Option<Base>,
    proxy: Proxy,
    /// Called once, when the next import asks for the free space.
    import: Arc<Mutex<Option<OnceHook>>>,
    dir: PathBuf,
}

impl Drop for World {
    fn drop(&mut self) {
        self.phone = None;
        self.base = None;
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl World {
    /// Trail and Base, not paired.
    fn new(name: &str) -> World {
        let name = format!("core-share-send-{}-{name}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        let mut world = World {
            phone: Some(open(&dir.join("phone"))),
            base: None,
            proxy: Proxy::new(),
            import: Arc::default(),
            dir,
        };
        world.start_base();
        world
    }

    fn paired(name: &str) -> World {
        let world = World::new(name);
        world.pair();
        world.proxy.seen();
        world
    }

    fn start_base(&mut self) {
        let app = Arc::new(open(&self.dir.join("base")));
        let import = Arc::clone(&self.import);
        let options = ReceiverOptions {
            free_space: Arc::new(move |_| {
                if std::thread::current().name() == Some("tour-import") {
                    let hook = import.lock().unwrap().take();
                    if let Some(hook) = hook {
                        hook();
                    }
                }
                Ok(1 << 40)
            }),
        };
        let receiver = app.receiver(options).unwrap();
        let server = ShareServer::start_with_transfer(
            "127.0.0.1:0".parse().unwrap(),
            Arc::clone(&app) as Arc<dyn ShareContent>,
            Arc::clone(&receiver),
            ShareOptions::default(),
        )
        .unwrap();
        self.proxy.connect_to(Some(server.local_addr()));
        self.base = Some(Base {
            server,
            receiver,
            app,
        });
    }

    fn stop_base(&mut self) {
        self.proxy.connect_to(None);
        self.base = None;
    }

    fn restart_phone(&mut self) {
        self.phone = None;
        self.phone = Some(open(&self.dir.join("phone")));
    }

    /// Holds up the next import until the sender is dropped, once the receiver
    /// was told that it began.
    fn hold_import(&self) -> (mpsc::Receiver<()>, mpsc::Sender<()>) {
        let (enter, entered) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        *self.import.lock().unwrap() = Some(Box::new(move || {
            let _ = enter.send(());
            let _ = released.recv();
        }));
        (entered, release)
    }

    fn phone(&self) -> &App {
        self.phone.as_ref().unwrap()
    }

    fn base(&self) -> &Base {
        self.base.as_ref().unwrap()
    }

    fn receiver(&self) -> &Receiver {
        &self.base().receiver
    }

    fn code_at(&self, address: &str) -> String {
        let pairing = self.receiver().start_pairing(address, now()).unwrap();
        pairing.code.to_url()
    }

    fn code(&self) -> String {
        self.code_at(&self.proxy.url())
    }

    fn pair(&self) {
        self.phone().pair_with_base(&self.code(), "T").unwrap();
    }

    fn idle(&self) {
        assert!(self.receiver().wait_idle(LONG));
    }

    // --- Trail ----------------------------------------------------------------

    /// A tour with a photo of `size` bytes.
    fn tour(&self, size: u64) -> Uuid {
        tour(self.phone(), size)
    }

    fn send_with(
        &self,
        tours: &[Uuid],
        batch: bool,
        control: &SendControl,
        progress: &mut dyn FnMut(SendProgress),
    ) -> SendSummary {
        send(self.phone(), tours, batch, control, progress)
    }

    /// Sends one tour. Nothing may go wrong.
    fn send(&self, tour: Uuid) -> SentTour {
        single(self.phone(), tour)
    }

    /// Sends a tour and pauses as soon as `bytes` are confirmed.
    fn send_until(&self, tour: Uuid, bytes: u64) {
        let control = SendControl::new();
        let summary = self.send_with(&[tour], false, &control, &mut |p| {
            if p.phase == SendPhase::Uploading && p.done_bytes >= bytes {
                control.pause();
            }
        });
        assert_eq!(summary.stopped.as_deref(), Some("paused"));
        assert_eq!(summary.tours[0].error, None);
    }

    fn status(&self, tour: Uuid) -> (SendStatus, bool) {
        let found = transfer(self.phone(), tour);
        (found.status, found.in_batch)
    }

    fn phone_storage(&self) -> Storage {
        Storage::open(&self.dir.join("phone/app.sqlite")).unwrap()
    }

    fn row(&self, tour: Uuid) -> Option<SentRow> {
        let base = self.phone().paired_base().unwrap().unwrap();
        self.phone_storage()
            .transfer_sent(base.base_id, tour)
            .unwrap()
    }

    /// The stored upload.
    fn upload(&self, tour: Uuid) -> Option<Value> {
        let json = self.row(tour)?.upload_json?;
        Some(serde_json::from_str(&json).unwrap())
    }

    fn package(&self, tour: Uuid) -> PathBuf {
        self.dir.join(format!("phone/outbox/{tour}.zip"))
    }

    fn outbox_is_empty(&self) -> bool {
        let files = std::fs::read_dir(self.phone().outbox_dir()).unwrap();
        files.count() == 0
    }

    // --- Base -----------------------------------------------------------------

    /// Whether Base has exactly the track and photos of Trail.
    fn same(&self, tour: Uuid) -> bool {
        let base = &self.base().app;
        let (theirs, ours) = (base.tour_marks(tour), self.phone().tour_marks(tour));
        let (theirs, ours) = (theirs.unwrap(), ours.unwrap());
        let read = |app: &App, id: Uuid| std::fs::read(app.media_path(id).unwrap()).unwrap();
        theirs.same_track(&ours)
            && theirs.media == ours.media
            && ours
                .media
                .iter()
                .all(|id| read(base, *id) == read(self.phone(), *id))
    }

    fn uploads_in_base(&self) -> usize {
        let storage = Storage::open(&self.dir.join("base/app.sqlite")).unwrap();
        storage.list_transfer_uploads().unwrap().len()
    }

    fn question(&self) -> Question {
        let mut questions = self.receiver().questions().unwrap();
        assert_eq!(questions.len(), 1);
        questions.remove(0)
    }

    fn answer(&self, yes: bool) {
        let id = self.question().upload_id;
        self.receiver().answer_question(id, yes).unwrap();
        self.idle();
    }
}

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Zugspitze</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

fn tour(app: &App, size: u64) -> Uuid {
    let id = app.import_gpx(GPX, None).unwrap()[0].id;
    photo(app, id, size);
    id
}

fn photo(app: &App, tour: Uuid, size: u64) -> Uuid {
    let name = format!("{}.jpg", Uuid::now_v7());
    let bytes: Vec<u8> = (0..size).map(|i| (i * 7 % 251) as u8).collect();
    std::fs::write(app.media_dir().join(&name), bytes).unwrap();
    let input = MediaInput {
        kind: MediaKind::Photo,
        source: MediaSource::Camera,
        file: Some(format!("media/{name}")),
        text: None,
        time_ms: None,
        lat: None,
        lon: None,
    };
    app.add_track_media(tour, Some(0), input).unwrap().record.id
}

fn change_track(app: &App, tour: Uuid, activity: Activity) {
    app.set_section_activity(tour, 0, activity).unwrap();
}

fn send(
    app: &App,
    tours: &[Uuid],
    batch: bool,
    control: &SendControl,
    progress: &mut dyn FnMut(SendProgress),
) -> SendSummary {
    let tours: Vec<TourToSend> = tours
        .iter()
        .map(|id| TourToSend {
            track_id: *id,
            utc_offset_min: 60,
        })
        .collect();
    app.send_tours(&tours, batch, control, progress).unwrap()
}

fn batch(app: &App, tours: &[Uuid]) -> SendSummary {
    send(app, tours, true, &SendControl::new(), &mut |_| {})
}

fn single(app: &App, tour: Uuid) -> SentTour {
    let mut summary = send(app, &[tour], false, &SendControl::new(), &mut |_| {});
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours.len(), 1);
    let sent = summary.tours.remove(0);
    assert_eq!((sent.track_id, &sent.error), (tour, &None));
    // The list says the same.
    let listed = transfer(app, tour);
    assert_eq!((listed.status, listed.missing), (sent.status, sent.missing));
    sent
}

fn transfer(app: &App, tour: Uuid) -> TourTransfer {
    let mut found = app.tour_transfers().unwrap();
    found.retain(|t| t.track_id == tour);
    assert_eq!(found.len(), 1);
    found.remove(0)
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

fn sent_bytes(seen: &[Seen]) -> usize {
    let pieces = seen.iter().filter(|s| s.method == "PUT");
    pieces.map(|s| s.sent).sum()
}

fn code_of<T>(result: Result<T, core_app::AppError>) -> &'static str {
    match result {
        Ok(_) => "ok",
        Err(e) => e.code(),
    }
}

// --- the way there ------------------------------------------------------------

#[test]
fn pair_send_and_import() {
    let world = World::new("pair");
    let phone = world.phone();
    let tour = world.tour(100);
    assert_eq!(phone.paired_base().unwrap(), None);
    assert!(phone.tour_transfers().unwrap().is_empty());
    let unpaired = phone.send_tours(&[], false, &SendControl::new(), &mut |_| {});
    assert_eq!(code_of(unpaired), "transfer_not_paired");

    let paired = phone
        .pair_with_base(&world.code(), "Telefon von T")
        .unwrap();
    assert_eq!(phone.paired_base().unwrap(), Some(paired.clone()));
    assert_eq!(paired.address, world.proxy.url());
    let devices = world.receiver().devices().unwrap();
    assert_eq!(devices.len(), 1);
    assert_eq!(devices[0].name, "Telefon von T");
    assert_eq!(world.status(tour), (SendStatus::NotSent, true));

    world.proxy.seen();
    let mut told = Vec::new();
    let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| told.push(p));
    assert_eq!(
        summary,
        SendSummary {
            tours: vec![SentTour {
                track_id: tour,
                status: SendStatus::Sent,
                missing: 0,
                error: None
            }],
            stopped: None
        }
    );
    assert_eq!(world.status(tour), (SendStatus::Sent, false));
    assert!(world.same(tour) && world.outbox_is_empty());
    assert_eq!(world.upload(tour), None);
    let seen = world.proxy.seen();
    let begin = [
        "POST hello",
        "POST compare",
        "POST uploads",
        "PUT uploads/*",
        "POST uploads/*/finish",
        "GET uploads/*",
    ];
    assert_eq!(steps(&seen)[..6], begin);
    assert!(steps(&seen)[6..].iter().all(|step| step == "GET uploads/*"));

    let mut phases: Vec<SendPhase> = told.iter().map(|p| p.phase).collect();
    phases.dedup();
    assert_eq!(
        phases,
        [
            SendPhase::Comparing,
            SendPhase::Packing,
            SendPhase::Uploading,
            SendPhase::Importing
        ]
    );
    assert!(
        told.iter()
            .all(|p| (p.track_id, p.index, p.total) == (tour, 0, 1))
    );
    let uploading: Vec<(u64, u64)> = told
        .iter()
        .filter(|p| p.phase == SendPhase::Uploading)
        .map(|p| (p.done_bytes, p.total_bytes))
        .collect();
    let size = sent_bytes(&seen) as u64;
    assert_eq!(uploading, [(0, size), (size, size)]);
}

#[test]
fn already_imported_tour_is_not_uploaded() {
    let world = World::paired("already");
    let tour = world.tour(100);
    let zip = world.dir.join("tour.zip");
    world.phone().export_tour(tour, &zip, 60).unwrap();
    let base = &world.base().app;
    base.import_tour(&zip, ImportMode::Default).unwrap();

    let summary = batch(world.phone(), &[tour]);
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    assert_eq!(steps(&world.proxy.seen()), ["POST hello", "POST compare"]);
    assert_eq!(world.status(tour), (SendStatus::Sent, false));
    photo(world.phone(), tour, 10);
    assert_eq!(world.status(tour), (SendStatus::Updates, true));
}

#[test]
fn resume_after_both_restart() {
    let mut world = World::paired("resume");
    let tour = world.tour(9 * MIB);
    world.send_until(tour, 5 * MIB);
    assert!(sent_bytes(&world.proxy.seen()) as u64 >= 8 * MIB);
    assert!(world.package(tour).exists());
    assert_eq!(world.status(tour), (SendStatus::NotSent, true));

    world.stop_base();
    world.restart_phone();
    world.start_base();
    assert!(world.package(tour).exists());
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    let seen = world.proxy.seen();
    let sent = sent_bytes(&seen) as u64;
    assert!(sent > 0 && sent < 5 * MIB, "{sent}");
    assert_eq!(
        steps(&seen)[..3],
        ["POST hello", "GET uploads/*", "PUT uploads/*"]
    );
    assert!(world.same(tour) && world.outbox_is_empty());
    assert_eq!(world.uploads_in_base(), 1);
}

#[test]
fn changed_text_rebuilds_package() {
    let world = World::paired("text");
    let tour = world.tour(5 * MIB);
    world.send_until(tour, MIB);
    let old = world.upload(tour).unwrap();
    world.phone().rename_track(tour, "Anders").unwrap();
    world.proxy.seen();

    assert_eq!(world.send(tour).status, SendStatus::Sent);
    let seen = world.proxy.seen();
    let begin = [
        "POST hello",
        "GET uploads/*",
        "DELETE uploads/*",
        "POST compare",
        "POST uploads",
    ];
    assert_eq!(steps(&seen)[..5], begin);
    let old_id = old["id"].as_str().unwrap();
    assert!(seen[2].target.ends_with(old_id));
    assert!(sent_bytes(&seen) as u64 > 5 * MIB);
    let name = world.base().app.track_detail(tour).unwrap().record.name;
    assert_eq!(name.as_deref(), Some("Anders"));
}

#[test]
fn missing_package_starts_over() {
    let world = World::paired("missing-package");
    let tour = world.tour(5 * MIB);
    for cut in [false, true] {
        world.send_until(tour, MIB);
        if cut {
            let mut options = std::fs::OpenOptions::new();
            let file = options.write(true).open(world.package(tour));
            file.unwrap().set_len(100).unwrap();
        } else {
            std::fs::remove_file(world.package(tour)).unwrap();
        }
        world.proxy.seen();
        let control = SendControl::new();
        let summary = world.send_with(&[tour], false, &control, &mut |p| {
            let pauses = match cut {
                true => p.phase == SendPhase::Importing,
                false => p.phase == SendPhase::Uploading && p.done_bytes > 0,
            };
            if pauses {
                control.pause();
            }
        });
        assert_eq!(summary.stopped.as_deref(), Some("paused"));
        let seen = steps(&world.proxy.seen());
        assert_eq!(seen[2..4], ["DELETE uploads/*", "POST compare"]);
    }
    // Paused during the import: its result is taken, without a comparison.
    world.idle();
    world.proxy.seen();
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert_eq!(steps(&world.proxy.seen()), ["POST hello", "GET uploads/*"]);
    assert!(world.same(tour) && world.outbox_is_empty());
}

#[test]
fn changes_during_upload_stay_news() {
    let world = World::paired("changes");
    let tour = world.tour(100);
    let mut added = false;
    let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| {
        if p.phase == SendPhase::Uploading && !added {
            photo(world.phone(), tour, 10);
            added = true;
        }
    });
    assert_eq!(summary.tours[0].status, SendStatus::Updates);
    assert_eq!(world.status(tour), (SendStatus::Updates, true));
    assert!(!world.same(tour));
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert!(world.same(tour));
}

/// The result of an older upload counts for what that had, not for what the
/// tour has by now.
#[test]
fn old_result_keeps_its_marks() {
    let world = World::paired("old-result");
    let tour = world.tour(100);
    let control = SendControl::new();
    let (entered, release) = world.hold_import();
    world.send_with(&[tour], false, &control, &mut |p| {
        if p.phase == SendPhase::Importing {
            control.pause();
        }
    });
    entered.recv_timeout(LONG).unwrap();
    let old = world.phone().tour_marks(tour).unwrap();
    photo(world.phone(), tour, 10);
    world.proxy.seen();
    // Nothing is cancelled that is being imported. Its result comes first.
    let control = SendControl::new();
    let mut release = Some(release);
    let summary = world.send_with(&[tour], false, &control, &mut |p| match p.phase {
        SendPhase::Importing => drop(release.take()),
        SendPhase::Packing => control.pause(),
        _ => {}
    });
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    assert_eq!(summary.tours[0].status, SendStatus::Updates);
    let done = world.row(tour).unwrap().done_json.unwrap();
    assert_eq!(serde_json::from_str::<TourMarks>(&done).unwrap(), old);
    let seen = steps(&world.proxy.seen());
    assert!(!seen.contains(&"DELETE uploads/*".to_owned()));
    assert_eq!(seen.last().unwrap(), "POST compare");
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert!(world.same(tour));
}

// --- answers that are lost, forged or odd -------------------------------------

#[test]
fn lost_answers_do_not_duplicate() {
    let world = World::new("lost");
    let mut left = vec!["pair", "uploads", "piece", "finish"];
    let lost = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&lost);
    world.proxy.set_rule(move |head: &Head| {
        let last = if head.method == "PUT" {
            "piece"
        } else {
            head.target.rsplit('/').next().unwrap()
        };
        let Some(at) = left.iter().position(|step| *step == last) else {
            return Action::Pass;
        };
        left.remove(at);
        count.fetch_add(1, Ordering::SeqCst);
        Action::Lose
    });
    world.pair();
    let tour = world.tour(100);
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert_eq!(lost.load(Ordering::SeqCst), 4);
    assert_eq!(world.receiver().devices().unwrap().len(), 1);
    assert_eq!(world.uploads_in_base(), 1);
    assert_eq!(world.base().app.list_tracks().unwrap().len(), 1);
    assert!(world.same(tour));
}

#[test]
fn forged_success_is_never_sent() {
    fn unsigned(answer: Vec<u8>) -> Vec<u8> {
        let text = String::from_utf8(answer).unwrap();
        text.replace("X-ZG-Mac", "X-Other").into_bytes()
    }
    fn changed(answer: Vec<u8>) -> Vec<u8> {
        let text = String::from_utf8(answer).unwrap();
        text.replace("\"new\"}", "\"complete\"}")
            .replace("Content-Length: 15", "Content-Length: 20")
            .into_bytes()
    }
    let forged = |end: &'static str, body: &'static str| {
        move |head: &Head| match head.target.ends_with(end) {
            true => Action::Answer(answer(200, "", body)),
            false => Action::Pass,
        }
    };
    let world = World::paired("forged");
    let tour = world.tour(100);
    let fails = |tour: Uuid| {
        let summary = batch(world.phone(), &[tour]);
        assert_eq!(summary.stopped.as_deref(), Some("transfer_interrupted"));
        assert_eq!(
            summary.tours[0].error.as_deref(),
            Some("transfer_interrupted")
        );
        assert_eq!(world.status(tour), (SendStatus::NotSent, true));
    };
    let proxy = &world.proxy;
    proxy.set_rule(forged("compare", r#"{"state":"complete"}"#));
    fails(tour);
    // The first request and three more, each only after Base proved itself.
    let seen = steps(&proxy.seen());
    assert_eq!(seen, ["POST hello", "POST compare"].repeat(4));
    proxy.set_rule(|head| match head.is("POST", "compare") {
        true => Action::Change(changed),
        false => Action::Pass,
    });
    fails(tour);
    proxy.set_rule(forged(
        "finish",
        r#"{"id":"x","state":{"kind":"done","missing":0}}"#,
    ));
    fails(tour);
    let upload = world.upload(tour).unwrap();
    proxy.set_rule(|head| match head.method == "GET" {
        true => Action::Change(unsigned),
        false => Action::Pass,
    });
    fails(tour);
    // Nothing was deleted because of that.
    assert_eq!(world.upload(tour), Some(upload));
    assert!(world.package(tour).exists());
    proxy.set_rule(|_| Action::Pass);
    assert_eq!(world.send(tour).status, SendStatus::Sent);

    // The same for a tour that waits.
    world.base().app.delete_track(tour).unwrap();
    photo(world.phone(), tour, 10);
    assert_eq!(world.send(tour).status, SendStatus::Waiting);
    world.answer(true);
    proxy.set_rule(|head| match head.method == "GET" {
        true => Action::Change(unsigned),
        false => Action::Pass,
    });
    let refreshed = world.phone().refresh_waiting();
    assert_eq!(code_of(refreshed), "transfer_interrupted");
    assert_eq!(world.status(tour), (SendStatus::Waiting, false));
}

#[test]
fn imposter_gets_no_tour_data() {
    let world = World::paired("imposter");
    let tour = world.tour(100);
    let base_id = world.phone().paired_base().unwrap().unwrap().base_id;
    let other = FakeBase::new(|_, _, _| panic!("no more than hello may arrive"));
    // Another Base, and one that says it is the paired one but cannot prove it.
    for id in [other.code.base_id, base_id] {
        world.proxy.seen();
        world.proxy.set_rule(move |_| {
            let reply = serde_json::to_string(&HelloReply {
                base_id: id,
                session_id: Uuid::now_v7(),
                server_nonce: [1; 32],
                proof: [2; 32],
            });
            Action::Answer(answer(200, "", &reply.unwrap()))
        });
        let summary = batch(world.phone(), &[tour]);
        assert_eq!(summary.stopped.as_deref(), Some("transfer_wrong_base"));
        let seen = world.proxy.seen();
        assert_eq!(steps(&seen), ["POST hello"]);
        assert_eq!(world.status(tour), (SendStatus::NotSent, true));
        assert!(world.outbox_is_empty());
    }
}

#[test]
fn redirect_is_not_followed() {
    let world = World::paired("redirect");
    let tour = world.tour(100);
    let other = Proxy::new();
    for end in ["hello", "compare"] {
        let location = format!("{}transfer/v1/{end}", other.url());
        for status in [302, 307, 308] {
            let location = format!("Location: {location}\r\n");
            world
                .proxy
                .set_rule(move |head| match head.is("POST", end) {
                    true => Action::Answer(answer(status, &location, "")),
                    false => Action::Pass,
                });
            let summary = batch(world.phone(), &[tour]);
            let expected = match end {
                "hello" => "transfer_unreachable",
                _ => "transfer_interrupted",
            };
            assert_eq!(summary.stopped.as_deref(), Some(expected));
        }
    }
    assert!(other.seen().is_empty());
    assert_eq!(world.status(tour), (SendStatus::NotSent, true));
}

/// A 401 and a 503 to a full piece reach Trail, which then goes on. Trail
/// talks to the real server here, and through the proxy to see what it sends.
#[test]
fn refused_pieces_arrive() {
    for direct in [true, false] {
        let mut world = World::new(if direct { "refused" } else { "refused-seen" });
        let addr = world.base().server.local_addr();
        let address = if direct {
            format!("http://{addr}/")
        } else {
            world.proxy.url()
        };
        let code = world.code_at(&address);
        world.phone().pair_with_base(&code, "T").unwrap();

        let tour = world.tour(9 * MIB);
        world.proxy.seen();
        let mut ended = 0;
        let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| {
            if p.phase == SendPhase::Uploading && p.done_bytes < p.total_bytes {
                world.receiver().end_sessions();
                ended += 1;
            }
        });
        assert_eq!(summary.tours[0].status, SendStatus::Sent, "{summary:?}");
        assert_eq!(ended, 3);
        let refused = |seen: &[Seen], status| {
            let refused = seen.iter().filter(|s| s.status == status);
            refused
                .map(|s| (s.method.clone(), s.sent))
                .collect::<Vec<_>>()
        };
        let seen = world.proxy.seen();
        if !direct {
            assert_eq!(refused(&seen, 401), vec![("PUT".to_owned(), 0); 3]);
        }

        // Both places are taken until Trail has had time to ask.
        let tour = world.tour(5 * MIB);
        let delays = [50, 1000, 1000].map(Duration::from_millis);
        world.phone().set_transfer_retry_delays(delays.to_vec());
        let mut taken = None;
        let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| {
            if p.phase == SendPhase::Uploading && p.done_bytes == 0 {
                let places = [take_place(addr), take_place(addr)];
                taken = Some(std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(300));
                    drop(places);
                }));
            }
        });
        taken.unwrap().join().unwrap();
        assert_eq!(summary.tours[0].status, SendStatus::Sent, "{summary:?}");
        if !direct {
            let mut refused = refused(&world.proxy.seen(), 503);
            // Then maybe the `hello` before the next attempt, too.
            assert_eq!(refused[0], ("PUT".to_owned(), 0));
            refused.retain(|(method, _)| method == "PUT");
            assert!(refused.iter().all(|(_, sent)| *sent == 0));
        }
        assert!(world.same(tour));
        world.stop_base();
    }
}

/// Takes one of the two places for requests with a body.
fn take_place(addr: SocketAddr) -> TcpStream {
    let mut stream = TcpStream::connect(addr).unwrap();
    let head = format!(
        "POST {HELLO_TARGET} HTTP/1.1\r\nContent-Length: 9\r\nExpect: 100-continue\r\n\r\n"
    );
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = [0; 25];
    stream.read_exact(&mut answer).unwrap();
    assert!(answer.starts_with(b"HTTP/1.1 100 "));
    stream
}

/// What Base can hardly say never counts as success, and the sending ends.
#[test]
fn impossible_answers_end_the_sending() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("impossible");
    let phone = world.phone();
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    let id = Uuid::now_v7();
    let reply = move |state: Value| (200, json!({ "id": id, "state": state }));
    let at = move |offset: u64| reply(json!({ "kind": "receiving", "offset": offset }));
    let done = move || reply(json!({ "kind": "done", "missing": 0 }));
    type Say = Box<dyn FnMut(&str, &str, &[u8]) -> (u16, Value) + Send>;
    let offset = |target: &str| -> u64 {
        let (_, offset) = target.split_once("offset=").unwrap();
        offset.parse().unwrap()
    };
    let cases: Vec<(&str, &str, Say)> = vec![
        (
            "beyond the size",
            "transfer_internal",
            Box::new(move |_, _, _| at(u64::MAX)),
        ),
        (
            "beyond the size after a piece",
            "transfer_internal",
            Box::new(move |m, _, _| at(if m == "PUT" { 1 << 40 } else { 0 })),
        ),
        (
            "never any progress",
            "transfer_interrupted",
            Box::new(move |_, _, _| at(0)),
        ),
        (
            "back and forth",
            "transfer_interrupted",
            Box::new(move |m, target, body| match m {
                "PUT" if offset(target) == 0 => at(body.len() as u64),
                _ => at(0),
            }),
        ),
        (
            "finish does nothing",
            "transfer_interrupted",
            Box::new(move |m, target, body| match m {
                "PUT" => at(offset(target) + body.len() as u64),
                _ if target.ends_with("finish") => at(5 * MIB),
                _ => at(0),
            }),
        ),
        (
            "done at once",
            "transfer_internal",
            Box::new(move |_, _, _| done()),
        ),
        (
            "done after a piece",
            "transfer_internal",
            Box::new(move |m, _, _| if m == "PUT" { done() } else { at(0) }),
        ),
        (
            "another upload",
            "transfer_internal",
            Box::new(move |_, _, _| {
                let state = json!({ "kind": "receiving", "offset": 0 });
                (200, json!({ "id": Uuid::now_v7(), "state": state }))
            }),
        ),
        (
            "receiving again after finish",
            "transfer_interrupted",
            Box::new(move |m, target, body| match m {
                "PUT" => at(offset(target) + body.len() as u64),
                _ if target.ends_with("finish") => reply(json!({ "kind": "importing" })),
                _ => at(0),
            }),
        ),
        (
            "unknown state",
            "transfer_internal",
            Box::new(move |_, _, _| reply(json!({ "kind": "x" }))),
        ),
        (
            "not JSON of the protocol",
            "transfer_internal",
            Box::new(|_, _, _| (200, json!([]))),
        ),
        (
            "odd error",
            "transfer_internal",
            Box::new(|_, _, _| (500, json!({"code": "odd"}))),
        ),
        (
            "409 without a code to the announcement",
            "transfer_interrupted",
            // Everything else is what an honest Base says, so only the
            // status of the first answer can end the sending.
            Box::new(move |m, target, body| match m {
                "POST" if target == UPLOADS => (
                    409,
                    json!({ "id": id, "state": { "kind": "receiving", "offset": 0 } }),
                ),
                "PUT" => at(offset(target) + body.len() as u64),
                _ if target.ends_with("finish") => done(),
                _ => at(0),
            }),
        ),
        (
            "finish always answers 409 with an earlier position",
            "transfer_interrupted",
            Box::new(move |m, target, body| match m {
                "PUT" => at(offset(target) + body.len() as u64),
                _ if target.ends_with("finish") => (
                    409,
                    json!({ "id": id, "state": { "kind": "receiving", "offset": 1 } }),
                ),
                _ => at(0),
            }),
        ),
        (
            "always forgotten",
            "transfer_interrupted",
            Box::new(move |m, target, _| match target == UPLOADS && m == "POST" {
                true => at(0),
                false => (404, json!({"code": "not_found"})),
            }),
        ),
    ];
    for (name, expected, mut say) in cases {
        let tour = world.tour(5 * MIB);
        fake.set(
            move |method, target, body| match target.ends_with("compare") {
                true => (200, json!({"state": "new"})),
                false => say(method, target, body),
            },
        );
        let summary = send(phone, &[tour], false, &SendControl::new(), &mut |_| {});
        let sent = &summary.tours[0];
        assert_eq!(sent.error.as_deref(), Some(expected), "{name}");
        assert_eq!(sent.status, SendStatus::NotSent, "{name}");
        assert!(fake.seen().len() < 40, "{name}");
        // It can be sent all the same, with whatever is left over.
        phone.delete_track(tour).unwrap();
    }
}

/// Base lost what it had confirmed: Trail goes on from there.
#[test]
fn position_may_move_back() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("back");
    let phone = world.phone();
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    let tour = world.tour(9 * MIB);
    let id = Uuid::now_v7();
    let mut lost = false;
    let mut got: Vec<u8> = Vec::new();
    let mut announced = Value::Null;
    fake.set(move |method, target, body| {
        let reply = |state: Value| (200, json!({ "id": id, "state": state }));
        let at = |offset| reply(json!({ "kind": "receiving", "offset": offset }));
        match method {
            "POST" if target.ends_with("compare") => (200, json!({"state": "new"})),
            "POST" if target == UPLOADS => {
                announced = serde_json::from_slice(body).unwrap();
                at(0)
            }
            "PUT" => {
                assert!(target.ends_with(&format!("?offset={}", got.len())));
                got.extend_from_slice(body);
                if got.len() as u64 >= 8 * MIB && !lost {
                    lost = true;
                    got.truncate(4 * MIB as usize);
                }
                at(got.len())
            }
            _ => {
                let hash = core_app::wire::to_hex(&core_app::wire::sha256(&got));
                assert_eq!(announced["sha256"], hash);
                assert_eq!(announced["size"], got.len());
                reply(json!({ "kind": "done", "missing": 0 }))
            }
        }
    });
    assert_eq!(single(phone, tour).status, SendStatus::Sent);
}

// --- addresses and errors -----------------------------------------------------

#[test]
fn new_address_is_taken_from_map_source() {
    let world = World::paired("address");
    let phone = world.phone();
    let tours = [world.tour(10), world.tour(10)];
    let address = || phone.paired_base().unwrap().unwrap().address;
    let old = address();
    // Base is at a new address, and at the old one another device.
    let new = Proxy::new();
    new.connect_to(Some(world.base().server.local_addr()));
    world
        .proxy
        .set_rule(|_| Action::Answer(answer(200, "", "Hello!")));
    for source in ["", "/maps", "ftp://127.0.0.1/"] {
        phone.set_catalog_source(source).unwrap();
        let summary = batch(phone, &tours[..1]);
        assert_eq!(summary.stopped.as_deref(), Some("transfer_wrong_base"));
    }
    // The more useful of two errors is told.
    let source = format!("{}some/catalog.json?x=http://127.0.0.1/", new.url());
    phone.set_catalog_source(&source).unwrap();
    for (first, second, code) in [
        (401, 426, "transfer_not_paired"),
        (426, 403, "transfer_not_paired"),
        (200, 426, "transfer_version"),
        (418, 200, "transfer_wrong_base"),
        (418, 418, "transfer_unreachable"),
    ] {
        let says = |status| move |_: &Head| Action::Answer(answer(status, "", "{}"));
        world.proxy.set_rule(says(first));
        new.set_rule(says(second));
        let summary = batch(phone, &tours[..1]);
        assert_eq!(summary.stopped.as_deref(), Some(code));
        assert_eq!(address(), old);
    }

    new.set_rule(|_| Action::Pass);
    new.seen();
    assert_eq!(single(phone, tours[0]).status, SendStatus::Sent);
    assert_eq!(address(), new.url());
    world.proxy.seen();
    // From now on that is where Trail goes first, whatever the maps say.
    phone.set_catalog_source("").unwrap();
    assert_eq!(single(phone, tours[1]).status, SendStatus::Sent);
    assert!(world.proxy.seen().is_empty());
}

#[test]
fn address_may_have_a_path() {
    for (name, prefix) in [("bare", ""), ("path", "/some/path")] {
        for slash in ["", "/"] {
            let world = World::new(&format!("{name}-{}", slash.len()));
            world.proxy.set_prefix(prefix);
            let url = world.proxy.url();
            let address = format!("{}{prefix}{slash}", url.trim_end_matches('/'));
            let code = world.code_at(&address);
            let paired = world.phone().pair_with_base(&code, "T").unwrap();
            assert_eq!(paired.address, address);
            assert_eq!(world.send(world.tour(10)).status, SendStatus::Sent);
        }
    }
}

#[test]
fn pairing_errors_have_their_own_code() {
    let world = World::new("pairing");
    let phone = world.phone();
    let pair = |code: &str| code_of(phone.pair_with_base(code, "T"));
    assert_eq!(pair("http://127.0.0.1/"), "transfer_pair_code");

    // Nobody listens there any more.
    let gone = Proxy::new().url();
    assert_eq!(pair(&world.code_at(&gone)), "transfer_unreachable");
    let code = world.code();
    for (status, body, expected) in [
        (401, "{}", "transfer_pair_expired"),
        (403, "{}", "transfer_pair_expired"),
        (404, "", "transfer_pair_expired"),
        (405, "", "transfer_pair_expired"),
        (403, r#"{"code":"pair_expired"}"#, "transfer_pair_expired"),
        (403, r#"{"code":"pair_used"}"#, "transfer_pair_used"),
        (426, r#"{"code":"transfer_version"}"#, "transfer_version"),
        (400, r#"{"code":"bad_request"}"#, "transfer_internal"),
        (500, r#"{"code":"internal"}"#, "transfer_internal"),
        (200, "{}", "transfer_wrong_base"),
        (503, "", "transfer_interrupted"),
    ] {
        world
            .proxy
            .set_rule(move |_| Action::Answer(answer(status, "", body)));
        assert_eq!(pair(&code), expected, "{status} {body}");
        assert_eq!(phone.paired_base().unwrap(), None);
    }

    // Only a signed answer to `pair` counts.
    world.proxy.set_rule(|head| match head.is("POST", "pair") {
        true => Action::Answer(answer(200, "", "{}")),
        false => Action::Pass,
    });
    assert_eq!(pair(&code), "transfer_interrupted");
    assert_eq!(phone.paired_base().unwrap(), None);
    world.proxy.set_rule(|_| Action::Pass);
    world.receiver().close_pairing();
    assert_eq!(pair(&code), "transfer_pair_expired");

    // Another installation uses the code first.
    let code = world.code();
    let other = open(&world.dir.join("other"));
    other.pair_with_base(&code, "Other").unwrap();
    assert_eq!(pair(&code), "transfer_pair_used");
    assert_eq!(phone.paired_base().unwrap(), None);
}

#[test]
fn pairing_can_be_repeated_after_a_restart() {
    let mut world = World::new("repeat");
    let code = world.code();
    world.proxy.set_rule(|head| match head.is("POST", "pair") {
        true => Action::Lose,
        false => Action::Pass,
    });
    let paired = world.phone().pair_with_base(&code, "T");
    assert_eq!(code_of(paired), "transfer_interrupted");
    assert_eq!(world.phone().paired_base().unwrap(), None);
    assert_eq!(world.receiver().devices().unwrap().len(), 1);

    world.restart_phone();
    world.proxy.set_rule(|_| Action::Pass);
    world.phone().pair_with_base(&code, "T").unwrap();
    assert_eq!(world.receiver().devices().unwrap().len(), 1);

    // Doing so once more keeps what is under way.
    let tour = world.tour(5 * MIB);
    world.send_until(tour, MIB);
    world.phone().pair_with_base(&code, "T").unwrap();
    world.proxy.seen();
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert!((sent_bytes(&world.proxy.seen()) as u64) < 2 * MIB);
}

#[test]
fn outage_is_interrupted_or_unreachable() {
    let mut world = World::paired("outage");
    let tours = [world.tour(5 * MIB), world.tour(10)];
    // While nothing has answered yet, it is not tried again.
    world.proxy.set_rule(|_| Action::Lose);
    let summary = batch(world.phone(), &tours);
    assert_eq!(summary.stopped.as_deref(), Some("transfer_unreachable"));
    assert_eq!(summary.tours.len(), 1);
    assert_eq!(world.proxy.seen().len(), 1);

    world.proxy.set_rule(|head| match head.method == "PUT" {
        true => Action::Lose,
        false => Action::Pass,
    });
    let summary = batch(world.phone(), &tours);
    assert_eq!(summary.stopped.as_deref(), Some("transfer_interrupted"));
    assert_eq!(summary.tours.len(), 1);
    let pieces = world
        .proxy
        .seen()
        .iter()
        .filter(|s| s.method == "PUT")
        .count();
    assert_eq!(pieces, 4);

    // Base ends in the middle and is back soon, at first without sessions.
    world.proxy.set_rule(|_| Action::Pass);
    let running = std::cell::RefCell::new(world.base.take());
    let proxy = &world.proxy;
    let phone = world.phone.as_ref().unwrap();
    let delays = [1, 1000, 1000].map(Duration::from_millis);
    phone.set_transfer_retry_delays(delays.to_vec());
    let restarted = std::cell::Cell::new(false);
    let summary = send(phone, &tours, true, &SendControl::new(), &mut |p| {
        if p.phase == SendPhase::Uploading && !restarted.replace(true) {
            let base = running.borrow_mut().take().unwrap();
            let Base {
                server,
                receiver,
                app,
            } = base;
            server.stop();
            let server = ShareServer::start_with_transfer(
                "127.0.0.1:0".parse().unwrap(),
                Arc::clone(&app) as Arc<dyn ShareContent>,
                Arc::clone(&receiver),
                ShareOptions::default(),
            );
            let server = server.unwrap();
            proxy.connect_to(Some(server.local_addr()));
            *running.borrow_mut() = Some(Base {
                server,
                receiver,
                app,
            });
        }
    });
    assert_eq!(summary.stopped, None);
    assert!(summary.tours.iter().all(|t| t.status == SendStatus::Sent));
    world.base = running.into_inner();
    assert!(world.same(tours[0]) && world.same(tours[1]));
}

// --- status -------------------------------------------------------------------

#[test]
fn status_table() {
    use SendStatus::{DeletedInBase, Incomplete, NotSent, Sent, Updates, Waiting};
    let world = World::paired("table");
    let phone = world.phone();
    let base_id = phone.paired_base().unwrap().unwrap().base_id;
    let tour = world.tour(10);
    let before = phone.tour_marks(tour).unwrap();
    photo(phone, tour, 10);
    let now = phone.tour_marks(tour).unwrap();
    let json = |marks: &TourMarks| serde_json::to_string(marks).unwrap();
    let mut storage = world.phone_storage();

    // Stored status; whether a newer state waits; what is shown without and
    // with news, and whether it counts for the batch.
    let table = [
        ("not_sent", false, (NotSent, true), (NotSent, true)),
        ("sent", false, (Sent, false), (Updates, true)),
        ("incomplete", false, (Incomplete, false), (Updates, true)),
        ("not_sent", true, (Waiting, false), (Waiting, true)),
        ("sent", true, (Waiting, false), (Waiting, true)),
        ("incomplete", true, (Waiting, false), (Waiting, true)),
        ("deleted_in_base", true, (Waiting, false), (Waiting, true)),
        (
            "deleted_in_base",
            false,
            (DeletedInBase, false),
            (DeletedInBase, false),
        ),
    ];
    for (status, waits, without, with) in table {
        for (marks, expected) in [(&now, without), (&before, with)] {
            let device = Uuid::now_v7();
            let pending = json!({ "id": Uuid::now_v7(), "device_id": device, "marks": marks });
            // While something waits, only its marks count.
            let done = if waits { &before } else { marks };
            let row = SentRow {
                base_id,
                tour_id: tour,
                status: status.into(),
                missing: 2,
                done_json: (status != "not_sent").then(|| json(done)),
                pending_json: waits.then(|| pending.to_string()),
                upload_json: None,
                updated_at: 1,
            };
            storage.save_transfer_sent(&row).unwrap();
            assert_eq!(world.status(tour), expected, "{status} {waits}");
            let missing = if expected.0 == Incomplete { 2 } else { 0 };
            assert_eq!(transfer(phone, tour).missing, missing);
        }
    }
    // Neither a running nor an interrupted recording is listed or sent.
    phone.start_recording(Activity::Hike).unwrap();
    phone.handle_fix(fix(0));
    let recording = phone.recording_status().track_id.unwrap();
    assert_eq!(phone.tour_transfers().unwrap().len(), 1);
    let summary = batch(phone, &[recording]);
    assert_eq!(summary.tours[0].error.as_deref(), Some("recording_active"));
    assert_eq!(summary.stopped, None);
    let mut world = world;
    world.restart_phone();
    assert!(world.phone().interrupted_recording().unwrap().is_some());
    assert_eq!(world.phone().tour_transfers().unwrap().len(), 1);
    let summary = batch(world.phone(), &[recording]);
    assert_eq!(summary.tours[0].error.as_deref(), Some("recording_active"));
}

fn fix(i: i64) -> Fix {
    Fix {
        time_ms: 1_800_000_000_000 + i * 10_000,
        lat: 47.0 + i as f64 * 0.001,
        lon: 11.0,
        ele: None,
        h_accuracy_m: None,
        speed_mps: None,
        course_deg: None,
    }
}

#[test]
fn incomplete_then_news() {
    let world = World::paired("incomplete");
    let phone = world.phone();
    let tour = world.tour(10);
    let lost = photo(phone, tour, 10);
    let file = phone.media_path(lost).unwrap();
    let bytes = std::fs::read(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    let sent = world.send(tour);
    assert_eq!((sent.status, sent.missing), (SendStatus::Incomplete, 1));
    assert_eq!(world.status(tour), (SendStatus::Incomplete, false));
    // In a batch nothing happens without news.
    world.proxy.seen();
    let summary = batch(phone, &[tour]);
    assert_eq!(summary.tours[0].status, SendStatus::Incomplete);
    assert!(world.proxy.seen().is_empty());

    photo(phone, tour, 20);
    assert_eq!(world.status(tour), (SendStatus::Updates, true));
    let summary = batch(phone, &[tour]);
    assert_eq!(summary.tours[0].status, SendStatus::Incomplete);
    assert_eq!(summary.tours[0].missing, 1);
    // On its own it can be sent again at any time.
    std::fs::write(&file, bytes).unwrap();
    let sent = world.send(tour);
    assert_eq!((sent.status, sent.missing), (SendStatus::Sent, 0));
    assert!(world.same(tour));
}

#[test]
fn waiting_then_answered() {
    let world = World::paired("waiting");
    let phone = world.phone();
    let refresh = || phone.refresh_waiting().unwrap();
    for yes in [true, false] {
        // The changed track.
        let tour = world.tour(10);
        assert_eq!(world.send(tour).status, SendStatus::Sent);
        change_track(phone, tour, Activity::Bike);
        assert_eq!(world.status(tour), (SendStatus::Updates, true));
        assert_eq!(world.send(tour).status, SendStatus::Waiting);
        assert!(world.outbox_is_empty());
        assert_eq!(world.upload(tour), None);
        assert_eq!(world.status(tour), (SendStatus::Waiting, false));
        assert!(!refresh());
        world.answer(yes);
        assert_eq!(world.status(tour), (SendStatus::Waiting, false));
        assert!(refresh());
        // Either answer completes this state.
        assert_eq!(world.status(tour), (SendStatus::Sent, false));
        assert_eq!(world.same(tour), yes);
        assert!(!refresh());

        // The deleted tour.
        world.base().app.delete_track(tour).unwrap();
        assert_eq!(world.send(tour).status, SendStatus::Waiting);
        world.answer(yes);
        // Sending takes the answer, too.
        let expected = if yes {
            (SendStatus::Sent, false)
        } else {
            (SendStatus::DeletedInBase, false)
        };
        assert!(refresh());
        assert_eq!(world.status(tour), expected);
    }

    // A newer package takes the place of one that waits.
    let tour = world.tour(10);
    world.send(tour);
    change_track(phone, tour, Activity::Bike);
    assert_eq!(world.send(tour).status, SendStatus::Waiting);
    let first = world.question().upload_id;
    change_track(phone, tour, Activity::Mtb);
    assert_eq!(world.status(tour), (SendStatus::Waiting, true));
    let summary = batch(phone, &[tour]);
    assert_eq!(summary.tours[0].status, SendStatus::Waiting);
    assert_eq!(world.status(tour), (SendStatus::Waiting, false));
    assert_ne!(world.question().upload_id, first);

    // So does one from another device. What counts then is what was before.
    let other = open(&world.dir.join("other"));
    other.pair_with_base(&world.code(), "Other").unwrap();
    let zip = world.dir.join("tour.zip");
    phone.export_tour(tour, &zip, 60).unwrap();
    other.import_tour(&zip, ImportMode::Default).unwrap();
    change_track(&other, tour, Activity::SkiTour);
    assert_eq!(single(&other, tour).status, SendStatus::Waiting);
    assert!(refresh());
    assert_eq!(world.status(tour), (SendStatus::Updates, true));
    // And it can be sent again.
    assert_eq!(world.send(tour).status, SendStatus::Waiting);
    world.answer(true);
    // Sending settles what waits before it compares.
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert!(world.same(tour));
}

/// A newer upload whose result Trail has not seen yet ended the question, and
/// now waits itself. Asking for results must not lose that.
#[test]
fn newer_question_is_not_lost() {
    let world = World::paired("newer-question");
    let phone = world.phone();
    let tour = world.tour(10);
    world.send(tour);
    change_track(phone, tour, Activity::Bike);
    assert_eq!(world.send(tour).status, SendStatus::Waiting);
    change_track(phone, tour, Activity::Mtb);
    let control = SendControl::new();
    let (entered, release) = world.hold_import();
    world.send_with(&[tour], false, &control, &mut |p| {
        if p.phase == SendPhase::Importing {
            control.pause();
        }
    });
    entered.recv_timeout(LONG).unwrap();
    assert!(!phone.refresh_waiting().unwrap());
    assert!(world.package(tour).exists());
    drop(release);
    world.idle();
    assert_eq!(world.status(tour), (SendStatus::Waiting, true));
    assert!(phone.refresh_waiting().unwrap());
    assert_eq!(world.status(tour), (SendStatus::Waiting, false));
    assert!(world.upload(tour).is_none() && world.outbox_is_empty());
    world.answer(false);
    assert!(phone.refresh_waiting().unwrap());
    assert_eq!(world.status(tour), (SendStatus::Sent, false));
}

#[test]
fn failed_and_superseded_can_be_sent_again() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("again");
    let phone = world.phone();
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    let answers = |end: Value| {
        let id = Uuid::now_v7();
        fake.set(move |method, target, body| {
            let reply = |state: &Value| (200, json!({ "id": id, "state": state }));
            match method {
                "POST" if target.ends_with("compare") => (200, json!({"state": "updates"})),
                "POST" if target == UPLOADS => reply(&json!({"kind": "receiving", "offset": 0})),
                "PUT" => reply(&json!({"kind": "receiving", "offset": body.len()})),
                "POST" => reply(&json!({"kind": "importing"})),
                _ => reply(&end),
            }
        });
    };
    let tour = world.tour(10);
    for (end, error) in [
        (
            json!({"kind": "failed", "code": "transfer_rejected"}),
            Some("transfer_rejected"),
        ),
        (
            json!({"kind": "failed", "code": "transfer_base_full"}),
            Some("transfer_base_full"),
        ),
        (
            json!({"kind": "failed", "code": "odd"}),
            Some("transfer_internal"),
        ),
        (json!({"kind": "superseded"}), None),
    ] {
        answers(end);
        let summary = batch(phone, &[tour]);
        assert_eq!(summary.tours[0].error.as_deref(), error);
        let stops = error == Some("transfer_base_full");
        assert_eq!(summary.stopped.as_deref(), error.filter(|_| stops));
        assert_eq!(world.status(tour), (SendStatus::NotSent, true));
        assert!(world.upload(tour).is_none() && world.outbox_is_empty());
    }
    // What is said of a stored upload that failed is not repeated once the
    // tour changed.
    let importing = json!({"kind": "importing"});
    answers(importing);
    let control = SendControl::new();
    world.send_with(&[tour], false, &control, &mut |p| {
        if p.phase == SendPhase::Importing {
            control.pause();
        }
    });
    phone.rename_track(tour, "Anders").unwrap();
    let first = world.upload(tour).unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let second = Uuid::now_v7();
    fake.set(move |method, target, body| {
        let reply = |state: Value| (200, json!({ "id": second, "state": state }));
        let failed = json!({"kind": "failed", "code": "transfer_rejected"});
        match method {
            "GET" if target.ends_with(&first) => (200, json!({"id": first, "state": failed})),
            "POST" if target.ends_with("compare") => (200, json!({"state": "new"})),
            "POST" if target == UPLOADS => reply(json!({"kind": "receiving", "offset": 0})),
            "PUT" => reply(json!({"kind": "receiving", "offset": body.len()})),
            _ => reply(json!({"kind": "done", "missing": 0})),
        }
    });
    assert_eq!(single(phone, tour).status, SendStatus::Sent);

    // A Base that says it has nothing of a tour after all.
    fake.set(|_, target, _| match target.ends_with("compare") {
        true => (200, json!({"state": "new"})),
        false => (507, json!({"code": "base_full"})),
    });
    let summary = send(phone, &[tour], false, &SendControl::new(), &mut |_| {});
    assert_eq!(summary.stopped.as_deref(), Some("transfer_base_full"));
    assert_eq!(world.status(tour), (SendStatus::NotSent, true));
}

// --- batches ------------------------------------------------------------------

#[test]
fn batch_skips_deleted_single_asks() {
    let world = World::paired("deleted");
    let phone = world.phone();
    let tours = [world.tour(10), world.tour(10)];
    assert_eq!(world.send(tours[0]).status, SendStatus::Sent);
    world.base().app.delete_track(tours[0]).unwrap();
    photo(phone, tours[0], 10);
    world.proxy.seen();
    let summary = batch(phone, &tours);
    let statuses: Vec<SendStatus> = summary.tours.iter().map(|t| t.status).collect();
    assert_eq!(statuses, [SendStatus::DeletedInBase, SendStatus::Sent]);
    assert_eq!(summary.stopped, None);
    let seen = steps(&world.proxy.seen());
    assert_eq!(seen.iter().filter(|s| *s == "POST uploads").count(), 1);
    assert_eq!(world.status(tours[0]), (SendStatus::DeletedInBase, false));
    assert!(world.receiver().questions().unwrap().is_empty());
    // From now on a batch does not even ask.
    world.proxy.seen();
    batch(phone, &tours);
    assert!(world.proxy.seen().is_empty());

    // Nor does it go on with what was sent on its own.
    world.send_until(tours[0], 1);
    let summary = batch(phone, &tours[..1]);
    assert_eq!(summary.tours[0].status, SendStatus::DeletedInBase);
    assert!(world.receiver().questions().unwrap().is_empty());

    assert_eq!(world.send(tours[0]).status, SendStatus::Waiting);
    world.answer(false);
    assert!(phone.refresh_waiting().unwrap());
    assert_eq!(world.status(tours[0]), (SendStatus::DeletedInBase, false));
    assert_eq!(world.send(tours[0]).status, SendStatus::Waiting);
    world.answer(true);
    assert!(phone.refresh_waiting().unwrap());
    assert_eq!(world.status(tours[0]), (SendStatus::Sent, false));
}

#[test]
fn batch_goes_on_or_stops() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("batch");
    let phone = world.phone();
    let mut code = fake.code.clone();
    let door = world.proxy.url();
    code.address = door;
    let fake_at = fake.code.address.trim_start_matches("http://");
    let fake_at: SocketAddr = fake_at.trim_end_matches('/').parse().unwrap();
    world.proxy.connect_to(Some(fake_at));
    phone.pair_with_base(&code.to_url(), "T").unwrap();

    // Says `first` of the first upload and takes the others.
    let says = |first: (u16, Value)| {
        let mut first = Some(first);
        fake.set(move |method, target, body| {
            let id = Uuid::from_u128(7);
            let reply = |state: Value| (200, json!({ "id": id, "state": state }));
            match method {
                "POST" if target.ends_with("compare") => (200, json!({"state": "new"})),
                "POST" if target == UPLOADS => reply(json!({"kind": "receiving", "offset": 0})),
                "PUT" => reply(json!({"kind": "receiving", "offset": body.len()})),
                _ => match first.take() {
                    Some((200, state)) => reply(state),
                    Some(error) => error,
                    None => reply(json!({"kind": "done", "missing": 0})),
                },
            }
        });
    };
    let run = || {
        let tours = [world.tour(10), world.tour(10)];
        (tours, batch(phone, &tours))
    };
    let goes_on = |summary: SendSummary, code: &str| {
        assert_eq!(summary.stopped, None, "{code}");
        assert_eq!(summary.tours.len(), 2);
        assert_eq!(summary.tours[0].error.as_deref(), Some(code));
        assert_eq!(summary.tours[0].status, SendStatus::NotSent);
        assert_eq!(summary.tours[1].status, SendStatus::Sent, "{code}");
    };
    let stops = |summary: SendSummary, code: &str| {
        assert_eq!(summary.stopped.as_deref(), Some(code));
        assert_eq!(summary.tours.len(), 1, "{code}");
        assert_eq!(summary.tours[0].error.as_deref(), Some(code));
        assert_eq!(summary.tours[0].status, SendStatus::NotSent);
    };

    let failed = |code: &str| (200, json!({"kind": "failed", "code": code}));
    says(failed("transfer_rejected"));
    goes_on(run().1, "transfer_rejected");
    says((400, json!({"code": "bad_request"})));
    goes_on(run().1, "transfer_rejected");
    says(failed("transfer_base_full"));
    stops(run().1, "transfer_base_full");
    says((507, json!({"code": "base_full"})));
    stops(run().1, "transfer_base_full");

    // A package that cannot be written, or not for want of space.
    says((200, json!({"kind": "done", "missing": 0})));
    let tours = [world.tour(10), world.tour(10)];
    let part = phone.outbox_dir().join(format!("{}.zip.part", tours[0]));
    std::fs::create_dir(&part).unwrap();
    goes_on(batch(phone, &tours), "export_failed");
    if cfg!(target_os = "linux") {
        let tours = [world.tour(10), world.tour(10)];
        let part = phone.outbox_dir().join(format!("{}.zip.part", tours[0]));
        full_disk(&part);
        stops(batch(phone, &tours), "export_no_space");
        assert!(part.symlink_metadata().is_err());
    }

    let only =
        |status, body: &'static str| move |_: &Head| Action::Answer(answer(status, "", body));
    for (status, code) in [
        (418, "transfer_unreachable"),
        (401, "transfer_not_paired"),
        (200, "transfer_wrong_base"),
        (426, "transfer_version"),
        (503, "transfer_interrupted"),
    ] {
        world.proxy.set_rule(only(status, "{}"));
        stops(run().1, code);
    }
    world.proxy.set_rule(|head| match head.is("POST", "hello") {
        true => Action::Pass,
        false => Action::Lose,
    });
    stops(run().1, "transfer_interrupted");
}

#[cfg(unix)]
fn full_disk(path: &Path) {
    std::os::unix::fs::symlink("/dev/full", path).unwrap();
}

#[cfg(not(unix))]
fn full_disk(_: &Path) {}

// --- stopping -----------------------------------------------------------------

#[test]
fn cancel_deletes_upload_and_package() {
    let mut world = World::paired("cancel");
    let tours = [world.tour(5 * MIB), world.tour(10)];
    // `cancel` also counts after `pause`.
    for pause in [false, true] {
        let control = SendControl::new();
        let summary = world.send_with(&tours, true, &control, &mut |p| {
            if p.phase == SendPhase::Uploading && p.done_bytes > 0 {
                assert_eq!(world.uploads_in_base(), 1);
                if pause {
                    control.pause();
                }
                control.cancel();
                control.pause();
            }
        });
        assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
        assert_eq!(summary.tours.len(), 1);
        assert_eq!(summary.tours[0].error, None);
        assert_eq!(world.uploads_in_base(), 0);
        assert!(world.upload(tours[0]).is_none() && world.outbox_is_empty());
        assert_eq!(world.status(tours[0]), (SendStatus::NotSent, true));
    }

    // While Base has begun it but Trail does not know its id yet.
    let control = Arc::new(SendControl::new());
    let cancel = Arc::clone(&control);
    let mut first = true;
    world.proxy.seen();
    world.proxy.set_rule(move |head| {
        if head.target == UPLOADS && std::mem::take(&mut first) {
            let cancel = Arc::clone(&cancel);
            return Action::Withhold(Box::new(move || cancel.cancel()));
        }
        Action::Pass
    });
    let summary = world.send_with(&tours, true, &control, &mut |_| {});
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    let seen = world.proxy.seen();
    assert_eq!(seen[2].status, 200, "Base began it");
    assert_eq!(world.uploads_in_base(), 0);
    assert!(world.upload(tours[0]).is_none() && world.outbox_is_empty());

    // Base cannot be reached any more, or does not answer.
    world.proxy.set_rule(|_| Action::Pass);
    for hang in [false, true] {
        let control = SendControl::new();
        let started = std::cell::Cell::new(None);
        let summary = world.send_with(&tours, true, &control, &mut |p| {
            if p.phase == SendPhase::Uploading && p.done_bytes > 0 {
                let (reached, _) = mpsc::channel();
                world.proxy.set_rule(move |_| match hang {
                    true => Action::Hang(reached.clone()),
                    false => Action::Lose,
                });
                started.set(Some(Instant::now()));
                control.cancel();
            }
        });
        let took = started.get().unwrap().elapsed();
        assert!(took < Duration::from_millis(1500), "{took:?}");
        assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
        assert!(world.upload(tours[0]).is_none() && world.outbox_is_empty());
        world.proxy.set_rule(|_| Action::Pass);
    }
    // What is left there does no harm.
    assert_eq!(world.send(tours[0]).status, SendStatus::Sent);
    world.stop_base();
}

#[test]
fn cancel_during_import_reports_result() {
    let world = World::paired("cancel-import");
    let tours = [world.tour(10), world.tour(10)];
    let control = SendControl::new();
    let (entered, release) = world.hold_import();
    let mut release = Some(release);
    let mut polls = 0;
    let summary = world.send_with(&tours[..1], true, &control, &mut |p| {
        if p.phase == SendPhase::Importing {
            polls += 1;
            control.cancel();
            if polls == 1 {
                entered.recv_timeout(LONG).unwrap();
                drop(release.take());
            }
        }
    });
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    assert!(world.same(tours[0]) && world.outbox_is_empty());

    // The answer to `finish` did not arrive, so Trail has to ask. The next
    // tour is not sent any more.
    let tours = [world.tour(10), world.tour(10)];
    let control = Arc::new(SendControl::new());
    let cancel = Arc::clone(&control);
    let finished = AtomicBool::new(false);
    world.proxy.set_rule(move |head| {
        if head.is("POST", "finish") && !finished.swap(true, Ordering::SeqCst) {
            let cancel = Arc::clone(&cancel);
            return Action::Withhold(Box::new(move || cancel.cancel()));
        }
        Action::Pass
    });
    world.proxy.seen();
    let (entered, release) = world.hold_import();
    let mut release = Some(release);
    let summary = world.send_with(&tours, true, &control, &mut |p| {
        if p.phase == SendPhase::Importing && release.is_some() {
            entered.recv_timeout(LONG).unwrap();
            drop(release.take());
        }
    });
    let seen = world.proxy.seen();
    let refused: Vec<&Seen> = seen.iter().filter(|s| s.method == "DELETE").collect();
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].status, 409);
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    assert_eq!(world.status(tours[1]), (SendStatus::NotSent, true));

    // Pausing ends the waiting at once, also after `cancel`.
    let tour = world.tour(10);
    let control = SendControl::new();
    let (_entered, release) = world.hold_import();
    world.phone().set_transfer_poll_interval(LONG);
    let summary = std::thread::scope(|scope| {
        let (told, importing) = mpsc::channel();
        let sending = scope.spawn(|| {
            let told = told;
            world.send_with(&[tour], true, &control, &mut |p| {
                if p.phase == SendPhase::Importing {
                    control.cancel();
                    told.send(()).unwrap();
                }
            })
        });
        importing.recv_timeout(LONG).unwrap();
        let started = Instant::now();
        control.pause();
        let summary = sending.join().unwrap();
        assert!(started.elapsed() < Duration::from_secs(1));
        summary
    });
    assert_eq!(summary.stopped.as_deref(), Some("paused"));
    assert!(world.package(tour).exists());
    drop(release);
    world.idle();
    assert_eq!(world.send(tour).status, SendStatus::Sent);
}

#[test]
fn pause_returns_quickly() {
    let world = World::paired("pause");
    let tour = world.tour(9 * MIB);
    let hangs = |hold: fn(&Head) -> bool| {
        let (reached, hanging) = mpsc::channel();
        world.proxy.set_rule(move |head| match hold(head) {
            true => Action::Hang(reached.clone()),
            false => Action::Pass,
        });
        hanging
    };
    let pauses = |wait: &dyn Fn()| {
        let control = SendControl::new();
        std::thread::scope(|scope| {
            let sending = scope.spawn(|| world.send_with(&[tour], false, &control, &mut |_| {}));
            wait();
            let started = Instant::now();
            control.pause();
            let summary = sending.join().unwrap();
            assert!(started.elapsed() < Duration::from_secs(1));
            assert_eq!(summary.stopped.as_deref(), Some("paused"));
        });
    };
    for hold in [
        (|head| head.is("POST", "hello")) as fn(&Head) -> bool,
        |head| head.is("POST", "compare"),
        |head| head.target == UPLOADS,
        |head| head.method == "PUT",
    ] {
        let hanging = hangs(hold);
        pauses(&|| hanging.recv_timeout(LONG).unwrap());
    }
    // It is kept, and the next time goes on with it.
    assert!(world.package(tour).exists() && world.upload(tour).is_some());

    // While it waits to try again.
    world
        .phone()
        .set_transfer_retry_delays(vec![LONG, LONG, LONG]);
    let (tried, trying) = mpsc::channel();
    world.proxy.set_rule(move |head| {
        if head.method == "PUT" {
            tried.send(()).unwrap();
            return Action::Answer(answer(503, "", ""));
        }
        Action::Pass
    });
    pauses(&|| trying.recv_timeout(LONG).unwrap());

    world.proxy.set_rule(|_| Action::Pass);
    world.proxy.seen();
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    let seen = steps(&world.proxy.seen());
    assert!(!seen.contains(&"POST uploads".to_owned()));
}

#[test]
fn second_send_is_busy() {
    let world = World::paired("busy");
    let phone = world.phone();
    let tour = world.tour(10);
    let code = world.code();
    // Another instance in the same process does not disturb it either.
    let check = |phone: &App| {
        let tours = [TourToSend {
            track_id: tour,
            utc_offset_min: 60,
        }];
        let second = phone.send_tours(&tours, false, &SendControl::new(), &mut |_| {});
        assert_eq!(code_of(second), "transfer_busy");
        assert_eq!(code_of(phone.unpair_base()), "transfer_busy");
        assert_eq!(code_of(phone.pair_with_base(&code, "T")), "transfer_busy");
    };
    let mut checked = Vec::new();
    let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| {
        if checked.last() != Some(&p.phase) {
            checked.push(p.phase);
            check(phone);
            // Nor does it clean up now. This could be a new package.
            let new = phone.outbox_dir().join(format!("{}.zip", Uuid::now_v7()));
            std::fs::write(&new, "x").unwrap();
            check(&open(&world.dir.join("phone")));
            assert!(new.exists());
            std::fs::remove_file(new).unwrap();
            if p.phase == SendPhase::Uploading {
                assert!(world.package(tour).exists());
            }
        }
    });
    assert_eq!(checked.len(), 4);
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    phone.unpair_base().unwrap();
}

#[test]
fn recording_goes_on_while_sending() {
    let world = World::paired("recording");
    let phone = world.phone();
    let tour = world.tour(5 * MIB);
    phone.start_recording(Activity::Hike).unwrap();
    let recording = phone.recording_status().track_id.unwrap();
    // A fix during each request, from another thread, and in each phase.
    let (reached, hanging) = mpsc::channel();
    let (go_on, wait) = mpsc::channel::<()>();
    world.proxy.set_rule(move |_| {
        reached.send(()).unwrap();
        wait.recv_timeout(LONG).unwrap();
        Action::Pass
    });
    let count = std::thread::scope(|scope| {
        let fixes = scope.spawn(move || {
            let mut count = 0;
            while hanging.recv().is_ok() {
                phone.handle_fix(fix(count));
                let status = phone.recording_status();
                assert_eq!(status.phase, RecordingPhase::Recording);
                count += 1;
                let _ = go_on.send(());
            }
            count
        });
        assert_eq!(world.send(tour).status, SendStatus::Sent);
        world.proxy.set_rule(|_| Action::Pass);
        fixes.join().unwrap()
    });
    assert!(count >= 5);
    phone.stop_recording().unwrap();
    let points = phone.track_detail(recording).unwrap().line;
    assert_eq!(points.iter().map(Vec::len).sum::<usize>(), count as usize);
}

// --- what is deleted or not paired any more -----------------------------------

#[test]
fn deleted_tour_leaves_no_package() {
    let mut world = World::paired("gone");
    let gone = |world: &World, tour: Uuid| {
        assert_eq!(world.row(tour), None);
        assert!(world.outbox_is_empty());
    };
    // An interrupted upload.
    let tour = world.tour(5 * MIB);
    let other = world.tour(10);
    world.send_until(tour, 1);
    assert!(world.package(tour).exists());
    world.phone().delete_track(tour).unwrap();
    gone(&world, tour);
    world.restart_phone();
    let summary = batch(world.phone(), &[tour, other]);
    assert_eq!(summary.stopped, None);
    assert_eq!(summary.tours.len(), 1);
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    gone(&world, tour);

    // An open question.
    let tour = world.tour(10);
    world.send(tour);
    change_track(world.phone(), tour, Activity::Bike);
    assert_eq!(world.send(tour).status, SendStatus::Waiting);
    world.phone().delete_track(tour).unwrap();
    gone(&world, tour);
    world.proxy.seen();
    assert!(!world.phone().refresh_waiting().unwrap());
    assert!(world.proxy.seen().is_empty());
    world.answer(true);

    // While it is being sent, at each step. The next tour is sent all the same.
    for (phase, bytes) in [
        (SendPhase::Comparing, 0),
        (SendPhase::Packing, 0),
        (SendPhase::Uploading, 0),
        (SendPhase::Uploading, MIB),
        (SendPhase::Uploading, 5 * MIB),
        (SendPhase::Importing, 0),
    ] {
        let tours = [world.tour(5 * MIB), world.tour(10)];
        let summary = world.send_with(&tours, true, &SendControl::new(), &mut |p| {
            if p.track_id == tours[0] && p.phase == phase && p.done_bytes >= bytes {
                // Only the first time.
                let _ = world.phone().delete_track(tours[0]);
                assert_eq!(world.row(tours[0]), None);
            }
        });
        assert_eq!(summary.stopped, None);
        let sent: Vec<Uuid> = summary.tours.iter().map(|t| t.track_id).collect();
        assert_eq!(sent, [tours[1]], "{phase:?} {bytes}");
        gone(&world, tours[0]);
    }
    // While the request is on its way.
    for step in ["compare", "uploads", "piece", "finish"] {
        let tour = world.tour(10);
        let phone = open(&world.dir.join("phone"));
        world.proxy.set_rule(move |head| {
            let piece = step == "piece" && head.method == "PUT";
            if piece || head.target.ends_with(step) {
                let _ = phone.delete_track(tour);
            }
            Action::Pass
        });
        let summary = batch(world.phone(), &[tour]);
        assert_eq!((summary.tours.len(), summary.stopped), (0, None));
        gone(&world, tour);
        // Nor is it left half sent in Base.
        world.idle();
        let incoming = std::fs::read_dir(world.dir.join("base/incoming")).unwrap();
        assert_eq!(incoming.count(), 0, "{step}");
    }
}

#[test]
fn unpair_and_pair_same_base_keeps_status() {
    let world = World::paired("again-paired");
    let phone = world.phone();
    let (sent, waiting, half) = (world.tour(10), world.tour(10), world.tour(5 * MIB));
    world.send(sent);
    world.send(waiting);
    change_track(phone, waiting, Activity::Bike);
    assert_eq!(world.send(waiting).status, SendStatus::Waiting);
    let statuses = || [sent, waiting, half].map(|tour| world.status(tour));
    let before = statuses();
    let expected = [
        (SendStatus::Sent, false),
        (SendStatus::Waiting, false),
        (SendStatus::NotSent, true),
    ];
    assert_eq!(before, expected);

    for unpair in [true, false] {
        world.send_until(half, 1);
        assert!(world.package(half).exists());
        if unpair {
            phone.unpair_base().unwrap();
            assert_eq!(phone.paired_base().unwrap(), None);
            assert!(phone.tour_transfers().unwrap().is_empty());
            assert!(!phone.refresh_waiting().unwrap());
            assert!(world.outbox_is_empty());
        } else {
            // A new pairing that fails changes nothing.
            let code = world.code();
            world.receiver().close_pairing();
            assert!(phone.pair_with_base(&code, "T").is_err());
            assert!(world.package(half).exists());
            assert!(world.upload(half).is_some());
        }
        world.pair();
        assert_eq!(statuses(), before);
        assert!(world.upload(half).is_none() && world.outbox_is_empty());
        // Base still asks, although it does not tell the new device about it.
        assert!(!phone.refresh_waiting().unwrap());
        assert_eq!(statuses(), before);
        world.question();
    }

    // Another Base knows nothing of them, and what is known of the first stays.
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    assert!(statuses().iter().all(|s| *s == (SendStatus::NotSent, true)));
    world.pair();
    assert_eq!(statuses(), before);
    assert_eq!(world.send(half).status, SendStatus::Sent);
}

#[test]
fn removed_device_keeps_local_pairing() {
    let world = World::paired("removed");
    let phone = world.phone();
    let tour = world.tour(5 * MIB);
    world.send_until(tour, 1);
    let pairing = phone.paired_base().unwrap();
    let upload = world.upload(tour);
    // Without any other device the share does not even know the protocol.
    for other in [true, false] {
        for device in world.receiver().devices().unwrap() {
            world.receiver().remove_device(device.id).unwrap();
        }
        if other {
            let other = open(&world.dir.join("other"));
            other.pair_with_base(&world.code(), "Other").unwrap();
        }
        let summary = batch(phone, &[tour]);
        assert_eq!(summary.stopped.as_deref(), Some("transfer_not_paired"));
        assert_eq!(phone.paired_base().unwrap(), pairing);
        assert_eq!(world.upload(tour), upload);
        assert!(upload.is_some() && world.package(tour).exists());
        assert_eq!(world.status(tour), (SendStatus::NotSent, true));
    }

    // In the middle of it.
    world.pair();
    let summary = world.send_with(&[tour], true, &SendControl::new(), &mut |p| {
        if p.phase == SendPhase::Uploading {
            for device in world.receiver().devices().unwrap() {
                world.receiver().remove_device(device.id).unwrap();
            }
        }
    });
    assert_eq!(summary.stopped.as_deref(), Some("transfer_not_paired"));
    assert!(phone.paired_base().unwrap().is_some());
}

#[test]
fn refresh_without_waiting_makes_no_request() {
    let mut world = World::new("refresh");
    assert!(!world.phone().refresh_waiting().unwrap());
    world.pair();
    let tour = world.tour(10);
    world.send(tour);
    world.send_until(world.tour(10), 1);
    world.proxy.seen();
    assert!(!world.phone().refresh_waiting().unwrap());
    assert!(world.proxy.seen().is_empty());

    change_track(world.phone(), tour, Activity::Bike);
    assert_eq!(world.send(tour).status, SendStatus::Waiting);
    world.stop_base();
    let refreshed = world.phone().refresh_waiting();
    assert_eq!(code_of(refreshed), "transfer_unreachable");
    assert_eq!(world.status(tour), (SendStatus::Waiting, false));

    // Base does not know of it any more: what was before counts again.
    world.start_base();
    let id = world.question().upload_id;
    let mut storage = Storage::open(&world.dir.join("base/app.sqlite")).unwrap();
    storage.delete_transfer_upload(id).unwrap();
    assert!(world.phone().refresh_waiting().unwrap());
    assert_eq!(world.status(tour), (SendStatus::Updates, true));
}

#[test]
fn open_deletes_only_packages_without_entry() {
    let mut world = World::paired("clean");
    let tour = world.tour(5 * MIB);
    world.send_until(tour, 1);
    let outbox = world.phone().outbox_dir();
    assert_eq!(outbox, world.dir.join("phone/outbox"));
    let id = Uuid::now_v7();
    // Its own id: on a case-insensitive disk (macOS) it would be the same file as `{id}.zip`.
    let upper = Uuid::now_v7();
    let stays = [
        format!("{tour}.zip"),
        "notes.zip".to_owned(),
        format!("{id}.txt"),
        format!("{}.zip", upper.to_string().to_uppercase()),
        format!("{id}.zip.part.part"),
    ];
    let goes = [format!("{id}.zip"), format!("{tour}.zip.part")];
    for name in stays[1..].iter().chain(&goes) {
        std::fs::write(outbox.join(name), "x").unwrap();
    }
    let folder = outbox.join(format!("{}.zip", Uuid::now_v7()));
    std::fs::create_dir(&folder).unwrap();
    let outside = world.dir.join("phone").join(format!("{id}.zip"));
    std::fs::write(&outside, "x").unwrap();
    world.restart_phone();
    for name in &stays {
        assert!(outbox.join(name).exists(), "{name}");
    }
    for name in &goes {
        assert!(!outbox.join(name).exists(), "{name}");
    }
    assert!(folder.is_dir() && outside.exists());
    assert_eq!(world.send(tour).status, SendStatus::Sent);
}

/// A package never has half of a change: it is written again once.
#[test]
fn tour_that_changes_while_packing() {
    let world = World::paired("packing");
    let phone = world.phone();
    let tour = world.tour(20 * MIB);
    let done = AtomicBool::new(false);
    let summary = std::thread::scope(|scope| {
        let (renamed, first) = mpsc::channel();
        let done = &done;
        scope.spawn(move || {
            let mut count = 0;
            while !done.load(Ordering::SeqCst) {
                phone.rename_track(tour, &format!("T{count}")).unwrap();
                count += 1;
                let _ = renamed.send(());
            }
        });
        first.recv_timeout(LONG).unwrap();
        let summary = batch(phone, &[tour]);
        done.store(true, Ordering::SeqCst);
        summary
    });
    assert_eq!(summary.stopped.as_deref(), Some("transfer_interrupted"));
    assert!(world.outbox_is_empty());
    let seen = steps(&world.proxy.seen());
    assert_eq!(seen, ["POST hello", "POST compare"]);
    assert_eq!(world.send(tour).status, SendStatus::Sent);
}

/// `cancel` after the sending was paused and ended.
#[test]
fn cancel_deletes_an_earlier_upload() {
    let world = World::paired("cancel-earlier");
    let tours = [world.tour(5 * MIB), world.tour(5 * MIB)];
    world.send_until(tours[0], MIB);
    assert_eq!(world.uploads_in_base(), 1);
    let control = SendControl::new();
    control.cancel();
    let summary = world.send_with(&tours, true, &control, &mut |_| {});
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(summary.tours.len(), 1);
    assert_eq!(world.uploads_in_base(), 0);
    assert!(world.upload(tours[0]).is_none() && world.outbox_is_empty());
}

/// Base has older data again, or none: what it confirmed counts no more, even
/// if the tour cannot be sent again at once.
#[test]
fn sent_is_taken_back_if_base_lost_it() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("lost-tour");
    let phone = world.phone();
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    for lost in ["new", "updates"] {
        let tour = world.tour(10);
        fake.set(|_, _, _| (200, json!({"state": "complete"})));
        assert_eq!(single(phone, tour).status, SendStatus::Sent);
        fake.set(move |_, target, _| match target.ends_with("compare") {
            true => (200, json!({ "state": lost })),
            false => (507, json!({"code": "base_full"})),
        });
        let summary = send(phone, &[tour], false, &SendControl::new(), &mut |_| {});
        assert_eq!(summary.stopped.as_deref(), Some("transfer_base_full"));
        assert_eq!(world.status(tour), (SendStatus::NotSent, true), "{lost}");
    }
}

/// The import of the newer upload ended the question, but is not done: until
/// then, the tour still waits.
#[test]
fn question_ended_by_a_running_import_still_waits() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("running-import");
    let phone = world.phone();
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    let tour = world.tour(10);
    let marks = phone.tour_marks(tour).unwrap();
    let (older, newer) = (Uuid::now_v7(), Uuid::now_v7());
    let upload = json!({
        "id": newer, "size": 1, "sha256": "00".repeat(32),
        "marks": marks, "stamp": "00".repeat(32),
    });
    let pending = json!({ "id": older, "device_id": fake.code.device_id, "marks": marks });
    let row = SentRow {
        base_id: fake.code.base_id,
        tour_id: tour,
        status: "not_sent".into(),
        missing: 0,
        done_json: None,
        pending_json: Some(pending.to_string()),
        upload_json: Some(upload.to_string()),
        updated_at: 1,
    };
    world.phone_storage().save_transfer_sent(&row).unwrap();
    let says = |state: Value| {
        fake.set(move |_, target, _| {
            let newest = target.ends_with(&newer.to_string());
            let (id, state) = match newest {
                true => (newer, state.clone()),
                false => (older, json!({"kind": "superseded"})),
            };
            (200, json!({ "id": id, "state": state }))
        });
    };
    says(json!({"kind": "importing"}));
    assert!(!phone.refresh_waiting().unwrap());
    assert_eq!(world.status(tour), (SendStatus::Waiting, false));
    says(json!({"kind": "done", "missing": 0}));
    assert!(phone.refresh_waiting().unwrap());
    assert_eq!(world.status(tour), (SendStatus::Sent, false));
}

/// The upload of a deleted tour says nothing about one with the same id.
#[test]
fn tour_that_comes_back_is_sent_anew() {
    let world = World::paired("back-again");
    let phone = world.phone();
    let tour = world.tour(5 * MIB);
    let zip = world.dir.join("tour.zip");
    phone.export_tour(tour, &zip, 60).unwrap();
    let mut back = false;
    let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| {
        if p.phase == SendPhase::Uploading && p.done_bytes == 0 && !back {
            back = true;
            phone.delete_track(tour).unwrap();
            phone.import_tour(&zip, ImportMode::Recreate).unwrap();
        }
    });
    assert_eq!(summary.tours[0].error, None);
    assert_eq!(world.status(tour), (SendStatus::Sent, false));
    assert!(world.same(tour) && world.outbox_is_empty());
}

/// `cancel` also counts if the request that it would have ended fails first.
#[test]
fn cancel_counts_although_the_request_failed() {
    let fake = FakeBase::new(|_, _, _| (200, json!({})));
    let world = World::new("cancel-failed");
    let phone = world.phone();
    phone.pair_with_base(&fake.code.to_url(), "T").unwrap();
    let tour = world.tour(10);
    let control = Arc::new(SendControl::new());
    let cancel = Arc::clone(&control);
    let id = Uuid::now_v7();
    fake.set(move |method, target, _| match method {
        "POST" if target.ends_with("compare") => (200, json!({"state": "new"})),
        "POST" => {
            let state = json!({"kind": "receiving", "offset": 0});
            (200, json!({ "id": id, "state": state }))
        }
        "PUT" => {
            cancel.cancel();
            (500, json!({"code": "internal"}))
        }
        _ => (200, json!({})),
    });
    fake.seen();
    let summary = world.send_with(&[tour], false, &control, &mut |_| {});
    assert_eq!(summary.stopped.as_deref(), Some("cancelled"));
    assert_eq!(summary.tours[0].error, None);
    let seen = fake.seen();
    assert!(seen.last().unwrap().starts_with("DELETE "), "{seen:?}");
    assert!(world.upload(tour).is_none() && world.outbox_is_empty());
}

// --- another device at the address of Base ------------------------------------

/// What happens to the first request that another device gets.
type First = fn() -> Action;

/// What another device says to everything, also to `hello`.
fn impostor() -> Vec<u8> {
    answer(200, "", r#"{"hello":"from another device"}"#)
}

/// Whether `hello` is all that arrived after the first request.
fn only_hello_after_first(seen: &[Seen]) -> bool {
    let steps = steps(seen);
    steps.len() > 1
        && steps[0] != "POST hello"
        && steps[1..].iter().all(|step| step == "POST hello")
}

/// Sends a tour whose `step` another device answers with `first`, like
/// everything after it. Returns what that device saw.
fn taken_over(
    world: &World,
    tour: Uuid,
    step: &'static str,
    first: First,
    expected: &str,
) -> Vec<Seen> {
    let begun = Arc::new(Mutex::new(None));
    let at = Arc::clone(&begun);
    let mut count = 0;
    world.proxy.seen();
    world.proxy.set_rule(move |head| {
        count += 1;
        let mut at = at.lock().unwrap();
        if at.is_some() {
            return Action::Take(impostor());
        }
        let name = match head.method.as_str() {
            "PUT" => "piece",
            _ => head.target.rsplit('/').next().unwrap(),
        };
        if name != step {
            return Action::Pass;
        }
        *at = Some(count - 1);
        first()
    });
    let summary = batch(world.phone(), &[tour]);
    world.proxy.set_rule(|_| Action::Pass);
    assert_eq!(summary.stopped.as_deref(), Some(expected), "{step}");
    assert_eq!(world.status(tour), (SendStatus::NotSent, true));
    let begun = begun.lock().unwrap().unwrap();
    world.proxy.seen().split_off(begun)
}

#[test]
fn takeover_after_a_broken_connection_gets_no_more() {
    let world = World::paired("takeover-broken");
    let tour = world.tour(5 * MIB);
    let seen = taken_over(
        &world,
        tour,
        "piece",
        || Action::Answer(Vec::new()),
        "transfer_interrupted",
    );
    assert!(only_hello_after_first(&seen), "{:?}", steps(&seen));
    assert_eq!(seen.len(), 1 + 3);
    assert_eq!(sent_bytes(&seen), 0);
    // Nothing was lost.
    assert!(world.upload(tour).is_some() && world.package(tour).exists());
    assert_eq!(world.send(tour).status, SendStatus::Sent);
}

#[test]
fn takeover_that_answers_a_piece_gets_only_this_one() {
    let world = World::paired("takeover-piece");
    let tour = world.tour(9 * MIB);
    let cases: [(First, &str, usize); 4] = [
        (|| Action::Take(impostor()), "transfer_interrupted", 3),
        (
            || Action::Take(answer(503, "", "")),
            "transfer_interrupted",
            3,
        ),
        // Renewed at once, and no more than that.
        (
            || Action::Take(answer(401, "", "")),
            "transfer_wrong_base",
            1,
        ),
        (
            || Action::Take(answer(409, "", "")),
            "transfer_wrong_base",
            1,
        ),
    ];
    for (first, expected, hellos) in cases {
        let seen = taken_over(&world, tour, "piece", first, expected);
        assert!(only_hello_after_first(&seen), "{:?}", steps(&seen));
        assert_eq!(seen.len(), 1 + hellos);
        assert_eq!(sent_bytes(&seen), 4 << 20);
    }
    assert_eq!(world.send(tour).status, SendStatus::Sent);
}

#[test]
fn takeover_of_compare_or_announcement_gets_only_this_one() {
    let world = World::paired("takeover-small");
    for step in ["compare", "uploads"] {
        let cases: [First; 3] = [
            || Action::Answer(Vec::new()),
            || Action::Take(impostor()),
            || Action::Take(answer(503, "", "")),
        ];
        for first in cases {
            let tour = world.tour(10);
            let seen = taken_over(&world, tour, step, first, "transfer_interrupted");
            assert!(only_hello_after_first(&seen), "{:?}", steps(&seen));
            assert_eq!(seen.len(), 1 + 3);
            assert_eq!(world.send(tour).status, SendStatus::Sent);
        }
    }
}

/// Another device, or nobody, only for a moment: it is sent all the same.
#[test]
fn short_takeover_or_outage_is_survived() {
    let world = World::paired("short");
    let cases: [First; 4] = [
        || Action::Take(impostor()),
        || Action::Answer(Vec::new()),
        || Action::Take(answer(500, "", "")),
        || Action::Take(answer(503, "", "")),
    ];
    for other in cases {
        let tour = world.tour(5 * MIB);
        let mut left = 0;
        let mut begun = false;
        world.proxy.seen();
        world.proxy.set_rule(move |head| {
            if head.method == "PUT" && !begun {
                begun = true;
                left = 3;
            }
            if left == 0 {
                return Action::Pass;
            }
            left -= 1;
            other()
        });
        assert_eq!(world.send(tour).status, SendStatus::Sent);
        let seen = steps(&world.proxy.seen());
        let piece = seen.iter().position(|s| s == "PUT uploads/*").unwrap();
        let after = ["POST hello", "POST hello", "POST hello", "PUT uploads/*"];
        assert_eq!(seen[piece + 1..piece + 5], after);
        assert!(world.same(tour));
    }
}

/// A proof does not last: after a gap, like while packing, Base has to prove
/// itself again.
#[test]
fn base_is_proved_again_after_a_gap() {
    let world = World::paired("gap");
    let tour = world.tour(10);
    world.phone().set_transfer_proof_age(Duration::ZERO);
    let mut count = 0;
    let summary = world.send_with(&[tour], true, &SendControl::new(), &mut |p| {
        if p.phase == SendPhase::Packing {
            world.proxy.set_rule(|_| Action::Take(impostor()));
            count = world.proxy.seen().len();
        }
    });
    assert_eq!(count, 2);
    assert_eq!(summary.stopped.as_deref(), Some("transfer_interrupted"));
    assert_eq!(steps(&world.proxy.seen()), ["POST hello"; 4]);

    world.proxy.set_rule(|_| Action::Pass);
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    let seen = steps(&world.proxy.seen());
    for pair in seen.chunks(2) {
        assert!(pair[0] == "POST hello" && pair[1] != "POST hello");
    }
}

// --- asking for answers meanwhile ---------------------------------------------

impl World {
    /// A tour that waits for an answer to a changed track.
    fn waiting_tour(&self) -> Uuid {
        let tour = self.tour(10);
        assert_eq!(self.send(tour).status, SendStatus::Sent);
        change_track(self.phone(), tour, Activity::Bike);
        assert_eq!(self.send(tour).status, SendStatus::Waiting);
        tour
    }
}

#[test]
fn refreshing_does_not_disturb_sending() {
    let world = World::paired("refresh-send");
    let waiting = world.waiting_tour();
    let tour = world.tour(5 * MIB);
    let other = open(&world.dir.join("phone"));
    // Holds up the first two pieces, also if the second one is the first
    // again.
    let (reached, held) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let released = Arc::new(Mutex::new(released));
    let mut left = 2;
    world.proxy.seen();
    world.proxy.set_rule(move |head| {
        if head.method != "PUT" || left == 0 {
            return Action::Pass;
        }
        left -= 1;
        let (reached, released) = (reached.clone(), Arc::clone(&released));
        Action::During(Box::new(move || {
            reached.send(()).unwrap();
            let _ = released.lock().unwrap().recv_timeout(LONG);
        }))
    });
    let summary = std::thread::scope(|scope| {
        let sending = scope.spawn(|| batch(world.phone(), &[tour]));
        let mut asked = Vec::new();
        for _ in 0..2 {
            held.recv_timeout(LONG).unwrap();
            for app in [world.phone(), &other, world.phone(), &other] {
                asked.push(app.refresh_waiting());
            }
            release.send(()).unwrap();
        }
        (sending.join().unwrap(), asked)
    });
    let (summary, asked) = summary;
    assert_eq!(summary.stopped, None, "{summary:?}");
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    assert!(asked.into_iter().all(|changed| !changed.unwrap()));
    let seen = world.proxy.seen();
    assert_eq!(steps(&seen)[0], "POST hello");
    assert_eq!(
        seen.iter()
            .filter(|s| s.method == "POST" && s.target == HELLO_TARGET)
            .count(),
        1
    );

    // It is only put off.
    world.answer(true);
    assert_eq!(world.status(waiting), (SendStatus::Waiting, false));
    assert!(other.refresh_waiting().unwrap());
    assert_eq!(world.status(waiting), (SendStatus::Sent, false));
}

/// Whatever needs the turn neither waits for a refresh nor is refused because
/// of it, and the refresh makes no more requests.
#[test]
fn refresh_gives_way() {
    for what in ["send", "pair", "unpair"] {
        // Its `hello`, its first question, and the wait before another attempt.
        for step in ["hello", "ask", "retry"] {
            let world = World::paired(&format!("way-{what}-{step}"));
            let waiting = world.waiting_tour();
            let tour = world.tour(10);
            let code = world.code();
            let other = Arc::new(open(&world.dir.join("phone")));
            other.set_transfer_retry_delays(vec![LONG; 3]);
            let (reached, held) = mpsc::channel();
            let mut first = true;
            world.proxy.seen();
            world.proxy.set_rule(move |head| {
                let hello = head.target == HELLO_TARGET;
                if !first || hello != (step == "hello") {
                    return Action::Pass;
                }
                first = false;
                if step == "retry" {
                    reached.send(()).unwrap();
                    return Action::Answer(answer(503, "", ""));
                }
                Action::Hang(reached.clone())
            });
            let (refreshed, result) = mpsc::channel();
            let refreshing = Arc::clone(&other);
            std::thread::spawn(move || refreshed.send(refreshing.refresh_waiting()));
            held.recv_timeout(LONG).unwrap();
            let before = world.proxy.seen().len();
            assert_eq!(before, if step == "hello" { 1 } else { 2 });

            let started = Instant::now();
            match what {
                "send" => assert_eq!(world.send(tour).status, SendStatus::Sent),
                "pair" => drop(world.phone().pair_with_base(&code, "T").unwrap()),
                _ => world.phone().unpair_base().unwrap(),
            }
            assert!(started.elapsed() < Duration::from_secs(10));
            // Asking while another refresh runs would have to wait for it.
            let result = result.recv_timeout(Duration::from_secs(10)).unwrap();
            assert!(!result.unwrap());
            let hellos = steps(&world.proxy.seen())
                .iter()
                .filter(|step| *step == "POST hello")
                .count();
            assert_eq!(hellos, usize::from(what != "unpair"));
            if what == "send" {
                assert_eq!(world.status(waiting), (SendStatus::Waiting, false));
                world.answer(true);
                assert!(other.refresh_waiting().unwrap());
            }
        }
    }
}

// --- questions from before a new pairing --------------------------------------

impl World {
    /// Pairs again as a new device, and removes the old one.
    fn pair_again(&self) {
        let old = self.receiver().devices().unwrap();
        self.pair();
        for device in old {
            self.receiver().remove_device(device.id).unwrap();
        }
        assert_eq!(self.receiver().devices().unwrap().len(), 1);
    }

    fn done_marks(&self, tour: Uuid) -> TourMarks {
        let done = self.row(tour).unwrap().done_json.unwrap();
        serde_json::from_str(&done).unwrap()
    }
}

#[test]
fn question_from_before_pairing_again_stays_until_settled() {
    for yes in [true, false] {
        let world = World::paired(&format!("earlier-changed-{yes}"));
        let phone = world.phone();
        let tour = world.waiting_tour();
        let asked = phone.tour_marks(tour).unwrap();
        world.pair_again();
        for _ in 0..2 {
            assert!(!phone.refresh_waiting().unwrap());
            assert_eq!(world.status(tour), (SendStatus::Waiting, false));
        }
        world.question();
        // What the tour got since then was not part of the question.
        photo(phone, tour, 10);
        assert_eq!(world.status(tour), (SendStatus::Waiting, true));
        assert!(!phone.refresh_waiting().unwrap());
        world.answer(yes);
        assert!(phone.refresh_waiting().unwrap());
        assert_eq!(world.status(tour), (SendStatus::Updates, true));
        assert_eq!(world.done_marks(tour), asked);
        assert_eq!(world.send(tour).status, SendStatus::Sent);
    }
    // Without anything new it is just sent.
    for yes in [true, false] {
        let world = World::paired(&format!("earlier-same-{yes}"));
        let tour = world.waiting_tour();
        world.pair_again();
        world.answer(yes);
        assert!(world.phone().refresh_waiting().unwrap());
        assert_eq!(world.status(tour), (SendStatus::Sent, false));
        assert!(!world.phone().refresh_waiting().unwrap());
    }
}

#[test]
fn deleted_tour_asked_before_pairing_again() {
    for yes in [true, false] {
        let world = World::paired(&format!("earlier-deleted-{yes}"));
        let phone = world.phone();
        let tour = world.tour(10);
        world.send(tour);
        world.base().app.delete_track(tour).unwrap();
        assert_eq!(world.send(tour).status, SendStatus::Waiting);
        world.pair_again();
        assert!(!phone.refresh_waiting().unwrap());
        assert_eq!(world.status(tour), (SendStatus::Waiting, false));

        world.answer(yes);
        if yes {
            assert!(phone.refresh_waiting().unwrap());
            assert_eq!(world.status(tour), (SendStatus::Sent, false));
            continue;
        }
        // Base says the same as before the answer.
        assert!(!phone.refresh_waiting().unwrap());
        photo(phone, tour, 10);
        world.proxy.seen();
        let summary = batch(phone, &[tour]);
        assert_eq!(summary.tours[0].status, SendStatus::Waiting);
        assert_eq!(summary.stopped, None);
        assert!(!steps(&world.proxy.seen()).contains(&"POST uploads".to_owned()));
        assert_eq!(world.status(tour), (SendStatus::Waiting, true));
        // On its own, it is asked anew, and that answer counts.
        assert_eq!(world.send(tour).status, SendStatus::Waiting);
        world.answer(false);
        assert!(phone.refresh_waiting().unwrap());
        assert_eq!(world.status(tour), (SendStatus::DeletedInBase, false));
    }
}

#[test]
fn sending_settles_a_question_from_before_pairing_again() {
    // A changed track: it is asked anew, and only that counts from then on.
    for in_batch in [false, true] {
        let world = World::paired(&format!("earlier-send-{in_batch}"));
        let phone = world.phone();
        let tour = world.waiting_tour();
        let first = world.question().upload_id;
        world.pair_again();
        if in_batch {
            // There is nothing new yet.
            let summary = batch(phone, &[tour]);
            assert_eq!(summary.tours[0].status, SendStatus::Waiting);
            assert_eq!(world.question().upload_id, first);
            change_track(phone, tour, Activity::Mtb);
            let summary = batch(phone, &[tour]);
            assert_eq!(summary.tours[0].status, SendStatus::Waiting);
        } else {
            assert_eq!(world.send(tour).status, SendStatus::Waiting);
        }
        assert_ne!(world.question().upload_id, first);
        world.answer(false);
        assert!(phone.refresh_waiting().unwrap());
        assert_eq!(world.status(tour), (SendStatus::Sent, false));
    }

    // A deleted tour: asked anew on its own, left alone by a batch.
    for in_batch in [false, true] {
        let world = World::paired(&format!("earlier-send-deleted-{in_batch}"));
        let phone = world.phone();
        let tour = world.tour(10);
        world.send(tour);
        world.base().app.delete_track(tour).unwrap();
        assert_eq!(world.send(tour).status, SendStatus::Waiting);
        let first = world.question().upload_id;
        photo(phone, tour, 10);
        world.pair_again();
        if in_batch {
            let summary = batch(phone, &[tour]);
            assert_eq!(summary.tours[0].status, SendStatus::Waiting);
            assert_eq!(world.question().upload_id, first);
            assert_eq!(world.status(tour), (SendStatus::Waiting, true));
        }
        assert_eq!(world.send(tour).status, SendStatus::Waiting);
        assert_ne!(world.question().upload_id, first);
        world.answer(true);
        assert!(phone.refresh_waiting().unwrap());
        assert_eq!(world.status(tour), (SendStatus::Sent, false));
    }
}

/// Base has what the tour is now, though not what it asked about. That
/// settles only a question that can never be asked for again.
#[test]
fn complete_settles_only_a_question_from_before() {
    for again in [false, true] {
        let world = World::paired(&format!("complete-{again}"));
        let phone = world.phone();
        let tour = world.waiting_tour();
        if again {
            world.pair_again();
        }
        change_track(phone, tour, Activity::Hike);
        assert_eq!(world.status(tour), (SendStatus::Waiting, true));
        world.proxy.seen();
        let sent = world.send(tour);
        assert!(!steps(&world.proxy.seen()).contains(&"POST uploads".to_owned()));
        world.question();
        match again {
            true => assert_eq!(sent.status, SendStatus::Sent),
            false => assert_eq!(sent.status, SendStatus::Waiting),
        }
    }
}

/// Base ends the sessions, and after the new one, another device is there for
/// a moment: that does not end the sending either.
#[test]
fn short_takeover_after_a_new_session_is_survived() {
    let world = World::paired("short-renewed");
    let tour = world.tour(5 * MIB);
    let mut pieces = 0;
    let mut left = 0;
    world.proxy.set_rule(move |head| {
        if left > 0 {
            left -= 1;
            return Action::Take(impostor());
        }
        if head.method != "PUT" {
            return Action::Pass;
        }
        pieces += 1;
        match pieces {
            1 => Action::Take(answer(401, "", "")),
            2 => {
                left = 1;
                Action::Answer(Vec::new())
            }
            _ => Action::Pass,
        }
    });
    assert_eq!(world.send(tour).status, SendStatus::Sent);
    assert!(world.same(tour));
}

// --- a refused `hello` ----------------------------------------------------------

/// How a `hello` can be refused, with the error if that does not end while it
/// is tried again.
fn refusals(base_id: Uuid) -> Vec<(&'static str, Vec<u8>, &'static str)> {
    let wrong_proof = |base_id| {
        let reply = HelloReply {
            base_id,
            session_id: Uuid::now_v7(),
            server_nonce: [1; 32],
            proof: [2; 32],
        };
        answer(200, "", &serde_json::to_string(&reply).unwrap())
    };
    let coded = |status, code: &str| answer(status, "", &json!({ "code": code }).to_string());
    vec![
        ("401", answer(401, "", "{}"), "transfer_not_paired"),
        ("404", answer(404, "", ""), "transfer_not_paired"),
        ("405", answer(405, "", ""), "transfer_not_paired"),
        ("403", answer(403, "", "{}"), "transfer_interrupted"),
        ("403 used", coded(403, "pair_used"), "transfer_pair_used"),
        (
            "403 expired",
            coded(403, "pair_expired"),
            "transfer_pair_expired",
        ),
        (
            "426",
            coded(426, "transfer_version"),
            "transfer_interrupted",
        ),
        ("400", coded(400, "bad_request"), "transfer_interrupted"),
        ("500", coded(500, "internal"), "transfer_interrupted"),
        ("503", answer(503, "", ""), "transfer_interrupted"),
        ("wrong proof", wrong_proof(base_id), "transfer_interrupted"),
        (
            "another Base",
            wrong_proof(Uuid::now_v7()),
            "transfer_interrupted",
        ),
    ]
}

/// What Trail gets for its requests, beginning with the first piece: each of
/// `first`, then `then` from now on, if there is one.
fn from_first_piece(world: &World, first: Vec<Vec<u8>>, then: Option<Vec<u8>>) {
    let mut begun = false;
    let mut first = first.into_iter();
    world.proxy.seen();
    world.proxy.set_rule(move |head| {
        begun |= head.method == "PUT";
        if !begun {
            return Action::Pass;
        }
        match first.next().or_else(|| then.clone()) {
            Some(bytes) => Action::Answer(bytes),
            None => Action::Pass,
        }
    });
}

/// How sending the tour ended, and the requests after the first piece.
fn outcome(world: &World, tour: Uuid) -> (String, Vec<String>) {
    let summary = batch(world.phone(), &[tour]);
    world.proxy.set_rule(|_| Action::Pass);
    let mut seen = steps(&world.proxy.seen());
    let piece = seen.iter().position(|step| step == "PUT uploads/*");
    let after = seen.split_off(piece.map_or(0, |piece| piece + 1));
    let ended = match (&summary.stopped, summary.tours[0].status) {
        (Some(code), SendStatus::NotSent) => code.clone(),
        (None, SendStatus::Sent) => "sent".to_owned(),
        other => format!("{other:?}"),
    };
    (ended, after)
}

/// One row of a table, for all that are wrong.
fn row(wrong: &mut Vec<String>, name: &str, found: (String, usize), expected: (&str, usize)) {
    if (found.0.as_str(), found.1) != expected {
        wrong.push(format!("{name}: {found:?} instead of {expected:?}"));
    }
}

#[test]
fn refused_hello_is_tried_again() {
    let world = World::paired("refused-hello");
    let base_id = world.phone().paired_base().unwrap().unwrap().base_id;
    let mut wrong = Vec::new();
    for (name, refusal, error) in refusals(base_id) {
        for broken in [true, false] {
            let first = if broken { Vec::new() } else { refusal.clone() };
            // What a refused session always ended with stays as it is.
            let renewed = !broken && error == "transfer_not_paired";
            let start = if broken { "broken" } else { "piece" };

            let tour = world.tour(10);
            from_first_piece(&world, vec![first.clone()], Some(refusal.clone()));
            let (ended, after) = outcome(&world, tour);
            assert!(after.iter().all(|step| step == "POST hello"));
            let expected = (error, if renewed { 1 } else { 3 });
            let name_of = |what: &str| format!("{name}, {start}, {what}");
            row(
                &mut wrong,
                &name_of("permanent"),
                (ended, after.len()),
                expected,
            );
            assert_eq!(world.send(tour).status, SendStatus::Sent);

            let tour = world.tour(10);
            from_first_piece(&world, vec![first, refusal.clone()], None);
            let (ended, after) = outcome(&world, tour);
            let hellos = after.iter().take_while(|step| *step == "POST hello");
            let expected = if renewed { (error, 1) } else { ("sent", 2) };
            row(
                &mut wrong,
                &name_of("brief"),
                (ended, hellos.count()),
                expected,
            );
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Also if the `hello` is only needed because the last proof is too old.
#[test]
fn refused_hello_after_a_gap_is_tried_again() {
    let world = World::paired("refused-gap");
    let base_id = world.phone().paired_base().unwrap().unwrap().base_id;
    world.phone().set_transfer_proof_age(Duration::ZERO);
    let mut wrong = Vec::new();
    for (name, refusal, error) in refusals(base_id) {
        for brief in [true, false] {
            let tour = world.tour(10);
            let mut seen = 0;
            let summary = world.send_with(&[tour], true, &SendControl::new(), &mut |p| {
                if p.phase == SendPhase::Packing {
                    let refusal = refusal.clone();
                    let mut left = if brief { 1 } else { usize::MAX };
                    world.proxy.seen();
                    world.proxy.set_rule(move |_| {
                        if left == 0 {
                            return Action::Pass;
                        }
                        left -= 1;
                        Action::Answer(refusal.clone())
                    });
                }
                if p.phase == SendPhase::Uploading && seen == 0 {
                    seen = world.proxy.seen().len();
                }
            });
            world.proxy.set_rule(|_| Action::Pass);
            let ended = summary.stopped.unwrap_or("sent".to_owned());
            if brief {
                // Two `hello` and the announcement.
                row(
                    &mut wrong,
                    &format!("{name}, brief"),
                    (ended, seen),
                    ("sent", 3),
                );
            } else {
                let seen = steps(&world.proxy.seen());
                assert!(seen.iter().all(|step| step == "POST hello"));
                let found = (ended, seen.len());
                row(&mut wrong, &format!("{name}, permanent"), found, (error, 4));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// If it does not help, the last refusal decides, until Base proves itself
/// again. 0 is a broken connection, 200 what Base does.
#[test]
fn last_refusal_decides() {
    let world = World::paired("last-refusal");
    let mut wrong = Vec::new();
    for (answers, error) in [
        ([0, 401, 500, 500], "transfer_interrupted"),
        ([0, 401, 401, 503], "transfer_interrupted"),
        ([0, 500, 503, 401], "transfer_not_paired"),
        ([0, 401, 0, 0], "transfer_not_paired"),
        // The request after the second `hello` breaks.
        ([0, 401, 200, 0], "transfer_interrupted"),
    ] {
        let tour = world.tour(10);
        let mut left = answers.into_iter();
        let mut begun = false;
        let mut break_piece = false;
        world.proxy.seen();
        world.proxy.set_rule(move |head| {
            begun |= head.method == "PUT";
            if !begun {
                return Action::Pass;
            }
            if std::mem::take(&mut break_piece) {
                return Action::Answer(Vec::new());
            }
            match left.next() {
                Some(200) => {
                    break_piece = true;
                    Action::Pass
                }
                None | Some(0) => Action::Answer(Vec::new()),
                Some(status) => Action::Answer(answer(status, "", "")),
            }
        });
        let (ended, _) = outcome(&world, tour);
        if ended != error {
            wrong.push(format!("{answers:?}: {ended} instead of {error}"));
        }
        assert_eq!(world.send(tour).status, SendStatus::Sent);
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The one new session right after a refused one: if it is refused, too, that
/// ends the sending, unless the request was being tried again already.
#[test]
fn refused_renewal_ends_only_a_first_attempt() {
    let world = World::paired("refused-renewal");
    let mut wrong = Vec::new();
    for (status, error) in [(403, "transfer_not_paired"), (426, "transfer_version")] {
        for session in [401, 404, 405, 409] {
            let (refused, hello) = (answer(session, "", ""), answer(status, "", ""));
            let name = format!("{session}, then {status}");
            let tour = world.tour(10);
            from_first_piece(&world, vec![refused.clone()], Some(hello.clone()));
            let (ended, after) = outcome(&world, tour);
            row(&mut wrong, &name, (ended, after.len()), (error, 1));

            // Broken, `hello`, refused, refused `hello`.
            let tour = world.tour(10);
            let (mut pieces, mut refuse) = (0, false);
            world.proxy.seen();
            world.proxy.set_rule(move |head| {
                if head.method == "PUT" {
                    pieces += 1;
                    refuse = pieces == 2;
                    return match pieces {
                        1 => Action::Answer(Vec::new()),
                        2 => Action::Answer(refused.clone()),
                        _ => Action::Pass,
                    };
                }
                match std::mem::take(&mut refuse) {
                    true => Action::Answer(hello.clone()),
                    false => Action::Pass,
                }
            });
            let (ended, after) = outcome(&world, tour);
            let hellos = after.iter().filter(|step| *step == "POST hello").count();
            let name = format!("broken, {name}");
            row(&mut wrong, &name, (ended, hellos), ("sent", 3));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn removed_device_is_told_after_a_broken_connection() {
    let mut wrong = Vec::new();
    for other in [false, true] {
        for broken in [false, true] {
            let name = format!("removed-{other}-{broken}");
            let world = World::paired(&name);
            let device = world.receiver().devices().unwrap()[0].id;
            if other {
                let other = open(&world.dir.join("other"));
                other.pair_with_base(&world.code(), "Other").unwrap();
            }
            world.receiver().close_pairing();
            let tour = world.tour(10);
            let receiver = Arc::clone(&world.base().receiver);
            let mut first = true;
            world.proxy.seen();
            world.proxy.set_rule(move |head| {
                if head.method != "PUT" || !std::mem::take(&mut first) {
                    return Action::Pass;
                }
                receiver.remove_device(device).unwrap();
                match broken {
                    true => Action::Answer(Vec::new()),
                    false => Action::Pass,
                }
            });
            let (ended, after) = outcome(&world, tour);
            let expected = ("transfer_not_paired", if broken { 3 } else { 1 });
            row(&mut wrong, &name, (ended, after.len()), expected);
            assert!(world.phone().paired_base().unwrap().is_some());
            assert!(world.upload(tour).is_some() && world.package(tour).exists());
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn refused_hello_while_pairing_is_tried_again() {
    let mut wrong = Vec::new();
    for index in 0..refusals(Uuid::nil()).len() {
        for brief in [true, false] {
            let world = World::new(&format!("refused-pair-{index}-{brief}"));
            let code = world.code();
            // With the id of this Base, so that a wrong proof is all that is
            // wrong with the answer.
            let base_id = PairCode::parse(&code).unwrap().base_id;
            let (name, refusal, error) = refusals(base_id).swap_remove(index);
            let mut lost = false;
            let mut left = if brief { 1 } else { usize::MAX };
            let refusal = refusal.clone();
            world.proxy.set_rule(move |head| {
                if head.is("POST", "pair") && !lost {
                    lost = true;
                    return Action::Lose;
                }
                if !lost || left == 0 {
                    return Action::Pass;
                }
                left -= 1;
                Action::Answer(refusal.clone())
            });
            let paired = world.phone().pair_with_base(&code, "T");
            let found = (code_of(paired).to_owned(), world.proxy.seen().len());
            // `hello` and `pair`, then the same after the refused `hello`, or
            // three of those.
            let expected = match error {
                _ if brief => ("ok", 5),
                "transfer_not_paired" => ("transfer_pair_expired", 5),
                error => (error, 5),
            };
            let stored = world.phone().paired_base().unwrap().is_some();
            assert_eq!(stored, found.0 == "ok");
            row(
                &mut wrong,
                &format!("{name}, brief: {brief}"),
                found,
                expected,
            );
            assert_eq!(world.receiver().devices().unwrap().len(), 1);
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

// --- a batch and a paused upload of a tour deleted in Base ----------------------

impl World {
    /// A tour that is deleted in Base, about which Base asks, and with a newer
    /// upload that was announced and paused. Returns the question, too.
    fn paused_deleted_tour(&self, again: bool) -> (Uuid, Uuid) {
        let tour = self.tour(10);
        self.send(tour);
        self.base().app.delete_track(tour).unwrap();
        assert_eq!(self.send(tour).status, SendStatus::Waiting);
        let question = self.question().upload_id;
        if again {
            self.pair_again();
        }
        photo(self.phone(), tour, 10);
        let summary = batch(self.phone(), &[tour]);
        assert_eq!(summary.tours[0].status, SendStatus::Waiting);
        assert_eq!(self.upload(tour), None);
        self.send_until(tour, 0);
        assert!(self.package(tour).exists());
        assert_eq!(self.status(tour), (SendStatus::Waiting, true));
        assert_eq!(self.question().upload_id, question);
        self.proxy.seen();
        (tour, question)
    }
}

#[test]
fn batch_leaves_paused_upload_of_deleted_tour() {
    for again in [false, true] {
        for declined in [false, true] {
            let world = World::paired(&format!("paused-{again}-{declined}"));
            let phone = world.phone();
            let (tour, question) = world.paused_deleted_tour(again);
            let upload = world.upload(tour);
            let mut status = (SendStatus::Waiting, true);
            if declined {
                world.answer(false);
                // Base does not tell the new device what became of it.
                assert_eq!(phone.refresh_waiting().unwrap(), !again);
                if !again {
                    status = (SendStatus::DeletedInBase, false);
                }
            }
            for _ in 0..2 {
                assert_eq!(world.status(tour), status);
                world.proxy.seen();
                let summary = batch(phone, &[tour]);
                assert_eq!((summary.stopped, &summary.tours[0].error), (None, &None));
                assert_eq!(summary.tours[0].status, status.0);
                let seen = steps(&world.proxy.seen());
                // Without news there is not even a reason to compare.
                let expected = ["POST hello", "GET uploads/*", "POST compare"];
                let count = if status.1 { 3 } else { 2 };
                assert_eq!(seen, expected[..count], "{again}, {declined}");
            }
            assert_eq!(world.status(tour), status);
            assert_eq!(world.upload(tour), upload);
            assert!(world.package(tour).exists());
            match declined {
                true => assert!(world.receiver().questions().unwrap().is_empty()),
                false => assert_eq!(world.question().upload_id, question),
            }

            // On its own it goes on where it was, and is asked about.
            world.proxy.seen();
            assert_eq!(world.send(tour).status, SendStatus::Waiting);
            let seen = steps(&world.proxy.seen());
            assert_eq!(seen[..3], ["POST hello", "GET uploads/*", "PUT uploads/*"]);
            let id = upload.unwrap()["id"].as_str().unwrap().to_owned();
            assert_eq!(world.question().upload_id.to_string(), id);
            world.answer(true);
            assert!(phone.refresh_waiting().unwrap());
            assert_eq!(world.status(tour), (SendStatus::Sent, false));
            assert!(world.same(tour) && world.outbox_is_empty());
        }
    }
}

/// Then the batch does what it does with any other tour.
#[test]
fn batch_goes_on_once_deleted_tour_is_restored() {
    for again in [false, true] {
        for now in ["older", "changed", "complete"] {
            let world = World::paired(&format!("restored-{again}-{now}"));
            let phone = world.phone();
            let (tour, _) = world.paused_deleted_tour(again);
            match now {
                "complete" => {
                    let zip = world.dir.join("tour.zip");
                    phone.export_tour(tour, &zip, 60).unwrap();
                    let base = &world.base().app;
                    base.import_tour(&zip, ImportMode::Recreate).unwrap();
                }
                _ => world.answer(true),
            }
            if now == "changed" {
                photo(phone, tour, 20);
            }
            world.proxy.seen();
            let summary = batch(phone, &[tour]);
            assert_eq!((summary.stopped, &summary.tours[0].error), (None, &None));
            let seen = world.proxy.seen();
            for step in seen.iter().filter(|step| step.method == "DELETE") {
                assert_eq!(step.status, 200);
            }
            let seen = steps(&seen);
            let expected = match now {
                "older" => vec!["PUT uploads/*", "POST uploads/*/finish"],
                _ => vec!["DELETE uploads/*"],
            };
            assert_eq!(seen[..3], ["POST hello", "GET uploads/*", "POST compare"]);
            assert_eq!(seen[3..3 + expected.len()], expected, "{now}");
            if now == "complete" {
                assert_eq!(seen.len(), 4);
                // The question of this device can still be answered.
                let status = match again {
                    true => SendStatus::Sent,
                    false => SendStatus::Waiting,
                };
                // There is news since that question.
                assert_eq!(world.status(tour), (status, !again));
            } else {
                assert_eq!(world.status(tour), (SendStatus::Sent, false), "{now}");
            }
            assert!(world.same(tour) && world.outbox_is_empty());
            assert_eq!(world.upload(tour), None);
        }
    }
}

/// Any other paused upload just goes on.
#[test]
fn batch_resumes_other_tours_without_comparing() {
    let world = World::paired("paused-other");
    let tour = world.tour(10);
    world.send_until(tour, 0);
    world.proxy.seen();
    let summary = batch(world.phone(), &[tour]);
    assert_eq!(summary.tours[0].status, SendStatus::Sent);
    let seen = steps(&world.proxy.seen());
    assert_eq!(seen[..3], ["POST hello", "GET uploads/*", "PUT uploads/*"]);
}

/// What Base already imports is not left alone: its result counts.
#[test]
fn batch_takes_result_of_deleted_tour() {
    for held in [false, true] {
        let world = World::paired(&format!("deleted-result-{held}"));
        let phone = world.phone();
        let (tour, question) = world.paused_deleted_tour(false);
        let control = SendControl::new();
        let (entered, release) = world.hold_import();
        world.send_with(&[tour], false, &control, &mut |p| {
            if p.phase == SendPhase::Importing {
                control.pause();
            }
        });
        entered.recv_timeout(LONG).unwrap();
        let mut release = Some(release);
        if !held {
            drop(release.take());
            world.idle();
        }
        world.proxy.seen();
        let summary = send(phone, &[tour], true, &SendControl::new(), &mut |p| {
            if p.phase == SendPhase::Importing {
                drop(release.take());
            }
        });
        assert_eq!(summary.tours[0].status, SendStatus::Waiting);
        assert_ne!(world.question().upload_id, question);
        assert_eq!(world.status(tour), (SendStatus::Waiting, false));
        assert!(world.upload(tour).is_none() && world.outbox_is_empty());
        let seen = steps(&world.proxy.seen());
        assert_eq!(seen[0], "POST hello");
        assert!(seen[1..].iter().all(|step| step == "GET uploads/*"));
    }
}

/// Makes the stored sections of a tour unreadable, as a failing disk might.
fn break_sections(world: &World, tour: Uuid) {
    let conn = rusqlite::Connection::open(world.dir.join("phone/app.sqlite")).unwrap();
    conn.execute_batch("PRAGMA foreign_keys = OFF").unwrap();
    let broken = conn
        .execute(
            "UPDATE track_segments SET id = randomblob(3) WHERE track_id = ?1",
            [tour],
        )
        .unwrap();
    assert_eq!(broken, 1);
}

/// A status that cannot be read ends the sending. Whatever was sent before is
/// still reported, and only an error before the first result is thrown.
#[test]
fn unreadable_status_keeps_earlier_results() {
    let world = World::paired("status-unreadable");
    let (first, second) = (world.tour(10), world.tour(10));
    let mut broke = false;
    let summary = world.send_with(&[first, second], false, &SendControl::new(), &mut |p| {
        if p.index == 1 && !std::mem::replace(&mut broke, true) {
            break_sections(&world, second);
        }
    });
    assert!(broke);
    let kept: Vec<_> = summary
        .tours
        .iter()
        .map(|t| (t.track_id, t.status))
        .collect();
    assert_eq!(kept, vec![(first, SendStatus::Sent)], "{summary:?}");
    assert_eq!(summary.stopped.as_deref(), Some("storage"), "{summary:?}");
    assert_eq!(summary.tours[0].error, None);

    // Before the first result the call still fails.
    let (third, fourth) = (world.tour(10), world.tour(10));
    let mut broke = false;
    let tours: Vec<TourToSend> = [third, fourth]
        .map(|track_id| TourToSend {
            track_id,
            utc_offset_min: 0,
        })
        .into();
    let result = world
        .phone()
        .send_tours(&tours, false, &SendControl::new(), &mut |p| {
            if p.index == 0 && !std::mem::replace(&mut broke, true) {
                break_sections(&world, third);
            }
        });
    assert_eq!(code_of(result), "storage");
}

/// Base lost the end of its file after confirming all pieces: it answers
/// `finish` with the position it is at, and the same call sends the rest.
#[test]
fn lost_end_of_upload_is_sent_again() {
    let world = World::paired("lost-end");
    let tour = world.tour(5 * MIB);
    let mut lost = false;
    let base_dir = world.dir.join("base");
    let summary = world.send_with(&[tour], false, &SendControl::new(), &mut |p| {
        // All pieces are confirmed when `finish` is next.
        if p.phase == SendPhase::Uploading && p.done_bytes == p.total_bytes && !lost {
            lost = true;
            let part = part_file(&base_dir).expect("Base has the file of the upload");
            let file = std::fs::OpenOptions::new().write(true).open(part).unwrap();
            file.set_len(p.total_bytes - 100_000).unwrap();
        }
    });
    assert!(lost);
    assert_eq!(summary.stopped, None, "{summary:?}");
    assert_eq!(summary.tours[0].error, None, "{summary:?}");
    assert_eq!(summary.tours[0].status, SendStatus::Sent, "{summary:?}");
    assert!(world.same(tour));
}

/// The file of an unfinished upload below `dir`.
fn part_file(dir: &Path) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()? {
        let path = entry.ok()?.path();
        if path.extension().is_some_and(|ext| ext == "part") {
            return Some(path);
        }
        if path.is_dir()
            && let Some(found) = part_file(&path)
        {
            return Some(found);
        }
    }
    None
}

/// Flights are refused before Base hears of them, also if it has them already.
#[test]
fn flights_are_not_sent() {
    let world = World::paired("flight");
    let [known, new, tour] = [0; 3].map(|_| world.tour(MIB));
    assert_eq!(world.send(known).error, None);
    let path = world.dir.join("phone/app.sqlite");
    let raw = rusqlite::Connection::open(path).unwrap();
    for id in [known, new] {
        let sql = "UPDATE tracks SET activity = 'flight' WHERE id = ?1";
        assert_eq!(raw.execute(sql, [id]).unwrap(), 1);
    }
    for id in [known, new] {
        world.proxy.seen();
        for batch in [false, true] {
            let summary = world.send_with(&[id], batch, &SendControl::new(), &mut |_| {});
            let error = summary.tours[0].error.as_deref();
            assert_eq!(error, Some("flight_activity"), "batch: {batch}");
        }
        assert!(world.proxy.seen().is_empty());
    }
    assert!(world.outbox_is_empty());

    // The others are still sent.
    let summary = batch(world.phone(), &[new, tour]);
    assert_eq!(summary.stopped, None);
    let errors: Vec<_> = summary.tours.iter().map(|sent| &sent.error).collect();
    assert_eq!(errors, [&Some("flight_activity".to_owned()), &None]);
    assert!(world.same(tour));
}

// --- the pairing code also sets the address of the catalog ---------------------

#[test]
fn pairing_sets_the_catalog_source() {
    let world = World::new("pair-source");
    let phone = world.phone();
    assert_eq!(phone.catalog_source().unwrap(), "");
    phone.pair_with_base(&world.code(), "T").unwrap();
    assert_eq!(phone.catalog_source().unwrap(), world.proxy.url());
}

#[test]
fn pairing_replaces_another_catalog_source() {
    let world = World::new("pair-source-replace");
    let phone = world.phone();
    phone.set_catalog_source("http://192.0.2.9:8765/").unwrap();
    phone.pair_with_base(&world.code(), "T").unwrap();
    assert_eq!(phone.catalog_source().unwrap(), world.proxy.url());
}

#[test]
fn failed_pairing_keeps_source_and_pairing() {
    let world = World::new("pair-source-failed");
    let phone = world.phone();
    let first = phone.pair_with_base(&world.code(), "T").unwrap();
    phone.set_catalog_source("http://192.0.2.9:8765/").unwrap();

    // A code that ran out.
    let old = world
        .receiver()
        .start_pairing(&world.proxy.url(), now() - 11 * 60_000)
        .unwrap()
        .code
        .to_url();
    assert_eq!(
        code_of(phone.pair_with_base(&old, "T")),
        "transfer_pair_expired"
    );
    assert_eq!(phone.catalog_source().unwrap(), "http://192.0.2.9:8765/");
    assert_eq!(phone.paired_base().unwrap(), Some(first));
}
