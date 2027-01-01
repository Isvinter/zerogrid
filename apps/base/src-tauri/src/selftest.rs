//! Keeps the self-tests that import, change and delete tours, start a
//! build or publish regions, away from real data. Checked before anything is opened.
//!
//! Also the second device of the sync self-test (`OUTDOOR_SELFTEST_SYNC`): a
//! second app of the kind Trail in a folder of its own, which the page drives
//! through `selftest_peer`. It changes tours and saves routes, and with the
//! access of that app it sends and deletes flight recordings at the server as
//! Sky does (Trail itself leaves flights alone). It also makes gear and a
//! packing module and ticks the packing list of a route.
//!
//! And the test server of the messages self-test (`OUTDOOR_SELFTEST_MESSAGES`):
//! the `zerogrid-server` built next to Base, in the data folder on a free
//! local port, with three accounts. The same second device then signs in to
//! another account than Base and writes to it. The books self-test signs in
//! at the same server, see `book_selftest.rs`.

use std::ffi::{OsStr, OsString};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_app::testing::{LiveTiming, SyncTiming, set_live_timing, set_sync_timing};
use core_app::{
    App, AppKind, AppListener, Contact, LegSpec, MediaInput, MessageView, PlacePoint, PlanRequest,
    RecordingStatus, SignIn, flight_id_of, recording_id,
};
use core_location::Fix;
use core_pack::{Category, Conditions, GearInput, ModuleInput, ModuleItem};
use core_routing::{LatLon, Profile};
use core_storage::{MediaKind, MediaSource, Storage};
use core_sync::content::RecordingData;
use core_sync::items::{
    FileRef, Item, KIND_FLIGHT, KIND_RECORDING, PushOutcome, ROLE_IGC, sha_hex,
};
use core_sync::sync_client::SyncClient;
use flight_core::flight_recording::FlightRecording;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::DATA_DIR_ENV;
use crate::book_selftest::SELFTEST_BOOKS_ENV;
use crate::calendar_selftest::SELFTEST_CALENDAR_ENV;
use crate::commands::{
    SELFTEST_ACCOUNTS_ENV, SELFTEST_BODY_ENV, SELFTEST_CLOSE_ENV, SELFTEST_FLIGHTMAP_ENV,
    SELFTEST_FLIGHTS_ENV, SELFTEST_GEAR_ENV, SELFTEST_MESSAGES_ENV, SELFTEST_PACK_ENV,
    SELFTEST_PUBLISH_ENV, SELFTEST_STATS_ENV, SELFTEST_TOURS_ENV,
};
use crate::data_adoption::{CURRENT_DIR_NAME, LEGACY_DIR_NAME};
use crate::error::{CommandError, CommandResult};
use crate::library_selftest::SELFTEST_LIBRARY_ENV;
use crate::people_selftest::SELFTEST_PEOPLE_ENV;
use crate::photo_selftest::SELFTEST_PHOTOS_ENV;
use crate::review_selftest::SELFTEST_REVIEW_ENV;
use crate::share::blocking;
use crate::tour_check_selftest::SELFTEST_TOUR_CHECK_ENV;
use crate::tour_photos_selftest::SELFTEST_TOUR_PHOTOS_ENV;
use crate::transfer::{SELFTEST_PHASE_ENV, SELFTEST_TRANSFER_ENV};

/// Set to the address of a ZeroGrid server with accounts and sync, with
/// `OUTDOOR_SELFTEST_SYNC_CODE=<code>` an invitation for `alex`, to run the
/// sync self-test on start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_SYNC_ENV: &str = "OUTDOOR_SELFTEST_SYNC";
const SELFTEST_SYNC_CODE_ENV: &str = "OUTDOOR_SELFTEST_SYNC_CODE";
/// `account` or `tours`: which part the picture of `OUTDOOR_SNAPSHOT` shows.
const SELFTEST_SYNC_SHOT_ENV: &str = "OUTDOOR_SELFTEST_SYNC_SHOT";
/// The fixtures of the repository this program was compiled in.
pub(crate) const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures");
/// The login of the account of the sync self-test, see docs/ENTWICKELN.md.
const PEER_LOGIN: &str = "alex";

/// Where the build script keeps its files, see `region-builder`.
pub(crate) const BUILD_DATA_ENV: &str = "OUTDOOR_DATA";
const BUILD_SCRIPT_ENV: &str = "OUTDOOR_BUILD_SCRIPT";
const REPO_ENV: &str = "OUTDOOR_REPO";
/// The repository this program was compiled in.
const REPO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
const FAKE_BUILD: &str = "crates/region-builder/tests/fixtures/fake-build.sh";
/// More links than this in one path are taken for a loop.
const MAX_LINKS: usize = 40;

/// What decides whether these self-tests may run.
struct Setup {
    /// `OUTDOOR_DATA_DIR` and `OUTDOOR_DATA`.
    data: [(&'static str, Option<OsString>); 2],
    /// Where relative paths start.
    current_dir: PathBuf,
    /// The locations used when they are not set.
    real: Vec<PathBuf>,
}

/// Whether one of these self-tests is asked for; `is_set` tells if a variable is.
fn asks_for_folders(is_set: impl Fn(&str) -> bool) -> bool {
    [
        SELFTEST_CLOSE_ENV,
        SELFTEST_TOURS_ENV,
        SELFTEST_TRANSFER_ENV,
        SELFTEST_FLIGHTS_ENV,
        SELFTEST_STATS_ENV,
        SELFTEST_GEAR_ENV,
        SELFTEST_BODY_ENV,
        SELFTEST_PACK_ENV,
        SELFTEST_FLIGHTMAP_ENV,
        SELFTEST_PUBLISH_ENV,
        SELFTEST_ACCOUNTS_ENV,
        SELFTEST_SYNC_ENV,
        SELFTEST_MESSAGES_ENV,
        SELFTEST_BOOKS_ENV,
        SELFTEST_PHOTOS_ENV,
        SELFTEST_LIBRARY_ENV,
        SELFTEST_PEOPLE_ENV,
        SELFTEST_CALENDAR_ENV,
        SELFTEST_REVIEW_ENV,
        SELFTEST_TOUR_PHOTOS_ENV,
        SELFTEST_TOUR_CHECK_ENV,
    ]
    .into_iter()
    .any(is_set)
}

/// An error with the reason if one of these self-tests is asked for and must
/// not run.
pub fn check() -> Result<(), String> {
    check_phase(
        std::env::var_os(SELFTEST_PHASE_ENV).as_deref(),
        std::env::var_os(SELFTEST_TRANSFER_ENV).is_some(),
    )?;
    if !asks_for_folders(|name| std::env::var_os(name).is_some()) {
        return Ok(());
    }
    let close = std::env::var_os(SELFTEST_CLOSE_ENV);
    let current_dir = std::env::current_dir().map_err(|e| format!("current folder: {e}"))?;
    let variable = |name| (name, std::env::var_os(name));
    let setup = Setup {
        data: [variable(DATA_DIR_ENV), variable(BUILD_DATA_ENV)],
        real: real_locations(
            dirs::data_dir(),
            dirs::home_dir(),
            std::env::var_os(REPO_ENV).map(PathBuf::from),
        ),
        current_dir,
    };
    check_data(&setup)?;
    if close.is_some_and(|spec| starts_build(&spec)) {
        let fake = Path::new(REPO).join(FAKE_BUILD);
        check_script(std::env::var_os(BUILD_SCRIPT_ENV).as_deref(), &fake)?;
    }
    Ok(())
}

/// The part of the transfer self-test around a restart must be `prepare` or
/// `verify`, and only makes sense for that self-test.
fn check_phase(phase: Option<&OsStr>, transfer: bool) -> Result<(), String> {
    let Some(phase) = phase else {
        return Ok(());
    };
    if !transfer {
        return Err(format!(
            "{SELFTEST_PHASE_ENV} needs {SELFTEST_TRANSFER_ENV}"
        ));
    }
    if phase == "prepare" || phase == "verify" {
        return Ok(());
    }
    Err(format!("{SELFTEST_PHASE_ENV} must be prepare or verify"))
}

/// The per-user data folder of the app, under its old name too, and the one
/// of the build script. Also where they are without `XDG_DATA_HOME` and
/// `OUTDOOR_REPO`, as those may be changed for the test only.
fn real_locations(
    data_root: Option<PathBuf>,
    home: Option<PathBuf>,
    repo: Option<PathBuf>,
) -> Vec<PathBuf> {
    let roots = [data_root, home.map(|home| home.join(".local/share"))];
    let app = roots
        .iter()
        .flatten()
        .flat_map(|root| [root.join(CURRENT_DIR_NAME), root.join(LEGACY_DIR_NAME)]);
    let repos = [Some(PathBuf::from(REPO)), repo];
    let build = repos.iter().flatten().map(|repo| repo.join("data"));
    app.chain(build).collect()
}

/// Whether the closing self-test starts a build; see `closeSelfTest` in
/// `diagnostics.ts` for its `<zip>;<mode>`.
fn starts_build(spec: &OsStr) -> bool {
    let spec = spec.to_string_lossy();
    spec.split(';').any(|part| part == "blocked")
}

/// Both folders must be named, and none of them, nor anything directly in
/// them, may be one of the real ones, lie in one or hold one.
fn check_data(setup: &Setup) -> Result<(), String> {
    let resolved = |path: &Path| {
        resolve(path, &setup.current_dir).ok_or_else(|| format!("{} is a loop", path.display()))
    };
    let real = setup
        .real
        .iter()
        .map(|path| resolved(path))
        .collect::<Result<Vec<_>, _>>()?;
    for (name, value) in &setup.data {
        let Some(value) = value.as_ref().filter(|value| !value.is_empty()) else {
            return Err(format!(
                "{name} is not set: this self-test needs a folder of its own"
            ));
        };
        let folder = resolved(Path::new(value))?;
        let refuse = |path: &Path, real: &Path| {
            format!(
                "{name}: {} belongs to the real data in {}",
                path.display(),
                real.display()
            )
        };
        for real in &real {
            if folder.starts_with(real) || real.starts_with(&folder) {
                return Err(refuse(&folder, real));
            }
        }
        // A folder that does not exist yet has nothing in it.
        for entry in std::fs::read_dir(&folder).into_iter().flatten() {
            let entry = entry.map_err(|e| format!("{}: {e}", folder.display()))?;
            let target = resolved(&entry.path())?;
            let of = |real: &&PathBuf| target.starts_with(real) || real.starts_with(&target);
            if let Some(real) = real.iter().find(of) {
                return Err(refuse(&entry.path(), real));
            }
        }
    }
    Ok(())
}

/// The build script must be the stand-in, not just any script.
fn check_script(script: Option<&OsStr>, fake: &Path) -> Result<(), String> {
    let script = script.and_then(|script| Path::new(script).canonicalize().ok());
    match (script, fake.canonicalize()) {
        (Some(script), Ok(fake)) if script == fake => Ok(()),
        _ => Err(format!(
            "{BUILD_SCRIPT_ENV} is not {FAKE_BUILD}: this self-test would start a real build"
        )),
    }
}

/// `path` without links, `.` and `..`, also where it does not exist (yet).
/// `None` if its links form a loop.
fn resolve(path: &Path, current_dir: &Path) -> Option<PathBuf> {
    let parts = |path: &Path| -> Vec<OsString> {
        let parts = path.components().rev();
        parts.map(|part| part.as_os_str().to_owned()).collect()
    };
    // What is still to be followed, the next part last.
    let mut pending = parts(&current_dir.join(path));
    let mut done = PathBuf::new();
    let mut links = 0;
    while let Some(part) = pending.pop() {
        match Path::new(&part).components().next() {
            Some(Component::ParentDir) => {
                done.pop();
            }
            Some(Component::CurDir) | None => {}
            Some(Component::RootDir | Component::Prefix(_)) => done.push(&part),
            Some(Component::Normal(_)) => {
                let next = done.join(&part);
                let Ok(target) = std::fs::read_link(&next) else {
                    done = next;
                    continue;
                };
                links += 1;
                if links > MAX_LINKS {
                    return None;
                }
                pending.extend(parts(&target));
            }
        }
    }
    Some(done)
}

// --- the sync self-test ----------------------------------------------------------

/// Rounds of the sync self-test: every second, soon after a change. Without
/// them a tour of the other device would come only after five minutes.
fn quick_timing() -> SyncTiming {
    SyncTiming {
        regular: Duration::from_secs(1),
        retry_first: Duration::from_secs(1),
        retry_max: Duration::from_secs(2),
        after_change: Duration::from_millis(300),
        ..SyncTiming::default()
    }
}

/// The second device reports every new position at once. Base looks for them
/// as it always does.
fn quick_live_timing() -> LiveTiming {
    let second = Duration::from_secs(1);
    LiveTiming {
        moving: second,
        still: second,
        ..LiveTiming::default()
    }
}

/// Only in the sync self-test: Base syncs every second, see [`quick_timing`].
pub fn quick_sync_for_selftest(app: &App) {
    if std::env::var_os(SELFTEST_SYNC_ENV).is_some() {
        set_sync_timing(app, quick_timing());
    }
}

/// What the sync self-test types in and imports. Address and code are never
/// part of its report.
#[derive(Serialize)]
pub struct SelftestSync {
    address: String,
    code: String,
    /// A tour package to make a tour in Base, as `OUTDOOR_SELFTEST_TOURS` does.
    tour: String,
    shot: String,
}

#[tauri::command]
pub fn selftest_sync() -> CommandResult<Option<SelftestSync>> {
    let Ok(address) = std::env::var(SELFTEST_SYNC_ENV) else {
        return Ok(None);
    };
    check().map_err(|reason| CommandError::task(&reason))?;
    let tour = Path::new(FIXTURES).join("tours/zugspitze-mini.zip");
    Ok(Some(SelftestSync {
        address,
        code: std::env::var(SELFTEST_SYNC_CODE_ENV).unwrap_or_default(),
        tour: tour.to_string_lossy().into_owned(),
        shot: std::env::var(SELFTEST_SYNC_SHOT_ENV).unwrap_or_else(|_| "account".into()),
    }))
}

fn sync_selftest_allowed() -> CommandResult<()> {
    if std::env::var_os(SELFTEST_SYNC_ENV).is_none() {
        let reason = format!("{SELFTEST_SYNC_ENV} is not set");
        return Err(CommandError::task(&reason));
    }
    check().map_err(|reason| CommandError::task(&reason))
}

/// The second device serves the sync and the messages self-test.
fn peer_allowed() -> CommandResult<()> {
    if std::env::var_os(SELFTEST_MESSAGES_ENV).is_some() {
        return messages_selftest_allowed();
    }
    sync_selftest_allowed()
}

/// While the sync self-test holds them back: the routes of `sync:routes`
/// not sent yet. `None`: the event goes out at once, as always outside it.
static HELD_ROUTES: Mutex<Option<Vec<Uuid>>> = Mutex::new(None);

/// Whether `routes` were held back for the sync self-test instead of sent.
pub fn hold_routes_event(routes: &[Uuid]) -> bool {
    let mut held = HELD_ROUTES.lock().unwrap_or_else(PoisonError::into_inner);
    match held.as_mut() {
        Some(list) => {
            list.extend_from_slice(routes);
            true
        }
        None => false,
    }
}

/// The sync self-test holds `sync:routes` back (`hold`: answers what is held
/// so far), or sends what it held as one event and lets the next go out.
#[tauri::command]
pub fn selftest_hold_routes(handle: AppHandle, hold: bool) -> CommandResult<Vec<Uuid>> {
    sync_selftest_allowed()?;
    let mut held = HELD_ROUTES.lock().unwrap_or_else(PoisonError::into_inner);
    if hold {
        return Ok(held.get_or_insert_with(Vec::new).clone());
    }
    let routes = held.take().unwrap_or_default();
    drop(held);
    if !routes.is_empty() {
        handle
            .emit(
                crate::sync::ROUTES_EVENT,
                crate::sync::routes_event(&routes),
            )
            .map_err(|e| CommandError::task(&e.to_string()))?;
    }
    Ok(routes)
}

/// The database in the data folder, as `main.rs` opens it.
const DATABASE: &str = "outdoor.sqlite";

/// Writes `{` as the stored packing list of `route`, so that the pack
/// self-test can open a list that cannot be read. Only in that self-test.
#[tauri::command]
pub async fn selftest_pack_damage(handle: AppHandle, route: Uuid) -> CommandResult<()> {
    if std::env::var_os(SELFTEST_PACK_ENV).is_none() {
        let reason = format!("{SELFTEST_PACK_ENV} is not set");
        return Err(CommandError::task(&reason));
    }
    check().map_err(|reason| CommandError::task(&reason))?;
    let now = now_ms()?;
    let data = std::env::var_os(DATA_DIR_ENV).unwrap_or_default();
    let path = Path::new(&data).join(DATABASE);
    crate::commands::blocking_job(handle, move |_| {
        Storage::open(&path)?.put_pack_list(route, "{", now)?;
        Ok(())
    })
    .await
}

struct PeerListener;

impl AppListener for PeerListener {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// The second device of the sync self-test: an app of the kind Trail in a
/// folder of its own, made on first use, in the foreground all the time.
pub struct Peer {
    dir: PathBuf,
    app: Mutex<Option<Arc<App>>>,
}

/// The file of the peer's database, in its folder.
const PEER_DB: &str = "outdoor.sqlite";

impl Peer {
    pub fn new(dir: PathBuf) -> Self {
        Self {
            dir,
            app: Mutex::new(None),
        }
    }

    /// The lock is not held afterwards: nothing that uses the network holds it.
    fn app(&self) -> CommandResult<Arc<App>> {
        let mut app = self.app.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(app) = app.as_ref() {
            return Ok(Arc::clone(app));
        }
        std::fs::create_dir_all(self.dir.join("media"))
            .map_err(|e| CommandError::io("peer", &e))?;
        let made = Arc::new(App::open(&self.dir.join(PEER_DB), Arc::new(PeerListener))?);
        made.set_app_kind(AppKind::Trail);
        set_sync_timing(&made, quick_timing());
        set_live_timing(&made, quick_live_timing());
        *app = Some(Arc::clone(&made));
        Ok(made)
    }

    /// Ends the rounds of the peer when Base closes.
    pub fn shutdown(&self) {
        let app = self.app.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(app) = app.as_ref() {
            app.sync_shutdown();
        }
    }

    /// A client at the server with the access of the peer's account, as Sky
    /// has one of its own. Read from its database: the app keeps it to itself.
    fn client(&self) -> CommandResult<SyncClient> {
        let storage = Storage::open(&self.dir.join(PEER_DB)).map_err(|e| CommandError::task(&e))?;
        let accounts = storage
            .list_accounts()
            .map_err(|e| CommandError::task(&e))?;
        let (server, token) = accounts
            .into_iter()
            .find_map(|row| Some((row.server, row.token?)))
            .ok_or_else(|| CommandError::task(&"the peer is not signed in"))?;
        SyncClient::new(&server, &token).map_err(|e| CommandError::task(&e))
    }
}

/// What the page asks of the second device.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum PeerRequest {
    /// Signs in at `address` to `alex` with the password the test typed in Base.
    SignIn {
        address: String,
        password: String,
    },
    /// A new tour of its own with one photo; answers its id.
    RecordTour {
        name: String,
    },
    Rename {
        tour: Uuid,
        name: String,
    },
    AddPhoto {
        tour: Uuid,
    },
    Delete {
        tour: Uuid,
    },
    /// Its tours with their names and notes.
    State,
    /// Saves a straight route through `waypoints`: a new one, or over
    /// `route`; answers its id and length.
    SaveRoute {
        route: Option<Uuid>,
        name: String,
        waypoints: Vec<LatLon>,
    },
    /// Its saved routes with their lengths.
    Routes,
    DeleteRoute {
        route: Uuid,
    },
    /// Sends the recording `file` of the flight fixtures with its file, as
    /// Sky does; answers its id and that of the flight Base makes of it.
    SendRecording {
        file: String,
    },
    /// Deletes the recording at the server, as "Löschen" in Sky does.
    DeleteRecording {
        recording: Uuid,
    },
    /// What the server has of the entry `id`: whether it is deleted, and its data.
    ServerItem {
        id: Uuid,
    },
    /// Changes fields of the flight `id` at the server as another Base
    /// would: `fields` replace those of its data, the time is now.
    ChangeFlight {
        id: Uuid,
        fields: serde_json::Map<String, serde_json::Value>,
    },
    /// A new piece of gear without a weight; answers its id.
    AddGear {
        name: String,
    },
    DeleteGear {
        gear: Uuid,
    },
    /// A new module without conditions (part of every list) with one of
    /// each of `gear`; answers its id.
    AddModule {
        name: String,
        gear: Vec<Uuid>,
    },
    /// Ticks `gear` in the packing list of `route`, or takes the tick off.
    PackChecked {
        route: Uuid,
        gear: Uuid,
        checked: bool,
    },
    /// The gear ticked in the packing list of `route`.
    PackTicks {
        route: Uuid,
    },
    /// Redeems the invitation `code` at `address` with `password` (messages self-test).
    Redeem {
        address: String,
        code: String,
        password: String,
    },
    /// The people the peer can write to.
    Contacts,
    /// Sends `text` to `to`; answers the message's id.
    SendMessage {
        to: Uuid,
        text: String,
    },
    /// Sends a small picture with `text`; answers the message's id, as the
    /// other three do.
    SendPicture {
        to: Uuid,
        text: String,
    },
    SendPoint {
        to: Uuid,
        point: PlacePoint,
        text: String,
    },
    SendRoute {
        to: Uuid,
        route: Uuid,
        text: String,
    },
    /// With its photos.
    SendTour {
        to: Uuid,
        tour: Uuid,
        text: String,
    },
    /// The conversation with `with` as the peer has it.
    Messages {
        with: Uuid,
    },
    /// Sends the live position to `to`, for `seconds` or until it is stopped.
    LiveStart {
        to: Uuid,
        seconds: Option<u64>,
    },
    /// The peer is at this place, and was there `age_s` ago.
    LiveFix {
        lat: f64,
        lon: f64,
        accuracy_m: f32,
        age_s: i64,
    },
    LiveStop,
}

#[derive(Serialize)]
pub struct PeerTour {
    id: Uuid,
    name: Option<String>,
    notes: Vec<String>,
    photos: usize,
}

#[derive(Serialize)]
#[serde(untagged)]
pub enum PeerAnswer {
    Done,
    Tour {
        id: Uuid,
    },
    State {
        tours: Vec<PeerTour>,
    },
    Route {
        id: Uuid,
        distance_m: f64,
    },
    Routes {
        routes: Vec<PeerRoute>,
    },
    Recording {
        recording: Uuid,
        flight: Uuid,
    },
    /// `None`: the server has no such entry.
    Item {
        item: Option<PeerItem>,
    },
    /// A piece of gear or a module the peer made.
    Made {
        id: Uuid,
    },
    Ticks {
        ticked: Vec<Uuid>,
    },
    Contacts {
        contacts: Vec<Contact>,
    },
    Messages {
        messages: Vec<MessageView>,
    },
}

#[derive(Serialize)]
pub struct PeerItem {
    kind: String,
    deleted: bool,
    data: serde_json::Value,
}

#[derive(Serialize)]
pub struct PeerRoute {
    id: Uuid,
    distance_m: f64,
}

/// A tour of two points in a corner of the Alps, recorded at a fixed time.
fn peer_gpx(name: &str) -> String {
    let name = name
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0"?><gpx version="1.1" creator="t"
 xmlns="http://www.topografix.com/GPX/1/1"><trk><name>{name}</name><type>hike</type>
 <trkseg><trkpt lat="47.42" lon="10.98"><time>2026-08-15T08:00:00Z</time></trkpt>
 <trkpt lat="47.421" lon="10.981"><time>2026-08-15T08:05:00Z</time></trkpt>
 <trkpt lat="47.422" lon="10.983"><time>2026-08-15T08:10:00Z</time></trkpt></trkseg>
 </trk></gpx>"#
    )
}

fn add_peer_photo(peer: &App, tour: Uuid) -> CommandResult<()> {
    let source = Path::new(FIXTURES).join("tours/src/a.jpg");
    let name = format!("{}.jpg", Uuid::now_v7());
    std::fs::copy(&source, peer.media_dir().join(&name))
        .map_err(|e| CommandError::io("photo", &e))?;
    peer.add_track_media(
        tour,
        Some(0),
        MediaInput {
            kind: MediaKind::Photo,
            source: MediaSource::Camera,
            file: Some(format!("media/{name}")),
            text: None,
            time_ms: None,
            lat: None,
            lon: None,
        },
    )?;
    Ok(())
}

fn save_peer_route(
    peer: &App,
    route: Option<Uuid>,
    name: &str,
    waypoints: Vec<LatLon>,
) -> CommandResult<PeerAnswer> {
    match route {
        // Loading makes "save" overwrite it.
        Some(id) => {
            peer.saved_route(id)?;
        }
        None => peer.start_new_route(),
    }
    let legs = (1..waypoints.len())
        .map(|_| LegSpec {
            profile: Profile::Manual,
            options: Default::default(),
        })
        .collect();
    let request = PlanRequest {
        waypoints,
        legs,
        stage_ends: Vec::new(),
    };
    let plan = peer.plan_route(&request)?;
    let record = peer.save_planned_route(name, &request)?;
    Ok(PeerAnswer::Route {
        id: record.id,
        distance_m: plan.total.distance_m,
    })
}

/// Pushes `item` to the server; it must be taken.
fn push_item(client: &SyncClient, item: Item) -> CommandResult<()> {
    let outcomes = client.push(&[item]).map_err(|e| CommandError::task(&e))?;
    match outcomes.as_slice() {
        [PushOutcome::Accepted { .. }] => Ok(()),
        _ => Err(CommandError::task(&"the server did not take the entry")),
    }
}

/// Sends a recording of the fixtures with its file, as Sky does: its entry
/// has the time of its end, then the file goes up.
fn send_peer_recording(client: &SyncClient, file: &str) -> CommandResult<PeerAnswer> {
    // A name in the folder of the flight fixtures, nothing else.
    if file.contains(['/', '\\']) || !file.ends_with(".igc") {
        return Err(CommandError::task(&"not a flight fixture"));
    }
    let path = Path::new(FIXTURES).join("flights").join(file);
    let bytes = std::fs::read(&path).map_err(|e| CommandError::io("igc", &e))?;
    let read = FlightRecording::read(&bytes).map_err(|e| CommandError::task(&e))?;
    let (first_ms, last_ms) = match (read.points.first(), read.points.last()) {
        (Some(first), Some(last)) => (first.time_ms, last.time_ms),
        _ => return Err(CommandError::task(&"no points")),
    };
    let sha = core_transfer::wire::sha256(&bytes);
    let recording = recording_id(&sha);
    let data = RecordingData {
        file_name: file.to_owned(),
        device: Some("Sky".into()),
        first_ms,
        last_ms,
    };
    let item = Item {
        kind: KIND_RECORDING.into(),
        id: recording,
        parent: None,
        updated_at_ms: last_ms,
        deleted: false,
        format: 1,
        data: serde_json::to_value(data).map_err(|e| CommandError::task(&e))?,
        files: vec![FileRef {
            role: ROLE_IGC.into(),
            sha256: sha_hex(&sha),
            size: bytes.len() as u64,
            present: false,
        }],
    };
    push_item(client, item)?;
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut source = std::io::Cursor::new(&bytes);
    client
        .upload(
            &sha,
            bytes.len() as u64,
            &mut source,
            &cancel,
            &mut |_, _| {},
        )
        .map_err(|e| CommandError::task(&e))?;
    Ok(PeerAnswer::Recording {
        recording,
        flight: flight_id_of(recording),
    })
}

fn now_ms() -> CommandResult<i64> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| CommandError::task(&e))?;
    Ok(i64::try_from(now.as_millis()).unwrap_or(i64::MAX))
}

/// The deletion of a recording as Sky sends it: no data, no file, now.
fn delete_peer_recording(client: &SyncClient, recording: Uuid) -> CommandResult<()> {
    let item = Item {
        kind: KIND_RECORDING.into(),
        id: recording,
        parent: None,
        updated_at_ms: now_ms()?,
        deleted: true,
        format: 1,
        data: serde_json::Value::Null,
        files: Vec::new(),
    };
    push_item(client, item)
}

/// The entry `id` as the server has it.
fn server_entry(client: &SyncClient, id: Uuid) -> CommandResult<Option<Item>> {
    let mut since = 0;
    loop {
        let changes = client.changes(since).map_err(|e| CommandError::task(&e))?;
        let found = changes.items.into_iter().find(|one| one.item.id == id);
        if let Some(one) = found {
            return Ok(Some(one.item));
        }
        if !changes.more {
            return Ok(None);
        }
        since = changes.next;
    }
}

fn server_item(client: &SyncClient, id: Uuid) -> CommandResult<Option<PeerItem>> {
    Ok(server_entry(client, id)?.map(|item| PeerItem {
        kind: item.kind,
        deleted: item.deleted,
        data: item.data,
    }))
}

/// Changes fields of a live flight at the server, as another Base would.
fn change_peer_flight(
    client: &SyncClient,
    id: Uuid,
    fields: serde_json::Map<String, serde_json::Value>,
) -> CommandResult<()> {
    let mut item = server_entry(client, id)?
        .filter(|item| item.kind == KIND_FLIGHT && !item.deleted)
        .ok_or_else(|| CommandError::task(&"no such flight at the server"))?;
    let data = item
        .data
        .as_object_mut()
        .ok_or_else(|| CommandError::task(&"the flight has no data"))?;
    data.extend(fields);
    item.updated_at_ms = now_ms()?.max(item.updated_at_ms + 1);
    push_item(client, item)
}

fn peer_state(peer: &App) -> CommandResult<Vec<PeerTour>> {
    let mut tours = Vec::new();
    for record in peer.list_tracks()? {
        // A tour whose points are not here yet has no details: its name counts.
        let media = peer
            .track_detail(record.id)
            .map(|detail| detail.media)
            .unwrap_or_default();
        tours.push(PeerTour {
            id: record.id,
            name: record.name,
            notes: media
                .iter()
                .filter(|media| media.record.kind != MediaKind::Photo)
                .filter_map(|media| media.record.text.clone())
                .collect(),
            photos: media
                .iter()
                .filter(|media| media.record.kind == MediaKind::Photo)
                .count(),
        });
    }
    Ok(tours)
}

/// The second device of the sync self-test does what the page asks.
#[tauri::command]
pub async fn selftest_peer(handle: AppHandle, request: PeerRequest) -> CommandResult<PeerAnswer> {
    peer_allowed()?;
    blocking(handle, move |handle| {
        let peer = handle.state::<Peer>().app()?;
        match request {
            PeerRequest::SignIn { address, password } => {
                peer.set_account_server(&address)?;
                let how = SignIn::Password {
                    login: PEER_LOGIN.to_owned(),
                    password,
                };
                peer.sign_in(how, "Trail", false)?;
                // Trail syncs only in the foreground.
                peer.sync_resume();
                Ok(PeerAnswer::Done)
            }
            PeerRequest::RecordTour { name } => {
                let records = peer.import_gpx(&peer_gpx(&name), None)?;
                let id = records
                    .first()
                    .map(|record| record.id)
                    .ok_or_else(|| CommandError::task(&"no tour"))?;
                add_peer_photo(&peer, id)?;
                Ok(PeerAnswer::Tour { id })
            }
            PeerRequest::Rename { tour, name } => {
                peer.rename_track(tour, &name)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::AddPhoto { tour } => {
                add_peer_photo(&peer, tour)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::Delete { tour } => {
                peer.delete_track(tour)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::State => Ok(PeerAnswer::State {
                tours: peer_state(&peer)?,
            }),
            PeerRequest::SaveRoute {
                route,
                name,
                waypoints,
            } => save_peer_route(&peer, route, &name, waypoints),
            PeerRequest::Routes => Ok(PeerAnswer::Routes {
                routes: peer
                    .saved_routes()?
                    .iter()
                    .map(|r| PeerRoute {
                        id: r.id,
                        distance_m: r.distance_m,
                    })
                    .collect(),
            }),
            PeerRequest::DeleteRoute { route } => {
                peer.delete_route(route)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::SendRecording { file } => {
                send_peer_recording(&handle.state::<Peer>().client()?, &file)
            }
            PeerRequest::DeleteRecording { recording } => {
                delete_peer_recording(&handle.state::<Peer>().client()?, recording)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::ServerItem { id } => Ok(PeerAnswer::Item {
                item: server_item(&handle.state::<Peer>().client()?, id)?,
            }),
            PeerRequest::ChangeFlight { id, fields } => {
                change_peer_flight(&handle.state::<Peer>().client()?, id, fields)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::AddGear { name } => Ok(PeerAnswer::Made {
                id: peer.add_gear(GearInput {
                    name,
                    category: Category::Other,
                    weight_g: None,
                    worn: false,
                })?,
            }),
            PeerRequest::DeleteGear { gear } => {
                peer.delete_gear(gear)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::AddModule { name, gear } => Ok(PeerAnswer::Made {
                id: peer.add_module(ModuleInput {
                    name,
                    conditions: Conditions::default(),
                    items: gear
                        .into_iter()
                        .map(|gear| ModuleItem { gear, count: 1 })
                        .collect(),
                })?,
            }),
            PeerRequest::PackChecked {
                route,
                gear,
                checked,
            } => {
                peer.set_pack_checked(route, gear, checked)?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::PackTicks { route } => Ok(PeerAnswer::Ticks {
                ticked: peer
                    .pack_list(route)?
                    .list
                    .groups
                    .iter()
                    .flat_map(|group| &group.items)
                    .filter(|item| item.checked)
                    .map(|item| item.id)
                    .collect(),
            }),
            PeerRequest::Redeem {
                address,
                code,
                password,
            } => {
                peer.set_account_server(&address)?;
                peer.sign_in(SignIn::Invite { code, password }, "Trail", false)?;
                peer.sync_resume();
                Ok(PeerAnswer::Done)
            }
            PeerRequest::Contacts => Ok(PeerAnswer::Contacts {
                contacts: peer.contacts()?,
            }),
            PeerRequest::SendMessage { to, text } => Ok(PeerAnswer::Made {
                id: peer.send_message(to, &text)?,
            }),
            PeerRequest::SendPicture { to, text } => {
                let (width, height) = PEER_PICTURE_SIZE;
                let file = Path::new(FIXTURES).join(PEER_PICTURE);
                Ok(PeerAnswer::Made {
                    id: peer.send_picture(to, &file, width, height, &text)?,
                })
            }
            PeerRequest::SendPoint { to, point, text } => Ok(PeerAnswer::Made {
                id: peer.send_point(to, &point, &text)?,
            }),
            PeerRequest::SendRoute { to, route, text } => Ok(PeerAnswer::Made {
                id: peer.send_route(to, route, &text)?,
            }),
            PeerRequest::SendTour { to, tour, text } => Ok(PeerAnswer::Made {
                id: peer.send_tour(to, tour, true, &text)?.id,
            }),
            PeerRequest::Messages { with } => Ok(PeerAnswer::Messages {
                messages: peer.chat_messages(with)?,
            }),
            PeerRequest::LiveStart { to, seconds } => {
                peer.live_start(&[to], seconds.map(Duration::from_secs))?;
                Ok(PeerAnswer::Done)
            }
            PeerRequest::LiveFix {
                lat,
                lon,
                accuracy_m,
                age_s,
            } => {
                peer.handle_fix(Fix {
                    lat,
                    lon,
                    ele: None,
                    time_ms: now_ms()?.saturating_sub(age_s.saturating_mul(1000)),
                    h_accuracy_m: Some(accuracy_m),
                    speed_mps: None,
                    course_deg: None,
                });
                Ok(PeerAnswer::Done)
            }
            PeerRequest::LiveStop => {
                peer.live_stop()?;
                Ok(PeerAnswer::Done)
            }
        }
    })
    .await
}

// --- the messages self-test ------------------------------------------------------

/// The accounts at the test server, login and display name: Base signs in as
/// the first, the second device as the second; the third is locked out and
/// let in again. Base also signs in as the second to switch.
const MESSAGE_ACCOUNTS: [(&str, &str); 3] = [("anna", "Anna"), ("ben", "Ben"), ("carla", "Carla")];
/// The server program, built next to Base: `cargo build -p zerogrid-server`.
const SERVER_PROGRAM: &str = "zerogrid-server";
/// The folder of the test server, in the data folder of the test.
const SERVER_DIR: &str = "server";
/// How long the test server may take to answer after its start.
const SERVER_START: Duration = Duration::from_secs(20);
/// The picture the second device sends, and its size.
const PEER_PICTURE: &str = "tours/src/b.jpg";
const PEER_PICTURE_SIZE: (u32, u32) = (64, 48);
/// The picture Base sends, chosen without the dialog: one of an iPhone's
/// format, so that it is converted on the way.
const BASE_PICTURE: &str = "heic/tiled.heic";
/// With `OUTDOOR_SNAPSHOT`, which picture of the whole window is saved:
/// `thread` a filled conversation, `live-thread` the button of somebody who
/// sends the live position, `live-map` the dot with its menu.
const SELFTEST_MESSAGES_SHOT_ENV: &str = "OUTDOOR_SELFTEST_MESSAGES_SHOT";

fn messages_selftest_allowed() -> CommandResult<()> {
    if std::env::var_os(SELFTEST_MESSAGES_ENV).is_none() {
        let reason = format!("{SELFTEST_MESSAGES_ENV} is not set");
        return Err(CommandError::task(&reason));
    }
    check().map_err(|reason| CommandError::task(&reason))
}

/// The running test server; it is stopped when Base closes.
#[derive(Default)]
pub struct TestServer(Mutex<Option<Running>>);

struct Running {
    child: Child,
    program: PathBuf,
    config: PathBuf,
    setup: SelftestMessages,
}

impl TestServer {
    pub fn shutdown(&self) {
        let mut running = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut server) = running.take() {
            let _ = server.child.kill();
            let _ = server.child.wait();
        }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// What the messages self-test needs. Address and codes are never part of its report.
#[derive(Clone, Serialize)]
pub struct SelftestMessages {
    address: String,
    /// Logins with display names and invitations, in the order of [`MESSAGE_ACCOUNTS`].
    accounts: Vec<TestAccount>,
    /// The picture to send, see [`BASE_PICTURE`].
    picture: PathBuf,
    shot: String,
}

#[derive(Clone, Serialize)]
struct TestAccount {
    login: String,
    name: String,
    code: String,
}

fn task(reason: impl std::fmt::Display) -> CommandError {
    CommandError::task(&reason)
}

/// Runs the server program with `args`; its output, or an error with what it said.
fn run_server(program: &Path, args: &[&OsStr]) -> CommandResult<String> {
    let output = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| task(format!("{}: {e}", program.display())))?;
    if !output.status.success() {
        let said = String::from_utf8_lossy(&output.stderr);
        return Err(task(format!("{SERVER_PROGRAM}: {}", said.trim())));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// `path` as a literal string of TOML, which knows no escapes.
fn toml_path(path: &Path) -> CommandResult<String> {
    let path = path
        .to_str()
        .filter(|path| !path.contains(['\'', '\n', '\r']))
        .ok_or_else(|| task("the data folder needs a plainer name for the test server"))?;
    Ok(format!("'{path}'"))
}

/// A local port nothing listens on just now.
fn free_port() -> CommandResult<u16> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").map_err(task)?;
    Ok(listener.local_addr().map_err(task)?.port())
}

/// Makes the server's folder with its configuration and the accounts, starts
/// it and waits until it answers.
fn start_server() -> CommandResult<Running> {
    let exe = std::env::current_exe().map_err(task)?;
    let program = exe
        .parent()
        .map(|dir| dir.join(SERVER_PROGRAM))
        .filter(|path| path.is_file())
        .ok_or_else(|| {
            task(format!(
                "no {SERVER_PROGRAM} next to Base: cargo build -p {SERVER_PROGRAM}"
            ))
        })?;
    let data = std::env::var_os(DATA_DIR_ENV).unwrap_or_default();
    let dir = Path::new(&data).join(SERVER_DIR);
    if dir.exists() {
        return Err(task(
            "the data folder has a test server already: use a fresh one",
        ));
    }
    std::fs::create_dir_all(&dir).map_err(|e| CommandError::io("server", &e))?;
    let key = run_server(&program, &[OsStr::new("new-key")])?;
    let port = free_port()?;
    let toml = format!(
        "library = {}\ndata = {}\nupload_key = '{}'\nlisten = '127.0.0.1:{port}'\n",
        toml_path(&dir.join("library"))?,
        toml_path(&dir.join("data"))?,
        key.trim(),
    );
    let config = dir.join("server.toml");
    std::fs::write(&config, toml).map_err(|e| CommandError::io("server.toml", &e))?;
    let mut accounts = Vec::new();
    for (login, name) in MESSAGE_ACCOUNTS {
        let said = run_server(
            &program,
            &[
                OsStr::new("--config"),
                config.as_os_str(),
                OsStr::new("user"),
                OsStr::new("add"),
                OsStr::new(login),
                OsStr::new("--display"),
                OsStr::new(name),
            ],
        )?;
        let code = said.lines().next().unwrap_or_default().trim().to_owned();
        accounts.push(TestAccount {
            login: login.to_owned(),
            name: name.to_owned(),
            code,
        });
    }
    let log = std::fs::File::create(dir.join("server.log"))
        .map_err(|e| CommandError::io("server.log", &e))?;
    let child = Command::new(&program)
        .arg("--config")
        .arg(&config)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log)
        .spawn()
        .map_err(|e| task(format!("{}: {e}", program.display())))?;
    let address = format!("127.0.0.1:{port}");
    let mut running = Running {
        child,
        program,
        config,
        setup: SelftestMessages {
            address: address.clone(),
            accounts,
            picture: Path::new(FIXTURES).join(BASE_PICTURE),
            shot: std::env::var(SELFTEST_MESSAGES_SHOT_ENV).unwrap_or_else(|_| "thread".into()),
        },
    };
    let status = format!("http://{address}/api/v1/status");
    let start = Instant::now();
    loop {
        if ureq::get(&status).call().is_ok() {
            return Ok(running);
        }
        if let Ok(Some(exit)) = running.child.try_wait() {
            return Err(task(format!("{SERVER_PROGRAM} ended: {exit}")));
        }
        if start.elapsed() > SERVER_START {
            let _ = running.child.kill();
            let _ = running.child.wait();
            return Err(task(format!("{SERVER_PROGRAM} does not answer")));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Starts the test server on the first call; `None` outside this self-test.
#[tauri::command]
pub async fn selftest_messages(handle: AppHandle) -> CommandResult<Option<SelftestMessages>> {
    if std::env::var_os(SELFTEST_MESSAGES_ENV).is_none() {
        return Ok(None);
    }
    messages_selftest_allowed()?;
    test_server(handle).await.map(Some)
}

/// The same test server for the books self-test, which signs in to one of its accounts.
#[tauri::command]
pub async fn selftest_books_server(handle: AppHandle) -> CommandResult<SelftestMessages> {
    if std::env::var_os(SELFTEST_BOOKS_ENV).is_none() {
        return Err(task(format!("{SELFTEST_BOOKS_ENV} is not set")));
    }
    check().map_err(task)?;
    test_server(handle).await
}

async fn test_server(handle: AppHandle) -> CommandResult<SelftestMessages> {
    blocking(handle, |handle| {
        let server = handle.state::<TestServer>();
        let mut running = server.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(running) = running.as_ref() {
            return Ok(running.setup.clone());
        }
        let started = start_server()?;
        let setup = started.setup.clone();
        *running = Some(started);
        Ok(setup)
    })
    .await
}

/// Brings the window to the front: a conversation counts as read only while
/// it is. GNOME refuses that to a window that asks for it while the user
/// works in another one, but gives it to a window that just opened: so one
/// that is not in front is hidden and shown again.
#[tauri::command]
pub fn selftest_focus(handle: AppHandle) -> CommandResult<()> {
    messages_selftest_allowed()?;
    for window in handle.webview_windows().values() {
        if !window.is_focused().map_err(task)? {
            window.hide().map_err(task)?;
            window.show().map_err(task)?;
        }
        window.set_focus().map_err(task)?;
    }
    Ok(())
}

/// Removes the file of a message, or of a photo of a tour in one, from the
/// disk of Base, as if the folder had been tidied by hand.
#[tauri::command]
pub async fn selftest_lose_message_file(handle: AppHandle, id: Uuid) -> CommandResult<()> {
    messages_selftest_allowed()?;
    blocking(handle, move |handle| {
        let app = handle.state::<App>();
        let path = app
            .message_file(id)
            .ok_or_else(|| task("the file is not here"))?;
        std::fs::remove_file(path).map_err(|e| CommandError::io("message file", &e))
    })
    .await
}

/// Locks an account of the test server out (`enabled == false`) or lets it in again.
#[tauri::command]
pub async fn selftest_server_user(
    handle: AppHandle,
    login: String,
    enabled: bool,
) -> CommandResult<()> {
    messages_selftest_allowed()?;
    if !MESSAGE_ACCOUNTS.iter().any(|(one, _)| *one == login) {
        return Err(task("not an account of the test server"));
    }
    blocking(handle, move |handle| {
        let server = handle.state::<TestServer>();
        let running = server.0.lock().unwrap_or_else(PoisonError::into_inner);
        let running = running
            .as_ref()
            .ok_or_else(|| task("the test server is not running"))?;
        let what = if enabled { "enable" } else { "disable" };
        run_server(
            &running.program,
            &[
                OsStr::new("--config"),
                running.config.as_os_str(),
                OsStr::new("user"),
                OsStr::new(what),
                OsStr::new(&login),
            ],
        )?;
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::symlink;

    #[test]
    fn only_prepare_and_verify_are_phases_of_the_transfer_test() {
        assert!(check_phase(None, false).is_ok());
        assert!(check_phase(None, true).is_ok());
        for phase in ["prepare", "verify"] {
            assert!(check_phase(Some(phase.as_ref()), true).is_ok());
            assert!(check_phase(Some(phase.as_ref()), false).is_err());
        }
        for other in ["", "Prepare", "verify ", "both", "1"] {
            assert!(
                check_phase(Some(other.as_ref()), true).is_err(),
                "{other:?}"
            );
        }
    }

    /// A folder with stand-ins for the real locations, removed at the end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("base-selftest-{}", uuid::Uuid::now_v7()));
            fs::create_dir_all(dir.join("home/share/app/media")).unwrap();
            fs::create_dir_all(dir.join("repo")).unwrap();
            fs::create_dir_all(dir.join("ssd/data")).unwrap();
            fs::create_dir_all(dir.join("test/data")).unwrap();
            // As in the real repository.
            symlink(dir.join("ssd/data"), dir.join("repo/data")).unwrap();
            Self(dir.canonicalize().unwrap())
        }

        /// Checks these values of the two variables, `None`: not set.
        fn check(&self, dir: Option<&str>, data: Option<&str>) -> Result<(), String> {
            let value = |v: Option<&str>| v.map(|v| v.replace("$S", &self.0.to_string_lossy()));
            check_data(&Setup {
                data: [
                    (DATA_DIR_ENV, value(dir).map(OsString::from)),
                    (BUILD_DATA_ENV, value(data).map(OsString::from)),
                ],
                current_dir: self.0.join("repo"),
                real: vec![
                    self.0.join("home/share/app"),
                    self.0.join("home/share/not-there"),
                    self.0.join("repo/data"),
                ],
            })
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn transfer_self_test_needs_the_folders_like_the_tours_one() {
        let only = |name: &'static str| move |asked: &str| asked == name;
        for name in [
            SELFTEST_TOURS_ENV,
            SELFTEST_CLOSE_ENV,
            SELFTEST_TRANSFER_ENV,
            SELFTEST_FLIGHTS_ENV,
            SELFTEST_STATS_ENV,
            SELFTEST_GEAR_ENV,
            SELFTEST_BODY_ENV,
            SELFTEST_PACK_ENV,
        ] {
            assert!(asks_for_folders(only(name)), "{name}");
        }
        assert!(!asks_for_folders(only("OUTDOOR_SELFTEST_SHARE")));
        assert!(!asks_for_folders(|_| false));
        assert_eq!(SELFTEST_TRANSFER_ENV, "OUTDOOR_SELFTEST_TRANSFER");
        assert_eq!(SELFTEST_GEAR_ENV, "OUTDOOR_SELFTEST_GEAR");
        assert_eq!(SELFTEST_PACK_ENV, "OUTDOOR_SELFTEST_PACK");
        assert_eq!(SELFTEST_BODY_ENV, "OUTDOOR_SELFTEST_BODY");
    }

    #[test]
    fn publish_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_PUBLISH_ENV, "OUTDOOR_SELFTEST_PUBLISH");
        assert!(asks_for_folders(|name| name == SELFTEST_PUBLISH_ENV));
        let s = Scratch::new();
        assert!(s.check(None, None).is_err());
        assert!(s.check(Some("$S/test"), None).is_err());
        assert!(
            s.check(Some("$S/home/share/app"), Some("$S/test/data"))
                .is_err()
        );
    }

    #[test]
    fn accounts_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_ACCOUNTS_ENV, "OUTDOOR_SELFTEST_ACCOUNTS");
        assert!(asks_for_folders(|name| name == SELFTEST_ACCOUNTS_ENV));
        let s = Scratch::new();
        assert!(s.check(None, None).is_err());
        assert!(s.check(Some("$S/test"), None).is_err());
        assert!(
            s.check(Some("$S/home/share/app"), Some("$S/test/data"))
                .is_err()
        );
    }

    #[test]
    fn sync_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_SYNC_ENV, "OUTDOOR_SELFTEST_SYNC");
        assert!(asks_for_folders(|name| name == SELFTEST_SYNC_ENV));
        let s = Scratch::new();
        assert!(s.check(None, None).is_err());
        assert!(s.check(Some("$S/test"), None).is_err());
        assert!(
            s.check(Some("$S/home/share/app"), Some("$S/test/data"))
                .is_err()
        );
    }

    #[test]
    fn messages_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_MESSAGES_ENV, "OUTDOOR_SELFTEST_MESSAGES");
        assert!(asks_for_folders(|name| name == SELFTEST_MESSAGES_ENV));
        let s = Scratch::new();
        assert!(s.check(None, None).is_err());
        assert!(s.check(Some("$S/test"), None).is_err());
        assert!(
            s.check(Some("$S/home/share/app"), Some("$S/test/data"))
                .is_err()
        );
    }

    #[test]
    fn books_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_BOOKS_ENV, "OUTDOOR_SELFTEST_BOOKS");
        assert!(asks_for_folders(|name| name == SELFTEST_BOOKS_ENV));
    }

    #[test]
    fn photos_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_PHOTOS_ENV, "OUTDOOR_SELFTEST_PHOTOS");
        assert!(asks_for_folders(|name| name == SELFTEST_PHOTOS_ENV));
    }

    #[test]
    fn library_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_LIBRARY_ENV, "OUTDOOR_SELFTEST_LIBRARY");
        assert!(asks_for_folders(|name| name == SELFTEST_LIBRARY_ENV));
    }

    #[test]
    fn people_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_PEOPLE_ENV, "OUTDOOR_SELFTEST_PEOPLE");
        assert!(asks_for_folders(|name| name == SELFTEST_PEOPLE_ENV));
    }

    #[test]
    fn calendar_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_CALENDAR_ENV, "OUTDOOR_SELFTEST_CALENDAR");
        assert!(asks_for_folders(|name| name == SELFTEST_CALENDAR_ENV));
    }

    #[test]
    fn review_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_REVIEW_ENV, "OUTDOOR_SELFTEST_REVIEW");
        assert!(asks_for_folders(|name| name == SELFTEST_REVIEW_ENV));
    }

    #[test]
    fn tour_photos_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_TOUR_PHOTOS_ENV, "OUTDOOR_SELFTEST_TOUR_PHOTOS");
        assert!(asks_for_folders(|name| name == SELFTEST_TOUR_PHOTOS_ENV));
    }

    #[test]
    fn tour_check_self_test_is_refused_without_folders_of_its_own() {
        assert_eq!(SELFTEST_TOUR_CHECK_ENV, "OUTDOOR_SELFTEST_TOUR_CHECK");
        assert!(asks_for_folders(|name| name == SELFTEST_TOUR_CHECK_ENV));
    }

    #[test]
    fn message_requests_of_the_peer_are_read_by_their_op() {
        let id = Uuid::from_u128(7);
        let request: PeerRequest = serde_json::from_value(serde_json::json!({
            "op": "send_message", "to": id, "text": "Hallo"
        }))
        .unwrap();
        assert!(
            matches!(request, PeerRequest::SendMessage { to, text } if to == id && text == "Hallo")
        );
        let request: PeerRequest = serde_json::from_value(serde_json::json!({
            "op": "send_point", "to": id, "text": "",
            "point": { "lat": 47.5, "lon": 11.5, "name": "Treffpunkt", "address": null }
        }))
        .unwrap();
        assert!(
            matches!(request, PeerRequest::SendPoint { point, .. } if point.name == "Treffpunkt")
        );
        let request: PeerRequest = serde_json::from_value(serde_json::json!({
            "op": "send_tour", "to": id, "tour": id, "text": ""
        }))
        .unwrap();
        assert!(matches!(request, PeerRequest::SendTour { tour, .. } if tour == id));
        let request: PeerRequest =
            serde_json::from_value(serde_json::json!({ "op": "messages", "with": id })).unwrap();
        assert!(matches!(request, PeerRequest::Messages { with } if with == id));
        let request: PeerRequest =
            serde_json::from_value(serde_json::json!({ "op": "contacts" })).unwrap();
        assert!(matches!(request, PeerRequest::Contacts));
        let request: PeerRequest = serde_json::from_value(serde_json::json!({
            "op": "redeem", "address": "a", "code": "c", "password": "p"
        }))
        .unwrap();
        assert!(matches!(request, PeerRequest::Redeem { code, .. } if code == "c"));
    }

    #[test]
    fn peer_requests_are_read_by_their_op() {
        let request: PeerRequest =
            serde_json::from_value(serde_json::json!({ "op": "record_tour", "name": "A" }))
                .unwrap();
        assert!(matches!(request, PeerRequest::RecordTour { name } if name == "A"));
        let request: PeerRequest =
            serde_json::from_value(serde_json::json!({ "op": "state" })).unwrap();
        assert!(matches!(request, PeerRequest::State));
        let request: PeerRequest = serde_json::from_value(serde_json::json!({
            "op": "save_route", "route": null, "name": "R",
            "waypoints": [{ "lat": 47.0, "lon": 11.0 }, { "lat": 47.1, "lon": 11.1 }],
        }))
        .unwrap();
        assert!(
            matches!(request, PeerRequest::SaveRoute { route: None, waypoints, .. } if waypoints.len() == 2)
        );
        let request: PeerRequest =
            serde_json::from_value(serde_json::json!({ "op": "send_recording", "file": "a.igc" }))
                .unwrap();
        assert!(matches!(request, PeerRequest::SendRecording { file } if file == "a.igc"));
        let id = Uuid::from_u128(5);
        let request: PeerRequest = serde_json::from_value(
            serde_json::json!({ "op": "delete_recording", "recording": id }),
        )
        .unwrap();
        assert!(matches!(request, PeerRequest::DeleteRecording { recording } if recording == id));
        let request: PeerRequest =
            serde_json::from_value(serde_json::json!({ "op": "server_item", "id": id })).unwrap();
        assert!(matches!(request, PeerRequest::ServerItem { id: one } if one == id));
        let request: PeerRequest = serde_json::from_value(serde_json::json!({
            "op": "change_flight", "id": id, "fields": { "pilot": "kim" }
        }))
        .unwrap();
        assert!(
            matches!(request, PeerRequest::ChangeFlight { id: one, fields } if one == id && fields["pilot"] == "kim")
        );
        assert!(serde_json::from_value::<PeerRequest>(serde_json::json!({ "op": "x" })).is_err());
    }

    #[test]
    fn flights_self_test_is_refused_without_folders_of_its_own() {
        assert!(asks_for_folders(|name| name == "OUTDOOR_SELFTEST_FLIGHTS"));
        let s = Scratch::new();
        assert!(s.check(None, None).is_err());
        assert!(s.check(Some("$S/test"), None).is_err());
    }

    #[test]
    fn separate_folders_are_allowed() {
        let s = Scratch::new();
        for (dir, data) in [
            ("$S/test", "$S/test/data"),
            ("$S/new", "$S/new/data"),
            ("../test", "../test/./data/../other"),
            // Only the beginning of the name is the same.
            ("$S/home/share/app2", "$S/ssd/data-test"),
        ] {
            assert_eq!(s.check(Some(dir), Some(data)), Ok(()), "{dir} {data}");
        }
    }

    #[test]
    fn both_folders_must_be_named() {
        let s = Scratch::new();
        let (dir, data) = (Some("$S/test"), Some("$S/test/data"));
        for (dir, data, missing) in [
            (None, None, DATA_DIR_ENV),
            (None, data, DATA_DIR_ENV),
            (Some(""), data, DATA_DIR_ENV),
            (dir, None, BUILD_DATA_ENV),
            (dir, Some(""), BUILD_DATA_ENV),
        ] {
            let reason = s.check(dir, data).unwrap_err();
            assert!(reason.contains(missing), "{reason}");
        }
    }

    #[test]
    fn real_locations_are_refused_however_they_are_written() {
        let s = Scratch::new();
        let at = |path: &str| s.0.join(path);
        symlink(at("home/share/app"), at("link")).unwrap();
        symlink("link", at("link-to-link")).unwrap();
        symlink(at("home"), at("link-above")).unwrap();
        symlink(at("home/share/not-there"), at("dangling")).unwrap();
        symlink("loop", at("loop")).unwrap();
        // The folder itself is fine, but the data in it is the real one.
        fs::create_dir(at("inside")).unwrap();
        symlink(at("home/share/app/media"), at("inside/media")).unwrap();
        for bad in [
            "$S/home/share/app",
            "$S/home/share/app/",
            "$S/home/share/app/media/deeper",
            "$S/home/share/not-there",
            "$S/home/share/not-there/new",
            "$S/home/share",
            "$S/home/new/../share/./app",
            "../home/share/app",
            "$S/link",
            "$S/link/new",
            "$S/link-to-link",
            "$S/link-above/share/app",
            "$S/link-above/share/not-there",
            "$S/dangling",
            "$S/dangling/new",
            "$S/loop",
            "$S/inside",
            "$S/repo/data",
            "$S/repo",
            "data",
            "data/sources",
            ".",
            "$S/ssd/data",
            "$S/ssd/data/regions",
            "/",
        ] {
            for (dir, data) in [(bad, "$S/test/data"), ("$S/test", bad)] {
                let result = s.check(Some(dir), Some(data));
                assert!(result.is_err(), "{dir} {data}");
            }
        }
    }

    #[test]
    fn real_locations_include_those_without_the_variables() {
        let path = |p: &str| Some(PathBuf::from(p));
        let real = real_locations(path("/xdg"), path("/home/me"), path("/other"));
        for expected in [
            "/xdg/de.zeibig.zerogrid.base",
            "/xdg/de.outdoor-app.desktop",
            "/home/me/.local/share/de.zeibig.zerogrid.base",
            "/home/me/.local/share/de.outdoor-app.desktop",
            "/other/data",
        ] {
            assert!(real.contains(&PathBuf::from(expected)), "{real:?}");
        }
        assert!(real.contains(&Path::new(REPO).join("data")));
        // What Base opens by default, and where `REPO` points.
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(config["identifier"], CURRENT_DIR_NAME);
        assert!(Path::new(REPO).join("scripts/build-region.sh").is_file());
    }

    #[test]
    fn only_the_stand_in_may_build() {
        let s = Scratch::new();
        let fake = Path::new(REPO).join(FAKE_BUILD);
        assert_eq!(check_script(Some(fake.as_os_str()), &fake), Ok(()));
        let copy = s.0.join("fake-build.sh");
        fs::copy(&fake, &copy).unwrap();
        let real = Path::new(REPO).join("scripts/build-region.sh");
        let missing = s.0.join("none.sh");
        for other in [copy.as_path(), &real, &missing, Path::new("")] {
            assert!(
                check_script(Some(other.as_os_str()), &fake).is_err(),
                "{other:?}"
            );
        }
        assert!(check_script(None, &fake).is_err());
        assert!(check_script(Some(missing.as_os_str()), &missing).is_err());

        for (spec, builds) in [
            ("tour.zip;blocked", true),
            ("tour.zip;blocked;more", true),
            ("tour.zip;saved", false),
            ("tour.zip", false),
            ("blocked.zip;fail", false),
        ] {
            assert_eq!(starts_build(OsStr::new(spec)), builds, "{spec}");
        }
    }
}
