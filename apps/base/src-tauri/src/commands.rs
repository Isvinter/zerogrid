//! Tauri commands: each one unpacks its arguments, calls the core and returns
//! the result. Commands are `async` so they run off the UI thread.

use std::fs::File;
use std::io::Write;
use std::path::Path;

use core_app::{
    App, AppError, GpxImport, ImportMode, KnownPosition, PlanRequest, ProfileInfo, RecordingStatus,
    RegionsOverview, RoutePlan, RouteStart, SearchResults, TrackDetail,
};
use core_gpx::parse_gpx;
use core_location::{GpsdSource, GpxReplaySource};
use core_maps::InstalledRegion;
use core_routing::LatLon;
use core_storage::{RouteRecord, TrackRecord};
use core_track::Activity;
use serde::Serialize;
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

use crate::account::{self, Accounts};
use crate::error::{CommandError, CommandResult};
use crate::photo_labels::commands::read_tours_in_background;
use crate::publish::AppPublisher;

/// Set to run the rendering benchmark on start and exit (see docs/ENTWICKELN.md).
const PROBE_ENV: &str = "OUTDOOR_FPS_PROBE";
/// Set to a GPX file to run the UI self-test on start and exit (see docs/ENTWICKELN.md).
const SELFTEST_ENV: &str = "OUTDOOR_SELFTEST";
/// Set to a PNG path to save a picture of the map after start and exit; with
/// `OUTDOOR_SNAPSHOT_VIEW=<lon>,<lat>,<zoom>` the map shows that place first.
const SNAPSHOT_ENV: &str = "OUTDOOR_SNAPSHOT";
const SNAPSHOT_VIEW_ENV: &str = "OUTDOOR_SNAPSHOT_VIEW";
/// `topo`, `winter`, `flying` or `online`: the map style to switch to before the picture is taken.
const SNAPSHOT_STYLE_ENV: &str = "OUTDOOR_SNAPSHOT_STYLE";
const DEFAULT_GPSD_ADDRESS: &str = "localhost:2947";

fn read_file(path: &str) -> CommandResult<String> {
    std::fs::read_to_string(path).map_err(|e| CommandError::io(path, &e))
}

/// Runs a long core operation (network, large files) on the blocking thread
/// pool. For reads: it never waits for a change of the account.
pub(crate) async fn blocking<T, F>(handle: AppHandle, operation: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&App) -> Result<T, AppError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        account::run_read(&handle.state::<App>(), operation)
    })
    .await
    .map_err(|e| CommandError::task(&e))?
    .map_err(CommandError::from)
}

/// Like [`blocking`], for an operation that writes entries: it runs as a
/// job, so the account stays until it is done (see `account.rs`).
pub(crate) async fn blocking_job<T, F>(handle: AppHandle, operation: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&App) -> Result<T, AppError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        account::run_job(
            &handle.state::<Accounts>(),
            &handle.state::<App>(),
            operation,
        )
    })
    .await
    .map_err(|e| CommandError::task(&e))?
    .map_err(CommandError::from)
}

/// Like [`blocking_job`], for a file of an import that began in the account
/// `owner`: `account_changed` if that is no longer open (see
/// [`account::run_job_of`]). The page hears of a change later than it happens.
pub(crate) async fn blocking_job_of<T, F>(
    handle: AppHandle,
    owner: Option<Uuid>,
    operation: F,
) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&App) -> Result<T, AppError> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || {
        account::run_job_of(
            &handle.state::<Accounts>(),
            &handle.state::<App>(),
            owner,
            operation,
        )
    })
    .await
    .map_err(|e| CommandError::task(&e))?
}

// --- map regions ------------------------------------------------------------

#[tauri::command]
pub async fn regions_overview(handle: AppHandle) -> CommandResult<RegionsOverview> {
    blocking(handle, |app| app.regions()).await
}

#[tauri::command]
pub async fn regions_set_source(app: State<'_, App>, source: String) -> CommandResult<()> {
    Ok(app.set_catalog_source(&source)?)
}

/// Returns when the region is installed; progress arrives as `regions:progress` events.
#[tauri::command]
pub async fn region_install(handle: AppHandle, id: String) -> CommandResult<InstalledRegion> {
    tauri::async_runtime::spawn_blocking(move || {
        // Not while the region is published; and it is not published meanwhile.
        let publisher = handle.state::<AppPublisher>();
        let _downloading = publisher.begin_download(&id)?;
        Ok(handle.state::<App>().install_region(&id)?)
    })
    .await
    .map_err(|e| CommandError::task(&e))?
}

#[tauri::command]
pub async fn region_cancel(app: State<'_, App>, id: String) -> CommandResult<()> {
    app.cancel_region_download(&id);
    Ok(())
}

/// Shows or hides an installed region without deleting it: a hidden region
/// serves no tiles, routing, elevation or search. The choice is kept.
#[tauri::command]
pub async fn region_set_enabled(handle: AppHandle, id: String, enabled: bool) -> CommandResult<()> {
    blocking(handle, move |app| app.set_region_enabled(&id, enabled)).await
}

// `region_delete` is in `build`: it also removes what a build left behind.

// --- search -----------------------------------------------------------------

#[tauri::command]
pub async fn search_text(
    handle: AppHandle,
    text: String,
    near: LatLon,
    radius_m: f64,
    limit: usize,
) -> CommandResult<SearchResults> {
    blocking(handle, move |app| {
        Ok(app.search(&text, near, radius_m, limit))
    })
    .await
}

#[tauri::command]
pub async fn search_category(
    handle: AppHandle,
    category: String,
    near: LatLon,
    radius_m: f64,
    limit: usize,
) -> CommandResult<SearchResults> {
    blocking(handle, move |app| {
        app.search_category(&category, near, radius_m, limit)
    })
    .await
}

#[tauri::command]
pub async fn route_start_check(
    app: State<'_, App>,
    position: Option<KnownPosition>,
    target: LatLon,
) -> CommandResult<RouteStart> {
    Ok(app.route_start(position, target))
}

#[tauri::command]
pub async fn route_is_unsaved(app: State<'_, App>, request: PlanRequest) -> CommandResult<bool> {
    Ok(app.route_is_unsaved(&request))
}

// --- routes -----------------------------------------------------------------

#[tauri::command]
pub async fn route_profiles(app: State<'_, App>) -> CommandResult<Vec<ProfileInfo>> {
    Ok(app.route_profiles())
}

/// Computes a route leg by leg; it becomes the planned route.
#[tauri::command]
pub async fn route_plan(handle: AppHandle, request: PlanRequest) -> CommandResult<RoutePlan> {
    blocking(handle, move |app| {
        Ok(app.plan_route(&request)?.for_display(DISPLAY_SAMPLES))
    })
    .await
}

/// Elevation samples sent to the page for a route: plenty for the chart, and
/// small enough to send on every click for routes of a thousand kilometres.
pub(crate) const DISPLAY_SAMPLES: usize = 2000;

#[tauri::command]
pub async fn route_clear(app: State<'_, App>) -> CommandResult<()> {
    app.clear_planned_route();
    Ok(())
}

/// "Leeren": the next "save" stores a new route instead of the loaded one.
#[tauri::command]
pub async fn route_new(app: State<'_, App>) -> CommandResult<()> {
    app.start_new_route();
    Ok(())
}

#[tauri::command]
pub async fn route_save(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    name: String,
    request: PlanRequest,
    over: Option<Uuid>,
) -> CommandResult<RouteRecord> {
    let _job = accounts.job();
    // `route_not_shown`: the core plans another route than `request`, the
    // one on the page; nothing was written. `over`: the saved route the page
    // stands for; if the core has another one loaded, a new route is stored.
    Ok(app.save_planned_route_over(&name, &request, over)?)
}

#[tauri::command]
pub async fn route_save_new(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    name: String,
    request: PlanRequest,
) -> CommandResult<RouteRecord> {
    let _job = accounts.job();
    Ok(app.save_planned_route_as_new(&name, &request)?)
}

#[tauri::command]
pub async fn routes_list(app: State<'_, App>) -> CommandResult<Vec<RouteRecord>> {
    Ok(app.saved_routes()?)
}

/// Loads a saved route; it becomes the planned route.
#[tauri::command]
pub async fn route_load(app: State<'_, App>, id: Uuid) -> CommandResult<RoutePlan> {
    Ok(app.saved_route(id)?.for_display(DISPLAY_SAMPLES))
}

/// The planned route of the core and the saved route it stands for.
#[derive(Serialize)]
pub struct PlannedRoute {
    /// `None` once the planned route no longer stands for a saved one, as
    /// after a change from elsewhere to a route edited here.
    id: Option<Uuid>,
    plan: RoutePlan,
}

/// What the core plans now; `None` if no route is planned. The page asks
/// after a round took the route it has loaded. Reading it tells the core
/// that the screen shows it: call it only to show it.
#[tauri::command]
pub async fn route_planned(app: State<'_, App>) -> CommandResult<Option<PlannedRoute>> {
    // The plan first: a round that changes either after these reads tells
    // the page again.
    let plan = app.planned_route();
    let id = app.loaded_route();
    Ok(plan.map(|plan| PlannedRoute {
        id,
        plan: plan.for_display(DISPLAY_SAMPLES),
    }))
}

/// The saved route the planned route stands for. Unlike `route_planned`, no
/// look at a plan the planner followed: the page asks it to decide.
#[tauri::command]
pub async fn route_loaded(app: State<'_, App>) -> CommandResult<Option<Uuid>> {
    Ok(app.loaded_route())
}

/// The planned route stays, but no longer stands for the saved one: the
/// next "save" stores a new route.
#[tauri::command]
pub async fn route_detach(app: State<'_, App>) -> CommandResult<()> {
    app.detach_planned_route();
    Ok(())
}

#[tauri::command]
pub async fn route_delete(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
) -> CommandResult<()> {
    let _job = accounts.job();
    Ok(app.delete_route(id)?)
}

/// Writes the planned route as GPX.
#[tauri::command]
pub async fn route_export_gpx(
    app: State<'_, App>,
    name: String,
    path: String,
) -> CommandResult<()> {
    let xml = app.export_planned_route_gpx(&name)?;
    std::fs::write(&path, xml).map_err(|e| CommandError::io(&path, &e))
}

// --- recording ------------------------------------------------------------

#[tauri::command]
pub async fn recording_start(
    app: State<'_, App>,
    activity: Activity,
) -> CommandResult<RecordingStatus> {
    Ok(app.start_recording(activity)?)
}

#[tauri::command]
pub async fn recording_pause(app: State<'_, App>) -> CommandResult<RecordingStatus> {
    Ok(app.pause_recording()?)
}

#[tauri::command]
pub async fn recording_resume(app: State<'_, App>) -> CommandResult<RecordingStatus> {
    Ok(app.resume_recording()?)
}

#[tauri::command]
pub async fn recording_stop(app: State<'_, App>) -> CommandResult<Option<TrackRecord>> {
    Ok(app.stop_recording()?)
}

/// Everything the frontend needs to draw the recording after a (re)load.
#[derive(Serialize)]
pub struct RecordingState {
    status: RecordingStatus,
    line: Vec<Vec<[f64; 2]>>,
    interrupted: Option<TrackRecord>,
}

#[tauri::command]
pub async fn recording_state(app: State<'_, App>) -> CommandResult<RecordingState> {
    Ok(RecordingState {
        status: app.recording_status(),
        line: app.recording_line(),
        interrupted: app.interrupted_recording()?,
    })
}

#[tauri::command]
pub async fn recording_continue_interrupted(app: State<'_, App>) -> CommandResult<RecordingState> {
    let status = app.continue_interrupted()?;
    Ok(RecordingState {
        status,
        line: app.recording_line(),
        interrupted: None,
    })
}

#[tauri::command]
pub async fn recording_finish_interrupted(
    app: State<'_, App>,
) -> CommandResult<Option<TrackRecord>> {
    Ok(app.finish_interrupted()?)
}

// --- tracks ---------------------------------------------------------------

#[tauri::command]
pub async fn tracks_list(app: State<'_, App>) -> CommandResult<Vec<TrackRecord>> {
    Ok(app.list_tracks()?)
}

#[tauri::command]
pub async fn track_detail(app: State<'_, App>, id: Uuid) -> CommandResult<TrackDetail> {
    Ok(app.track_detail(id)?)
}

#[tauri::command]
pub async fn flight_ground(app: State<'_, App>, id: Uuid) -> CommandResult<Vec<Option<f64>>> {
    Ok(app.flight_ground(id)?)
}

#[tauri::command]
pub async fn track_rename(
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
    name: String,
) -> CommandResult<()> {
    let _job = accounts.job();
    Ok(app.rename_track(id, &name)?)
}

#[tauri::command]
pub async fn track_delete(
    handle: AppHandle,
    app: State<'_, App>,
    accounts: State<'_, Accounts>,
    id: Uuid,
) -> CommandResult<()> {
    {
        let _job = accounts.job();
        crate::media::delete_tour(&app, id)?;
    }
    // The faces on its photos go too.
    read_tours_in_background(&handle);
    Ok(())
}

/// Takes over what of a GPX file is not there yet. The page asks for the
/// refresh of the stored values itself, once after all files of an import
/// (`refresh_tour_values`): each run looks at every tour.
#[tauri::command]
pub async fn track_import_gpx(
    handle: AppHandle,
    path: String,
    activity: Option<Activity>,
    mode: ImportMode,
    account: Option<Uuid>,
) -> CommandResult<GpxImport> {
    // Without the path, as errors are logged; the page names the file.
    let xml = std::fs::read_to_string(&path).map_err(|e| CommandError::io("GPX", &e))?;
    blocking_job_of(handle, account, move |app| {
        app.take_gpx(&xml, activity, mode)
    })
    .await
}

#[tauri::command]
pub async fn track_export_gpx(app: State<'_, App>, id: Uuid, path: String) -> CommandResult<()> {
    let xml = app.export_gpx(id)?;
    std::fs::write(&path, xml).map_err(|e| CommandError::io(&path, &e))
}

// --- location -------------------------------------------------------------

/// Plays back the first track of a GPX file as if it were the GPS receiver.
#[tauri::command]
pub async fn location_start_replay(
    app: State<'_, App>,
    path: String,
    speed: f64,
) -> CommandResult<()> {
    let doc = parse_gpx(&read_file(&path)?).map_err(core_app::AppError::from)?;
    let points = doc
        .tracks
        .into_iter()
        .flat_map(|t| t.segments)
        .flat_map(|s| s.points)
        .collect();
    Ok(app.set_location_source(Box::new(GpxReplaySource::new(points, speed)))?)
}

#[tauri::command]
pub async fn location_start_gpsd(
    app: State<'_, App>,
    address: Option<String>,
) -> CommandResult<()> {
    let address = address.unwrap_or_else(|| DEFAULT_GPSD_ADDRESS.to_owned());
    Ok(app.set_location_source(Box::new(GpsdSource::new(address)))?)
}

#[tauri::command]
pub async fn location_stop(app: State<'_, App>) -> CommandResult<()> {
    app.stop_location_source();
    Ok(())
}

// --- diagnostics ----------------------------------------------------------

#[tauri::command]
pub fn probe_enabled() -> bool {
    std::env::var_os(PROBE_ENV).is_some()
}

/// Set to run the self-test of the sections in the rail on start and exit (see docs/ENTWICKELN.md).
const SELFTEST_SHELL_ENV: &str = "OUTDOOR_SELFTEST_SHELL";

#[tauri::command]
pub fn selftest_shell() -> bool {
    std::env::var_os(SELFTEST_SHELL_ENV).is_some()
}

/// Set to a tour package (ZIP from Trail) to import it twice through the
/// "Touren" section on start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_TOURS_ENV: &str = "OUTDOOR_SELFTEST_TOURS";

#[tauri::command]
pub fn selftest_tours() -> Option<String> {
    std::env::var(SELFTEST_TOURS_ENV).ok()
}

/// Set to the folder `fixtures/flights` to import its flights and go through
/// the flight log in "Touren" on start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_FLIGHTS_ENV: &str = "OUTDOOR_SELFTEST_FLIGHTS";

#[tauri::command]
pub fn selftest_flights() -> Option<String> {
    std::env::var(SELFTEST_FLIGHTS_ENV).ok()
}

/// Set to `<tour package>;<folder>` (`fixtures/tours/zugspitze-mini.zip` and
/// `fixtures/flights`) to import them and go through "Statistik" on start,
/// report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_STATS_ENV: &str = "OUTDOOR_SELFTEST_STATS";

#[tauri::command]
pub fn selftest_stats() -> Option<String> {
    std::env::var(SELFTEST_STATS_ENV).ok()
}

/// Set to `1` to go through "Ausrüstung" on start (items, modules, deleting),
/// report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_GEAR_ENV: &str = "OUTDOOR_SELFTEST_GEAR";

#[tauri::command]
pub fn selftest_gear() -> bool {
    std::env::var_os(SELFTEST_GEAR_ENV).is_some()
}

/// Set to a tour package (`fixtures/tours/zugspitze-mini.zip`) to import it
/// and go through the body data and the energy of the tour on start, report
/// and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_BODY_ENV: &str = "OUTDOOR_SELFTEST_BODY";

#[tauri::command]
pub fn selftest_body() -> Option<String> {
    std::env::var(SELFTEST_BODY_ENV).ok()
}

/// Set to `1` to plan and save a route and go through its "Packliste" on
/// start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_PACK_ENV: &str = "OUTDOOR_SELFTEST_PACK";
/// Which state of the packing list the picture of `OUTDOOR_SNAPSHOT` shows:
/// `fresh`, `modules`, `ticked`, `removed`, `add` or `list` (see docs/ENTWICKELN.md).
const SELFTEST_PACK_SHOT_ENV: &str = "OUTDOOR_SELFTEST_PACK_SHOT";

/// What the packing list self-test needs to know.
#[derive(Serialize)]
pub struct SelftestPack {
    /// The state the picture shows; `None` without `OUTDOOR_SNAPSHOT`.
    shot: Option<String>,
}

#[tauri::command]
pub fn selftest_pack() -> Option<SelftestPack> {
    std::env::var_os(SELFTEST_PACK_ENV)?;
    let shot = std::env::var_os(SNAPSHOT_ENV)
        .map(|_| std::env::var(SELFTEST_PACK_SHOT_ENV).unwrap_or_else(|_| "list".into()));
    Some(SelftestPack { shot })
}

/// Writes a new file into the data folder, to be imported; returns its path.
/// Only in the self-tests of the tours and the flights.
#[tauri::command]
pub fn selftest_flight_file(name: String, text: String) -> CommandResult<String> {
    let wanted = [SELFTEST_FLIGHTS_ENV, SELFTEST_TOURS_ENV];
    if wanted.iter().all(|name| std::env::var_os(name).is_none()) {
        let reason = format!("none of {} is set", wanted.join(", "));
        return Err(CommandError::task(&reason));
    }
    crate::selftest::check().map_err(|reason| CommandError::task(&reason))?;
    if Path::new(&name).file_name() != Some(name.as_ref()) {
        return Err(CommandError::task(&"not the name of a file"));
    }
    let dir = std::env::var_os(crate::DATA_DIR_ENV).unwrap_or_default();
    let path = Path::new(&dir).join(&name);
    File::create_new(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|e| CommandError::io(&name, &e))?;
    Ok(path.to_string_lossy().into_owned())
}

/// Set to the folder `fixtures` to run the self-test of the flight map on start,
/// report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_FLIGHTMAP_ENV: &str = "OUTDOOR_SELFTEST_FLIGHTMAP";

#[tauri::command]
pub fn selftest_flightmap() -> Option<String> {
    std::env::var(SELFTEST_FLIGHTMAP_ENV).ok()
}

/// Copies `fixtures/regions/mini` into the regions folder of `data`, before the core
/// opens it (it reads the regions only then). Only in the flight map self-test.
pub fn selftest_flightmap_region(data: &Path) -> Result<(), String> {
    let Ok(fixtures) = std::env::var(SELFTEST_FLIGHTMAP_ENV) else {
        return Ok(());
    };
    crate::selftest::check()?;
    copy_mini_region(Path::new(&fixtures), data)
}

/// Copies `regions/mini` of the folder `fixtures` into the regions folder of `data`.
pub(crate) fn copy_mini_region(fixtures: &Path, data: &Path) -> Result<(), String> {
    let region = data.join("regions").join("mini");
    std::fs::create_dir_all(&region).map_err(|e| format!("regions: {e}"))?;
    let source = fixtures.join("regions").join("mini");
    for entry in std::fs::read_dir(&source).map_err(|e| format!("{}: {e}", source.display()))? {
        let entry = entry.map_err(|e| format!("mini: {e}"))?;
        std::fs::copy(entry.path(), region.join(entry.file_name()))
            .map_err(|e| format!("mini: {e}"))?;
    }
    Ok(())
}

/// Set to the address of a ZeroGrid server (with `OUTDOOR_SELFTEST_PUBLISH_KEY`
/// its upload key) to publish a test region to it through the "Server" part
/// of "Karten" on start, report and exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_PUBLISH_ENV: &str = "OUTDOOR_SELFTEST_PUBLISH";
const SELFTEST_PUBLISH_KEY_ENV: &str = "OUTDOOR_SELFTEST_PUBLISH_KEY";
/// The fixtures of the repository this program was compiled in.
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../fixtures");

/// What the publish self-test types in. Never part of its report.
#[derive(Serialize)]
pub struct SelftestPublish {
    address: String,
    key: String,
}

#[tauri::command]
pub fn selftest_publish() -> Option<SelftestPublish> {
    let address = std::env::var(SELFTEST_PUBLISH_ENV).ok()?;
    let key = std::env::var(SELFTEST_PUBLISH_KEY_ENV).unwrap_or_default();
    Some(SelftestPublish { address, key })
}

/// Set to the address of a ZeroGrid server with accounts, with
/// `OUTDOOR_SELFTEST_ACCOUNTS_CODES=<code>,<code>` invitations for `alex` and
/// `kim`, to sign in, switch and lock through the page on start, report and
/// exit (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_ACCOUNTS_ENV: &str = "OUTDOOR_SELFTEST_ACCOUNTS";
const SELFTEST_ACCOUNTS_CODES_ENV: &str = "OUTDOOR_SELFTEST_ACCOUNTS_CODES";
/// `signin` or `account`: which page the picture of `OUTDOOR_SNAPSHOT` shows.
const SELFTEST_ACCOUNTS_SHOT_ENV: &str = "OUTDOOR_SELFTEST_ACCOUNTS_SHOT";

/// Set to `1` to run the self-test of "Nachrichten" on start, report and exit:
/// Base starts a test server of its own (the `zerogrid-server` built next to
/// it) in the data folder on a free local port, see `selftest.rs` and docs/ENTWICKELN.md.
pub(crate) const SELFTEST_MESSAGES_ENV: &str = "OUTDOOR_SELFTEST_MESSAGES";

/// What the accounts self-test types in and imports. Address and codes are
/// never part of its report.
#[derive(Serialize)]
pub struct SelftestAccounts {
    address: String,
    codes: Vec<String>,
    /// A tour package with a note and a GPX file: two tours without owner.
    tours: Vec<String>,
    shot: String,
}

#[tauri::command]
pub fn selftest_accounts() -> CommandResult<Option<SelftestAccounts>> {
    let Ok(address) = std::env::var(SELFTEST_ACCOUNTS_ENV) else {
        return Ok(None);
    };
    crate::selftest::check().map_err(|reason| CommandError::task(&reason))?;
    let codes = std::env::var(SELFTEST_ACCOUNTS_CODES_ENV).unwrap_or_default();
    let codes: Vec<String> = codes
        .split(',')
        .map(|code| code.trim().to_owned())
        .collect();
    let fixtures = Path::new(FIXTURES);
    let tours = [
        fixtures.join("tours/zugspitze-mini.zip"),
        fixtures.join("gpx/synthetic_two_segments.gpx"),
    ];
    Ok(Some(SelftestAccounts {
        address,
        codes,
        tours: tours
            .iter()
            .map(|path| path.to_string_lossy().into_owned())
            .collect(),
        shot: std::env::var(SELFTEST_ACCOUNTS_SHOT_ENV).unwrap_or_else(|_| "account".into()),
    }))
}

/// Copies `fixtures/regions/mini` into the regions folder of `data` before the
/// core opens it, as `selftest_flightmap_region` does. Only in the publish self-test.
pub fn selftest_publish_region(data: &Path) -> Result<(), String> {
    if std::env::var_os(SELFTEST_PUBLISH_ENV).is_none() {
        return Ok(());
    }
    crate::selftest::check()?;
    copy_mini_region(Path::new(FIXTURES), data)
}

/// Installs the region `mini` again with a higher `version` in its manifest,
/// so that the server has an older one; returns the new version. Only in the
/// publish self-test.
#[tauri::command]
pub fn selftest_publish_bump(app: State<'_, App>) -> CommandResult<String> {
    if std::env::var_os(SELFTEST_PUBLISH_ENV).is_none() {
        let reason = format!("{SELFTEST_PUBLISH_ENV} is not set");
        return Err(CommandError::task(&reason));
    }
    crate::selftest::check().map_err(|reason| CommandError::task(&reason))?;
    let data = std::env::var_os(crate::DATA_DIR_ENV).unwrap_or_default();
    let installed = Path::new(&data).join("regions").join("mini");
    let package = Path::new(&data).join("selftest-bump");
    std::fs::create_dir_all(&package).map_err(|e| CommandError::io("selftest-bump", &e))?;
    for entry in std::fs::read_dir(&installed).map_err(|e| CommandError::io("mini", &e))? {
        let entry = entry.map_err(|e| CommandError::io("mini", &e))?;
        std::fs::copy(entry.path(), package.join(entry.file_name()))
            .map_err(|e| CommandError::io("mini", &e))?;
    }
    let manifest = package.join("manifest.json");
    let text = std::fs::read_to_string(&manifest).map_err(|e| CommandError::io("manifest", &e))?;
    let mut json: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| CommandError::task(&e))?;
    let old = json["version"].as_str().unwrap_or_default().to_owned();
    // Versions are compared as text; a longer one with the same start is higher.
    let version = old
        .parse::<u64>()
        .map_or_else(|_| format!("{old}1"), |n| (n + 1).to_string());
    json["version"] = serde_json::Value::String(version.clone());
    std::fs::write(&manifest, json.to_string()).map_err(|e| CommandError::io("manifest", &e))?;
    app.install_local_region(&package)?;
    Ok(version)
}

/// Copies the invented airspaces from `fixtures` into the data folder; the region
/// came at the start, see `selftest_flightmap_region`. Only in that self-test.
#[tauri::command]
pub fn selftest_flightmap_prepare(fixtures: String) -> CommandResult<()> {
    if std::env::var_os(SELFTEST_FLIGHTMAP_ENV).is_none() {
        let reason = format!("{SELFTEST_FLIGHTMAP_ENV} is not set");
        return Err(CommandError::task(&reason));
    }
    crate::selftest::check().map_err(|reason| CommandError::task(&reason))?;
    let data = std::env::var_os(crate::DATA_DIR_ENV).unwrap_or_default();
    let airspace = Path::new(&data).join("airspace");
    std::fs::create_dir_all(&airspace).map_err(|e| CommandError::io("airspace", &e))?;
    let file = "sylvenstein-test.txt";
    std::fs::copy(
        Path::new(&fixtures).join("flights-map").join(file),
        airspace.join(file),
    )
    .map_err(|e| CommandError::io(file, &e))?;
    Ok(())
}

/// Set to `<zip>;<mode>` to type into a note of the tour package on start and
/// close the window at once (see docs/ENTWICKELN.md).
pub(crate) const SELFTEST_CLOSE_ENV: &str = "OUTDOOR_SELFTEST_CLOSE";

#[tauri::command]
pub fn selftest_close() -> Option<String> {
    std::env::var(SELFTEST_CLOSE_ENV).ok()
}

/// Asks the window to close as its close button does, once after each of these
/// times from now, whatever the page does meanwhile; only in that self-test.
#[tauri::command]
pub fn selftest_close_window(window: tauri::WebviewWindow, after_ms: Vec<u64>) {
    if std::env::var_os(SELFTEST_CLOSE_ENV).is_none() {
        return;
    }
    for ms in after_ms {
        let window = window.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            eprintln!("[selftest] close requested {ms} ms after the call");
            if let Err(e) = window.close() {
                eprintln!("error: {e}");
            }
        });
    }
}

/// Set to a catalog location to run the region self-test on start and exit (see docs/ENTWICKELN.md).
const SELFTEST_REGIONS_ENV: &str = "OUTDOOR_SELFTEST_REGIONS";

#[tauri::command]
pub fn selftest_regions() -> Option<String> {
    std::env::var(SELFTEST_REGIONS_ENV).ok()
}

/// Set to `<lat>,<lon>;<lat>,<lon>[;…]` to plan a hike between these points
/// through the user interface on start, report and exit (see docs/ENTWICKELN.md).
const SELFTEST_ROUTE_ENV: &str = "OUTDOOR_SELFTEST_ROUTE";

#[tauri::command]
pub fn selftest_route() -> Option<String> {
    std::env::var(SELFTEST_ROUTE_ENV).ok()
}

/// Set to `<text>;<lat>,<lon>` to go through search and "Route hierher" with
/// real mouse events on start, report and exit (see docs/ENTWICKELN.md).
const SELFTEST_SEARCH_ENV: &str = "OUTDOOR_SELFTEST_SEARCH";

#[tauri::command]
pub fn selftest_search() -> Option<String> {
    std::env::var(SELFTEST_SEARCH_ENV).ok()
}

/// Replay speed of the recording self-test; 1 records in real time.
#[tauri::command]
pub fn selftest_speed() -> Option<f64> {
    std::env::var("OUTDOOR_SELFTEST_SPEED").ok()?.parse().ok()
}

/// Set to report how long the page took to start and exit (see docs/ENTWICKELN.md).
#[tauri::command]
pub fn startup_probe() -> bool {
    std::env::var_os("OUTDOOR_STARTUP_PROBE").is_some()
}

#[tauri::command]
pub fn selftest_gpx() -> Option<String> {
    std::env::var(SELFTEST_ENV).ok()
}

#[tauri::command]
pub fn probe_report(app: tauri::AppHandle, report: serde_json::Value) {
    println!("{report}");
    app.exit(0);
}

/// Forwards frontend diagnostics to the terminal.
#[tauri::command]
pub fn ui_log(level: String, message: String) {
    eprintln!("[ui:{level}] {message}");
}

#[derive(Serialize)]
pub struct SnapshotRequest {
    path: String,
    view: Option<[f64; 3]>,
    style: Option<String>,
}

#[tauri::command]
pub fn snapshot_request() -> Option<SnapshotRequest> {
    let path = std::env::var(SNAPSHOT_ENV).ok()?;
    let view = std::env::var(SNAPSHOT_VIEW_ENV).ok().and_then(|value| {
        let numbers: Vec<f64> = value
            .split(',')
            .filter_map(|part| part.trim().parse().ok())
            .collect();
        <[f64; 3]>::try_from(numbers).ok()
    });
    let style = std::env::var(SNAPSHOT_STYLE_ENV).ok();
    Some(SnapshotRequest { path, view, style })
}

/// Writes the picture requested through `OUTDOOR_SNAPSHOT` and ends the app.
#[tauri::command]
pub fn snapshot_save(app: tauri::AppHandle, png: Vec<u8>) {
    let Ok(path) = std::env::var(SNAPSHOT_ENV) else {
        return;
    };
    let code = match std::fs::write(&path, &png) {
        Ok(()) if !png.is_empty() => 0,
        Ok(()) => {
            eprintln!("error: the map could not be captured");
            1
        }
        Err(e) => {
            eprintln!("error: {path}: {e}");
            1
        }
    };
    app.exit(code);
}
