//! Flights sent by devices: what Base says it has, and how it takes them in.
//! All flights are invented, over the Atlantic at 45.5° N, 20° W.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use common::phone::{ADDRESS, Phone};
use common::{open_with, temp_dir};
use core_app::wire::{BeginUpload, KIND_FLIGHT, KIND_TOUR, flight_target, sha256};
use core_app::{
    App, AppListener, FLIGHTS_DIR, FlightChange, FlightMode, ItemKind, MAX_IGC_BYTES, QuestionKind,
    Receiver, ReceiverOptions, RecordingStatus, TransferEvent, recording_id,
};
use core_location::{Fix, SourceStatus};
use core_storage::{Storage, UploadRow};
use serde_json::{Value, json};
use uuid::Uuid;

/// Later than the real time, which counts when a receiver is opened.
const T0: i64 = 4_000_000_000_000;
/// How long Base keeps an unfinished upload.
const PARTIAL_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const LONG: Duration = Duration::from_secs(60);
const UPLOADS: &str = "/transfer/v1/uploads";
const SKY: &str = "iPhone von T (Sky)";

fn fixture(name: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/flights");
    fs::read(path.join(name)).unwrap()
}

fn gaggle() -> Vec<u8> {
    fixture("gaggle.igc")
}

/// Another recording of the flight in `gaggle.igc`.
fn second() -> Vec<u8> {
    fixture("second.igc")
}

/// A recording that does not move, with a point every 10 s between these
/// seconds after 13:00 UTC on 2026-11-14, and these header lines.
fn still(from_s: u32, to_s: u32, header: &str) -> Vec<u8> {
    let mut igc = format!("HFDTE141126\r\n{header}");
    for s in (from_s..=to_s).step_by(10) {
        let (h, m, s) = (13 + s / 3600, s / 60 % 60, s % 60);
        igc += &format!("B{h:02}{m:02}{s:02}4530000N02000000WA0000001480\r\n");
    }
    igc.into_bytes()
}

fn id_of(igc: &[u8]) -> Uuid {
    recording_id(&sha256(igc))
}

/// Keeps what it is told.
#[derive(Default)]
struct Events {
    transfers: Mutex<Vec<TransferEvent>>,
}

impl AppListener for Events {
    fn on_position(&self, _: &Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &SourceStatus) {}
    fn on_error(&self, _: &str) {}
    fn on_transfer(&self, event: &TransferEvent) {
        self.transfers.lock().unwrap().push(event.clone());
    }
}

/// A Base with its own folder, removed at the end.
struct Base {
    dir: PathBuf,
    app: Option<App>,
    receiver: Option<Arc<Receiver>>,
    events: Arc<Events>,
}

impl Drop for Base {
    fn drop(&mut self) {
        self.stop();
        let _ = fs::remove_dir_all(&self.dir);
    }
}

impl Base {
    fn new(name: &str) -> Base {
        let mut base = Base {
            dir: temp_dir(&format!("receive-flights-{name}")),
            app: None,
            receiver: None,
            events: Arc::default(),
        };
        base.start(true);
        base
    }

    /// Opens Base. Without imports it stores what arrives and what is
    /// answered, as if it ended right after.
    fn start(&mut self, imports: bool) {
        let app = open_with(&self.dir, self.events.clone());
        let options = ReceiverOptions {
            free_space: Arc::new(|_| Ok(1 << 40)),
        };
        let receiver = if imports {
            app.receiver(options)
        } else {
            app.receiver_without_imports(options)
        };
        self.receiver = Some(receiver.unwrap());
        self.app = Some(app);
    }

    fn stop(&mut self) {
        self.receiver = None;
        self.app = None;
    }

    fn restart(&mut self, imports: bool) {
        self.stop();
        self.start(imports);
    }

    fn app(&self) -> &App {
        self.app.as_ref().unwrap()
    }

    fn receiver(&self) -> &Arc<Receiver> {
        self.receiver.as_ref().unwrap()
    }

    fn idle(&self) {
        assert!(self.receiver().wait_idle(LONG), "still importing");
    }

    /// The events since the last call.
    fn events(&self) -> Vec<TransferEvent> {
        std::mem::take(&mut *self.events.transfers.lock().unwrap())
    }

    fn flights_received(&self) -> Vec<TransferEvent> {
        let events = self.events();
        let received = |e: &TransferEvent| matches!(e, TransferEvent::FlightReceived { .. });
        events.into_iter().filter(received).collect()
    }

    /// The database, seen from outside.
    fn storage(&self) -> Storage {
        Storage::open(&self.dir.join("app.sqlite")).unwrap()
    }

    fn row(&self, id: Uuid) -> UploadRow {
        self.storage().transfer_upload(id).unwrap().unwrap()
    }

    fn package(&self, id: Uuid) -> PathBuf {
        self.dir.join(format!("incoming/{id}.zip"))
    }

    fn original(&self, igc: &[u8]) -> PathBuf {
        self.dir
            .join(FLIGHTS_DIR)
            .join(format!("{}.igc", id_of(igc)))
    }

    fn flights(&self) -> Vec<Uuid> {
        let flights = self.app().tours_overview().unwrap().flights;
        flights.into_iter().map(|flight| flight.id).collect()
    }

    /// Start of the flight of a recording, as Base has it.
    fn start_ms(&self, igc: &[u8]) -> i64 {
        let row = self.storage().recording(id_of(igc)).unwrap().unwrap();
        row.times().0
    }

    // --- the device -----------------------------------------------------------

    fn phone(&self, name: &str) -> Phone {
        let pairing = self.receiver().start_pairing(ADDRESS, T0).unwrap();
        let phone = Phone::new(pairing.code);
        let mut session = phone.connect(self.receiver(), T0).unwrap();
        let reply = session.pair_as(self.receiver(), name, T0);
        assert_eq!(session.signed(&reply), (200, json!({})));
        self.events();
        phone
    }

    fn sky(&self) -> Phone {
        self.phone(SKY)
    }

    fn request(&self, phone: &Phone, method: &str, target: &str, body: &[u8]) -> (u16, Value) {
        let mut session = phone.connect(self.receiver(), T0).unwrap();
        let reply = session.request(self.receiver(), method, target, body, T0);
        session.signed(&reply)
    }

    fn compare(&self, phone: &Phone, recording: Uuid) -> (u16, Value) {
        self.request(phone, "GET", &flight_target(recording), b"")
    }

    /// What Base says it has of a file.
    fn has(&self, phone: &Phone, igc: &[u8]) -> Value {
        let (status, reply) = self.compare(phone, id_of(igc));
        assert_eq!(status, 200, "{reply}");
        reply["state"].clone()
    }

    fn begin(&self, phone: &Phone, begin: &BeginUpload) -> (u16, Value) {
        let body = serde_json::to_vec(begin).unwrap();
        self.request(phone, "POST", UPLOADS, &body)
    }

    /// Sends a file and does not wait for its import.
    fn send_named(&self, phone: &Phone, igc: &[u8], name: Option<&str>) -> Uuid {
        let begin = announce(igc, name);
        let (status, reply) = self.begin(phone, &begin);
        assert_eq!(status, 200, "{reply}");
        let id: Uuid = reply["id"].as_str().unwrap().parse().unwrap();
        let target = format!("{UPLOADS}/{id}?offset=0");
        assert_eq!(self.request(phone, "PUT", &target, igc).0, 200);
        let finish = format!("{UPLOADS}/{id}/finish");
        let (status, reply) = self.request(phone, "POST", &finish, b"");
        assert_eq!((status, &reply["state"]), (200, &kind("importing")));
        id
    }

    fn send(&self, phone: &Phone, igc: &[u8]) -> Uuid {
        self.send_named(phone, igc, None)
    }

    /// Sends a file and returns the state after its import.
    fn deliver(&self, phone: &Phone, igc: &[u8]) -> (Uuid, Value) {
        let id = self.send(phone, igc);
        self.idle();
        (id, self.state(phone, id))
    }

    fn state(&self, phone: &Phone, id: Uuid) -> Value {
        let (status, reply) = self.request(phone, "GET", &format!("{UPLOADS}/{id}"), b"");
        assert_eq!(status, 200, "{reply}");
        reply["state"].clone()
    }

    fn answer(&self, id: Uuid, yes: bool) {
        self.receiver().answer_question(id, yes).unwrap();
        self.idle();
    }
}

fn announce(igc: &[u8], name: Option<&str>) -> BeginUpload {
    BeginUpload {
        kind: KIND_FLIGHT.into(),
        item_id: id_of(igc),
        size: igc.len() as u64,
        sha256: sha256(igc),
        name: name.map(str::to_owned),
    }
}

fn kind(kind: &str) -> Value {
    json!({ "kind": kind })
}

fn done() -> Value {
    json!({ "kind": "done", "missing": 0 })
}

fn waiting() -> Value {
    json!({ "kind": "waiting", "missing": 0 })
}

fn failed(code: &str) -> Value {
    json!({ "kind": "failed", "code": code })
}

fn error(status: u16, code: &str) -> (u16, Value) {
    (status, json!({ "code": code }))
}

#[test]
fn compare_says_new_complete_and_deleted() {
    let base = Base::new("compare");
    let sky = base.sky();
    assert_eq!(base.has(&sky, &gaggle()), "new");
    base.app()
        .import_flight_bytes(&gaggle(), "a.igc", FlightMode::Default)
        .unwrap();
    assert_eq!(base.has(&sky, &gaggle()), "complete");

    // Without its original Base wants the file again, which brings it back.
    fs::remove_file(base.original(&gaggle())).unwrap();
    assert_eq!(base.has(&sky, &gaggle()), "new");
    base.app()
        .import_flight_bytes(&gaggle(), "a.igc", FlightMode::Default)
        .unwrap();
    assert_eq!(base.has(&sky, &gaggle()), "complete");

    // A changed original is no original either.
    fs::write(base.original(&gaggle()), b"x").unwrap();
    assert_eq!(base.has(&sky, &gaggle()), "new");
    base.app()
        .import_flight_bytes(&gaggle(), "a.igc", FlightMode::Default)
        .unwrap();

    let [flight] = base.flights()[..] else {
        panic!("{:?}", base.flights());
    };
    base.app().delete_track(flight).unwrap();
    assert_eq!(base.has(&sky, &gaggle()), "deleted");

    // Ids that are no ids are not found.
    let target = format!("/transfer/v1/flights/{}x", id_of(&gaggle()));
    assert_eq!(
        base.request(&sky, "GET", &target, b""),
        error(404, "not_found")
    );
    let body = announce(&gaggle(), None);
    let body = serde_json::to_vec(&body).unwrap();
    let target = flight_target(id_of(&gaggle()));
    assert_eq!(
        base.request(&sky, "GET", &target, &body),
        error(400, "bad_request")
    );
}

#[test]
fn a_sent_flight_is_imported_like_a_file() {
    let base = Base::new("imported");
    let sky = base.sky();
    let id = base.send_named(&sky, &gaggle(), Some("Sonntag.igc"));
    base.idle();
    assert_eq!(base.state(&sky, id), done());
    let [flight] = base.flights()[..] else {
        panic!("{:?}", base.flights());
    };
    let recording = base.storage().recording(id_of(&gaggle())).unwrap().unwrap();
    assert_eq!(recording.flight, Some(flight));
    assert_eq!(recording.file_name, "Sonntag.igc");
    assert_eq!(fs::read(base.original(&gaggle())).unwrap(), gaggle());
    assert_eq!(
        base.flights_received(),
        [TransferEvent::FlightReceived {
            recording: id_of(&gaggle()),
            flight: Some(flight),
            start_ms: base.start_ms(&gaggle()),
            device: SKY.into(),
            owner: None,
        }]
    );
    assert!(!base.package(id).exists());
    assert_eq!(base.has(&sky, &gaggle()), "complete");
    let device = &base.receiver().devices().unwrap()[0];
    assert_eq!(device.last_sent_at_ms, Some(T0));

    // Without a name it is called after its recording.
    let other = still(7200, 7800, "");
    assert_eq!(base.deliver(&sky, &other).1, done());
    let recording = base.storage().recording(id_of(&other)).unwrap().unwrap();
    assert_eq!(recording.file_name, format!("{}.igc", id_of(&other)));
    assert_eq!(base.flights().len(), 2);
}

#[test]
fn a_wrong_id_or_size_is_refused() {
    let base = Base::new("refused");
    let sky = base.sky();
    let igc = gaggle();
    let cases = [
        BeginUpload {
            item_id: id_of(&second()),
            ..announce(&igc, None)
        },
        BeginUpload {
            size: MAX_IGC_BYTES + 1,
            ..announce(&igc, None)
        },
        BeginUpload {
            size: 0,
            ..announce(&igc, None)
        },
    ];
    for begin in cases {
        assert_eq!(base.begin(&sky, &begin), error(400, "bad_request"));
    }
    assert!(base.storage().list_transfer_uploads().unwrap().is_empty());

    // Other bytes than announced.
    let mut other = igc.clone();
    let last = other.len() - 3;
    other[last] = b'9';
    let begin = announce(&igc, None);
    let (_, reply) = base.begin(&sky, &begin);
    let id: Uuid = reply["id"].as_str().unwrap().parse().unwrap();
    let target = format!("{UPLOADS}/{id}?offset=0");
    assert_eq!(base.request(&sky, "PUT", &target, &other).0, 200);
    let finish = format!("{UPLOADS}/{id}/finish");
    assert_eq!(base.request(&sky, "POST", &finish, b"").0, 200);
    base.idle();
    assert_eq!(base.state(&sky, id), failed("transfer_rejected"));
    assert!(base.app().list_tracks().unwrap().is_empty());
    assert!(!base.original(&igc).exists() && !base.original(&other).exists());
}

#[test]
fn a_damaged_file_fails_without_question() {
    let base = Base::new("damaged");
    let sky = base.sky();
    let no_date = b"B1300004530000N02000000WA0000001480\r\n".to_vec();
    let (id, state) = base.deliver(&sky, &no_date);
    assert_eq!(state, failed("flight_no_date"));
    let failure = TransferEvent::Failed {
        device: SKY.into(),
        code: "flight_no_date".into(),
        owner: None,
    };
    assert!(base.events().contains(&failure));
    assert!(base.receiver().questions().unwrap().is_empty());
    assert!(base.flights().is_empty());
    assert!(!base.package(id).exists());

    let one_point = still(0, 0, "");
    let (_, state) = base.deliver(&sky, &one_point);
    assert_eq!(state, failed("flight_too_few_points"));
    assert!(base.receiver().questions().unwrap().is_empty());
}

#[test]
fn same_flight_does_not_make_the_device_wait() {
    let base = Base::new("same");
    let sky = base.sky();
    assert_eq!(base.deliver(&sky, &gaggle()).1, done());
    base.events();
    assert_eq!(base.deliver(&sky, &second()).1, done());
    let events = base.events();
    let received = TransferEvent::FlightReceived {
        recording: id_of(&second()),
        flight: None,
        start_ms: base.start_ms(&second()),
        device: SKY.into(),
        owner: None,
    };
    assert!(events.contains(&received), "{events:?}");
    assert!(events.contains(&TransferEvent::Questions), "{events:?}");
    let overview = base.app().tours_overview().unwrap();
    assert_eq!(overview.questions.len(), 1);
    assert_eq!(overview.questions[0].recording, id_of(&second()));
    assert!(base.receiver().questions().unwrap().is_empty());
    assert_eq!(base.has(&sky, &second()), "complete");

    // The same file again changes nothing and tells nothing.
    assert_eq!(base.deliver(&sky, &second()).1, done());
    assert!(base.flights_received().is_empty());
    assert_eq!(base.app().tours_overview().unwrap().questions.len(), 1);
}

#[test]
fn a_deleted_flight_is_asked_about() {
    let base = Base::new("deleted");
    let sky = base.sky();
    let igc = gaggle();
    assert_eq!(base.deliver(&sky, &igc).1, done());
    let old = base.flights()[0];
    base.events();
    let site = FlightChange::TakeoffSite("Sonnenkopf".into());
    base.app().change_flight(old, site).unwrap();
    base.app().delete_track(old).unwrap();
    let start_ms = base.start_ms(&igc);

    let ask = |base: &Base| {
        let (id, state) = base.deliver(&sky, &igc);
        assert_eq!(state, waiting());
        let questions = base.receiver().questions().unwrap();
        let [question] = questions.as_slice() else {
            panic!("{questions:?}");
        };
        assert_eq!(question.upload_id, id);
        assert_eq!(question.tour_id, id_of(&igc));
        assert_eq!(question.item, ItemKind::Flight);
        assert_eq!(question.kind, QuestionKind::Deleted);
        assert_eq!(
            (question.name.clone(), question.start_ms),
            (None, Some(start_ms))
        );
        assert_eq!(question.device, SKY);
        let json = serde_json::to_value(question).unwrap();
        assert_eq!(
            (&json["item"], &json["start_ms"]),
            (&json!("flight"), &json!(start_ms))
        );
        assert!(base.flights_received().is_empty());
        assert!(base.package(id).exists());
        id
    };

    let id = ask(&base);
    base.answer(id, false);
    assert_eq!(base.state(&sky, id), kind("deleted_in_base"));
    assert!(base.flights().is_empty());
    assert!(!base.package(id).exists());
    assert_eq!(base.has(&sky, &igc), "deleted");

    let id = ask(&base);
    base.answer(id, true);
    assert_eq!(base.state(&sky, id), done());
    let [new] = base.flights()[..] else {
        panic!("{:?}", base.flights());
    };
    assert_ne!(new, old);
    let detail = base.app().track_detail(new).unwrap().flight.unwrap();
    assert_eq!(detail.fields.takeoff_site, None);
    let received = base.flights_received();
    let expected = TransferEvent::FlightReceived {
        recording: id_of(&igc),
        flight: Some(new),
        start_ms,
        device: SKY.into(),
        owner: None,
    };
    assert_eq!(received, [expected]);
    assert!(base.receiver().questions().unwrap().is_empty());
    assert_eq!(base.has(&sky, &igc), "complete");
}

#[test]
fn a_waiting_flight_upload_survives_clean_up_and_restart() {
    let mut base = Base::new("survives");
    let sky = base.sky();
    let igc = gaggle();
    assert_eq!(base.deliver(&sky, &igc).1, done());
    base.app().delete_track(base.flights()[0]).unwrap();
    let (id, state) = base.deliver(&sky, &igc);
    assert_eq!(state, waiting());

    base.receiver().clean_up(T0 + PARTIAL_MS + 1).unwrap();
    assert!(base.package(id).exists());
    base.restart(true);
    base.idle();
    base.receiver().clean_up(T0 + 2 * PARTIAL_MS).unwrap();
    assert!(base.package(id).exists());
    assert_eq!(base.receiver().questions().unwrap().len(), 1);

    base.answer(id, true);
    assert_eq!(base.state(&sky, id), done());
    assert_eq!(base.flights().len(), 1);
    assert!(!base.package(id).exists());
}

#[test]
fn restart_during_import_makes_one_flight() {
    let mut base = Base::new("restart");
    let sky = base.sky();
    let igc = gaggle();

    // It ended before the import.
    base.restart(false);
    let id = base.send(&sky, &igc);
    assert_eq!(base.state(&sky, id), kind("importing"));
    let before = base.row(id);
    base.restart(true);
    base.idle();
    assert_eq!(base.state(&sky, id), done());
    assert_eq!(base.flights().len(), 1);

    // It ended after the import, before its result was stored.
    for _ in 0..2 {
        base.stop();
        fs::write(base.package(id), &igc).unwrap();
        base.storage().save_transfer_upload(&before).unwrap();
        base.start(true);
        base.idle();
        assert_eq!(base.state(&sky, id), done());
        assert_eq!(base.flights().len(), 1);
        assert!(!base.package(id).exists());
    }

    // Sent again.
    let (_, state) = base.deliver(&sky, &igc);
    assert_eq!(state, done());
    assert_eq!(base.flights().len(), 1);
}

#[test]
fn long_header_fields_are_cut() {
    let base = Base::new("long");
    let sky = base.sky();
    let long = "x".repeat(1000);
    let header =
        format!("HFPLTPILOTINCHARGE:{long}\r\nHFGTYGLIDERTYPE:{long}\r\nHFFTYFRTYPE:{long}\r\n");
    let igc = still(0, 600, &header);
    assert_eq!(base.deliver(&sky, &igc).1, done());
    let row = base.storage().recording(id_of(&igc)).unwrap().unwrap();
    for field in [row.pilot, row.glider, row.device] {
        assert_eq!(field.unwrap().chars().count(), 200);
    }
}

#[test]
fn an_older_base_refuses_flights() {
    let base = Base::new("older");
    let sky = base.sky();
    base.receiver().set_flights_refused(true);
    assert_eq!(
        base.compare(&sky, id_of(&gaggle())),
        error(404, "not_found")
    );
    let begin = announce(&gaggle(), None);
    assert_eq!(base.begin(&sky, &begin), error(400, "bad_request"));

    base.receiver().set_flights_refused(false);
    assert_eq!(base.has(&sky, &gaggle()), "new");
    assert_eq!(base.deliver(&sky, &gaggle()).1, done());
}

const GPX: &str = r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>Zugspitze</name><type>hike</type>
 <trkseg><trkpt lat="47.0" lon="11"><time>2027-01-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.001" lon="11"><time>2027-01-15T08:01:00Z</time></trkpt></trkseg>
 </trk></gpx>"#;

#[test]
fn trail_and_sky_send_at_the_same_time() {
    let base = Base::new("both");
    let trail_dir = base.dir.join("trail");
    fs::create_dir_all(&trail_dir).unwrap();
    let trail = open_with(&trail_dir, Arc::new(common::Listener));
    let tour = trail.import_gpx(GPX, None).unwrap()[0].id;
    let zip = trail_dir.join("tour.zip");
    trail.export_tour(tour, &zip, 0).unwrap();
    let package = fs::read(&zip).unwrap();

    let (phone, sky) = (base.phone("iPhone von T"), base.sky());
    let igc = gaggle();
    let ids = std::thread::scope(|scope| {
        let tour_sent = scope.spawn(|| {
            let begin = BeginUpload {
                kind: KIND_TOUR.into(),
                item_id: tour,
                size: package.len() as u64,
                sha256: sha256(&package),
                name: None,
            };
            let (status, reply) = base.begin(&phone, &begin);
            assert_eq!(status, 200, "{reply}");
            let id: Uuid = reply["id"].as_str().unwrap().parse().unwrap();
            let target = format!("{UPLOADS}/{id}?offset=0");
            assert_eq!(base.request(&phone, "PUT", &target, &package).0, 200);
            let finish = format!("{UPLOADS}/{id}/finish");
            assert_eq!(base.request(&phone, "POST", &finish, b"").0, 200);
            id
        });
        let flight_sent = scope.spawn(|| base.send(&sky, &igc));
        (tour_sent.join().unwrap(), flight_sent.join().unwrap())
    });
    base.idle();
    assert_eq!(base.state(&phone, ids.0), done());
    assert_eq!(base.state(&sky, ids.1), done());
    assert_eq!(base.flights().len(), 1);
    let tracks = base.app().list_tracks().unwrap();
    assert!(tracks.iter().any(|track| track.id == tour));
    assert_eq!(tracks.len(), 2);
}

// --- accounts -------------------------------------------------------------------

#[test]
fn flight_goes_to_who_paired_the_phone() {
    let base = Base::new("owner");
    let server = common::accounts_server("flights-owner");
    let kim = common::join(base.app(), &server, "kim");
    let sky = base.sky();
    base.app().lock().unwrap();
    let alex = common::join(base.app(), &server, "alex");

    let (id, state) = base.deliver(&sky, &gaggle());
    assert_eq!(state, done());
    assert!(base.flights().is_empty());
    let received = base.flights_received();
    let [TransferEvent::FlightReceived { owner, .. }] = &received[..] else {
        panic!("{received:?}");
    };
    assert_eq!(*owner, Some(kim.user_id));
    assert_eq!(base.row(id).owner, Some(kim.user_id));
    assert_eq!(base.has(&sky, &gaggle()), "complete");

    base.app().lock().unwrap();
    let password = common::ACCOUNT_PASSWORD;
    base.app().unlock(kim.user_id, password).unwrap();
    assert_eq!(base.flights().len(), 1);
    assert_eq!(fs::read(base.original(&gaggle())).unwrap(), gaggle());

    // The same file from a phone of another account is refused; nothing of
    // the first is lost.
    base.app().lock().unwrap();
    base.app().unlock(alex.user_id, password).unwrap();
    let alex_sky = base.phone("iPhone von A");
    let (_, state) = base.deliver(&alex_sky, &gaggle());
    assert_eq!(state["kind"], "failed", "{state}");
    assert!(base.flights().is_empty());
    assert_eq!(fs::read(base.original(&gaggle())).unwrap(), gaggle());
    base.app().lock().unwrap();
    base.app().unlock(kim.user_id, password).unwrap();
    assert_eq!(base.flights().len(), 1);
}
