//! The app: glue between the user interface and the crates that do the work.
//!
//! This first version is the test app for iOS background operation: it plays the vario
//! tone from the sensors, shows how regularly each sensor delivers, and logs everything.
//! On the desktop the sensors are replaced by a simulated flight.

mod airspace;
mod airspace_update;
mod audio;
mod hotspot_store;
mod maps;
mod send;
mod session_marker;
mod settings;
mod share;
#[cfg(desktop)]
mod sim;
mod smoke;
mod stats;
mod sync;
mod thermal_cache;
mod thermal_layer;
mod transfer_log;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use flight_core::airspace_warning::WarningSettings;
use flight_core::settings::VarioSettings;
use serde::Serialize;

use crate::settings::{SettingsDto, WarningDto};
use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_vario_sensors::{Permissions, SensorStart, VarioSensorsExt};
use vario_audio::alert::Alert;
use vario_audio::voice::ToneControl;
use vario_engine::flights::{self, FlightEntry};
use vario_engine::{Engine, HotspotLayer, Status, TrackPoint};

use crate::audio::AudioThread;

/// Everything that exists only while the vario is running. Dropping it stops it all.
struct Session {
    engine: Engine,
    /// The layers of thermal points this engine got last; `None` until the first. Kept
    /// per session: a new engine gets them at its start (see `hand_layers_at_start`) and
    /// again with the page's next tick.
    hotspot_layers: Option<Vec<HotspotLayer>>,
    // The two fields below are never read; they are kept because dropping them stops
    // the audio output and the simulator.
    _audio: Option<AudioThread>,
    #[cfg(desktop)]
    _simulator: sim::Simulator,
}

/// State managed by Tauri and handed to the commands below.
#[derive(Default)]
struct AppState {
    session: Mutex<Option<Session>>,
    /// The current settings; loaded from the settings file when the app starts.
    settings: Mutex<VarioSettings>,
    /// Airspace warning settings, from their own file.
    warning: Mutex<WarningSettings>,
    /// Start (Unix time) of the last session if it ended without "Stop"; shown to the
    /// user once.
    interrupted: Mutex<Option<i64>>,
}

impl AppState {
    fn session(&self) -> std::sync::MutexGuard<'_, Option<Session>> {
        self.session
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn settings(&self) -> std::sync::MutexGuard<'_, VarioSettings> {
        self.settings
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn warning(&self) -> std::sync::MutexGuard<'_, WarningSettings> {
        self.warning
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Runs `f` with the engine if the vario is running.
    fn with_engine(&self, f: impl FnOnce(&Engine)) {
        if let Some(session) = self.session().as_ref() {
            f(&session.engine);
        }
    }

    fn interrupted(&self) -> std::sync::MutexGuard<'_, Option<i64>> {
        self.interrupted
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

/// What `start` reports back to the user interface.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StartInfo {
    sensors: SensorStart,
    /// Description of the audio output, or the reason why there is none.
    audio: String,
    log_dir: Option<String>,
}

// A function marked `#[tauri::command]` can be called from JavaScript with
// `invoke("start")`. Commands declared `async` run on a background thread; that is
// required here because the plugin call waits for work done on the main thread.
#[tauri::command]
async fn start(app: AppHandle, state: State<'_, AppState>) -> Result<StartInfo, String> {
    // The flight goes first: a send to Base and a round of the synchronisation end on
    // their own threads, not waited for.
    app.state::<send::Transfer>().gate.pause_for_start();
    app.state::<sync::AccountSync>().gate.cancel();
    if state.session().is_some() {
        return Err("already running".to_owned());
    }

    // `*` copies the settings out of the lock, which is released right away.
    let settings = *state.settings();
    let control = ToneControl::new(&settings);
    // Open the channel first so no sample of the sensors started next is lost.
    let events = sensor_bridge::connect();

    // On iOS this also activates the audio session, which must happen before the
    // audio output is opened.
    let sensors = app
        .vario_sensors()
        .start()
        .inspect_err(|_| sensor_bridge::disconnect())?;

    let (audio, audio_info) = match AudioThread::start(control.clone()) {
        Ok((thread, info)) => (Some(thread), info),
        Err(error) => (None, format!("no audio: {error}")),
    };

    let log_dir = log_dir(&app);
    let engine = Engine::start(
        events,
        control,
        &settings,
        log_dir.clone(),
        flights_dir(&app),
    )
    .map_err(|error| format!("could not start: {error}"))
    .inspect_err(|_| sensor_bridge::disconnect())?;
    engine.set_warning_settings(state.warning().clone());
    engine.set_airspaces(airspace::loaded(&app));
    if let Some(terrain) = engine_terrain(&app) {
        engine.set_terrain(terrain);
    }

    session_marker::create(&app);
    *state.interrupted() = None;
    let mut session = state.session();
    *session = Some(Session {
        engine,
        hotspot_layers: None,
        _audio: audio,
        #[cfg(desktop)]
        _simulator: sim::Simulator::start(),
    });
    // A send or a round that began since the pause above (they check the session under
    // the same lock) is stopped as well.
    app.state::<send::Transfer>().gate.pause_for_start();
    app.state::<sync::AccountSync>().gate.cancel();
    drop(session);
    hand_layers_at_start(&app);

    Ok(StartInfo {
        sensors,
        audio: audio_info,
        log_dir: log_dir.map(|dir| dir.to_string_lossy().into_owned()),
    })
}

/// The ground for the engine: the installed regions. In the desktop self-test also the
/// made-up ground under the simulated flight where no region knows the ground
/// (`sim::SmokeGround`), so that it can check the landing point and the thermal points.
// `Arc<dyn Terrain>`: a shared terrain of any type that implements the trait.
fn engine_terrain(app: &AppHandle) -> Option<Arc<dyn flight_core::terrain::Terrain>> {
    let regions = maps::store(app).map(|store| {
        Arc::new(maps::RegionTerrain(store)) as Arc<dyn flight_core::terrain::Terrain>
    });
    #[cfg(desktop)]
    if smoke::enabled() {
        return Some(Arc::new(sim::SmokeGround { regions }));
    }
    regions
}

#[tauri::command]
async fn stop(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    // `take` moves the session out of the state and leaves `None` behind.
    let session = state.session().take();
    let result = app.vario_sensors().stop();
    sensor_bridge::disconnect();
    drop(session);
    session_marker::remove(&app);
    result
}

/// The last session, if it ended without "Stop" (see [`session_marker`]).
#[tauri::command]
async fn interrupted_session(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<session_marker::InterruptedSession>, String> {
    let Some(started) = *state.interrupted() else {
        return Ok(None);
    };
    let mut flights = Vec::new();
    if let Some(dir) = flights_dir(&app) {
        for flight in flights::list(&dir).map_err(|error| error.to_string())? {
            if let Some(modified) = session_marker::modified_unix(&dir.join(&flight.file_name)) {
                flights.push((flight, modified));
            }
        }
    }
    Ok(Some(session_marker::describe(started, &flights)))
}

/// The user has seen the notice about the interrupted session.
#[tauri::command]
fn dismiss_interrupted_session(state: State<'_, AppState>) {
    *state.interrupted() = None;
}

/// The permissions the app depends on. `async` because the plugin call must not run on
/// the main thread, where Tauri runs synchronous commands.
#[tauri::command]
async fn permissions(app: AppHandle) -> Result<Permissions, String> {
    app.vario_sensors().permissions()
}

/// Opens the app's page in the system settings, where the user can grant permissions.
#[tauri::command]
async fn open_settings(app: AppHandle) -> Result<(), String> {
    app.vario_sensors().open_settings()
}

/// Installed offline map regions and the map style for them. Reads the regions folder
/// again, so regions copied in meanwhile are found.
#[tauri::command]
async fn offline_maps(app: AppHandle) -> Result<maps::OfflineMaps, String> {
    let maps = maps::reload(&app)?;
    // Regions may have changed: the engine gets the new ground elevations.
    if let Some(terrain) = engine_terrain(&app) {
        app.state::<AppState>()
            .with_engine(|engine| engine.set_terrain(terrain));
    }
    Ok(maps)
}

/// All airspaces from the OpenAir files in the folder `airspace`, as GeoJSON for the
/// map, plus what was read from each file. Reads the folder again every time.
#[tauri::command]
async fn airspaces(app: AppHandle) -> Result<airspace::Airspaces, String> {
    let airspaces = airspace::load(&app)?;
    // The warnings must refer to the same list as the map (indices).
    let list = airspace::loaded(&app);
    app.state::<AppState>()
        .with_engine(|engine| engine.set_airspaces(list));
    Ok(airspaces)
}

/// The countries whose airspaces can be loaded from openAIP, and which are chosen.
#[tauri::command]
fn airspace_countries(app: AppHandle) -> Vec<airspace_update::Country> {
    airspace_update::countries(&app)
}

/// What `update_airspaces` reports: per country, and the airspaces read afterwards.
#[derive(Serialize)]
struct AirspaceUpdate {
    results: Vec<airspace_update::CountryResult>,
    airspaces: airspace::Airspaces,
}

/// Downloads the airspaces of these countries from openAIP where they changed, then
/// reads all files again (the warnings use them at once).
#[tauri::command]
async fn update_airspaces(
    app: AppHandle,
    countries: Vec<String>,
) -> Result<AirspaceUpdate, String> {
    // The download blocks; keep it off the threads that serve the page.
    let worker = app.clone();
    let results =
        tauri::async_runtime::spawn_blocking(move || airspace_update::update(&worker, &countries))
            .await
            .map_err(|error| error.to_string())??;
    let airspaces = airspaces(app).await?;
    Ok(AirspaceUpdate { results, airspaces })
}

/// Deletes an OpenAir file and reads the remaining ones; the warnings use them at once.
#[tauri::command]
async fn delete_airspace_file(app: AppHandle, name: String) -> Result<airspace::Airspaces, String> {
    airspace::delete_file(&app, &name)?;
    airspaces(app).await
}

#[tauri::command]
fn get_warning_settings(state: State<'_, AppState>) -> WarningDto {
    state.warning().clone().into()
}

#[tauri::command]
fn default_warning_settings() -> WarningDto {
    WarningSettings::default().into()
}

/// Checks, applies and saves the airspace warning settings.
#[tauri::command]
fn set_warning_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: WarningDto,
) -> Result<(), String> {
    let settings = WarningSettings::from(settings);
    settings.validate().map_err(|error| error.to_string())?;
    *state.warning() = settings.clone();
    state.with_engine(|engine| engine.set_warning_settings(settings.clone()));
    settings::save_warning(&app, &settings)
}

/// Silences the near warning of an airspace until it ends.
#[tauri::command]
fn acknowledge_warning(state: State<'_, AppState>, index: usize) {
    state.with_engine(|engine| engine.acknowledge_warning(index));
}

/// The airspaces at a position (from the files read last), lowest first.
#[tauri::command]
fn airspaces_at(
    app: AppHandle,
    latitude: f64,
    longitude: f64,
) -> Vec<airspace_store::AirspaceInfo> {
    airspace::at(&app, latitude, longitude)
}

/// Saves which airspace categories the map hides; returns them as stored.
#[tauri::command]
fn set_hidden_airspace(app: AppHandle, hidden: Vec<String>) -> Result<Vec<String>, String> {
    airspace::save_hidden(&app, &hidden)
}

/// Chooses the offline map style (flying or topo) and saves the choice.
#[tauri::command]
fn set_offline_map_style(app: AppHandle, style: maps::OfflineStyle) -> Result<(), String> {
    maps::save_style(&app, style)
}

/// Light or dark, and whether the dark map shows its relief.
#[tauri::command]
fn get_map_look(app: AppHandle) -> maps::MapLook {
    maps::load_look(&app)
}

/// Saves light or dark and the relief.
#[tauri::command]
fn set_map_look(app: AppHandle, look: maps::MapLook) -> Result<(), String> {
    maps::save_look(&app, look)
}

/// The address of the desktop's share; empty if none is set.
#[tauri::command]
fn get_map_source(app: AppHandle) -> String {
    share::load_source(&app)
}

/// Saves the address of the desktop's share and returns it as stored.
#[tauri::command]
fn set_map_source(app: AppHandle, source: String) -> Result<String, String> {
    share::save_source(&app, &source)
}

/// The address of the ZeroGrid Server; empty if none is set.
#[tauri::command]
fn get_map_server(app: AppHandle) -> String {
    share::load_server(&app)
}

/// Saves the address of the ZeroGrid Server and returns it as stored; blank clears it.
/// An account at another address is forgotten (the flights stay). `async`: that waits
/// for the disk, which the main thread should not.
#[tauri::command]
async fn set_map_server(app: AppHandle, source: String) -> Result<String, String> {
    let stored = share::save_server(&app, &source)?;
    let account = app.state::<sync::AccountSync>();
    if let Some(sync) = account.get() {
        account.gate.cancel();
        sync.server_changed(&stored);
    }
    Ok(stored)
}

/// Regions on this device and, with `catalog`, on offer from the desktop and the
/// server. `async`: reading the catalogs can take a while.
#[tauri::command]
async fn map_regions(app: AppHandle, catalog: bool) -> Result<share::RegionList, String> {
    share::regions(&app, catalog)
}

/// Starts downloading a region from the desktop or the server, whichever offers the
/// newest version; progress comes as events. `async`: finding the source reads the
/// catalogs, which can take a while.
#[tauri::command]
async fn download_region(app: AppHandle, id: String) -> Result<(), String> {
    share::start_download(&app, id)
}

#[tauri::command]
fn cancel_region_download(app: AppHandle, id: String) {
    share::cancel_download(&app, &id);
}

/// Shows or hides an installed region without deleting it. The page then calls
/// `offline_maps`, as after deleting, so the map and the terrain follow.
#[tauri::command]
async fn set_region_enabled(app: AppHandle, id: String, enabled: bool) -> Result<(), String> {
    share::set_enabled(&app, &id, enabled)
}

#[tauri::command]
async fn delete_region(app: AppHandle, id: String) -> Result<(), String> {
    share::delete(&app, &id)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> SettingsDto {
    (*state.settings()).into()
}

#[tauri::command]
fn default_settings() -> SettingsDto {
    VarioSettings::default().into()
}

#[tauri::command]
fn get_thermal_map(app: AppHandle) -> thermal_layer::ThermalSettings {
    thermal_layer::load(&app)
}

#[tauri::command]
fn set_thermal_map(app: AppHandle, settings: thermal_layer::ThermalSettings) -> Result<(), String> {
    // Tell the cache first, so requests that are still waiting do not go to kk7 any
    // more, even if saving the file fails.
    if let Some(cache) = app.state::<thermal_cache::ThermalState>().get(&app) {
        cache.set_enabled(settings.enabled);
    }
    thermal_layer::save(&app, &settings)
}

/// Which thermal layer fits now and here, and the tile URL template for it.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ThermalTiles {
    key: String,
    url: String,
}

#[tauri::command]
fn thermal_tiles(app: AppHandle, latitude: f64, longitude: f64) -> ThermalTiles {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64);
    let key =
        thermal_layer::choose(&thermal_layer::load(&app), now, latitude, longitude).as_string();
    ThermalTiles {
        url: maps::thermal_url(&key),
        key,
    }
}

#[tauri::command]
async fn thermal_cache_size(app: AppHandle) -> u64 {
    // The folder walk is blocking work; keep it off the async runtime.
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<thermal_cache::ThermalState>()
            .get(&app)
            .map_or(0, |cache| cache.size_bytes())
    })
    .await
    .unwrap_or(0)
}

/// Clears the tiles of the thermal map and the stock of thermal points. Every step runs,
/// also when one fails (a half-cleared stock must still reach the engine and the page);
/// the first error is returned.
#[tauri::command]
async fn clear_thermal_cache(app: AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let store = app.state::<hotspot_store::HotspotState>().get(&app);
        let cache = app.state::<thermal_cache::ThermalState>().get(&app);
        // The points first: their files lie inside the tile folder.
        run_every_step(vec![
            Box::new(|| store.as_ref().map_or(Ok(()), |store| store.clear())),
            Box::new(|| {
                if let Some(store) = &store {
                    refresh_hotspot_layers(&app, store);
                }
                Ok(())
            }),
            Box::new(|| {
                if store.is_some() {
                    let _ = app.emit(HOTSPOTS_CHANGED, ());
                }
                Ok(())
            }),
            Box::new(|| cache.map_or(Ok(()), |cache| cache.clear())),
        ])
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Event to the page after the stock of thermal points changed (no payload).
const HOTSPOTS_CHANGED: &str = "hotspots-changed";
/// The map shows at most this many points of a view, the strongest: more markers would
/// hide the map and slow it down, and weaker points add little.
const VIEW_POINTS_LIMIT: usize = 300;

/// A thermal point for the map.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct HotspotDto {
    latitude_deg: f64,
    longitude_deg: f64,
    probability: f64,
}

/// Seconds since 1970 (0 if the clock is before that).
fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs() as i64)
}

/// The gate for requests, from the settings and the engine status. Holds no lock
/// afterwards.
fn hotspot_gate(state: &AppState) -> hotspot_store::Gate {
    let settings = *state.settings();
    // The status is copied out; the session lock is released at the end of the statement.
    let status = state
        .session()
        .as_ref()
        .map(|session| session.engine.status());
    hotspot_store::gate(&settings, status.as_ref())
}

/// Hands the layers to the running engine if they differ from what it got last.
/// Holds the session lock only for the comparison and the hand-over (both quick).
fn hand_hotspot_layers(state: &AppState, layers: Vec<HotspotLayer>) {
    let mut session = state.session();
    if let Some(session) = session.as_mut()
        && !session
            .hotspot_layers
            .as_deref()
            .is_some_and(|last| hotspot_store::same_layers(last, &layers))
    {
        session.engine.set_hotspot_layers(layers.clone());
        session.hotspot_layers = Some(layers);
    }
}

/// The layer list for this place and now, with the stored points (no request).
fn layers_at(
    app: &AppHandle,
    store: &hotspot_store::HotspotStore,
    latitude: f64,
    longitude: f64,
) -> (thermal_layer::LayerKey, Vec<HotspotLayer>) {
    let key = thermal_layer::choose(&thermal_layer::load(app), unix_now(), latitude, longitude);
    (key, hotspot_store::layer_list(key, |key| store.points(key)))
}

/// A new session gets the stored points at once, before the page's first tick and without
/// waiting for the ground: a takeoff right after "Start", a page that is asleep (locked
/// screen) or a vario started again in the air still has them. Without a fix yet the
/// layers are chosen for where the stock was fetched last; the page's tick hands over the
/// layers for the own position soon after. Handing over is no request.
fn hand_layers_at_start(app: &AppHandle) {
    let state = app.state::<AppState>();
    let settings = *state.settings();
    if !(settings.assistant_enabled && settings.hotspots_enabled) {
        return;
    }
    let Some(store) = app.state::<hotspot_store::HotspotState>().get(app) else {
        return;
    };
    if let Some([latitude, longitude]) = store.last_place() {
        hand_hotspot_layers(&state, layers_at(app, &store, latitude, longitude).1);
    }
}

/// After the stock changed: the engine gets the same layers as last time with the
/// stored points as they are now.
fn refresh_hotspot_layers(app: &AppHandle, store: &hotspot_store::HotspotStore) {
    let state = app.state::<AppState>();
    // The keys are copied out first: the store is not read under the session lock.
    let keys: Option<Vec<thermal_layer::LayerKey>> = state.session().as_ref().and_then(|s| {
        s.hotspot_layers.as_ref().map(|layers| {
            layers
                .iter()
                .filter_map(|layer| thermal_layer::LayerKey::parse(&layer.key))
                .collect()
        })
    });
    if let Some(keys) = keys {
        let layers = keys
            .into_iter()
            .map(|key| HotspotLayer {
                key: key.as_string(),
                points: store.points(key),
            })
            .collect();
        hand_hotspot_layers(&state, layers);
    }
}

/// Runs a request of the store on a thread of its own (it may wait for the network for
/// seconds) and does not wait for it. After a successful one the engine gets the new
/// points, and the page hears of new ones.
fn spawn_hotspot_fetch(
    app: AppHandle,
    store: Arc<hotspot_store::HotspotStore>,
    // `FnOnce`: a closure that is called once; `Send + 'static` so it may go to another
    // thread and outlive this function.
    fetch: impl FnOnce(&hotspot_store::HotspotStore) -> hotspot_store::Outcome + Send + 'static,
) {
    tauri::async_runtime::spawn_blocking(move || {
        if let hotspot_store::Outcome::Fetched { new_points } = fetch(&store) {
            refresh_hotspot_layers(&app, &store);
            if new_points > 0 {
                let _ = app.emit(HOTSPOTS_CHANGED, ());
            }
        }
    });
}

/// Called by the UI every 10 s while there is a fix, on the ground and in the air. Hands
/// the layers to the engine and fetches around the position if allowed and needed (the
/// gate allows it only standing on the ground).
#[tauri::command]
async fn hotspots_tick(
    app: AppHandle,
    state: State<'_, AppState>,
    latitude: f64,
    longitude: f64,
) -> Result<(), String> {
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return Err("no valid position".to_owned());
    }
    let store = app
        .state::<hotspot_store::HotspotState>()
        .get(&app)
        .ok_or("no data folder")?;
    let (key, layers) = layers_at(&app, &store, latitude, longitude);
    hand_hotspot_layers(&state, layers);
    let gate = hotspot_gate(&state);
    let now = std::time::SystemTime::now();
    spawn_hotspot_fetch(app.clone(), store, move |store| {
        store.fetch_around(key, latitude, longitude, gate, now)
    });
    Ok(())
}

/// The stored points of the layer shown now inside the view (strongest 300), and a
/// request for the view if allowed and needed. `map_on`: the "Thermik" button is on.
/// `layer`: the layer of the flight (`status.thermal.hotspotLayer`), else `null`.
// `allow`: a Tauri command takes its arguments one by one, as the page names them.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
async fn hotspots_in_view(
    app: AppHandle,
    state: State<'_, AppState>,
    south: f64,
    west: f64,
    north: f64,
    east: f64,
    zoom: f64,
    map_on: bool,
    layer: Option<String>,
) -> Result<Vec<HotspotDto>, String> {
    let mut gate = hotspot_gate(&state);
    if !gate.enabled {
        // Points or assistant off: nothing shown, nothing requested.
        return Ok(Vec::new());
    }
    // Requests for the view only while the "Thermik" button is on.
    gate.enabled = map_on;
    let view = hotspot_store::Bounds {
        south,
        west,
        north,
        east,
    };
    let (latitude, longitude) = ((south + north) / 2.0, (west + east) / 2.0);
    if !latitude.is_finite() || !longitude.is_finite() {
        return Err("no valid view".to_owned());
    }
    let chosen = thermal_layer::choose(&thermal_layer::load(&app), unix_now(), latitude, longitude);
    let key = hotspot_store::shown_layer(layer.as_deref(), chosen)?;
    let store = app
        .state::<hotspot_store::HotspotState>()
        .get(&app)
        .ok_or("no data folder")?;
    // In a flight only its layer; on the ground a fallback where the chosen one is empty.
    let flight_layer = layer.is_some().then_some(key);
    let points = store
        .points_shown(chosen, flight_layer, &view, VIEW_POINTS_LIMIT)
        .into_iter()
        .map(|point| HotspotDto {
            latitude_deg: point.latitude_deg,
            longitude_deg: point.longitude_deg,
            probability: point.probability,
        })
        .collect();
    let now = std::time::SystemTime::now();
    spawn_hotspot_fetch(app.clone(), store, move |store| {
        store.fetch_view(key, &view, zoom, gate, now)
    });
    Ok(points)
}

/// How many points are stored and when the surroundings were fetched last. `async`: the
/// first call reads the stored files, which the main thread should not wait for.
#[tauri::command]
async fn hotspots_info(app: AppHandle) -> hotspot_store::StoreInfo {
    match app.state::<hotspot_store::HotspotState>().get(&app) {
        Some(store) => store.info(),
        None => hotspot_store::StoreInfo {
            points: 0,
            position_fetched_unix_s: None,
        },
    }
}

#[tauri::command]
fn get_map_style(app: AppHandle) -> String {
    settings::load_map_style(&app)
}

/// Saves the map style URL and returns it as stored (empty input gives the default).
#[tauri::command]
fn set_map_style(app: AppHandle, url: String) -> Result<String, String> {
    settings::save_map_style(&app, &url)
}

/// Checks, applies and saves new settings. A running vario uses them immediately.
#[tauri::command]
fn set_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: SettingsDto,
) -> Result<(), String> {
    let settings = VarioSettings::from(settings);
    settings.validate().map_err(|error| error.to_string())?;
    *state.settings() = settings;
    if let Some(session) = state.session().as_ref() {
        session.engine.set_settings(settings);
    }
    settings::save(&app, &settings)
}

/// The current engine status, or `null` while stopped.
#[tauri::command]
fn status(state: State<'_, AppState>) -> Option<Status> {
    state
        .session()
        .as_ref()
        .map(|session| session.engine.status())
}

/// The track points from index `from` on; empty while stopped.
#[tauri::command]
fn track(state: State<'_, AppState>, from: usize) -> Vec<TrackPoint> {
    state
        .session()
        .as_ref()
        .map(|session| session.engine.track_since(from))
        .unwrap_or_default()
}

/// All recorded flights, newest first.
#[tauri::command]
async fn list_flights(app: AppHandle) -> Result<Vec<FlightEntry>, String> {
    let dir = flights_dir(&app).ok_or("no flights folder")?;
    flights::list(&dir).map_err(|error| error.to_string())
}

/// The track of one recorded flight.
#[tauri::command]
async fn flight_track(app: AppHandle, file_name: String) -> Result<Vec<TrackPoint>, String> {
    let dir = flights_dir(&app).ok_or("no flights folder")?;
    flights::track(&dir, &file_name).map_err(|error| error.to_string())
}

/// The points of one recorded flight with time and ground, for the 3D replay. Without
/// installed regions every ground is `null`.
#[tauri::command]
async fn flight_replay(app: AppHandle, file_name: String) -> Result<flights::ReplayFlight, String> {
    let dir = flights_dir(&app).ok_or("no flights folder")?;
    let terrain: Arc<dyn flight_core::terrain::Terrain> = match engine_terrain(&app) {
        Some(terrain) => terrain,
        None => Arc::new(flight_core::terrain::NoTerrain),
    };
    flights::replay(&dir, &file_name, terrain.as_ref()).map_err(|error| error.to_string())
}

/// Deletes a recorded flight; with an account the deletion goes everywhere (the page
/// then starts a round).
#[tauri::command]
async fn delete_flight(app: AppHandle, file_name: String) -> Result<(), String> {
    if let Some(sync) = app.state::<sync::AccountSync>().get() {
        return sync
            .delete_flight(&file_name)
            .map_err(|error| error.to_string());
    }
    let dir = flights_dir(&app).ok_or("no flights folder")?;
    flights::delete(&dir, &file_name).map_err(|error| error.to_string())
}

/// Plays the tone for the given climb rate regardless of the sensors; `null` ends it.
#[tauri::command]
fn test_tone(state: State<'_, AppState>, climb_rate_mps: Option<f64>) {
    if let Some(session) = state.session().as_ref() {
        session.engine.set_test_climb(climb_rate_mps);
    }
}

/// Plays a warning sound (`near` or `alarm`) regardless of the airspaces; `null` ends
/// it.
#[tauri::command]
fn test_alert(state: State<'_, AppState>, level: Option<String>) -> Result<(), String> {
    let alert = match level.as_deref() {
        None => None,
        Some("near") => Some(Alert::Near),
        Some("alarm") => Some(Alert::Alarm),
        Some(other) => return Err(format!("unknown warning level '{other}'")),
    };
    state.with_engine(|engine| engine.set_test_alert(alert));
    Ok(())
}

/// Where the files the user may want to get at are kept. On iOS this is the app's
/// Documents folder, which the Files app shows (see `Info.ios.plist`).
fn data_dir(app: &AppHandle) -> Option<PathBuf> {
    let base = if cfg!(target_os = "ios") {
        app.path().document_dir()
    } else {
        app.path().app_data_dir()
    };
    base.ok()
}

/// Where the sensor logs go.
fn log_dir(app: &AppHandle) -> Option<PathBuf> {
    data_dir(app).map(|dir| dir.join("logs"))
}

/// Where the recorded flights (IGC files) go.
fn flights_dir(app: &AppHandle) -> Option<PathBuf> {
    if smoke::enabled() {
        // Keep the test's flights out of the real flight list.
        return Some(std::env::temp_dir().join("vario-smoke-test-flights"));
    }
    data_dir(app).map(|dir| dir.join("flights"))
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_vario_sensors::init())
        .manage(AppState::default())
        .manage(maps::Maps::default())
        .manage(thermal_cache::ThermalState::default())
        .manage(hotspot_store::HotspotState::default())
        .manage(airspace::Loaded::default())
        .manage(share::Downloads::default())
        .manage(stats::Cache::default())
        .register_asynchronous_uri_scheme_protocol(maps::SCHEME, |context, request, responder| {
            // Tiles are read from disk; keep that off the main thread.
            let app = context.app_handle().clone();
            // `spawn_blocking` uses a thread pool instead of a new thread per tile.
            tauri::async_runtime::spawn_blocking(move || {
                responder.respond(maps::respond(&app, &request));
            });
        })
        .invoke_handler(tauri::generate_handler![
            start,
            stop,
            status,
            track,
            list_flights,
            flight_track,
            flight_replay,
            delete_flight,
            stats::flight_statistics,
            test_tone,
            test_alert,
            get_settings,
            set_settings,
            default_settings,
            get_map_style,
            set_map_style,
            get_thermal_map,
            set_thermal_map,
            thermal_tiles,
            thermal_cache_size,
            clear_thermal_cache,
            hotspots_tick,
            hotspots_in_view,
            hotspots_info,
            permissions,
            open_settings,
            interrupted_session,
            offline_maps,
            set_offline_map_style,
            get_map_look,
            set_map_look,
            airspaces,
            set_hidden_airspace,
            airspaces_at,
            delete_airspace_file,
            airspace_countries,
            update_airspaces,
            get_warning_settings,
            set_warning_settings,
            default_warning_settings,
            acknowledge_warning,
            get_map_source,
            set_map_source,
            get_map_server,
            set_map_server,
            map_regions,
            download_region,
            cancel_region_download,
            delete_region,
            set_region_enabled,
            dismiss_interrupted_session,
            send::paired_base,
            send::scan_code,
            send::pair_base,
            send::unpair_base,
            send::flight_transfers,
            send::send_flights,
            send::cancel_send,
            send::refresh_flight_transfers,
            sync::account_info,
            sync::account_available,
            sync::account_claim_count,
            sync::account_sign_in,
            sync::account_redeem_invite,
            sync::account_use_code,
            sync::account_sign_out,
            sync::account_sync,
            sync::flight_sync_states,
            smoke::smoke_report,
            smoke::smoke_note,
            smoke::smoke_keep_flight,
            smoke::smoke_thermal_counts,
            smoke::smoke_hotspot_names
        ])
        .setup(|app| {
            *app.state::<AppState>().settings() = settings::load(app.handle());
            *app.state::<AppState>().warning() = settings::load_warning(app.handle());
            // Session files left by a crash become flights before the notice about the
            // interrupted session looks for them.
            if let Some(dir) = flights_dir(app.handle()) {
                for note in vario_engine::flights::recover_sessions(&dir) {
                    eprintln!("{note}");
                }
            }
            *app.state::<AppState>().interrupted() = session_marker::take_interrupted(app.handle());
            // The only outbox for the transfer folder, for the whole run.
            app.manage(send::Transfer::open(app.handle()));
            // The only synchronisation of the flights folder, for the whole run.
            app.manage(sync::AccountSync::open(app.handle()));
            send::keep_out_of_backup_on_start(app.handle());
            smoke::maybe_run(app.handle());
            Ok(())
        })
        .on_window_event(|window, event| {
            // The app goes to the background: sending ends cleanly and goes on with
            // the next tap; a round of the synchronisation ends and goes on with the next.
            if let tauri::WindowEvent::Focused(false) = event
                && window.label() == "main"
            {
                if let Some(transfer) = window.app_handle().try_state::<send::Transfer>() {
                    transfer.gate.pause_for_start();
                }
                if let Some(account) = window.app_handle().try_state::<sync::AccountSync>() {
                    account.gate.cancel();
                }
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                end_session_on_exit(app);
            }
        });
}

/// Runs every step in order, also after one failed, and returns the first error.
// `Box<dyn FnOnce() -> …>`: any closure that is called once, boxed so different ones fit in
// one list; `'_` lets them borrow from the caller.
fn run_every_step(steps: Vec<Box<dyn FnOnce() -> Result<(), String> + '_>>) -> Result<(), String> {
    let mut first = Ok(());
    for step in steps {
        let result = step();
        if first.is_ok() {
            first = result;
        }
    }
    first
}

/// The app is about to end without the user having pressed "Stop": the window was
/// closed, or iOS terminates the app (e.g. swiped away in the app switcher, also while
/// running in the background). Ends the session like "Stop" does, so the flight file
/// and the logs get their last seconds; otherwise up to one save interval (10 s) of
/// track would be lost.
///
/// Runs on the main thread, so the native sensors are not stopped through the plugin
/// (that call waits for the main thread); the process ends right after anyway. If iOS
/// kills the app outright (low memory, crash, empty battery), nothing runs here and
/// the files keep the state of their last save.
pub(crate) fn end_session_on_exit(app: &AppHandle) {
    let session = app.state::<AppState>().session().take();
    if session.is_some() {
        sensor_bridge::disconnect();
        // Dropping stops the engine thread, which saves the flight and flushes the logs
        // before it ends; `drop` waits for that.
        drop(session);
        session_marker::remove(app);
        eprintln!("session ended on exit, flights and logs saved");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn every_step_runs_and_the_first_error_is_returned() {
        // `RefCell`: lets the closures below note what ran through a shared reference.
        let ran = RefCell::new(Vec::new());
        let step = |name: &'static str, result: Result<(), String>| {
            let ran = &ran;
            Box::new(move || {
                ran.borrow_mut().push(name);
                result
            }) as Box<dyn FnOnce() -> Result<(), String> + '_>
        };
        let result = run_every_step(vec![
            step("points", Err("points failed".to_owned())),
            step("engine", Ok(())),
            step("page", Ok(())),
            step("tiles", Err("tiles failed".to_owned())),
        ]);
        assert_eq!(result, Err("points failed".to_owned()));
        assert_eq!(*ran.borrow(), ["points", "engine", "page", "tiles"]);
        assert_eq!(run_every_step(vec![step("a", Ok(()))]), Ok(()));
    }
}
