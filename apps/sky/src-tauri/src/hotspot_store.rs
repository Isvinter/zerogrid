//! On-device stock of the kk7 thermal points (hotspots) and the rules for fetching them.
//!
//! Every request to kk7 goes through one function, `HotspotStore::request`, which checks
//! in this order: the gate (setting on, standing on the ground), whether the request is
//! needed at all, and then the pacing (one request at a time, at most one every 2 s,
//! pauses after errors). Only then is `Fetch::get` called. The tests count those calls.
//!
//! Also here: the Tauri state holding the store (`HotspotState`) and the decisions of the
//! commands in `lib.rs` that need no window (the gate, the layer list for the engine,
//! whether that list changed, which layer the map shows).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use flight_core::geo;
use flight_core::hotspots::Hotspot;
use flight_core::settings::VarioSettings;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use vario_engine::{HotspotLayer, Status};

use crate::thermal_cache::{Fetch, FetchError, UreqFetch};
use crate::thermal_layer::{DayTime, LayerKey, Season, fallbacks};

/// Half the side of the rectangle fetched around the position (m): 30 km in every
/// direction, so the 250 strongest points of the whole flying area arrive in one request.
const AROUND_HALF_SIDE_M: f64 = 30_000.0;
/// Points per answer; kk7 sends the strongest first, so these are the 250 best.
const POINTS_LIMIT: usize = 250;
/// A stored rectangle younger than this (s, 30 days) needs no new request.
const FRESH_FOR_S: i64 = 30 * 24 * 3600;
/// A new request around the position only once the position is this far (m) from the
/// centre of a fresh rectangle around an earlier position. Inside it the stored ±30 km
/// still reach at least 20 km in every direction.
const REFETCH_DISTANCE_M: f64 = 10_000.0;
/// The viewed map section is fetched only from this zoom on; further out a section
/// would be so large that 250 points say little about it.
const MIN_VIEW_ZOOM: f64 = 9.0;
/// A viewed section is grown outward to a grid of this size (degrees, about 5.5 km north
/// to south) before it is checked, requested and stored, so that a map following the GPS
/// by centimetres does not ask again for every new position (see `Bounds::snapped_outward`).
/// It adds at most 0.05° on each side: a section stays about as large as seen.
const VIEW_GRID_DEG: f64 = 0.05;
/// How close (in grid steps; a few micrometres) a value must be to a grid line to count as
/// on it: only floating point rounding, never a real position.
const GRID_TOLERANCE: f64 = 1e-9;
/// At most one request every 2 s, both triggers together.
const REQUEST_SPACING: Duration = Duration::from_secs(2);
/// No request for 30 s after the network was unreachable (as for the tiles).
const OFFLINE_PAUSE: Duration = Duration::from_secs(30);
/// No request for 10 min after an HTTP error or an unreadable answer (as for the tiles).
const ERROR_PAUSE: Duration = Duration::from_secs(10 * 60);
/// Two points closer than this in latitude and longitude (degrees, about 1 cm) are the
/// same point, even if they arrive in two rectangles.
const SAME_POINT_DEG: f64 = 1e-7;
/// No rectangle around a position closer to a pole than this (degrees latitude): there the
/// east-west extent of ±30 km grows without bound (it divides by the cosine of the latitude).
const MAX_AROUND_LATITUDE_DEG: f64 = 89.0;
/// A stored point this close to the position (m) means the engine has something to choose
/// from there: its own radius for the layer of a flight.
const NEAR_M: f64 = vario_engine::processor::LAYER_RADIUS_M;

/// A rectangle in degrees. Does not handle sections across the 180° meridian.
// `Serialize`/`Deserialize`: serde can turn it into JSON and back (for the stock file).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Bounds {
    pub south: f64,
    pub west: f64,
    pub north: f64,
    pub east: f64,
}

impl Bounds {
    /// The square with `half_side_m` metres in every direction around a position.
    pub fn around(latitude_deg: f64, longitude_deg: f64, half_side_m: f64) -> Bounds {
        let (south, west) =
            geo::offset_position(latitude_deg, longitude_deg, -half_side_m, -half_side_m);
        let (north, east) =
            geo::offset_position(latitude_deg, longitude_deg, half_side_m, half_side_m);
        Bounds {
            south,
            west,
            north,
            east,
        }
    }

    /// True when `other` lies completely inside this rectangle.
    pub fn contains(&self, other: &Bounds) -> bool {
        self.south <= other.south
            && self.west <= other.west
            && self.north >= other.north
            && self.east >= other.east
    }

    fn contains_point(&self, point: &Hotspot) -> bool {
        (self.south..=self.north).contains(&point.latitude_deg)
            && (self.west..=self.east).contains(&point.longitude_deg)
    }

    /// This rectangle grown outward to the next lines of a [`VIEW_GRID_DEG`] grid (south
    /// and west down, north and east up), at most to ±90° / ±180°. A map that follows the
    /// own position moves by centimetres with every status; on the grid such a view is
    /// the same rectangle again, and the one stored for it still covers it.
    pub fn snapped_outward(&self) -> Bounds {
        // In grid steps; `GRID_TOLERANCE` lets a value that lies on a line (up to rounding)
        // stay on it instead of going one whole step further out.
        let steps = 1.0 / VIEW_GRID_DEG;
        let down = |value: f64| (value * steps + GRID_TOLERANCE).floor() / steps;
        let up = |value: f64| (value * steps - GRID_TOLERANCE).ceil() / steps;
        // `clamp` keeps a value inside the range; NaN stays NaN (and is never valid).
        Bounds {
            south: down(self.south).clamp(-90.0, 90.0),
            west: down(self.west).clamp(-180.0, 180.0),
            north: up(self.north).clamp(-90.0, 90.0),
            east: up(self.east).clamp(-180.0, 180.0),
        }
    }

    /// Finite, inside ±90° / ±180° and not empty; anything else is never requested,
    /// stored or written (serde_json would write NaN as `null`, and the file would no
    /// longer load).
    fn is_valid(&self) -> bool {
        // NaN fails every comparison, so these checks also reject NaN.
        -90.0 <= self.south
            && self.south < self.north
            && self.north <= 90.0
            && -180.0 <= self.west
            && self.west < self.east
            && self.east <= 180.0
    }
}

/// "https://thermal.kk7.ch/api/hotspots/geojson/<key>/<south>,<west>,<north>,<east>?limit=250",
/// five decimals, no `src`.
pub fn hotspots_url(key: LayerKey, bounds: &Bounds) -> String {
    // `{:.5}`: five decimals, about 1 m; kk7 rejects any parameter but `limit` (HTTP 400).
    format!(
        "https://thermal.kk7.ch/api/hotspots/geojson/{}/{:.5},{:.5},{:.5},{:.5}?limit={POINTS_LIMIT}",
        key.as_string(),
        bounds.south,
        bounds.west,
        bounds.north,
        bounds.east
    )
}

/// The points of a kk7 answer; Err if it is not a GeoJSON feature collection. Points
/// without finite coordinates or with a probability outside 0..=1 are skipped.
pub fn parse_hotspots(body: &[u8]) -> Result<Vec<Hotspot>, String> {
    // `serde_json::Value`: any JSON, looked into step by step; one broken point must not
    // throw away the others, which a fixed struct for the whole answer would do.
    let json: serde_json::Value =
        serde_json::from_slice(body).map_err(|e| format!("no JSON: {e}"))?;
    if let Some(kind) = json.get("type")
        && kind != "FeatureCollection"
    {
        return Err(format!("not a FeatureCollection but {kind}"));
    }
    let features = json
        .get("features")
        .and_then(|features| features.as_array())
        .ok_or("no list of features")?;
    Ok(features.iter().filter_map(parse_feature).collect())
}

/// One feature `{"geometry":{"coordinates":[lon, lat]},"properties":{"probability":p}}`;
/// `None` if anything is missing or out of range. `?` on an `Option` returns `None` early.
fn parse_feature(feature: &serde_json::Value) -> Option<Hotspot> {
    let coordinates = feature.get("geometry")?.get("coordinates")?.as_array()?;
    let longitude_deg = coordinates.first()?.as_f64()?;
    let latitude_deg = coordinates.get(1)?.as_f64()?;
    let probability = feature.get("properties")?.get("probability")?.as_f64()?;
    Some(Hotspot {
        latitude_deg,
        longitude_deg,
        probability,
    })
    .filter(is_valid_point)
}

/// Inside ±90° / ±180° with a probability in 0..=1 (`contains` is false for NaN).
fn is_valid_point(point: &Hotspot) -> bool {
    (-90.0..=90.0).contains(&point.latitude_deg)
        && (-180.0..=180.0).contains(&point.longitude_deg)
        && (0.0..=1.0).contains(&point.probability)
}

/// What must hold before any request.
#[derive(Debug, Clone, Copy)]
pub struct Gate {
    /// The setting "Thermikpunkte" is on.
    pub enabled: bool,
    /// Phase "bereit" or "gelandet" and slower than 2 m/s for at least 10 s.
    pub ground_still: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreInfo {
    /// Points of all layers together.
    pub points: usize,
    /// When the newest rectangle around a position was fetched (Unix seconds).
    pub position_fetched_unix_s: Option<i64>,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    /// A request was sent and its answer stored; `new_points` were not in the stock yet.
    Fetched { new_points: usize },
    /// The stock already covers it (or the map is zoomed out too far).
    NotNeeded,
    /// The setting is off or Sky is not standing on the ground.
    NotAllowed,
    /// A request would be needed, but another one is running, the last one was less
    /// than 2 s ago, or a pause after an error is on. Try again later.
    Waiting,
    /// The request was sent and failed; a pause follows.
    Failed(FetchError),
}

pub struct HotspotStore {
    dir: PathBuf,
    // `Box<dyn Fetch>`: any type implementing `Fetch`, chosen at run time
    // (real HTTP in the app, a fake in tests).
    fetch: Box<dyn Fetch>,
    /// All changing data behind one lock. The lock is never held during `fetch.get`.
    state: Mutex<State>,
    /// Calls of `fetch.get`.
    requests: AtomicU64,
    /// How long a request took, given when it started. `Instant::elapsed` in the app; tests
    /// put in a fixed duration instead of sleeping. `dyn Fn`: any function or closure.
    elapsed_since: Box<dyn Fn(Instant) -> Duration + Send + Sync>,
}

impl HotspotStore {
    /// A store on `dir`; loads what is stored there.
    pub fn new(dir: PathBuf, fetch: Box<dyn Fetch>) -> Self {
        Self::with_stopwatch(dir, fetch, Box::new(|started| started.elapsed()))
    }

    fn with_stopwatch(
        dir: PathBuf,
        fetch: Box<dyn Fetch>,
        elapsed_since: Box<dyn Fn(Instant) -> Duration + Send + Sync>,
    ) -> Self {
        let state = State {
            layers: load_layers(&dir),
            ..State::default()
        };
        Self {
            dir,
            fetch,
            state: Mutex::new(state),
            requests: AtomicU64::new(0),
            elapsed_since,
        }
    }

    /// One request for ±30 km around the position, if allowed and needed.
    ///
    /// Asked for is the chosen layer. Once that is fetched and neither it nor one of its
    /// fallbacks has a stored point within [`NEAR_M`] of the position (kk7 has few or no
    /// points for a winter morning in flat country), the next call asks for the whole day
    /// of the season instead, and the one after that for the whole year: at most two
    /// more requests per place. The engine knows these layers as fallbacks already.
    pub fn fetch_around(
        &self,
        key: LayerKey,
        latitude_deg: f64,
        longitude_deg: f64,
        gate: Gate,
        now: SystemTime,
    ) -> Outcome {
        let bounds = Bounds::around(latitude_deg, longitude_deg, AROUND_HALF_SIDE_M);
        let center = [latitude_deg, longitude_deg];
        let now_s = unix_s(now);
        // Never for a broken position (NaN, infinite) or one near a pole.
        let usable = latitude_deg.abs() <= MAX_AROUND_LATITUDE_DEG
            && longitude_deg.is_finite()
            && bounds.is_valid();
        // Needed unless a fresh rectangle around a position less than 10 km away exists.
        let needed = |layer: Option<&Layer>| {
            usable
                && !layer.is_some_and(|layer| {
                    layer.rects.iter().any(|rect| {
                        rect.is_fresh(now_s)
                            && rect.center.is_some_and(|[lat, lon]| {
                                geo::distance_m(lat, lon, latitude_deg, longitude_deg)
                                    <= REFETCH_DISTANCE_M
                            })
                    })
                })
        };
        let outcome = self.request(key, bounds, Some(center), gate, now, needed);
        if outcome != Outcome::NotNeeded || !usable {
            return outcome;
        }
        let has_point_near = |key: LayerKey| {
            self.points(key).iter().any(|point| {
                geo::distance_m(
                    latitude_deg,
                    longitude_deg,
                    point.latitude_deg,
                    point.longitude_deg,
                ) <= NEAR_M
            })
        };
        if std::iter::once(key)
            .chain(fallbacks(key))
            .any(has_point_near)
        {
            return Outcome::NotNeeded;
        }
        for wider in wider_layers(key) {
            let outcome = self.request(wider, bounds, Some(center), gate, now, needed);
            // Fetched already (and empty near here, as checked above): the next wider one.
            if outcome != Outcome::NotNeeded {
                return outcome;
            }
        }
        Outcome::NotNeeded
    }

    /// One request for the viewed section, if allowed and not covered by a fresh stored
    /// rectangle of the layer.
    pub fn fetch_view(
        &self,
        key: LayerKey,
        view: &Bounds,
        zoom: f64,
        gate: Gate,
        now: SystemTime,
    ) -> Outcome {
        let now_s = unix_s(now);
        // The view as seen must be valid: the clamp of the snapping must not turn a view
        // out of range into a valid one. Checked, requested and stored is the snapped one.
        let valid = view.is_valid();
        let snapped = view.snapped_outward();
        // Covered means: inside ONE fresh rectangle. A section that is only covered by
        // two rectangles together is fetched once more; afterwards its own rectangle is
        // stored and covers it, so the same view never asks twice.
        let needed = |layer: Option<&Layer>| {
            zoom >= MIN_VIEW_ZOOM
                && valid
                && snapped.is_valid()
                && !layer.is_some_and(|layer| {
                    layer
                        .rects
                        .iter()
                        .any(|rect| rect.is_fresh(now_s) && rect.bounds.contains(&snapped))
                })
        };
        self.request(key, snapped, None, gate, now, needed)
    }

    /// All points of a layer, strongest first. An `Arc` so readers share the list
    /// without copying it.
    pub fn points(&self, key: LayerKey) -> Arc<Vec<Hotspot>> {
        lock(&self.state)
            .layers
            .get(&key.as_string())
            .map(|layer| layer.points.clone())
            .unwrap_or_default()
    }

    /// The strongest points of a layer inside `bounds`, at most `limit`.
    pub fn points_in(&self, key: LayerKey, bounds: &Bounds, limit: usize) -> Vec<Hotspot> {
        // The list is sorted strongest first, so the first `limit` matches are the strongest.
        self.points(key)
            .iter()
            .filter(|point| bounds.contains_point(point))
            .take(limit)
            .copied()
            .collect()
    }

    /// What the map shows inside `bounds`: the points of the flight's layer if the flight
    /// has one (`flight_layer`), else those of the chosen layer or, if it has none in the
    /// view, of its first fallback that has some, as the engine would choose in a flight.
    pub fn points_shown(
        &self,
        chosen: LayerKey,
        flight_layer: Option<LayerKey>,
        bounds: &Bounds,
        limit: usize,
    ) -> Vec<Hotspot> {
        if let Some(key) = flight_layer {
            return self.points_in(key, bounds, limit);
        }
        std::iter::once(chosen)
            .chain(fallbacks(chosen))
            .map(|key| self.points_in(key, bounds, limit))
            .find(|points| !points.is_empty())
            .unwrap_or_default()
    }

    /// Where the stock was fetched last: the position of the newest rectangle around a
    /// position, or the middle of the newest viewed section, whichever is newer. `None`
    /// without any. Lets a new session choose its layers before it has a fix.
    pub fn last_place(&self) -> Option<[f64; 2]> {
        let state = lock(&self.state);
        state
            .layers
            .values()
            .flat_map(|layer| &layer.rects)
            // `max_by_key`: the rectangle with the largest fetch time.
            .max_by_key(|rect| rect.fetched_unix_s)
            .map(|rect| {
                rect.center.unwrap_or([
                    (rect.bounds.south + rect.bounds.north) / 2.0,
                    (rect.bounds.west + rect.bounds.east) / 2.0,
                ])
            })
    }

    pub fn info(&self) -> StoreInfo {
        let state = lock(&self.state);
        StoreInfo {
            points: state.layers.values().map(|layer| layer.points.len()).sum(),
            position_fetched_unix_s: state
                .layers
                .values()
                .flat_map(|layer| &layer.rects)
                .filter(|rect| rect.center.is_some())
                .map(|rect| rect.fetched_unix_s)
                .max(),
        }
    }

    /// Removes the whole stock, on disk and in memory. The pacing (2 s, pauses) stays,
    /// so clearing cannot cause a burst of requests. An answer still on its way is
    /// thrown away.
    pub fn clear(&self) -> Result<(), String> {
        let mut state = lock(&self.state);
        state.layers.clear();
        state.generation += 1;
        match std::fs::remove_dir_all(&self.dir) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Calls of `Fetch::get` (requests really sent), for the self-test.
    pub fn requests(&self) -> u64 {
        self.requests.load(Ordering::Relaxed)
    }

    /// The only way to kk7. Order: gate, need, pacing; then the request without the lock.
    /// `needed` looks at the stored layer (`None` if there is none yet). `impl Fn`: any
    /// closure that takes that and answers true or false.
    fn request(
        &self,
        key: LayerKey,
        bounds: Bounds,
        center: Option<[f64; 2]>,
        gate: Gate,
        now: SystemTime,
        needed: impl Fn(Option<&Layer>) -> bool,
    ) -> Outcome {
        if !gate.enabled || !gate.ground_still {
            return Outcome::NotAllowed;
        }
        let layer_key = key.as_string();
        let generation = {
            let mut state = lock(&self.state);
            if !needed(state.layers.get(&layer_key)) {
                return Outcome::NotNeeded;
            }
            // A running request means `Waiting`, not `NotNeeded`: it may be for another
            // place or layer, so this one may still be needed once it is done.
            let too_soon = state
                .last_request
                .is_some_and(|last| last + REQUEST_SPACING > now);
            let paused = state.pause_until.is_some_and(|until| until > now);
            if state.busy || too_soon || paused {
                return Outcome::Waiting;
            }
            state.busy = true;
            state.last_request = Some(now);
            state.generation
        };
        // From here on no lock is held: other threads read points while kk7 answers.
        // The guard clears `busy` when it goes out of scope, also on a panic.
        let _busy = Busy(&self.state);
        self.requests.fetch_add(1, Ordering::Relaxed);
        let started = Instant::now();
        let answer = self
            .fetch
            .get(&hotspots_url(key, &bounds))
            .and_then(|body| parse_hotspots(&body).map_err(FetchError::Other));

        let mut state = lock(&self.state);
        let points = match answer {
            Ok(points) => points,
            Err(error) => {
                // Counted from when the error arrived, not from the request start (a
                // timeout alone takes up to 8 s), as the tile cache does.
                let pause = match error {
                    FetchError::Offline => OFFLINE_PAUSE,
                    // `Other` (also an unreadable answer) is treated like an HTTP error,
                    // so a broken answer is not asked for again every 2 s.
                    FetchError::Http(_) | FetchError::Other(_) => ERROR_PAUSE,
                };
                state.pause_until = Some(now + (self.elapsed_since)(started) + pause);
                return Outcome::Failed(error);
            }
        };
        if state.generation != generation {
            // The stock was cleared while the request ran; do not bring it back.
            return Outcome::Fetched { new_points: 0 };
        }
        let layer = state.layers.entry(layer_key.clone()).or_default();
        let new_points = layer.add(
            Rect {
                bounds,
                fetched_unix_s: unix_s(now),
                center,
            },
            points,
        );
        // A failed write is not fatal: the points are in memory for this run.
        let _ = write_layer(&self.dir, &layer_key, layer);
        Outcome::Fetched { new_points }
    }
}

/// Clears `busy` when dropped (end of scope, early return or panic).
struct Busy<'a>(&'a Mutex<State>);

impl Drop for Busy<'_> {
    fn drop(&mut self) {
        lock(self.0).busy = false;
    }
}

#[derive(Default)]
struct State {
    /// By layer key (`jul_10` …).
    layers: HashMap<String, Layer>,
    /// A request is running.
    busy: bool,
    last_request: Option<SystemTime>,
    pause_until: Option<SystemTime>,
    /// Counts `clear` calls, so an answer that arrives after one is dropped.
    generation: u64,
}

#[derive(Default)]
struct Layer {
    rects: Vec<Rect>,
    /// Strongest first, each point once.
    points: Arc<Vec<Hotspot>>,
}

impl Layer {
    /// Stores a fetched rectangle with its points (also when there are none, so it counts
    /// as fetched). Returns how many points were new; a known point takes the newer
    /// probability.
    /// A rectangle with a broken value is not stored at all (nor its points).
    fn add(&mut self, rect: Rect, points: Vec<Hotspot>) -> usize {
        if !rect.is_valid() {
            return 0;
        }
        let now_s = rect.fetched_unix_s;
        // The newest rectangle around a position stays even when stale, so `info` can
        // still say when the surroundings were fetched last (unless the new one is such).
        let last_around = self
            .rects
            .iter()
            .filter(|old| old.center.is_some())
            .map(|old| old.fetched_unix_s)
            .max()
            .filter(|_| rect.center.is_none());
        self.rects.retain(|old| {
            let stale = !old.is_fresh(now_s);
            let keep_as_last_around =
                old.center.is_some() && Some(old.fetched_unix_s) == last_around;
            // Only a rectangle of the same kind replaces one inside it: a large viewed
            // section must not remove the rectangle around the position, or the next
            // `fetch_around` there would ask again.
            let same_kind = old.center.is_some() == rect.center.is_some();
            let replaced = same_kind && rect.bounds.contains(&old.bounds);
            !(replaced || (stale && !keep_as_last_around))
        });
        self.rects.push(rect);
        let mut all: Vec<Hotspot> = self.points.as_ref().clone();
        let mut new_points = 0;
        for point in points {
            match all.iter_mut().find(|known| same_point(known, &point)) {
                Some(known) => known.probability = point.probability,
                None => {
                    all.push(point);
                    new_points += 1;
                }
            }
        }
        sort_strongest_first(&mut all);
        self.points = Arc::new(all);
        new_points
    }
}

fn same_point(a: &Hotspot, b: &Hotspot) -> bool {
    (a.latitude_deg - b.latitude_deg).abs() < SAME_POINT_DEG
        && (a.longitude_deg - b.longitude_deg).abs() < SAME_POINT_DEG
}

fn sort_strongest_first(points: &mut [Hotspot]) {
    points.sort_by(|a, b| b.probability.total_cmp(&a.probability));
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Rect {
    bounds: Bounds,
    fetched_unix_s: i64,
    /// The position for a rectangle around it; `None` for a viewed section.
    center: Option<[f64; 2]>,
}

impl Rect {
    fn is_valid(&self) -> bool {
        self.bounds.is_valid()
            && self.center.is_none_or(|[lat, lon]| {
                (-90.0..=90.0).contains(&lat) && (-180.0..=180.0).contains(&lon)
            })
    }

    fn is_fresh(&self, now_s: i64) -> bool {
        now_s - self.fetched_unix_s < FRESH_FOR_S
    }
}

/// One layer on disk: `<dir>/<key>.json`. Points as `[latitude, longitude, probability]`
/// to keep the file small.
#[derive(Serialize, Deserialize)]
struct LayerFile {
    rects: Vec<Rect>,
    points: Vec<[f64; 3]>,
}

fn unix_s(time: SystemTime) -> i64 {
    match time.duration_since(SystemTime::UNIX_EPOCH) {
        Ok(since) => since.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

/// All readable layer files of the folder; an unreadable file counts as empty and is
/// replaced at the next fetch of its layer.
fn load_layers(dir: &Path) -> HashMap<String, Layer> {
    let mut layers = HashMap::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return layers;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_suffix(".json"))
        else {
            continue;
        };
        if LayerKey::parse(name).is_none() {
            continue;
        }
        let Some(file) = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<LayerFile>(&bytes).ok())
        else {
            continue;
        };
        let mut points: Vec<Hotspot> = file
            .points
            .iter()
            .map(|&[latitude_deg, longitude_deg, probability]| Hotspot {
                latitude_deg,
                longitude_deg,
                probability,
            })
            .filter(is_valid_point)
            .collect();
        sort_strongest_first(&mut points);
        let layer = Layer {
            // A rectangle with a value out of range (edited by hand?) is skipped alone.
            rects: file.rects.into_iter().filter(Rect::is_valid).collect(),
            points: Arc::new(points),
        };
        layers.insert(name.to_string(), layer);
    }
    layers
}

/// Writes to a temp file first, then renames, so a crash never leaves half a file.
fn write_layer(dir: &Path, key: &str, layer: &Layer) -> std::io::Result<()> {
    let file = LayerFile {
        rects: layer.rects.clone(),
        points: layer
            .points
            .iter()
            .map(|p| [p.latitude_deg, p.longitude_deg, p.probability])
            .collect(),
    };
    let json = serde_json::to_vec(&file).map_err(std::io::Error::other)?;
    std::fs::create_dir_all(dir)?;
    let target = dir.join(format!("{key}.json"));
    let temp = dir.join(format!("{key}.json.tmp"));
    std::fs::write(&temp, json)?;
    std::fs::rename(&temp, target)
}

/// Tauri state holding the store. It is created on first use, because the folder needs
/// the `AppHandle`, which does not exist yet when the state is set up (as `ThermalState`).
#[derive(Default)]
pub struct HotspotState {
    // `OnceLock`: set once, then shared; the first caller fills it.
    store: OnceLock<Arc<HotspotStore>>,
}

impl HotspotState {
    /// The store; `None` if the app data folder is unknown (then there are no points).
    pub fn get(&self, app: &AppHandle) -> Option<Arc<HotspotStore>> {
        if let Some(store) = self.store.get() {
            return Some(store.clone());
        }
        let smoke_offline = std::env::var_os("VARIO_SMOKE_TEST").is_some()
            && std::env::var_os("VARIO_SMOKE_KK7").is_none();
        let (dir, fetch): (PathBuf, Box<dyn Fetch>) = if smoke_offline {
            // Own folder, emptied first, so test points never mix with real ones.
            let dir = std::env::temp_dir().join("vario-smoke-hotspots");
            let _ = std::fs::remove_dir_all(&dir);
            (dir, smoke_fetch())
        } else {
            // Next to the tiles of the thermal map, so clearing those removes the files too.
            let dir = app
                .path()
                .app_data_dir()
                .ok()?
                .join("thermals")
                .join("hotspots");
            (dir, Box::new(UreqFetch::new()))
        };
        // If two threads race, one value wins and the other is dropped.
        Some(
            self.store
                .get_or_init(|| Arc::new(HotspotStore::new(dir, fetch)))
                .clone(),
        )
    }
}

/// The fetcher of the self-test: it never reaches the network.
fn smoke_fetch() -> Box<dyn Fetch> {
    Box::new(SmokeHotspots)
}

/// A test point of the self-test: where it lies from the middle of the requested
/// rectangle (m north, m east) and its probability, which no other test point has, so
/// that the self-test can tell from the stock which one was shown.
pub struct SmokePoint {
    pub name: &'static str,
    pub north_m: f64,
    pub east_m: f64,
    pub probability: f64,
}

/// The test points around the middle of every requested rectangle. The self-test fetches
/// once, standing at the launch of the desktop flight (`sim::long_flight`), so the middle
/// is the launch (the rectangle is ±30 km around the position) and these are places in
/// that flight. The flight (ground track, with 4 m/s of wind from the west; north and east
/// of the launch) circles in the first thermal from 50 s to 250 s, drifting east along
/// north ≈ -25 m from east 420 m to 1220 m; it glides on east along north 0 to east 1640 m
/// (285 s), circles weakly at east 1680–1800 m (to 325 s) and in lift at east 1830–2060 m,
/// north -5 to -45 m (to 385 s), then glides south along east ≈ 2040 m (north -640 m at
/// 450 s, -1420 m at 545 s). Where the self-test looks for the points (from 255 s on, and
/// at 385–450 s), the two that must never be shown are nearer than the reachable one, so
/// that a broken filter would show them instead:
///
/// - "reachable", probability 0.5, 800 m north, 1500 m east: about 830 m from the glider
///   when it leaves the first thermal at 1920 m, and reachable with a school glider in the
///   wind with more than 1000 m to spare over the valley (the ground of the self-test is
///   `sim::SmokeGround`). It stays more than 800 m from every circle of the flight, and
///   the flight never passes within 300 m of it, so it is never ticked off.
/// - "weak", probability 0.10, under the 0.15 a point needs: 550 m north, 1300 m east,
///   about 550 m from the glider at 255 s; more than 500 m from every circle and 300 m
///   from the track, so only its probability keeps it out.
/// - "own thermal", probability 0.65: 450 m south, 1100 m east, about 425 m from the
///   circles of the first thermal (closer than the 500 m that make it the same lift) and
///   about 400 m from the track while circling (more than the 300 m that tick a point
///   off), so only the rule about the own thermal keeps it out. Before the first thermal
///   it is a fair choice and is chosen: without a wind estimate the glide holds ±30°
///   around the course east, and it lies about 28° off it; the glider has not circled
///   there yet. The self-test allows it there and only there.
///
/// The test `the_test_points_lie_as_the_self_test_needs` in `sim.rs` checks all of this
/// against the flight.
pub const SMOKE_POINTS: [SmokePoint; 3] = [
    SmokePoint {
        name: "reachable",
        north_m: 800.0,
        east_m: 1500.0,
        probability: 0.5,
    },
    SmokePoint {
        name: "weak",
        north_m: 550.0,
        east_m: 1300.0,
        probability: 0.10,
    },
    SmokePoint {
        name: "own thermal",
        north_m: -450.0,
        east_m: 1100.0,
        probability: 0.65,
    },
];

/// The name of the test point with this probability, `None` for any other.
pub fn smoke_point_name(probability: f64) -> Option<&'static str> {
    SMOKE_POINTS
        .iter()
        .find(|point| point.probability == probability)
        .map(|point| point.name)
}

/// Answers every request with [`SMOKE_POINTS`] around the middle of the requested
/// rectangle, as a GeoJSON feature collection like kk7's, without sending anything.
struct SmokeHotspots;

impl Fetch for SmokeHotspots {
    fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
        let bounds = bounds_of_url(url)
            .filter(Bounds::is_valid)
            .ok_or_else(|| FetchError::Other(format!("no rectangle in {url}")))?;
        let (latitude, longitude) = (
            (bounds.south + bounds.north) / 2.0,
            (bounds.west + bounds.east) / 2.0,
        );
        let features: Vec<serde_json::Value> = SMOKE_POINTS
            .iter()
            .map(|point| {
                let (lat, lon) =
                    geo::offset_position(latitude, longitude, point.north_m, point.east_m);
                // `json!` builds a JSON value from this literal, in kk7's shape.
                serde_json::json!({
                    "type": "Feature",
                    "geometry": { "type": "Point", "coordinates": [lon, lat] },
                    "properties": { "probability": point.probability },
                })
            })
            .collect();
        serde_json::to_vec(&serde_json::json!({
            "type": "FeatureCollection",
            "features": features,
        }))
        .map_err(|error| FetchError::Other(error.to_string()))
    }

    fn reaches_network(&self) -> bool {
        false
    }
}

/// The rectangle of a URL made by [`hotspots_url`]: the four numbers after the last `/`
/// and before `?`.
fn bounds_of_url(url: &str) -> Option<Bounds> {
    let last = url.rsplit('/').next()?;
    let numbers: Vec<f64> = last
        .split('?')
        .next()?
        .split(',')
        .map(|part| part.parse().ok())
        // `collect` into `Option<Vec<_>>`: `None` as soon as one part is not a number.
        .collect::<Option<_>>()?;
    match numbers[..] {
        [south, west, north, east] => Some(Bounds {
            south,
            west,
            north,
            east,
        }),
        _ => None,
    }
}

/// The layers asked for around a position when the chosen one has nothing near, in this
/// order: the whole day of the season, then the whole year.
pub fn wider_layers(key: LayerKey) -> Vec<LayerKey> {
    let mut wider = vec![
        LayerKey {
            season: key.season,
            day_time: DayTime::All,
        },
        LayerKey {
            season: Season::All,
            day_time: DayTime::All,
        },
    ];
    wider.dedup();
    wider.retain(|&layer| layer != key);
    wider
}

/// The gate from the settings and the engine status (`None` while the vario is stopped:
/// then Sky has no position and does not count as standing on the ground).
pub fn gate(settings: &VarioSettings, status: Option<&Status>) -> Gate {
    Gate {
        // Without the thermal assistant there are no thermal points at all.
        enabled: settings.assistant_enabled && settings.hotspots_enabled,
        ground_still: status.is_some_and(|status| status.ground_still),
    }
}

/// The layers for the engine, best first: the chosen layer, then its fallbacks, each
/// with its stored points (`points_of`, usually `HotspotStore::points`). Layers without
/// points stay in the list; the engine takes the first one with points near the takeoff.
pub fn layer_list(
    chosen: LayerKey,
    points_of: impl Fn(LayerKey) -> Arc<Vec<Hotspot>>,
) -> Vec<HotspotLayer> {
    // `std::iter::once`: an iterator over just this one value, put before the fallbacks.
    std::iter::once(chosen)
        .chain(fallbacks(chosen))
        .map(|key| HotspotLayer {
            key: key.as_string(),
            points: points_of(key),
        })
        .collect()
}

/// The same keys in the same order, each with the same stock: the same list of points
/// (`Arc::ptr_eq`: the very same allocation, as every fetch makes a new one) or none in
/// both. Comparing the allocation instead of the content keeps this cheap.
pub fn same_layers(a: &[HotspotLayer], b: &[HotspotLayer]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.key == b.key
                && (Arc::ptr_eq(&a.points, &b.points)
                    || (a.points.is_empty() && b.points.is_empty()))
        })
}

/// The layer whose points the map shows: in flight the layer of the flight (the map then
/// shows the same points as the assist row), otherwise the layer chosen now.
pub fn shown_layer(flight_layer: Option<&str>, chosen: LayerKey) -> Result<LayerKey, String> {
    match flight_layer {
        None => Ok(chosen),
        Some(text) => LayerKey::parse(text).ok_or_else(|| format!("unknown layer '{text}'")),
    }
}

/// Locks a mutex; a panic in another thread must not block the store forever.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fake {
        calls: AtomicU64,
        urls: Mutex<Vec<String>>,
        reply: Mutex<Result<Vec<u8>, FetchError>>,
        delay: Duration,
    }

    impl Fake {
        fn new(reply: Result<Vec<u8>, FetchError>) -> Arc<Fake> {
            Fake::slow(reply, Duration::ZERO)
        }

        fn slow(reply: Result<Vec<u8>, FetchError>, delay: Duration) -> Arc<Fake> {
            Arc::new(Fake {
                calls: AtomicU64::new(0),
                urls: Mutex::new(Vec::new()),
                reply: Mutex::new(reply),
                delay,
            })
        }

        fn calls(&self) -> u64 {
            self.calls.load(Ordering::SeqCst)
        }

        fn set_reply(&self, reply: Result<Vec<u8>, FetchError>) {
            *lock(&self.reply) = reply;
        }

        fn last_url(&self) -> String {
            lock(&self.urls).last().cloned().unwrap()
        }
    }

    // The store owns a `Box<dyn Fetch>`; tests keep a second handle to the fake via `Arc`.
    impl Fetch for Arc<Fake> {
        fn get(&self, url: &str) -> Result<Vec<u8>, FetchError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            lock(&self.urls).push(url.to_string());
            std::thread::sleep(self.delay);
            lock(&self.reply).clone()
        }
    }

    /// A kk7 answer with these `(latitude, longitude, probability)` points.
    fn answer(points: &[(f64, f64, f64)]) -> Vec<u8> {
        let features: Vec<serde_json::Value> = points
            .iter()
            .map(|&(lat, lon, p)| {
                serde_json::json!({
                    "type": "Feature",
                    "geometry": { "type": "Point", "coordinates": [lon, lat] },
                    "properties": { "probability": p }
                })
            })
            .collect();
        serde_json::json!({ "type": "FeatureCollection", "features": features })
            .to_string()
            .into_bytes()
    }

    const LAT: f64 = 46.68;
    const LON: f64 = 7.86;

    fn three_points() -> Vec<u8> {
        answer(&[
            (46.70, 7.90, 0.37),
            (46.65, 7.80, 0.30),
            (46.69, 7.85, 0.20),
        ])
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("vario-hotspots-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn store(name: &str, reply: Result<Vec<u8>, FetchError>) -> (HotspotStore, Arc<Fake>, PathBuf) {
        let dir = temp_dir(name);
        let fake = Fake::new(reply);
        // Requests take no time by the stopwatch, so pauses end exactly on the second.
        let store = HotspotStore::with_stopwatch(
            dir.clone(),
            Box::new(fake.clone()),
            Box::new(|_| Duration::ZERO),
        );
        (store, fake, dir)
    }

    fn key(text: &str) -> LayerKey {
        LayerKey::parse(text).unwrap()
    }

    const OPEN: Gate = Gate {
        enabled: true,
        ground_still: true,
    };

    fn t0() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }

    fn after(seconds: u64) -> SystemTime {
        t0() + Duration::from_secs(seconds)
    }

    const DAY: u64 = 24 * 3600;

    /// A section of about 11 km × 15 km inside the rectangle around (LAT, LON).
    fn small_view() -> Bounds {
        Bounds {
            south: 46.63,
            west: 7.76,
            north: 46.73,
            east: 7.96,
        }
    }

    #[test]
    fn the_url_has_key_bounds_and_limit_but_no_src() {
        let bounds = Bounds {
            south: 46.5,
            west: 7.123456,
            north: 46.9,
            east: 8.0,
        };
        assert_eq!(
            hotspots_url(key("jul_10"), &bounds),
            "https://thermal.kk7.ch/api/hotspots/geojson/jul_10/46.50000,7.12346,46.90000,8.00000?limit=250"
        );
    }

    #[test]
    fn parse_reads_points_and_skips_broken_ones() {
        let body = br#"{"type":"FeatureCollection","features":[
            {"type":"Feature","geometry":{"type":"Point","coordinates":[7.9,46.7]},"properties":{"probability":0.373}},
            {"type":"Feature","geometry":{"type":"Point","coordinates":[7.8,46.6]},"properties":{"probability":0.2}},
            {"type":"Feature","geometry":{"type":"Point","coordinates":[7.7,46.5]},"properties":{}},
            {"type":"Feature","geometry":{"type":"Point","coordinates":[7.6,46.4]},"properties":{"probability":1.7}},
            {"type":"Feature","geometry":{"type":"Point","coordinates":["NaN",46.3]},"properties":{"probability":0.3}},
            {"type":"Feature","geometry":{"type":"Point","coordinates":["x",46.2]},"properties":{"probability":0.3}}
        ]}"#;
        assert_eq!(
            parse_hotspots(body).unwrap(),
            vec![
                Hotspot {
                    latitude_deg: 46.7,
                    longitude_deg: 7.9,
                    probability: 0.373
                },
                Hotspot {
                    latitude_deg: 46.6,
                    longitude_deg: 7.8,
                    probability: 0.2
                },
            ]
        );
        assert!(parse_hotspots(b"<html>busy</html>").is_err());
        assert!(parse_hotspots(br#"{"type":"FeatureCollection"}"#).is_err());
        assert!(parse_hotspots(b"").is_err());
        assert_eq!(
            parse_hotspots(br#"{"type":"FeatureCollection","features":[]}"#).unwrap(),
            vec![]
        );
    }

    #[test]
    fn no_request_unless_enabled_and_standing() {
        let (s, fake, _dir) = store("gate", Ok(three_points()));
        let closed = [
            Gate {
                enabled: false,
                ground_still: true,
            },
            Gate {
                enabled: true,
                ground_still: false,
            },
            Gate {
                enabled: false,
                ground_still: false,
            },
        ];
        for (i, gate) in closed.into_iter().enumerate() {
            let now = after(10 * i as u64);
            assert_eq!(
                s.fetch_around(key("jul_10"), LAT, LON, gate, now),
                Outcome::NotAllowed
            );
            assert_eq!(
                s.fetch_view(key("jul_10"), &small_view(), 12.0, gate, now),
                Outcome::NotAllowed
            );
        }
        assert_eq!(fake.calls(), 0);
        assert_eq!(s.requests(), 0);
    }

    #[test]
    fn around_fetches_once_and_then_not_again() {
        let (s, fake, _dir) = store("around", Ok(three_points()));
        let k = key("jul_10");
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, t0()),
            Outcome::Fetched { new_points: 3 }
        );
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(10)),
            Outcome::NotNeeded
        );
        let (lat9, lon9) = geo::offset_position(LAT, LON, 9_000.0, 0.0);
        assert_eq!(
            s.fetch_around(k, lat9, lon9, OPEN, after(20)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 1);
        let (lat11, lon11) = geo::offset_position(LAT, LON, 0.0, 11_000.0);
        assert_eq!(
            s.fetch_around(k, lat11, lon11, OPEN, after(30)),
            Outcome::Fetched { new_points: 0 }
        );
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(31 * DAY)),
            Outcome::Fetched { new_points: 0 }
        );
        assert_eq!(
            s.fetch_around(key("jul_07"), LAT, LON, OPEN, after(31 * DAY + 10)),
            Outcome::Fetched { new_points: 3 }
        );
        assert_eq!(fake.calls(), 4);
        assert_eq!(s.requests(), 4);
    }

    #[test]
    fn the_rectangle_around_is_30_km_each_way() {
        let (s, fake, _dir) = store("rect30", Ok(three_points()));
        s.fetch_around(key("jul_10"), LAT, LON, OPEN, t0());
        let url = fake.last_url();
        let rest = url
            .strip_prefix("https://thermal.kk7.ch/api/hotspots/geojson/jul_10/")
            .unwrap();
        let (numbers, query) = rest.split_once('?').unwrap();
        assert_eq!(query, "limit=250");
        let n: Vec<f64> = numbers.split(',').map(|x| x.parse().unwrap()).collect();
        let (south, west, north, east) = (n[0], n[1], n[2], n[3]);
        let near = |metres: f64| (metres - 30_000.0).abs() < 300.0;
        assert!(near(geo::distance_m(LAT, LON, south, LON)), "south");
        assert!(near(geo::distance_m(LAT, LON, north, LON)), "north");
        assert!(near(geo::distance_m(LAT, LON, LAT, west)), "west");
        assert!(near(geo::distance_m(LAT, LON, LAT, east)), "east");
    }

    #[test]
    fn a_view_inside_a_fresh_rectangle_needs_no_request() {
        let (s, fake, _dir) = store("view", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        assert_eq!(
            s.fetch_view(k, &small_view(), 12.0, OPEN, after(10)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 1);
        let partly_outside = Bounds {
            south: 46.9,
            west: 7.8,
            north: 47.0,
            east: 8.0,
        };
        assert_eq!(
            s.fetch_view(k, &partly_outside, 12.0, OPEN, after(20)),
            Outcome::Fetched { new_points: 0 }
        );
        // The section just fetched is stored and covers itself.
        assert_eq!(
            s.fetch_view(k, &partly_outside, 12.0, OPEN, after(30)),
            Outcome::NotNeeded
        );
        let elsewhere = Bounds {
            south: 45.0,
            west: 6.0,
            north: 45.1,
            east: 6.2,
        };
        assert_eq!(
            s.fetch_view(k, &elsewhere, 8.9, OPEN, after(40)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 2);
        assert_eq!(
            s.fetch_view(k, &elsewhere, 9.0, OPEN, after(50)),
            Outcome::Fetched { new_points: 0 }
        );
        assert_eq!(fake.calls(), 3);
    }

    #[test]
    fn a_view_larger_than_every_rectangle_is_fetched_once() {
        let (s, fake, _dir) = store("largeview", Ok(three_points()));
        let k = key("jul_10");
        let large = Bounds {
            south: 45.0,
            west: 6.0,
            north: 48.0,
            east: 10.0,
        };
        assert_eq!(
            s.fetch_view(k, &large, 9.0, OPEN, t0()),
            Outcome::Fetched { new_points: 3 }
        );
        for i in 1..10 {
            assert_eq!(
                s.fetch_view(k, &large, 9.0, OPEN, after(10 * i)),
                Outcome::NotNeeded
            );
        }
        assert_eq!(fake.calls(), 1);
    }

    /// The four numbers of a URL of [`hotspots_url`].
    fn url_bounds(url: &str) -> Bounds {
        bounds_of_url(url).expect("a rectangle in the URL")
    }

    /// A view of about 10 × 15 km around (LAT, LON) that is not wholly inside the
    /// rectangle around the position: it reaches north of it.
    fn view_at(south: f64, west: f64) -> Bounds {
        Bounds {
            south,
            west,
            north: south + 0.0937,
            east: west + 0.1913,
        }
    }

    #[test]
    fn a_view_that_jitters_by_centimetres_asks_once() {
        let (s, fake, _dir) = store("jitter", Ok(three_points()));
        let k = key("jul_10");
        let first = view_at(46.9012, 7.8123);
        assert!(matches!(
            s.fetch_view(k, &first, 9.2, OPEN, t0()),
            Outcome::Fetched { .. }
        ));
        // GPS jitter moves the followed map by about 10 cm every status.
        for i in 1..20u64 {
            let shift = 1e-6 * if i % 2 == 0 { 1.0 } else { -1.0 };
            let jittered = view_at(46.9012 + shift, 7.8123 - shift);
            assert_eq!(
                s.fetch_view(k, &jittered, 9.2, OPEN, after(3 * i)),
                Outcome::NotNeeded,
                "step {i}"
            );
        }
        assert_eq!(fake.calls(), 1);
    }

    #[test]
    fn a_view_jittering_across_a_grid_line_asks_at_most_once_more() {
        let (s, fake, _dir) = store("gridline", Ok(three_points()));
        let k = key("jul_10");
        // The south edge sits right on the line 46.90; jitter of up to 2e-6° (about 20 cm)
        // moves it above and below (first above), every status somewhere else.
        for i in 0..20u64 {
            let shift = 1e-6 * (2.0 - (i * 7 % 5) as f64);
            let view = view_at(46.9 + shift, 7.8123 + shift);
            s.fetch_view(k, &view, 9.2, OPEN, after(3 * i));
        }
        assert_eq!(fake.calls(), 2);
    }

    #[test]
    fn a_view_is_snapped_outward_to_the_grid() {
        let (s, fake, _dir) = store("snap", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_view(k, &view_at(46.9012, 7.8123), 9.2, OPEN, t0());
        let url = fake.last_url();
        assert!(
            url.ends_with("/jul_10/46.90000,7.80000,47.00000,8.05000?limit=250"),
            "{url}"
        );
        // Outward by at most 0.05° on every side.
        let sent = url_bounds(&url);
        let view = view_at(46.9012, 7.8123);
        assert!(sent.contains(&view));
        for (a, b) in [
            (view.south, sent.south),
            (sent.west, view.west),
            (sent.north, view.north),
            (sent.east, view.east),
        ] {
            assert!((a - b).abs() <= 0.05 + 1e-9, "{a} {b}");
        }
        // The stored rectangle is the snapped one.
        assert_eq!(rects(&s, k)[0].bounds, sent);
        // A grid value stays where it is.
        let on_grid = Bounds {
            south: 45.0,
            west: 6.0,
            north: 45.1,
            east: 6.2,
        };
        assert_eq!(on_grid.snapped_outward(), on_grid);
        // At the edges of the world the grid stops at ±90° / ±180°.
        let edge = Bounds {
            south: -89.99,
            west: -179.99,
            north: 89.99,
            east: 179.99,
        };
        assert_eq!(
            edge.snapped_outward(),
            Bounds {
                south: -90.0,
                west: -180.0,
                north: 90.0,
                east: 180.0
            }
        );
    }

    #[test]
    fn snapping_keeps_the_zoom_and_validity_rules() {
        let (s, fake, _dir) = store("snaprules", Ok(three_points()));
        let k = key("jul_10");
        // Zoomed out too far: still nothing.
        assert_eq!(
            s.fetch_view(k, &view_at(46.9012, 7.8123), 8.9, OPEN, t0()),
            Outcome::NotNeeded
        );
        // A view out of range is not made valid by the clamp at ±180°.
        let beyond = Bounds {
            east: 180.02,
            ..view_at(46.9, 179.9)
        };
        assert_eq!(
            s.fetch_view(k, &beyond, 12.0, OPEN, after(10)),
            Outcome::NotNeeded
        );
        let broken = Bounds {
            north: f64::NAN,
            ..view_at(46.9012, 7.8123)
        };
        assert_eq!(
            s.fetch_view(k, &broken, 12.0, OPEN, after(20)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 0);
    }

    #[test]
    fn the_last_place_is_the_middle_of_the_newest_rectangle() {
        let (s, _fake, _dir) = store("lastplace", Ok(three_points()));
        assert_eq!(s.last_place(), None);
        s.fetch_around(key("jul_10"), LAT, LON, OPEN, t0());
        assert_eq!(s.last_place(), Some([LAT, LON]));
        // A viewed section fetched later, in another layer: its middle.
        let elsewhere = Bounds {
            south: 45.0,
            west: 6.0,
            north: 45.1,
            east: 6.2,
        };
        s.fetch_view(key("jul_07"), &elsewhere, 10.0, OPEN, after(10));
        let [lat, lon] = s.last_place().unwrap();
        assert!(
            (lat - 45.05).abs() < 1e-9 && (lon - 6.1).abs() < 1e-9,
            "{lat} {lon}"
        );
        s.clear().unwrap();
        assert_eq!(s.last_place(), None);
    }

    #[test]
    fn two_requests_keep_2_s_apart() {
        let (s, fake, _dir) = store("spacing", Ok(three_points()));
        assert!(matches!(
            s.fetch_around(key("jul_10"), LAT, LON, OPEN, t0()),
            Outcome::Fetched { .. }
        ));
        let now = t0() + Duration::from_millis(1_900);
        assert_eq!(
            s.fetch_around(key("jul_07"), LAT, LON, OPEN, now),
            Outcome::Waiting
        );
        assert_eq!(
            s.fetch_view(key("jul_07"), &small_view(), 12.0, OPEN, now),
            Outcome::Waiting
        );
        assert_eq!(fake.calls(), 1);
        assert!(matches!(
            s.fetch_around(key("jul_07"), LAT, LON, OPEN, after(2)),
            Outcome::Fetched { .. }
        ));
        assert_eq!(fake.calls(), 2);
    }

    #[test]
    fn offline_pauses_30_s() {
        let (s, fake, _dir) = store("offline", Err(FetchError::Offline));
        let k = key("jul_10");
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, t0()),
            Outcome::Failed(FetchError::Offline)
        );
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(29)),
            Outcome::Waiting
        );
        assert_eq!(
            s.fetch_view(k, &small_view(), 12.0, OPEN, after(29)),
            Outcome::Waiting
        );
        assert_eq!(fake.calls(), 1);
        fake.set_reply(Ok(three_points()));
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(30)),
            Outcome::Fetched { new_points: 3 }
        );
        assert_eq!(fake.calls(), 2);
    }

    #[test]
    fn an_http_error_pauses_10_minutes() {
        let (s, fake, _dir) = store("http", Err(FetchError::Http(503)));
        let k = key("jul_10");
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, t0()),
            Outcome::Failed(FetchError::Http(503))
        );
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(599)),
            Outcome::Waiting
        );
        assert_eq!(fake.calls(), 1);
        fake.set_reply(Ok(three_points()));
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(600)),
            Outcome::Fetched { new_points: 3 }
        );
        assert_eq!(fake.calls(), 2);
    }

    #[test]
    fn a_broken_answer_pauses_10_minutes_too() {
        let (s, fake, _dir) = store("brokenpause", Ok(b"<html>".to_vec()));
        let k = key("jul_10");
        assert!(matches!(
            s.fetch_around(k, LAT, LON, OPEN, t0()),
            Outcome::Failed(FetchError::Other(_))
        ));
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(599)),
            Outcome::Waiting
        );
        assert_eq!(fake.calls(), 1);
    }

    #[test]
    fn a_failed_or_broken_answer_leaves_the_stock_as_it_was() {
        let (s, fake, _dir) = store("keepstock", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        let before = s.points(k);
        let info = s.info();
        fake.set_reply(Err(FetchError::Http(500)));
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(31 * DAY)),
            Outcome::Failed(FetchError::Http(500))
        );
        fake.set_reply(Ok(b"{\"features\":7}".to_vec()));
        assert!(matches!(
            s.fetch_around(k, LAT, LON, OPEN, after(31 * DAY + 601)),
            Outcome::Failed(FetchError::Other(_))
        ));
        assert_eq!(s.points(k), before);
        assert_eq!(s.info(), info);
        assert_eq!(fake.calls(), 3);
    }

    #[test]
    fn the_same_point_from_two_rectangles_counts_once() {
        let (s, fake, _dir) = store("dedupe", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        // The second rectangle brings one known point (now stronger) and one new one.
        fake.set_reply(Ok(answer(&[(46.95, 7.90, 0.5), (46.70, 7.90, 0.4)])));
        let north = Bounds {
            south: 46.9,
            west: 7.8,
            north: 47.0,
            east: 8.0,
        };
        assert_eq!(
            s.fetch_view(k, &north, 12.0, OPEN, after(10)),
            Outcome::Fetched { new_points: 1 }
        );
        let points = s.points(k);
        assert_eq!(points.len(), 4);
        let probabilities: Vec<f64> = points.iter().map(|p| p.probability).collect();
        assert_eq!(probabilities, vec![0.5, 0.4, 0.30, 0.20]);
        assert_eq!(s.info().points, 4);
    }

    #[test]
    fn points_in_gives_the_strongest_first_and_at_most_limit() {
        let (s, _fake, _dir) = store(
            "pointsin",
            Ok(answer(&[
                (46.70, 7.90, 0.2),
                (46.65, 7.80, 0.37),
                (46.69, 7.85, 0.3),
                (46.95, 7.85, 0.9),
            ])),
        );
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        let inside = s.points_in(k, &small_view(), 2);
        let probabilities: Vec<f64> = inside.iter().map(|p| p.probability).collect();
        assert_eq!(probabilities, vec![0.37, 0.3]);
        assert_eq!(s.points_in(k, &small_view(), 10).len(), 3);
        assert!(s.points_in(key("jul_07"), &small_view(), 10).is_empty());
    }

    #[test]
    fn the_stock_survives_a_restart() {
        let (s, fake, dir) = store("restart", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        let points = s.points(k);
        drop(s);
        let again = HotspotStore::new(dir, Box::new(fake.clone()));
        assert_eq!(again.points(k), points);
        assert_eq!(again.info().position_fetched_unix_s, Some(1_800_000_000));
        assert_eq!(
            again.fetch_around(k, LAT, LON, OPEN, after(10)),
            Outcome::NotNeeded
        );
        assert_eq!(
            again.fetch_view(k, &small_view(), 12.0, OPEN, after(20)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 1);
    }

    #[test]
    fn an_old_stock_is_still_used() {
        let (s, fake, dir) = store("oldstock", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        drop(s);
        fake.set_reply(Err(FetchError::Offline));
        let again = HotspotStore::new(dir, Box::new(fake.clone()));
        assert_eq!(
            again.fetch_around(k, LAT, LON, OPEN, after(40 * DAY)),
            Outcome::Failed(FetchError::Offline)
        );
        assert_eq!(again.points(k).len(), 3);
        assert_eq!(again.points_in(k, &small_view(), 10).len(), 3);
    }

    #[test]
    fn a_broken_file_counts_as_empty() {
        let dir = temp_dir("brokenfile");
        std::fs::write(dir.join("jul_10.json"), b"{ half a file").unwrap();
        let fake = Fake::new(Ok(three_points()));
        let s = HotspotStore::new(dir.clone(), Box::new(fake.clone()));
        let k = key("jul_10");
        assert!(s.points(k).is_empty());
        assert_eq!(s.info().points, 0);
        // The next fetch replaces the broken file.
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, t0()),
            Outcome::Fetched { new_points: 3 }
        );
        drop(s);
        let again = HotspotStore::new(dir, Box::new(fake));
        assert_eq!(again.points(k).len(), 3);
    }

    #[test]
    fn an_empty_answer_still_counts_as_fetched() {
        let (s, fake, dir) = store("emptyanswer", Ok(answer(&[])));
        let k = key("jul_10");
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, t0()),
            Outcome::Fetched { new_points: 0 }
        );
        assert_eq!(s.info().position_fetched_unix_s, Some(1_800_000_000));
        // The two wider layers follow, one per call; after that nothing more.
        for seconds in [10, 20] {
            assert_eq!(
                s.fetch_around(k, LAT, LON, OPEN, after(seconds)),
                Outcome::Fetched { new_points: 0 }
            );
        }
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(30)),
            Outcome::NotNeeded
        );
        drop(s);
        let again = HotspotStore::new(dir, Box::new(fake.clone()));
        assert_eq!(
            again.fetch_around(k, LAT, LON, OPEN, after(40)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 3);
    }

    /// The layer keys of the requests so far, in order.
    fn asked_layers(fake: &Fake) -> Vec<String> {
        lock(&fake.urls)
            .iter()
            .map(|url| {
                let rest = url.split("/geojson/").nth(1).unwrap();
                rest.split('/').next().unwrap().to_string()
            })
            .collect()
    }

    #[test]
    fn an_empty_layer_is_followed_by_the_whole_day_then_the_whole_year() {
        let (s, fake, _dir) = store("wider", Ok(answer(&[])));
        let k = key("jan_04");
        for seconds in [0, 10, 20, 30] {
            s.fetch_around(k, LAT, LON, OPEN, after(seconds));
        }
        assert_eq!(asked_layers(&fake), ["jan_04", "jan_all", "all_all"]);
        // Each for the same rectangle around the position.
        let urls = lock(&fake.urls).clone();
        assert_eq!(url_bounds(&urls[0]), url_bounds(&urls[1]));
        assert_eq!(url_bounds(&urls[0]), url_bounds(&urls[2]));
        // The pacing holds for the wider request itself: the chosen layer is fetched, so
        // this call is about `jan_all`, less than 2 s after the last request.
        let (s, fake, _dir) = store("widergate", Ok(answer(&[])));
        s.fetch_around(k, LAT, LON, OPEN, t0());
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(1)),
            Outcome::Waiting
        );
        // And the gate.
        let flying = Gate {
            enabled: true,
            ground_still: false,
        };
        assert_eq!(
            s.fetch_around(k, LAT, LON, flying, after(10)),
            Outcome::NotAllowed
        );
        assert_eq!(fake.calls(), 1);
        // An error pauses the wider requests like any other.
        fake.set_reply(Err(FetchError::Offline));
        assert!(matches!(
            s.fetch_around(k, LAT, LON, OPEN, after(10)),
            Outcome::Failed(_)
        ));
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(20)),
            Outcome::Waiting
        );
        assert_eq!(asked_layers(&fake), ["jan_04", "jan_all"]);
    }

    #[test]
    fn the_wider_layers_stop_at_the_first_with_a_point_near() {
        let (s, fake, _dir) = store("widerstop", Ok(answer(&[])));
        let k = key("jan_04");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        fake.set_reply(Ok(three_points()));
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(10)),
            Outcome::Fetched { new_points: 3 }
        );
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(20)),
            Outcome::NotNeeded
        );
        assert_eq!(asked_layers(&fake), ["jan_04", "jan_all"]);
    }

    #[test]
    fn points_far_from_the_position_do_not_count_as_near() {
        // 25 km north: inside the rectangle, but further than the engine looks (15 km).
        let (far_lat, far_lon) = geo::offset_position(LAT, LON, 25_000.0, 0.0);
        let (s, fake, _dir) = store("widerfar", Ok(answer(&[(far_lat, far_lon, 0.3)])));
        let k = key("jan_04");
        for seconds in [0, 10, 20, 30] {
            s.fetch_around(k, LAT, LON, OPEN, after(seconds));
        }
        assert_eq!(asked_layers(&fake), ["jan_04", "jan_all", "all_all"]);
    }

    #[test]
    fn another_time_of_day_with_points_near_needs_no_wider_layer() {
        let (s, fake, _dir) = store("widersibling", Ok(three_points()));
        // The morning brought points; midday is empty.
        s.fetch_around(key("jan_04"), LAT, LON, OPEN, t0());
        fake.set_reply(Ok(answer(&[])));
        s.fetch_around(key("jan_07"), LAT, LON, OPEN, after(10));
        assert_eq!(
            s.fetch_around(key("jan_07"), LAT, LON, OPEN, after(20)),
            Outcome::NotNeeded
        );
        assert_eq!(asked_layers(&fake), ["jan_04", "jan_07"]);
    }

    #[test]
    fn the_map_shows_a_fallback_layer_where_the_chosen_one_is_empty() {
        let (s, fake, _dir) = store("shown", Ok(answer(&[])));
        let (chosen, wider) = (key("jan_04"), key("jan_all"));
        let view = Bounds::around(LAT, LON, 20_000.0);
        s.fetch_around(chosen, LAT, LON, OPEN, t0());
        assert!(s.points_shown(chosen, None, &view, 300).is_empty());
        fake.set_reply(Ok(three_points()));
        s.fetch_around(chosen, LAT, LON, OPEN, after(10));
        assert_eq!(s.points_shown(chosen, None, &view, 300).len(), 3);
        // A flight shows its own layer and nothing else.
        assert!(s.points_shown(chosen, Some(chosen), &view, 300).is_empty());
        assert_eq!(s.points_shown(chosen, Some(wider), &view, 2).len(), 2);
        // The chosen layer wins as soon as it has points in the view.
        fake.set_reply(Ok(answer(&[(46.70, 7.90, 0.5)])));
        s.fetch_around(key("jan_07"), LAT, LON, OPEN, after(20));
        let shown = s.points_shown(key("jan_07"), None, &view, 300);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].probability, 0.5);
    }

    #[test]
    fn the_wider_layers_never_repeat_the_chosen_one() {
        let names = |text: &str| -> Vec<String> {
            wider_layers(key(text))
                .into_iter()
                .map(LayerKey::as_string)
                .collect()
        };
        assert_eq!(names("jan_04"), ["jan_all", "all_all"]);
        assert_eq!(names("jan_all"), ["all_all"]);
        assert_eq!(names("all_07"), ["all_all"]);
        assert!(names("all_all").is_empty());
    }

    #[test]
    fn clear_empties_everything() {
        let (s, fake, dir) = store("clear", Ok(three_points()));
        let k = key("jul_10");
        assert_eq!(
            s.info(),
            StoreInfo {
                points: 0,
                position_fetched_unix_s: None
            }
        );
        s.fetch_around(k, LAT, LON, OPEN, t0());
        s.fetch_view(key("jul_07"), &small_view(), 12.0, OPEN, after(10));
        assert_eq!(
            s.info(),
            StoreInfo {
                points: 6,
                position_fetched_unix_s: Some(1_800_000_000)
            }
        );
        s.clear().unwrap();
        assert_eq!(
            s.info(),
            StoreInfo {
                points: 0,
                position_fetched_unix_s: None
            }
        );
        assert!(s.points(k).is_empty());
        assert!(
            HotspotStore::new(dir, Box::new(fake.clone()))
                .points(k)
                .is_empty()
        );
        assert!(matches!(
            s.fetch_around(k, LAT, LON, OPEN, after(20)),
            Outcome::Fetched { .. }
        ));
        assert_eq!(fake.calls(), 3);
    }

    #[test]
    fn a_second_fetch_while_one_runs_waits_and_the_stock_stays_readable() {
        let dir = temp_dir("busy");
        let fake = Fake::slow(Ok(three_points()), Duration::from_millis(400));
        let s = Arc::new(HotspotStore::new(dir, Box::new(fake.clone())));
        let k = key("jul_10");
        let running = {
            let s = s.clone();
            std::thread::spawn(move || s.fetch_around(k, LAT, LON, OPEN, t0()))
        };
        std::thread::sleep(Duration::from_millis(100));
        // 10 s later by the clock passed in, so only the running request can say "wait".
        let started = std::time::Instant::now();
        assert_eq!(
            s.fetch_view(key("jul_07"), &small_view(), 12.0, OPEN, after(10)),
            Outcome::Waiting
        );
        assert!(s.points(k).is_empty());
        assert_eq!(s.info().points, 0);
        assert!(started.elapsed() < Duration::from_millis(100));
        assert_eq!(running.join().unwrap(), Outcome::Fetched { new_points: 3 });
        assert_eq!(fake.calls(), 1);
    }

    fn rects(s: &HotspotStore, k: LayerKey) -> Vec<Rect> {
        lock(&s.state)
            .layers
            .get(&k.as_string())
            .map(|layer| layer.rects.clone())
            .unwrap_or_default()
    }

    #[test]
    fn a_large_view_keeps_the_rectangle_around_the_position() {
        let (s, fake, _dir) = store("largekeeps", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        let fetched = s.info().position_fetched_unix_s;
        // At zoom 9 a phone shows about 80 × 120 km: more than the ±30 km around.
        let large = Bounds {
            south: 46.0,
            west: 7.0,
            north: 47.5,
            east: 9.0,
        };
        assert!(large.contains(&Bounds::around(LAT, LON, AROUND_HALF_SIDE_M)));
        assert!(matches!(
            s.fetch_view(k, &large, 9.0, OPEN, after(10)),
            Outcome::Fetched { .. }
        ));
        assert_eq!(s.info().position_fetched_unix_s, fetched);
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(20)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 2);
    }

    #[test]
    fn no_request_for_a_broken_or_polar_position() {
        let (s, fake, _dir) = store("badposition", Ok(three_points()));
        let k = key("jul_10");
        let positions = [
            (f64::NAN, LON),
            (LAT, f64::NAN),
            (f64::INFINITY, LON),
            (LAT, f64::NEG_INFINITY),
            (89.99, LON),
            (-89.99, LON),
            // ±30 km would reach over the 180° meridian.
            (LAT, 179.9),
        ];
        for (i, (lat, lon)) in positions.into_iter().enumerate() {
            assert_eq!(
                s.fetch_around(k, lat, lon, OPEN, after(10 * i as u64)),
                Outcome::NotNeeded,
                "{lat} {lon}"
            );
        }
        let broken_view = Bounds {
            south: f64::NAN,
            ..small_view()
        };
        assert_eq!(
            s.fetch_view(k, &broken_view, 12.0, OPEN, after(100)),
            Outcome::NotNeeded
        );
        assert_eq!(fake.calls(), 0);
    }

    #[test]
    fn a_rectangle_with_a_broken_value_is_never_stored() {
        let mut layer = Layer::default();
        let point = Hotspot {
            latitude_deg: LAT,
            longitude_deg: LON,
            probability: 0.3,
        };
        let broken = [
            Rect {
                bounds: Bounds {
                    south: f64::NAN,
                    ..small_view()
                },
                fetched_unix_s: 0,
                center: None,
            },
            Rect {
                bounds: Bounds {
                    east: 200.0,
                    ..small_view()
                },
                fetched_unix_s: 0,
                center: None,
            },
            Rect {
                bounds: small_view(),
                fetched_unix_s: 0,
                center: Some([f64::INFINITY, LON]),
            },
        ];
        for rect in broken {
            assert_eq!(layer.add(rect, vec![point]), 0);
        }
        assert!(layer.rects.is_empty());
        assert!(layer.points.is_empty());

        // From a file: the broken rectangle and point are skipped, the good ones stay.
        let dir = temp_dir("brokenrect");
        std::fs::write(
            dir.join("jul_10.json"),
            br#"{"rects":[
                {"bounds":{"south":-100.0,"west":7.0,"north":46.0,"east":8.0},"fetchedUnixS":1800000000,"center":null},
                {"bounds":{"south":46.0,"west":7.0,"north":47.0,"east":8.0},"fetchedUnixS":1800000000,"center":null}
            ],"points":[[46.7,7.9,0.3],[95.0,7.9,0.3],[46.6,7.8,1.5]]}"#,
        )
        .unwrap();
        let fake = Fake::new(Ok(three_points()));
        let s = HotspotStore::new(dir, Box::new(fake));
        assert_eq!(rects(&s, key("jul_10")).len(), 1);
        assert_eq!(s.points(key("jul_10")).len(), 1);
    }

    /// A store whose requests take `took` (by the stopwatch, without sleeping).
    fn timed_store(
        name: &str,
        reply: Result<Vec<u8>, FetchError>,
        took: Duration,
    ) -> (HotspotStore, Arc<Fake>) {
        let fake = Fake::new(reply);
        let s = HotspotStore::with_stopwatch(
            temp_dir(name),
            Box::new(fake.clone()),
            Box::new(move |_| took),
        );
        (s, fake)
    }

    #[test]
    fn the_pause_counts_from_the_answer() {
        let k = key("jul_10");
        // A timeout after 8 s: the 30 s pause ends 38 s after the request began.
        let (s, fake) = timed_store(
            "pauseoffline",
            Err(FetchError::Offline),
            Duration::from_secs(8),
        );
        s.fetch_around(k, LAT, LON, OPEN, t0());
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(37)),
            Outcome::Waiting
        );
        fake.set_reply(Ok(three_points()));
        assert!(matches!(
            s.fetch_around(k, LAT, LON, OPEN, after(38)),
            Outcome::Fetched { .. }
        ));
        assert_eq!(fake.calls(), 2);

        let (s, fake) = timed_store(
            "pausehttp",
            Err(FetchError::Http(503)),
            Duration::from_secs(5),
        );
        s.fetch_around(k, LAT, LON, OPEN, t0());
        assert_eq!(
            s.fetch_around(k, LAT, LON, OPEN, after(604)),
            Outcome::Waiting
        );
        fake.set_reply(Ok(three_points()));
        assert!(matches!(
            s.fetch_around(k, LAT, LON, OPEN, after(605)),
            Outcome::Fetched { .. }
        ));
        assert_eq!(fake.calls(), 2);
    }

    #[test]
    fn stale_rectangles_go_but_their_points_stay() {
        let (s, fake, dir) = store("prune", Ok(three_points()));
        let k = key("jul_10");
        s.fetch_around(k, LAT, LON, OPEN, t0());
        fake.set_reply(Ok(answer(&[(45.05, 6.1, 0.25)])));
        let elsewhere = Bounds {
            south: 45.0,
            west: 6.0,
            north: 45.1,
            east: 6.2,
        };
        s.fetch_view(k, &elsewhere, 10.0, OPEN, after(10));
        assert_eq!(rects(&s, k).len(), 2);

        // 40 days later a view somewhere else: the old view goes; the old rectangle
        // around the position stays as the newest one around a position.
        fake.set_reply(Ok(answer(&[(44.05, 5.1, 0.6)])));
        let third = Bounds {
            south: 44.0,
            west: 5.0,
            north: 44.1,
            east: 5.2,
        };
        let later = after(40 * DAY);
        s.fetch_view(k, &third, 10.0, OPEN, later);
        let kept = rects(&s, k);
        assert_eq!(kept.len(), 2);
        assert!(kept.iter().any(|rect| rect.center.is_some()));
        assert!(kept.iter().all(|rect| rect.bounds != elsewhere));
        assert_eq!(s.info().position_fetched_unix_s, Some(1_800_000_000));

        // A new fetch around a position replaces the stale one.
        fake.set_reply(Ok(answer(&[])));
        s.fetch_around(k, 45.5, 6.5, OPEN, after(40 * DAY + 10));
        let kept = rects(&s, k);
        assert_eq!(kept.len(), 2);
        assert_eq!(
            s.info().position_fetched_unix_s,
            Some(1_800_000_000 + 40 * DAY as i64 + 10)
        );
        // No point was deleted, also not on disk.
        assert_eq!(s.points(k).len(), 5);
        drop(s);
        let again = HotspotStore::new(dir, Box::new(fake));
        assert_eq!(rects(&again, k).len(), 2);
        assert_eq!(again.points(k).len(), 5);
    }

    // ---- Wiring into the app: the decisions the Tauri commands make ----

    fn hotspot(probability: f64) -> Hotspot {
        Hotspot {
            latitude_deg: LAT,
            longitude_deg: LON,
            probability,
        }
    }

    fn keys(layers: &[HotspotLayer]) -> Vec<String> {
        layers.iter().map(|layer| layer.key.clone()).collect()
    }

    #[test]
    fn the_layer_list_has_the_chosen_layer_first_then_its_fallbacks() {
        let jul = Arc::new(vec![hotspot(0.4)]);
        let all = Arc::new(vec![hotspot(0.3), hotspot(0.2)]);
        let layers = layer_list(key("jul_10"), |k| match k.as_string().as_str() {
            "jul_10" => jul.clone(),
            "all_all" => all.clone(),
            _ => Arc::default(),
        });
        assert_eq!(
            keys(&layers),
            ["jul_10", "jul_07", "jul_04", "jul_all", "all_all"]
        );
        assert!(Arc::ptr_eq(&layers[0].points, &jul));
        assert!(Arc::ptr_eq(&layers[4].points, &all));
        // Layers without points stay in the list (the engine skips them at takeoff).
        assert!(layers[1..4].iter().all(|layer| layer.points.is_empty()));
    }

    #[test]
    fn the_layer_list_of_the_whole_year_has_no_duplicate() {
        let layers = layer_list(key("all_all"), |_| Arc::default());
        assert_eq!(keys(&layers), ["all_all", "all_07", "all_04", "all_10"]);
    }

    fn settings(assistant: bool, hotspots: bool) -> VarioSettings {
        VarioSettings {
            assistant_enabled: assistant,
            hotspots_enabled: hotspots,
            ..VarioSettings::default()
        }
    }

    fn standing(still: bool) -> Status {
        Status {
            ground_still: still,
            ..Status::default()
        }
    }

    #[test]
    fn the_gate_opens_only_with_both_settings_on_and_standing_still() {
        let still = standing(true);
        // Both on, standing still: open.
        let open = gate(&settings(true, true), Some(&still));
        assert!(open.enabled && open.ground_still);
        // Assistant off: no thermal points, so no requests.
        assert!(!gate(&settings(false, true), Some(&still)).enabled);
        // "Thermikpunkte" off.
        assert!(!gate(&settings(true, false), Some(&still)).enabled);
        // Moving, or the vario not running (no status): not on the ground.
        let moving = gate(&settings(true, true), Some(&standing(false)));
        assert!(moving.enabled && !moving.ground_still);
        let stopped = gate(&settings(true, true), None);
        assert!(stopped.enabled && !stopped.ground_still);
    }

    fn layer(key: &str, points: &Arc<Vec<Hotspot>>) -> HotspotLayer {
        HotspotLayer {
            key: key.to_owned(),
            points: points.clone(),
        }
    }

    #[test]
    fn the_list_counts_as_changed_when_a_key_or_a_stock_changed() {
        let a = Arc::new(vec![hotspot(0.4)]);
        let same_content = Arc::new(vec![hotspot(0.4)]);
        let list = vec![layer("jul_10", &a), layer("all_all", &Arc::default())];
        // The same lists; empty layers are equal even as two different `Arc`s.
        assert!(same_layers(
            &list,
            &[layer("jul_10", &a), layer("all_all", &Arc::default())]
        ));
        // A new fetch gives a new list of points (a new `Arc`), even with equal content.
        assert!(!same_layers(
            &list,
            &[
                layer("jul_10", &same_content),
                layer("all_all", &Arc::default())
            ]
        ));
        // Points arrived in a layer that was empty.
        assert!(!same_layers(
            &list,
            &[layer("jul_10", &a), layer("all_all", &a)]
        ));
        // Another layer chosen (time of day changed).
        assert!(!same_layers(
            &list,
            &[layer("jul_04", &a), layer("all_all", &Arc::default())]
        ));
        assert!(!same_layers(&list, &list[..1]));
    }

    #[test]
    fn the_view_shows_the_flight_layer_or_else_the_chosen_one() {
        assert_eq!(
            shown_layer(Some("all_all"), key("jul_10")),
            Ok(key("all_all"))
        );
        assert_eq!(shown_layer(None, key("jul_10")), Ok(key("jul_10")));
        assert!(shown_layer(Some("../jul_10"), key("jul_10")).is_err());
    }

    #[test]
    fn the_smoke_fetch_never_reaches_the_network() {
        assert!(!smoke_fetch().reaches_network());
    }

    #[test]
    fn the_smoke_fetch_answers_its_points_around_the_middle_of_the_rectangle() {
        let bounds = Bounds::around(47.664, 11.527, AROUND_HALF_SIDE_M);
        let body = smoke_fetch()
            .get(&hotspots_url(key("jul_10"), &bounds))
            .expect("an answer");
        let points = parse_hotspots(&body).expect("parsable points");
        assert_eq!(points.len(), SMOKE_POINTS.len());
        for (point, wanted) in points.iter().zip(&SMOKE_POINTS) {
            // The URL has five decimals (about 1 m), so the middle is known to about 1 m.
            let (lat, lon) = geo::offset_position(47.664, 11.527, wanted.north_m, wanted.east_m);
            assert!(geo::distance_m(lat, lon, point.latitude_deg, point.longitude_deg) < 2.0);
            assert_eq!(point.probability, wanted.probability);
            assert_eq!(smoke_point_name(point.probability), Some(wanted.name));
        }
        // Another rectangle, other places: the points move with its middle.
        let body = smoke_fetch()
            .get(&hotspots_url(
                key("jul_10"),
                &Bounds::around(46.0, 8.0, 5000.0),
            ))
            .expect("an answer");
        let moved = parse_hotspots(&body).expect("parsable points");
        assert!((moved[0].latitude_deg - 46.0).abs() < 0.02);
        assert!((moved[0].longitude_deg - 8.0).abs() < 0.03);
    }

    #[test]
    fn the_smoke_fetch_refuses_a_url_without_a_rectangle() {
        assert!(matches!(
            smoke_fetch().get("https://thermal.kk7.ch/api/hotspots/geojson/jul_10/x?limit=250"),
            Err(FetchError::Other(_))
        ));
        assert!(matches!(
            smoke_fetch().get("https://thermal.kk7.ch/api/hotspots/geojson/jul_10/1,0,0,1"),
            Err(FetchError::Other(_))
        ));
        assert_eq!(smoke_point_name(0.42), None);
    }
}
