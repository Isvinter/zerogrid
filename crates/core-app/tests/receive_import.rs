//! What happens to a package once it arrived: the import, the questions to the
//! user of Base, and what a restart makes of both. Packages come from a real
//! Trail (another `App`) and are sent by the device of the other tests.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::HashSet;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak, mpsc};
use std::time::Duration;

use common::phone::{ADDRESS, Phone};
use common::{open_with, temp_dir};
use core_app::wire::{BeginUpload, CompareReply, CompareState, sha256};
use core_app::{
    App, AppListener, ImportMode, ItemKind, MediaInput, Question, QuestionKind, Receiver,
    ReceiverOptions, RecordingStatus, TransferEvent,
};
use core_location::{Fix, SourceStatus};
use core_storage::{MediaKind, MediaSource, Presence, Storage, UploadRow};
use core_track::Activity;
use serde_json::{Value, json};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

/// Later than the real time, which counts when a receiver is opened.
const T0: i64 = 4_000_000_000_000;
const GIB: u64 = 1 << 30;
/// Far longer than anything here takes.
const LONG: Duration = Duration::from_secs(60);
const UPLOADS: &str = "/transfer/v1/uploads";

type OnceHook = Box<dyn FnOnce() + Send>;
type Hook = Mutex<Option<Box<dyn Fn(TransferEvent) + Send>>>;

/// Keeps what it is told. Asks the receiver back on each event, which would
/// never return if a lock were held.
#[derive(Default)]
struct Events {
    transfers: Mutex<Vec<TransferEvent>>,
    errors: Mutex<Vec<String>>,
    receiver: Mutex<Weak<Receiver>>,
    /// Called on each event.
    hook: Hook,
}

impl AppListener for Events {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, message: &str) {
        self.errors.lock().unwrap().push(message.to_owned());
    }
    fn on_transfer(&self, event: &TransferEvent) {
        let receiver = self.receiver.lock().unwrap().upgrade();
        if let Some(receiver) = receiver {
            receiver.close_pairing();
            receiver.questions().unwrap();
            receiver.clean_up(T0).unwrap();
        }
        self.transfers.lock().unwrap().push(event.clone());
        if let Some(hook) = &*self.hook.lock().unwrap() {
            hook(event.clone());
        }
    }
}

/// Holds the import up where it asks for the free space: the package is
/// checked, nothing of the tour is there yet. Dropping it lets the import go.
struct Gate {
    entered: mpsc::Receiver<()>,
    /// Only dropped.
    _release: mpsc::Sender<()>,
}

impl Gate {
    fn wait(&self) {
        self.entered.recv_timeout(LONG).expect("an import begins");
    }
}

/// What a receiver asks for the free space.
#[derive(Clone, Default)]
struct Space {
    /// `u64::MAX` is an error.
    free: Arc<AtomicU64>,
    /// Called once, when an import next asks.
    hook: Arc<Mutex<Option<OnceHook>>>,
    /// Imports that asked.
    asked: Arc<AtomicUsize>,
}

impl Space {
    fn options(&self) -> ReceiverOptions {
        let space = self.clone();
        ReceiverOptions {
            free_space: Arc::new(move |path| {
                assert!(path.is_dir());
                if std::thread::current().name() == Some("tour-import") {
                    space.asked.fetch_add(1, Ordering::SeqCst);
                    let hook = space.hook.lock().unwrap().take();
                    if let Some(hook) = hook {
                        hook();
                    }
                }
                match space.free.load(Ordering::SeqCst) {
                    u64::MAX => Err(io::Error::other("no idea")),
                    free => Ok(free),
                }
            }),
        }
    }

    fn gate(&self) -> Gate {
        let (enter, entered) = mpsc::channel();
        let (release, released) = mpsc::channel::<()>();
        *self.hook.lock().unwrap() = Some(Box::new(move || {
            let _ = enter.send(());
            let _ = released.recv();
        }));
        Gate {
            entered,
            _release: release,
        }
    }
}

/// A Base and a Trail, each with its own folder, removed at the end.
struct World {
    dir: PathBuf,
    trail: App,
    app: Option<App>,
    receiver: Option<Arc<Receiver>>,
    events: Arc<Events>,
    space: Space,
}

impl Drop for World {
    fn drop(&mut self) {
        self.stop();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl World {
    fn new(name: &str) -> World {
        let dir = temp_dir(&format!("receive-import-{name}"));
        for sub in ["base", "trail"] {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
        }
        let space = Space::default();
        space.free.store(1 << 40, Ordering::SeqCst);
        let mut world = World {
            trail: open_with(&dir.join("trail"), Arc::new(common::Listener)),
            app: None,
            receiver: None,
            events: Arc::default(),
            space,
            dir,
        };
        world.start(true);
        world
    }

    /// Opens Base. Without imports it stores what arrives and what is
    /// answered, as if it ended right after.
    fn start(&mut self, imports: bool) {
        let app = open_with(&self.dir.join("base"), self.events.clone());
        let options = self.space.options();
        let receiver = if imports {
            app.receiver(options)
        } else {
            app.receiver_without_imports(options)
        }
        .unwrap();
        *self.events.receiver.lock().unwrap() = Arc::downgrade(&receiver);
        self.app = Some(app);
        self.receiver = Some(receiver);
    }

    fn stop(&mut self) {
        self.receiver = None;
        self.app = None;
    }

    fn restart(&mut self, imports: bool) {
        self.stop();
        self.start(imports);
    }

    fn base(&self) -> &App {
        self.app.as_ref().unwrap()
    }

    fn receiver(&self) -> &Arc<Receiver> {
        self.receiver.as_ref().unwrap()
    }

    fn idle(&self) {
        assert!(self.receiver().wait_idle(LONG), "still importing");
    }

    /// The events and errors since the last call.
    fn events(&self) -> Vec<TransferEvent> {
        std::mem::take(&mut *self.events.transfers.lock().unwrap())
    }

    fn errors(&self) -> Vec<String> {
        std::mem::take(&mut *self.events.errors.lock().unwrap())
    }

    /// The database, seen from outside.
    fn storage(&self) -> Storage {
        Storage::open(&self.dir.join("base/app.sqlite")).unwrap()
    }

    fn row(&self, id: Uuid) -> UploadRow {
        self.storage().transfer_upload(id).unwrap().unwrap()
    }

    fn declined(&self, tour: Uuid) -> bool {
        self.storage().transfer_declined(tour).unwrap().is_some()
    }

    fn zip(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("base/incoming/{id}.zip"))
    }

    fn part(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("base/incoming/{id}.part"))
    }

    fn media_files(&self) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(self.dir.join("base/media"))
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn set_free(&self, free: u64) {
        self.space.free.store(free, Ordering::SeqCst);
    }

    // --- Trail ----------------------------------------------------------------

    /// A tour in Trail of two sections, with a photo.
    fn tour(&self) -> Uuid {
        let id = self.trail.import_gpx(GPX, None).unwrap()[0].id;
        self.photo(id);
        id
    }

    fn photo(&self, tour: Uuid) -> Uuid {
        let name = format!("{}.jpg", Uuid::now_v7());
        std::fs::write(self.trail.media_dir().join(&name), name.as_bytes()).unwrap();
        let input = MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Camera,
            file: Some(format!("media/{name}")),
            text: None,
            time_ms: None,
            lat: None,
            lon: None,
        };
        let added = self.trail.add_track_media(tour, Some(0), input).unwrap();
        added.record.id
    }

    /// Changes the track of a tour in Trail.
    fn change(&self, tour: Uuid, activity: Activity) {
        self.trail.set_section_activity(tour, 1, activity).unwrap();
    }

    fn package(&self, tour: Uuid) -> Vec<u8> {
        let path = self.dir.join(format!("{}.zip", Uuid::now_v7()));
        self.trail.export_tour(tour, &path, 60).unwrap();
        let package = std::fs::read(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        package
    }

    /// Whether Base has exactly the track of Trail.
    fn same_track(&self, tour: Uuid) -> bool {
        let marks = |app: &App| app.tour_marks(tour).unwrap();
        marks(self.base()).same_track(&marks(&self.trail))
    }

    fn media_ids(app: &App, tour: Uuid) -> HashSet<Uuid> {
        app.tour_marks(tour).unwrap().media.into_iter().collect()
    }

    /// Whether Base has the photos of Trail, with their files.
    fn same_media(&self, tour: Uuid) -> bool {
        let ids = World::media_ids(self.base(), tour);
        let files = ids.iter().all(|id| {
            let read = |app: &App| std::fs::read(app.media_path(*id).unwrap()).unwrap();
            read(self.base()) == read(&self.trail)
        });
        files && ids == World::media_ids(&self.trail, tour)
    }

    // --- the device -----------------------------------------------------------

    fn phone(&self) -> Phone {
        let pairing = self.receiver().start_pairing(ADDRESS, T0).unwrap();
        let phone = Phone::new(pairing.code);
        let mut session = phone.connect(self.receiver(), T0).unwrap();
        assert_eq!(session.pair(self.receiver(), T0), (200, json!({})));
        self.events();
        phone
    }

    fn request(&self, phone: &Phone, method: &str, target: &str, body: &[u8]) -> (u16, Value) {
        let mut session = phone.connect(self.receiver(), T0).unwrap();
        let reply = session.request(self.receiver(), method, target, body, T0);
        session.signed(&reply)
    }

    fn begin(&self, phone: &Phone, tour: Uuid, package: &[u8]) -> Uuid {
        self.announce(phone, tour, package.len(), sha256(package))
    }

    fn announce(&self, phone: &Phone, tour: Uuid, size: usize, sha256: [u8; 32]) -> Uuid {
        let begin = BeginUpload {
            kind: "tour".into(),
            item_id: tour,
            size: size as u64,
            sha256,
            name: None,
        };
        let body = serde_json::to_vec(&begin).unwrap();
        let (status, reply) = self.request(phone, "POST", UPLOADS, &body);
        assert_eq!(status, 200, "{reply}");
        reply["id"].as_str().unwrap().parse().unwrap()
    }

    fn put(&self, phone: &Phone, id: Uuid, package: &[u8]) {
        let target = format!("{UPLOADS}/{id}?offset=0");
        assert_eq!(self.request(phone, "PUT", &target, package).0, 200);
    }

    fn finish(&self, phone: &Phone, id: Uuid) {
        let (status, reply) = self.request(phone, "POST", &format!("{UPLOADS}/{id}/finish"), b"");
        assert_eq!((status, &reply["state"]), (200, &importing()));
    }

    /// Sends a package and does not wait for its import.
    fn send(&self, phone: &Phone, tour: Uuid, package: &[u8]) -> Uuid {
        let id = self.begin(phone, tour, package);
        self.put(phone, id, package);
        self.finish(phone, id);
        id
    }

    /// Sends a tour of Trail and returns the state after its import.
    fn deliver(&self, phone: &Phone, tour: Uuid) -> (Uuid, Value) {
        let id = self.send(phone, tour, &self.package(tour));
        self.idle();
        (id, self.state(phone, id))
    }

    fn state(&self, phone: &Phone, id: Uuid) -> Value {
        let (status, reply) = self.request(phone, "GET", &format!("{UPLOADS}/{id}"), b"");
        assert_eq!(status, 200);
        assert_eq!(reply.as_object().unwrap().len(), 2, "{reply}");
        reply["state"].clone()
    }

    /// The state as stored, also of a device that was removed.
    fn stored(&self, id: Uuid) -> Value {
        let stored: Value = serde_json::from_str(&self.row(id).state_json).unwrap();
        stored["state"].clone()
    }

    /// What Base says it has of a tour of Trail.
    fn compare(&self, phone: &Phone, tour: Uuid) -> CompareState {
        let marks = serde_json::to_vec(&self.trail.tour_marks(tour).unwrap()).unwrap();
        let (_, reply) = self.request(phone, "POST", "/transfer/v1/compare", &marks);
        serde_json::from_value::<CompareReply>(reply).unwrap().state
    }

    // --- questions ------------------------------------------------------------

    fn question(&self) -> Question {
        let mut questions = self.receiver().questions().unwrap();
        assert_eq!(questions.len(), 1, "{questions:?}");
        questions.remove(0)
    }

    fn asks_nothing(&self) -> bool {
        self.receiver().questions().unwrap().is_empty()
    }

    fn answer(&self, id: Uuid, yes: bool) {
        self.receiver().answer_question(id, yes).unwrap();
        self.idle();
    }

    fn refuses_answer(&self, id: Uuid) -> bool {
        [true, false].into_iter().all(|yes| {
            let error = self.receiver().answer_question(id, yes).unwrap_err();
            error.code() == "storage" && error.to_string().contains(&id.to_string())
        })
    }

    /// Sends a tour, then its changed track, which Base asks about.
    fn changed(&self, phone: &Phone) -> (Uuid, Uuid) {
        let tour = self.tour();
        assert_eq!(self.deliver(phone, tour).1, done(0));
        self.change(tour, Activity::Bike);
        let (id, state) = self.deliver(phone, tour);
        assert_eq!(state, waiting(0));
        self.events();
        (tour, id)
    }

    /// Sends a tour, deletes it in Base and sends it again, which Base asks
    /// about.
    fn deleted(&self, phone: &Phone) -> (Uuid, Uuid) {
        let tour = self.tour();
        assert_eq!(self.deliver(phone, tour).1, done(0));
        self.base().delete_track(tour).unwrap();
        let (id, state) = self.deliver(phone, tour);
        assert_eq!(state["kind"], "waiting");
        self.events();
        (tour, id)
    }

    fn tours(&self) -> Vec<Uuid> {
        let tracks = self.base().list_tracks().unwrap();
        tracks.into_iter().map(|track| track.id).collect()
    }
}

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Zugspitze</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 <trkseg><trkpt lat="47.1" lon="11"><time>2027-01-15T09:00:00Z</time></trkpt>
 <trkpt lat="47.101" lon="11"><time>2027-01-15T09:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

fn importing() -> Value {
    json!({ "kind": "importing" })
}

fn done(missing: u32) -> Value {
    json!({ "kind": "done", "missing": missing })
}

fn waiting(missing: u32) -> Value {
    json!({ "kind": "waiting", "missing": missing })
}

fn failed(code: &str) -> Value {
    json!({ "kind": "failed", "code": code })
}

fn kind(kind: &str) -> Value {
    json!({ "kind": kind })
}

fn received(track_id: Uuid, added: usize, missing: u32, is_new: bool) -> TransferEvent {
    TransferEvent::Received {
        track_id,
        name: Some("Zugspitze".into()),
        device: "iPhone von T".into(),
        added,
        missing,
        is_new,
        owner: None,
    }
}

fn failure(code: &str) -> TransferEvent {
    TransferEvent::Failed {
        device: "iPhone von T".into(),
        code: code.into(),
        owner: None,
    }
}

/// Changes the uncompressed size the central directory gives for photos.
fn declare(package: &[u8], size: u32) -> Vec<u8> {
    let mut package = package.to_vec();
    let mut changed = 0;
    for at in 0..package.len() - 46 {
        if package[at..].starts_with(b"PK\x01\x02") && package[at + 46..].starts_with(b"fotos/") {
            package[at + 24..at + 28].copy_from_slice(&size.to_le_bytes());
            changed += 1;
        }
    }
    assert_eq!(changed, 1);
    package
}

/// The package with other bytes for one entry, or without it.
fn with_entry(package: &[u8], entry: &str, content: Option<&[u8]>) -> Vec<u8> {
    let mut from = ZipArchive::new(io::Cursor::new(package)).unwrap();
    let mut to = ZipWriter::new(io::Cursor::new(Vec::new()));
    for i in 0..from.len() {
        let mut file = from.by_index(i).unwrap();
        let name = file.name().unwrap().into_owned();
        let mut data = Vec::new();
        file.read_to_end(&mut data).unwrap();
        if name.starts_with(entry) {
            match content {
                Some(content) => data = content.to_vec(),
                None => continue,
            }
        }
        to.start_file(name, SimpleFileOptions::default()).unwrap();
        to.write_all(&data).unwrap();
    }
    to.finish().unwrap().into_inner()
}

#[test]
fn new_tour_is_imported_once() {
    let world = World::new("new");
    let phone = world.phone();
    let tour = world.tour();
    let package = world.package(tour);
    let gate = world.space.gate();
    let id = world.send(&phone, tour, &package);
    gate.wait();
    // Opening another receiver takes nothing up that is being imported.
    let other = world.base().receiver(world.space.options()).unwrap();
    assert_eq!(world.state(&phone, id), importing());
    assert!(world.tours().is_empty());
    assert!(!other.wait_idle(Duration::ZERO));
    drop(gate);
    world.idle();
    assert!(other.wait_idle(Duration::ZERO));

    assert_eq!(world.space.asked.load(Ordering::SeqCst), 1);
    assert_eq!(world.state(&phone, id), done(0));
    assert_eq!(world.tours(), [tour]);
    assert!(world.same_track(tour) && world.same_media(tour));
    assert!(!world.zip(id).exists());
    assert_eq!(
        world.events(),
        [received(tour, 1, 0, true), TransferEvent::Devices]
    );
    let devices = world.receiver().devices().unwrap();
    assert_eq!(devices[0].last_sent_at_ms, Some(T0));

    // With either receiver gone the other still imports.
    drop(other);
    let again = world.send(&phone, tour, &package);
    world.idle();
    assert_ne!(again, id);
    assert_eq!(world.state(&phone, again), done(0));
    assert_eq!(world.tours(), [tour]);
    assert_eq!(world.media_files().len(), 1);
    // Nothing was received this time.
    assert_eq!(world.events(), [TransferEvent::Devices]);
    assert!(world.asks_nothing() && world.errors().is_empty());
}

#[test]
fn known_tour_adds_media() {
    let world = World::new("known");
    let phone = world.phone();
    let tour = world.tour();
    // Base has it from a file.
    let file = world.dir.join("tour.zip");
    std::fs::write(&file, world.package(tour)).unwrap();
    world
        .base()
        .import_tour(&file, ImportMode::Default)
        .unwrap();
    world.base().rename_track(tour, "Base").unwrap();
    world.photo(tour);
    world.photo(tour);
    let (_, state) = world.deliver(&phone, tour);
    assert_eq!(state, done(0));
    assert!(world.same_media(tour));
    assert_eq!(world.tours(), [tour]);
    // It is known by its name in Base.
    let TransferEvent::Received {
        name,
        added,
        is_new,
        ..
    } = world.events().remove(0)
    else {
        panic!("not received");
    };
    assert_eq!((name.as_deref(), added, is_new), (Some("Base"), 2, false));
}

#[test]
fn changed_track_waits_and_media_are_there() {
    let world = World::new("changed");
    let phone = world.phone();
    let tour = world.tour();
    world.deliver(&phone, tour);
    world.events();
    world.change(tour, Activity::Bike);
    world.photo(tour);
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state, waiting(0));
    assert!(world.same_media(tour) && !world.same_track(tour));
    assert!(world.zip(id).exists());
    let question = Question {
        upload_id: id,
        tour_id: tour,
        name: Some("Zugspitze".into()),
        device: "iPhone von T".into(),
        kind: QuestionKind::Changed,
        item: ItemKind::Tour,
        start_ms: None,
    };
    assert_eq!(
        serde_json::to_value(&question).unwrap()["kind"],
        json!("changed")
    );
    assert_eq!(world.question(), question);
    let events = world.events();
    assert_eq!(events.len(), 3, "{events:?}");
    assert!(events.contains(&received(tour, 1, 0, false)));
    assert!(events.contains(&TransferEvent::Questions));
    assert!(events.contains(&TransferEvent::Devices));

    // Others are asked after it.
    let (_, second) = world.deleted(&phone);
    let questions = world.receiver().questions().unwrap();
    let ids: Vec<Uuid> = questions.iter().map(|q| q.upload_id).collect();
    assert_eq!(ids, [id, second]);
    // Cleaning up leaves what waits alone.
    world.receiver().clean_up(i64::MAX).unwrap();
    assert!(world.zip(id).exists() && world.zip(second).exists());
}

#[test]
fn answers_have_their_effect() {
    let world = World::new("answers");
    let phone = world.phone();
    let ended = |id| !world.zip(id).exists() && world.row(id).answer.is_none();

    // A changed track, yes.
    let (tour, id) = world.changed(&phone);
    let gate = world.space.gate();
    world.receiver().answer_question(id, true).unwrap();
    assert_eq!(world.events(), [TransferEvent::Questions]);
    gate.wait();
    // While the answer is carried out, nothing can be answered any more.
    assert_eq!(world.state(&phone, id), importing());
    assert_eq!(world.row(id).answer.as_deref(), Some("replace_track"));
    assert!(world.asks_nothing() && world.refuses_answer(id));
    drop(gate);
    world.idle();
    assert_eq!(world.state(&phone, id), done(0));
    assert!(world.same_track(tour) && world.same_media(tour) && ended(id));
    assert_eq!(world.events()[0], received(tour, 0, 0, false));
    assert!(world.asks_nothing() && world.refuses_answer(id));
    assert!(!world.declined(tour));

    // A changed track, no.
    let (tour, id) = world.changed(&phone);
    assert_eq!(world.compare(&phone, tour), CompareState::Updates);
    world.answer(id, false);
    assert_eq!(world.state(&phone, id), done(0));
    assert!(!world.same_track(tour) && world.declined(tour) && ended(id));
    assert_eq!(world.compare(&phone, tour), CompareState::Complete);
    assert_eq!(world.events(), [TransferEvent::Questions]);

    // A deleted tour, yes.
    let (tour, id) = world.deleted(&phone);
    assert_eq!(world.question().kind, QuestionKind::Deleted);
    assert_eq!(world.question().name.as_deref(), Some("Zugspitze"));
    assert!(!world.tours().contains(&tour));
    world.answer(id, true);
    assert_eq!(world.state(&phone, id), done(0));
    assert!(world.same_track(tour) && world.same_media(tour) && ended(id));
    assert!(world.events().contains(&received(tour, 1, 0, true)));

    // A deleted tour, no.
    let (tour, id) = world.deleted(&phone);
    world.answer(id, false);
    assert_eq!(world.state(&phone, id), kind("deleted_in_base"));
    assert!(!world.tours().contains(&tour) && ended(id));
    assert_eq!(world.events(), [TransferEvent::Questions]);

    assert!(world.refuses_answer(id) && world.refuses_answer(Uuid::now_v7()));
    assert!(world.asks_nothing() && world.errors().is_empty());
}

#[test]
fn answer_fits_what_base_has_by_then() {
    let world = World::new("meanwhile");
    let phone = world.phone();

    // Deleted while the question about its track waits: not recreated.
    let (tour, id) = world.changed(&phone);
    world.base().delete_track(tour).unwrap();
    assert_eq!(world.question().kind, QuestionKind::Changed);
    world.answer(id, true);
    assert_eq!(world.state(&phone, id)["kind"], "waiting");
    assert!(world.tours().is_empty() && world.zip(id).exists());
    assert_eq!(world.question().kind, QuestionKind::Deleted);
    assert_eq!(world.row(id).answer, None);
    assert!(world.events().contains(&TransferEvent::Questions));
    world.answer(id, true);
    assert_eq!(world.state(&phone, id), done(0));
    assert!(world.same_track(tour));

    // The same, but the user declines what was asked.
    let (tour, id) = world.changed(&phone);
    world.base().delete_track(tour).unwrap();
    world.answer(id, false);
    assert_eq!(world.state(&phone, id), done(0));
    assert!(world.declined(tour));
    // Recreated, it has the new track. What was declined does not count then.
    let (id, _) = world.deliver(&phone, tour);
    world.answer(id, true);
    assert!(world.same_track(tour) && !world.declined(tour));

    // Recreated from a file and changed in Base: that stays as it is.
    let (tour, id) = world.deleted(&phone);
    let file = world.dir.join("tour.zip");
    std::fs::write(&file, world.package(tour)).unwrap();
    world
        .base()
        .import_tour(&file, ImportMode::Recreate)
        .unwrap();
    world
        .base()
        .set_section_activity(tour, 1, Activity::Mtb)
        .unwrap();
    world.answer(id, true);
    assert_eq!(world.state(&phone, id), done(0));
    assert!(!world.same_track(tour) && world.asks_nothing());

    // The changed track came from a file: yes and no both end it, and no
    // declines nothing Base has.
    for yes in [true, false] {
        let (tour, id) = world.changed(&phone);
        std::fs::write(&file, world.package(tour)).unwrap();
        world
            .base()
            .import_tour(&file, ImportMode::ReplaceTrack)
            .unwrap();
        world.answer(id, yes);
        assert_eq!(world.state(&phone, id), done(0), "{yes}");
        assert!(world.same_track(tour) && !world.declined(tour));
    }
    assert!(world.errors().is_empty());
}

#[test]
fn declined_change_is_not_asked_again() {
    let world = World::new("declined");
    let phone = world.phone();
    let (tour, id) = world.changed(&phone);
    world.answer(id, false);
    world.photo(tour);
    assert_eq!(world.compare(&phone, tour), CompareState::Updates);
    world.events();
    let (_, state) = world.deliver(&phone, tour);
    assert_eq!(state, done(0));
    assert!(world.same_media(tour) && !world.same_track(tour));
    assert!(world.asks_nothing());
    assert_eq!(world.events()[0], received(tour, 1, 0, false));

    // Another change is asked about; the declined one, sent again, is not.
    world.change(tour, Activity::Mtb);
    let (other, state) = world.deliver(&phone, tour);
    assert_eq!(state, waiting(0));
    world.change(tour, Activity::Bike);
    assert_eq!(world.deliver(&phone, tour).1, done(0));
    assert!(world.refuses_answer(other) && !world.zip(other).exists());
    assert!(world.asks_nothing() && world.declined(tour));

    // Once Trail has Base's track again, changing it is new.
    world.change(tour, Activity::Hike);
    assert_eq!(world.deliver(&phone, tour).1, done(0));
    assert!(world.same_track(tour) && !world.declined(tour));
    world.change(tour, Activity::Bike);
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state, waiting(0));

    // What was declined in place of one track says nothing about another,
    // even if that came from a file.
    world.answer(id, false);
    world.change(tour, Activity::Mtb);
    let file = world.dir.join("tour.zip");
    std::fs::write(&file, world.package(tour)).unwrap();
    world
        .base()
        .import_tour(&file, ImportMode::ReplaceTrack)
        .unwrap();
    assert!(!world.declined(tour));
    world.change(tour, Activity::Bike);
    assert_eq!(world.compare(&phone, tour), CompareState::Updates);
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state, waiting(0));
    world.answer(id, true);
    assert!(world.same_track(tour) && !world.declined(tour));
}

#[test]
fn failed_answer_keeps_question() {
    let world = World::new("failed-answer");
    let phone = world.phone();
    for deleted in [false, true] {
        let (tour, id) = if deleted {
            world.deleted(&phone)
        } else {
            world.changed(&phone)
        };
        let question = world.question();
        for (free, code) in [
            (0, "transfer_base_full"),
            (GIB, "transfer_base_full"),
            (u64::MAX, "transfer_internal"),
        ] {
            let state = world.state(&phone, id);
            world.set_free(free);
            world.answer(id, true);
            assert_eq!(world.state(&phone, id), state);
            assert_eq!(world.question(), question);
            assert_eq!(world.row(id).answer, None);
            assert!(world.zip(id).exists());
            let events = world.events();
            assert_eq!(events[0], TransferEvent::Questions);
            assert!(events.contains(&failure(code)), "{events:?}");
            assert!(events[1..].contains(&TransferEvent::Questions));
            assert_eq!(world.errors().len(), 1);
        }
        world.set_free(1 << 40);
        // Neither does a panic lose it.
        *world.space.hook.lock().unwrap() = Some(Box::new(|| panic!("expected in this test")));
        world.answer(id, true);
        assert_eq!(world.question(), question);
        assert!(world.events().contains(&failure("transfer_internal")));
        assert_eq!(world.errors().len(), 1);

        world.answer(id, true);
        assert_eq!(world.state(&phone, id), done(0));
        assert!(world.same_track(tour) && world.same_media(tour));
        assert!(world.asks_nothing() && !world.zip(id).exists());
    }

    // A package that was damaged since can never be taken over.
    let damage: [&dyn Fn(&Path); 3] = [
        &|zip| {
            let mut package = std::fs::read(zip).unwrap();
            package[100] ^= 1;
            std::fs::write(zip, package).unwrap();
        },
        &|zip| std::fs::write(zip, b"short").unwrap(),
        &|zip| std::fs::remove_file(zip).unwrap(),
    ];
    for damage in damage {
        let (tour, id) = world.changed(&phone);
        damage(&world.zip(id));
        world.answer(id, true);
        assert_eq!(world.state(&phone, id), failed("transfer_rejected"));
        assert!(!world.same_track(tour) && world.asks_nothing());
        assert!(!world.zip(id).exists() && world.row(id).answer.is_none());
        assert!(world.events().contains(&failure("transfer_rejected")));
        // "No" needs no package.
        let (_, id) = world.changed(&phone);
        damage(&world.zip(id));
        world.answer(id, false);
        assert_eq!(world.state(&phone, id), done(0));
    }
}

#[test]
fn failed_recreate_still_asks_after_no() {
    let world = World::new("failed-recreate");
    let phone = world.phone();
    let (tour, id) = world.deleted(&phone);
    world
        .storage()
        .save_transfer_declined(tour, "kept")
        .unwrap();
    let db = rusqlite::Connection::open(world.dir.join("base/app.sqlite")).unwrap();
    db.execute_batch(
        "CREATE TRIGGER refuse BEFORE INSERT ON tracks
         BEGIN SELECT RAISE(ABORT, 'expected in this test'); END",
    )
    .unwrap();
    world.answer(id, true);
    db.execute_batch("DROP TRIGGER refuse").unwrap();
    assert_eq!(world.question().upload_id, id);
    let presence = || world.storage().track_presence(tour).unwrap();
    assert_eq!(presence(), Presence::Deleted);
    for photo in World::media_ids(&world.trail, tour) {
        assert!(world.storage().media_known(photo).unwrap());
    }
    assert!(world.declined(tour) && world.media_files().is_empty());

    world.answer(id, false);
    assert_eq!(world.state(&phone, id), kind("deleted_in_base"));
    assert_eq!(world.compare(&phone, tour), CompareState::Deleted);
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state["kind"], "waiting");
    assert_eq!(world.question().kind, QuestionKind::Deleted);
    assert!(world.tours().is_empty());
    world.answer(id, true);
    assert!(world.same_track(tour) && world.same_media(tour));
}

#[test]
fn newer_package_supersedes_question() {
    let mut world = World::new("supersedes");
    let (phone, second) = (world.phone(), world.phone());
    let (tour, first) = world.changed(&phone);

    // A broken newer one leaves the question alone.
    let package = world.package(tour);
    let mut broken = package.clone();
    broken[100] ^= 1;
    let id = world.begin(&second, tour, &package);
    world.put(&second, id, &broken);
    world.finish(&second, id);
    world.idle();
    assert_eq!(world.state(&second, id), failed("transfer_rejected"));
    let id = world.send(&second, tour, b"not a package");
    world.idle();
    assert_eq!(world.state(&second, id), failed("transfer_rejected"));
    let id = world.begin(&second, tour, &package);
    world.put(&second, id, &package);
    world.set_free(0);
    world.finish(&second, id);
    world.idle();
    assert_eq!(world.state(&second, id), failed("transfer_base_full"));
    assert_eq!(world.question().upload_id, first);
    world.set_free(1 << 40);
    world.events();

    // A good one supersedes it, from any device, but only about its tour.
    let (other, asked) = world.deleted(&phone);
    world.change(tour, Activity::Mtb);
    let (newer, state) = world.deliver(&second, tour);
    assert_eq!(state, waiting(0));
    assert_eq!(world.state(&phone, first), kind("superseded"));
    assert!(!world.zip(first).exists() && world.refuses_answer(first));
    let questions = world.receiver().questions().unwrap();
    let ids: Vec<Uuid> = questions.iter().map(|q| q.upload_id).collect();
    assert_eq!(ids, [asked, newer]);
    let events = world.events();
    assert_eq!(events[0], TransferEvent::Questions);
    world.answer(asked, true);
    assert!(world.same_track(other));

    // Created earlier but complete only now, it is the one that ends, and
    // changes nothing. Neither does a restart change which is newer.
    for restart in [false, true] {
        let only_there = world.photo(tour);
        world.change(tour, Activity::Bike);
        let package = world.package(tour);
        world.trail.delete_media(only_there).unwrap();
        let older = world.begin(&phone, tour, &package);
        world.put(&phone, older, &package);
        world.change(tour, Activity::Mtb);
        world.photo(tour);
        let (newer, state) = world.deliver(&second, tour);
        assert_eq!(state, waiting(0));
        let media = world.media_files();
        if restart {
            world.restart(false);
            world.finish(&phone, older);
            world.restart(true);
        } else {
            world.finish(&phone, older);
        }
        world.idle();
        assert_eq!(world.state(&phone, older), kind("superseded"));
        assert!(!world.zip(older).exists());
        assert_eq!(world.question().upload_id, newer);
        assert_eq!(world.media_files(), media);
    }
}

#[test]
fn queue_goes_by_creation() {
    let mut world = World::new("queue");
    let (phone, second, third) = (world.phone(), world.phone(), world.phone());
    let (tour, first) = world.changed(&phone);
    // A yes and two newer packages of the tour, the older of them completed
    // last, all not worked on yet.
    world.restart(false);
    let package = world.package(tour);
    let older = world.begin(&third, tour, &package);
    world.put(&third, older, &package);
    world.change(tour, Activity::Mtb);
    let newer = world.send(&second, tour, &world.package(tour));
    world.finish(&third, older);
    world.receiver().answer_question(first, true).unwrap();
    assert!(!world.receiver().wait_idle(Duration::from_millis(1)));
    world.restart(true);
    world.idle();
    assert_eq!(world.state(&phone, first), done(0));
    // By then Base had the track of the second.
    assert_eq!(world.state(&third, older), done(0));
    assert_eq!(world.state(&second, newer), waiting(0));
    assert_eq!(world.question().upload_id, newer);

    // A yes that comes while a newer package is being imported, before that
    // supersedes the question, is not carried out any more.
    world.change(tour, Activity::Other);
    let gate = world.space.gate();
    let newest = world.send(&phone, tour, &world.package(tour));
    gate.wait();
    world.receiver().answer_question(newer, true).unwrap();
    drop(gate);
    world.idle();
    assert_eq!(world.state(&second, newer), kind("superseded"));
    assert!(!world.zip(newer).exists() && world.row(newer).answer.is_none());
    assert_eq!(world.state(&phone, newest), waiting(0));
    assert_eq!(world.question().upload_id, newest);
    let in_base = || world.base().tour_marks(tour).unwrap().sections[1].activity;
    assert_eq!(in_base(), Activity::Bike);

    // Not even if the newer package has nothing to ask about.
    world.change(tour, Activity::Bike);
    let gate = world.space.gate();
    let last = world.send(&third, tour, &world.package(tour));
    gate.wait();
    world.receiver().answer_question(newest, true).unwrap();
    drop(gate);
    world.idle();
    assert_eq!(world.state(&third, last), done(0));
    assert_eq!(world.state(&phone, newest), kind("superseded"));
    assert_eq!(in_base(), Activity::Bike);
    assert!(world.asks_nothing());
}

#[test]
fn question_survives_restart_and_device_removal() {
    let mut world = World::new("survives");
    let phone = world.phone();
    let (changed, first) = world.changed(&phone);
    let (deleted, second) = world.deleted(&phone);
    let questions = world.receiver().questions().unwrap();
    assert_eq!(questions.len(), 2);
    world
        .receiver()
        .remove_device(phone.code.device_id)
        .unwrap();
    assert_eq!(world.receiver().questions().unwrap(), questions);
    world.restart(true);
    world.idle();
    world.receiver().clean_up(i64::MAX).unwrap();
    assert_eq!(world.receiver().questions().unwrap(), questions);
    assert!(world.zip(first).exists() && world.zip(second).exists());
    world.events();

    world.answer(first, true);
    // There is no device any more whose last time could change.
    let events = world.events();
    assert_eq!(
        events,
        [TransferEvent::Questions, received(changed, 0, 0, false)]
    );
    world.answer(second, true);
    assert!(world.same_track(changed) && world.same_track(deleted));
    assert!(world.same_media(changed) && world.same_media(deleted));
    assert_eq!(world.stored(first), done(0));
    assert!(world.receiver().devices().unwrap().is_empty());
}

#[test]
fn missing_media_are_counted() {
    let world = World::new("missing");
    let phone = world.phone();
    let tour = world.tour();
    world.photo(tour);
    let whole = world.package(tour);
    let marks = world.trail.tour_marks(tour).unwrap();
    let lost = format!("fotos/{}", marks.media[0]);
    let package = with_entry(&whole, &lost, None);
    let id = world.send(&phone, tour, &package);
    world.idle();
    assert_eq!(world.state(&phone, id), done(1));
    assert_eq!(world.events()[0], received(tour, 1, 1, true));

    // Those Base deleted are not missing.
    let kept = World::media_ids(world.base(), tour);
    for id in kept {
        world.base().delete_media(id).unwrap();
    }
    let id = world.send(&phone, tour, &package);
    world.idle();
    assert_eq!(world.state(&phone, id), done(1));

    // Also while and after a question.
    world.change(tour, Activity::Bike);
    let package = with_entry(&world.package(tour), &lost, None);
    for (yes, state) in [(false, done(1)), (true, done(1))] {
        if yes {
            world.storage().delete_transfer_declined(tour).unwrap();
        }
        let id = world.send(&phone, tour, &package);
        world.idle();
        assert_eq!(world.state(&phone, id), waiting(1));
        world.answer(id, yes);
        assert_eq!(world.state(&phone, id), state);
    }
    let id = world.send(&phone, tour, &whole);
    world.idle();
    assert_eq!(world.state(&phone, id), waiting(0));
}

#[test]
fn bad_checksum_or_tour_id_is_rejected() {
    let world = World::new("rejected");
    let phone = world.phone();
    let tour = world.tour();
    let package = world.package(tour);
    let rejected = |id: Uuid| {
        world.idle();
        assert_eq!(world.state(&phone, id), failed("transfer_rejected"));
        assert_eq!(world.events(), [failure("transfer_rejected")]);
        assert_eq!(world.errors().len(), 1);
        assert!(world.tours().is_empty() && world.media_files().is_empty());
        assert!(world.zip(id).symlink_metadata().is_err());
        assert_eq!(world.receiver().devices().unwrap()[0].last_sent_at_ms, None);
    };

    // Another checksum than announced, although it is a good package.
    let photo = world.photo(tour);
    let id = world.announce(&phone, tour, package.len(), sha256(b"other"));
    world.put(&phone, id, &package);
    world.finish(&phone, id);
    rejected(id);

    // The package of another tour, under this id.
    rejected(world.send(&phone, Uuid::now_v7(), &package));
    for broken in [
        b"not a package".to_vec(),
        with_entry(&package, "tour.json", None),
        with_entry(&package, "track.gpx", Some(b"<gpx")),
    ] {
        rejected(world.send(&phone, tour, &broken));
    }
    // An entry whose checksum is wrong.
    let content = world.trail.media_path(photo).unwrap();
    let content = std::fs::read(content).unwrap();
    let mut damaged = world.package(tour);
    let at = damaged
        .windows(content.len())
        .position(|bytes| bytes == content)
        .expect("photos are not compressed");
    damaged[at] ^= 1;
    rejected(world.send(&phone, tour, &damaged));

    // Neither another size nor anything but a file is even read.
    #[cfg(unix)]
    for longer in [false, true] {
        let mut kept = World::new("rejected-file");
        let phone = kept.phone();
        kept.restart(false);
        let id = kept.send(&phone, tour, &package);
        let zip = kept.zip(id);
        if longer {
            let mut file = std::fs::OpenOptions::new().append(true).open(&zip).unwrap();
            file.write_all(b"x").unwrap();
        } else {
            let target = kept.dir.join("target.zip");
            std::fs::rename(&zip, &target).unwrap();
            std::os::unix::fs::symlink(&target, &zip).unwrap();
        }
        kept.restart(true);
        kept.idle();
        assert_eq!(kept.state(&phone, id), failed("transfer_rejected"));
        assert!(zip.symlink_metadata().is_err() && kept.tours().is_empty());
    }
}

#[test]
fn inflated_size_is_refused() {
    let world = World::new("inflated");
    let phone = world.phone();
    let tour = world.tour();
    let package = world.package(tour);
    let nothing = || world.tours().is_empty() && world.media_files().is_empty();

    // Just below 4 GiB, with 4 GiB free.
    world.set_free(4 * GIB);
    let id = world.send(&phone, tour, &declare(&package, u32::MAX - 1));
    world.idle();
    assert_eq!(world.state(&phone, id), failed("transfer_base_full"));
    assert!(nothing() && !world.zip(id).exists());
    assert_eq!(world.events(), [failure("transfer_base_full")]);
    world.set_free(1 << 40);

    // More than it says.
    let larger = declare(&package, 5);
    let id = world.send(&phone, tour, &larger);
    world.idle();
    assert_eq!(world.state(&phone, id), failed("transfer_rejected"));
    assert!(nothing());
    let file = world.dir.join("tour.zip");
    std::fs::write(&file, &larger).unwrap();
    let imported = world.base().import_tour(&file, ImportMode::Default);
    assert!(imported.is_err() && nothing(), "{imported:?}");

    // The tour can be sent again.
    assert_eq!(world.deliver(&phone, tour).1, done(0));
}

#[test]
fn passing_errors_and_panics_end_the_upload() {
    let world = World::new("passing");
    let phone = world.phone();
    let tour = world.tour();
    world.set_free(u64::MAX - 1);
    let package = world.package(tour);
    let id = world.begin(&phone, tour, &package);
    world.put(&phone, id, &package);
    world.set_free(u64::MAX);
    world.finish(&phone, id);
    world.idle();
    assert_eq!(world.state(&phone, id), failed("transfer_internal"));
    assert_eq!(world.events(), [failure("transfer_internal")]);
    assert!(!world.zip(id).exists());
    world.set_free(1 << 40);

    *world.space.hook.lock().unwrap() = Some(Box::new(|| panic!("expected in this test")));
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state, failed("transfer_internal"));
    assert_eq!(world.errors().len(), 2);
    assert!(world.tours().is_empty() && !world.zip(id).exists());

    // A listener that panics changes nothing, and is told of the rest.
    *world.events.hook.lock().unwrap() = Some(Box::new(|_| panic!("expected in this test")));
    world.events();
    world.deliver(&phone, tour);
    assert_eq!(world.tours(), [tour]);
    assert_eq!(world.events().len(), 2);
}

#[test]
fn restart_imports_once_and_cleans_parts() {
    let mut world = World::new("restart");
    let phone = world.phone();
    let media = world.dir.join("base/media");
    let nothing_twice = |world: &World, tour: Uuid| {
        assert_eq!(world.tours().iter().filter(|id| **id == tour).count(), 1);
        assert!(world.same_media(tour));
    };

    // It ended before the import, while unpacking.
    world.restart(false);
    let tour = world.tour();
    let id = world.send(&phone, tour, &world.package(tour));
    assert_eq!(world.state(&phone, id), importing());
    for name in ["x.part", "x.part.jpg", "part"] {
        std::fs::write(media.join(name), b"x").unwrap();
    }
    std::fs::create_dir_all(media.join("dir.part")).unwrap();
    std::fs::write(media.join("dir.part/x.part"), b"x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(media.join("part"), media.join("link.part")).unwrap();
    world.restart(true);
    world.idle();
    assert_eq!(world.state(&phone, id), done(0));
    nothing_twice(&world, tour);
    assert!(!media.join("x.part").exists());
    for name in ["x.part.jpg", "part", "dir.part/x.part"] {
        assert!(media.join(name).exists(), "{name}");
    }
    assert!(!cfg!(unix) || media.join("link.part").symlink_metadata().is_ok());

    // After each import, before its result was stored: the same again.
    let (known, changed) = (world.tour(), world.tour());
    world.deliver(&phone, known);
    world.photo(known);
    world.deliver(&phone, changed);
    world.change(changed, Activity::Bike);
    world.photo(changed);
    for (tour, result) in [
        (world.tour(), done(0)),
        (known, done(0)),
        (changed, waiting(0)),
    ] {
        world.restart(false);
        let package = world.package(tour);
        let id = world.send(&phone, tour, &package);
        let before = world.row(id);
        world.restart(true);
        world.idle();
        assert_eq!(world.state(&phone, id), result);
        let files = world.media_files();
        for _ in 0..2 {
            world.stop();
            std::fs::write(world.zip(id), &package).unwrap();
            world.storage().save_transfer_upload(&before).unwrap();
            world.start(true);
            world.idle();
            assert_eq!(world.state(&phone, id), result);
            assert_eq!(world.media_files(), files);
            nothing_twice(&world, tour);
            assert_eq!(world.zip(id).exists(), result == waiting(0));
        }
    }

    // After each yes was stored, and again after it was carried out.
    let ask = world.question().upload_id;
    let (recreated, deleted) = world.deleted(&phone);
    for (tour, id) in [(changed, ask), (recreated, deleted)] {
        let package = std::fs::read(world.zip(id)).unwrap();
        world.restart(false);
        world.receiver().answer_question(id, true).unwrap();
        assert!(world.refuses_answer(id));
        let before = world.row(id);
        assert!(before.answer.is_some());
        world.restart(true);
        world.idle();
        for again in [true, false] {
            assert_eq!(world.state(&phone, id), done(0));
            assert!(world.same_track(tour) && world.row(id).answer.is_none());
            nothing_twice(&world, tour);
            assert!(!world.zip(id).exists());
            if again {
                world.stop();
                std::fs::write(world.zip(id), &package).unwrap();
                world.storage().save_transfer_upload(&before).unwrap();
                world.start(true);
                world.idle();
            }
        }
    }

    // After the result was stored, before the package was deleted.
    world.stop();
    std::fs::write(world.zip(id), b"x").unwrap();
    world.start(true);
    assert!(!world.zip(id).exists());
    assert_eq!(world.state(&phone, id), done(0));
    assert!(world.asks_nothing() && world.errors().is_empty());
}

#[test]
fn two_devices_are_imported_one_by_one() {
    let world = World::new("two-devices");
    let (one, two) = (world.phone(), world.phone());
    let (first, early, late) = (world.tour(), world.tour(), world.tour());
    let gate = world.space.gate();
    let blocking = world.send(&one, first, &world.package(first));
    gate.wait();
    // Complete in another order than they were created in.
    let (early_package, late_package) = (world.package(early), world.package(late));
    let early_id = world.begin(&one, early, &early_package);
    let late_id = world.send(&two, late, &late_package);
    world.put(&one, early_id, &early_package);
    world.finish(&one, early_id);
    for (phone, id) in [(&one, blocking), (&one, early_id), (&two, late_id)] {
        assert_eq!(world.state(phone, id), importing());
    }
    assert_eq!(world.space.asked.load(Ordering::SeqCst), 1);
    assert!(!world.receiver().wait_idle(Duration::from_millis(1)));
    drop(gate);
    world.idle();
    let order: Vec<Uuid> = world
        .events()
        .into_iter()
        .filter_map(|event| match event {
            TransferEvent::Received { track_id, .. } => Some(track_id),
            _ => None,
        })
        .collect();
    assert_eq!(order, [first, early, late]);
    assert_eq!(world.tours().len(), 3);
}

#[test]
fn nothing_touches_what_is_being_imported() {
    let world = World::new("untouched");
    let (phone, other) = (world.phone(), world.phone());
    let tour = world.tour();
    let package = world.package(tour);
    let gate = world.space.gate();
    let id = world.send(&phone, tour, &package);
    gate.wait();
    let row = world.row(id);
    world.receiver().clean_up(i64::MAX).unwrap();
    assert_eq!(world.begin(&phone, tour, &package), id);
    world.put(&phone, id, &package);
    world.finish(&phone, id);
    let target = format!("{UPLOADS}/{id}");
    assert_eq!(world.request(&phone, "DELETE", &target, b"").0, 409);
    let partial = world.begin(&phone, Uuid::now_v7(), b"abc");
    world.put(&phone, partial, b"a");
    assert!(world.refuses_answer(id));
    // Everything the other device does works, too.
    assert_ne!(world.begin(&other, tour, &package), id);
    world
        .receiver()
        .remove_device(phone.code.device_id)
        .unwrap();
    assert!(!world.part(partial).exists());
    assert_eq!(world.row(id), row);
    assert!(std::fs::read(world.zip(id)).unwrap() == package);
    world.events();
    drop(gate);
    world.idle();
    assert_eq!(world.stored(id), done(0));
    assert_eq!(world.events(), [received(tour, 1, 0, true)]);
    assert!(!world.zip(id).exists());

    // If its entry changed all the same, no result is stored.
    let tour = world.tour();
    let gate = world.space.gate();
    let id = world.send(&other, tour, &world.package(tour));
    gate.wait();
    let changed = UploadRow {
        updated_at: 1,
        ..world.row(id)
    };
    world.storage().save_transfer_upload(&changed).unwrap();
    drop(gate);
    world.idle();
    assert_eq!(world.row(id), changed);
    assert!(world.zip(id).exists() && !world.errors().is_empty());
}

#[test]
fn recording_goes_on_during_import() {
    let world = World::new("recording");
    let phone = world.phone();
    let tour = world.tour();
    world.base().start_recording(Activity::Hike).unwrap();
    let mut time = T0;
    let mut walk = || {
        for _ in 0..5 {
            time += 10_000;
            world.base().handle_fix(Fix {
                lat: 47.0 + (time - T0) as f64 * 1e-8,
                lon: 11.0,
                ele: None,
                time_ms: time,
                h_accuracy_m: Some(4.0),
                speed_mps: None,
                course_deg: None,
            });
        }
    };
    walk();
    let gate = world.space.gate();
    let id = world.send(&phone, tour, &world.package(tour));
    gate.wait();
    walk();
    let points = |world: &World| world.base().recording_line().concat().len();
    assert_eq!(points(&world), 10);
    assert_eq!(world.state(&phone, id), importing());
    drop(gate);
    world.idle();
    assert_eq!(world.state(&phone, id), done(0));
    walk();
    assert_eq!(points(&world), 15);
    let recorded = world.base().stop_recording().unwrap().unwrap().id;
    let tours: HashSet<Uuid> = world.tours().into_iter().collect();
    assert_eq!(tours, HashSet::from([tour, recorded]));
}

#[test]
fn import_goes_on_after_end_sessions() {
    let mut world = World::new("end-sessions");
    let phone = world.phone();
    let tour = world.tour();
    let gate = world.space.gate();
    let id = world.send(&phone, tour, &world.package(tour));
    gate.wait();
    world.receiver().end_sessions();
    drop(gate);
    world.idle();
    assert_eq!(world.state(&phone, id), done(0));

    // Dropping the receiver waits for nobody; what runs is finished, the rest
    // is for the next one.
    let (running, queued) = (world.tour(), world.tour());
    let gate = world.space.gate();
    let running_id = world.send(&phone, running, &world.package(running));
    gate.wait();
    let queued_id = world.send(&phone, queued, &world.package(queued));
    let (told, events) = mpsc::channel();
    *world.events.hook.lock().unwrap() = Some(Box::new(move |event| {
        let _ = told.send(event);
    }));
    world.receiver = None;
    assert_eq!(world.stored(running_id), importing());
    drop(gate);
    assert_eq!(
        events.recv_timeout(LONG).unwrap(),
        received(running, 1, 0, true)
    );
    assert_eq!(world.stored(running_id), done(0));
    let receiver = world.base().receiver(world.space.options()).unwrap();
    assert!(receiver.wait_idle(LONG));
    assert_eq!(world.stored(queued_id), done(0));
    assert_eq!(world.tours().len(), 3);
    assert_eq!(world.space.asked.load(Ordering::SeqCst), 3);
}

// --- accounts -------------------------------------------------------------------

#[test]
fn tour_goes_to_who_paired_the_phone() {
    let world = World::new("owner");
    let server = common::accounts_server("receive-owner");
    let kim = common::join(world.base(), &server, "kim");
    let phone = world.phone();
    assert_eq!(world.receiver().devices().unwrap().len(), 1);
    world.base().lock().unwrap();
    let alex = common::join(world.base(), &server, "alex");
    assert_eq!(world.receiver().devices().unwrap(), []);

    let tour = world.tour();
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state, done(0));
    assert!(world.tours().is_empty());
    let events = world.events();
    let told = events.iter().find_map(|event| match event {
        TransferEvent::Received {
            track_id, owner, ..
        } => Some((*track_id, *owner)),
        _ => None,
    });
    assert_eq!(told, Some((tour, Some(kim.user_id))));
    assert_eq!(world.row(id).owner, Some(kim.user_id));

    // A question is for the one who paired the phone, too.
    world.change(tour, Activity::Bike);
    let (id, state) = world.deliver(&phone, tour);
    assert_eq!(state, waiting(0));
    assert!(world.asks_nothing());
    assert!(world.receiver().answer_question(id, true).is_err());

    world.base().lock().unwrap();
    let password = common::ACCOUNT_PASSWORD;
    world.base().unlock(kim.user_id, password).unwrap();
    assert_eq!(world.tours(), [tour]);
    assert_eq!(world.question().upload_id, id);
    world.answer(id, true);
    assert!(world.same_track(tour));
    world.base().lock().unwrap();
    world.base().unlock(alex.user_id, password).unwrap();
    assert!(world.tours().is_empty());
}

#[test]
fn receiving_works_while_signed_out() {
    let mut world = World::new("signed-out");
    let server = common::accounts_server("receive-signed-out");
    let kim = common::join(world.base(), &server, "kim");
    let phone = world.phone();
    world.base().lock().unwrap();
    let first = world.tour();
    assert_eq!(world.deliver(&phone, first).1, done(0));
    // Opened again, nobody is signed in.
    world.restart(true);
    let second = world.tour();
    assert_eq!(world.deliver(&phone, second).1, done(0));
    assert_eq!(world.compare(&phone, second), CompareState::Complete);
    assert!(world.tours().is_empty());
    world
        .base()
        .unlock(kim.user_id, common::ACCOUNT_PASSWORD)
        .unwrap();
    let mut expected = vec![first, second];
    expected.sort();
    let mut tours = world.tours();
    tours.sort();
    assert_eq!(tours, expected);
    assert_eq!(world.errors(), Vec::<String>::new());
}

#[test]
fn pairing_needs_someone_signed_in() {
    let world = World::new("pairing-account");
    // Without accounts as before.
    world.phone();
    let server = common::accounts_server("receive-pairing");
    common::join(world.base(), &server, "kim");
    world.phone();
    world.base().lock().unwrap();
    let refused = world.receiver().start_pairing(ADDRESS, T0).unwrap_err();
    assert_eq!(refused.code(), "account_not_signed_in");
}

#[test]
fn an_open_code_ends_when_the_scope_changes() {
    let world = World::new("code-scope");
    let server = common::accounts_server("receive-code-scope");
    let no_devices = |world: &World| {
        let devices = world.storage().transfer_devices_of_all_owners().unwrap();
        assert_eq!(devices, []);
    };
    // Made without accounts, the first sign-in ends it.
    let pairing = world.receiver().start_pairing(ADDRESS, T0).unwrap();
    let phone = Phone::new(pairing.code);
    let mut early = phone.connect(world.receiver(), T0).unwrap();
    let kim = common::join(world.base(), &server, "kim");
    assert_eq!(early.pair_as(world.receiver(), "iPhone", T0).status, 401);
    assert_eq!(phone.refused(world.receiver(), T0).0, 401);
    no_devices(&world);

    // Made by kim, locking ends it; so does unlocking.
    for change in ["lock", "unlock"] {
        if change == "unlock" {
            world.base().lock().unwrap();
            world
                .base()
                .unlock(kim.user_id, common::ACCOUNT_PASSWORD)
                .unwrap();
        }
        let pairing = world.receiver().start_pairing(ADDRESS, T0).unwrap();
        let phone = Phone::new(pairing.code);
        let mut early = phone.connect(world.receiver(), T0).unwrap();
        match change {
            "lock" => world.base().lock().unwrap(),
            _ => {
                world
                    .base()
                    .unlock(kim.user_id, common::ACCOUNT_PASSWORD)
                    .unwrap();
            }
        }
        let reply = early.pair_as(world.receiver(), "iPhone", T0);
        assert_eq!(reply.status, 401, "{change}");
        no_devices(&world);
    }
}
