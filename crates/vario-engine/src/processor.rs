//! The engine's logic without any threading: feed it samples, ask it for the status.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use flight_core::airspace::Airspace;
use flight_core::airspace_warning::{Altitudes, Fix, Level, Warner, Warning, WarningSettings};
use flight_core::flight_phase::{FlightPhaseDetector, HISTORY_S, Phase, PhaseEvent, PhaseSample};
use flight_core::flightlog;
use flight_core::geo;
use flight_core::glide::{self, Glide, GlideEstimator, GlideSample};
use flight_core::hotspots::{
    DEFAULT_AIRSPEED_MPS, DEFAULT_SINK_MPS, GlideModel, Hotspot, Performance, Position,
};
use flight_core::igc::FlightMeta;
use flight_core::landing::{LandingPoint, LandingQuery};
use flight_core::sensor::{GpsFix, SensorEvent};
use flight_core::settings::VarioSettings;
use flight_core::terrain::{NoTerrain, Terrain};
use flight_core::thermal::{Advice, CircleView, Drift, ThermalAssistant, ThermalSample};
use flight_core::thermal_memory::{RememberedThermal, ThermalMemory};
use flight_core::time::Timestamp;
use flight_core::track::TrackRecorder;
use flight_core::vario::VarioFilter;
use flight_core::wind::{WindEstimator, WindSample};
use serde::Serialize;
use vario_audio::alert::Alert;
use vario_audio::voice::ToneControl;

use crate::HotspotLayer;
use crate::flights;

/// Number of summary lines kept for display.
const MAX_SUMMARIES: usize = 400;
/// Without a new GPS fix for this long, airspace warnings end: they would describe a
/// position that is no longer known.
pub const WARNING_GPS_TIMEOUT_S: f64 = 30.0;
/// Shortest time between two track points. Slightly below one second so that a GPS
/// delivering at 1 Hz with a little jitter does not lose every other point.
const TRACK_INTERVAL_S: f64 = 0.9;
/// How long pressure samples and fixes are kept for a flight whose takeoff is detected
/// later than it happened: the takeoff is dated back at most [`HISTORY_S`], the landing
/// at most a minute.
const BUFFER_S: f64 = HISTORY_S + 30.0;
/// Distance (metres) to the last thermal from which "back to the thermal" shows. Closer,
/// the glider is still at the thermal, and the direction would only jump around.
const MIN_BACK_DISTANCE_M: f64 = 50.0;
/// Shortest time (s) between two choices of the next thermal point: each one checks the
/// ground along glide paths, which must not run at the pace of the vario. "At most once
/// per second" is a cost limit; like [`TRACK_INTERVAL_S`] it is slightly below one second
/// so that a GPS delivering at 1 Hz with a little jitter does not lose every other choice.
const HOTSPOT_INTERVAL_S: f64 = 0.9;
/// In the air, the first layer with a thermal point this close (m) to the takeoff is the
/// layer of the flight (looked for at every fix until one has such a point): as far as a
/// choice ever reaches ([`hotspots::MAX_DISTANCE_M`]).
///
/// [`hotspots::MAX_DISTANCE_M`]: flight_core::hotspots::MAX_DISTANCE_M
pub const LAYER_RADIUS_M: f64 = 15_000.0;
/// How long (s) a measured glide performance is used: after 30 minutes the air (and the
/// pilot's speed bar) may have changed.
const PERFORMANCE_VALID_S: f64 = 1800.0;
/// Least sink (m/s) of a glide whose performance is remembered; less is a glide in rising
/// air, which would promise far too much reach. (A remembered sink below the school
/// glider's is still not used as it is, see `glide_model_from`; this keeps its airspeed.)
const MIN_PERFORMANCE_SINK_MPS: f64 = 0.5;
/// Airspeeds (m/s) of a glide whose performance is remembered: 18 to 72 km/h covers every
/// paraglider from minimum sink to full speed bar; outside, the wind estimate is off.
const PERFORMANCE_AIRSPEED_MPS: std::ops::RangeInclusive<f64> = 5.0..=20.0;
/// A delivered thermal point is shown at most this long (s of fix time) after the fix of
/// the choice it answers. The choosing thread answers about every second; a thread that
/// died or hangs must not leave its last point standing while the glider flies on.
const HOTSPOT_RESULT_MAX_AGE_S: f64 = 5.0;
/// From this speed over ground (m/s, about 7 km/h) a fix shows that Sky is moving.
const GROUND_STILL_SPEED_MPS: f64 = 2.0;
/// How long (s) no fix may have shown that speed before Sky counts as standing still.
const GROUND_STILL_S: f64 = 10.0;
/// From this climb or sink of the vario (m/s) Sky counts as moving, too. A paraglider
/// sinks about 1 m/s; a phone lying in a house shows about 0. This keeps the thermal
/// points from being fetched in a flight whose takeoff is not detected yet because no fix
/// has arrived (the takeoff detection runs on fixes only).
const GROUND_STILL_CLIMB_MPS: f64 = 0.7;

/// State of the flight recording.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecordingInfo {
    /// Name of the IGC file; `None` until the first fix has been saved.
    pub file_name: Option<String>,
    /// Number of fixes recorded so far (one per second).
    pub fix_count: usize,
    /// Why the last attempt to save failed, if it did.
    pub error: Option<String>,
}

/// One point of the flown track, for drawing it on the map.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrackPoint {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
}

/// The wind estimated from circling, for the user interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindInfo {
    /// Direction the wind blows from, degrees true.
    pub from_deg: f64,
    pub speed_mps: f64,
    /// Confidence, 1 to 3.
    pub stars: u8,
}

/// Where the current glide meets the terrain, for the user interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LandingInfo {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub distance_m: f64,
}

impl From<LandingPoint> for LandingInfo {
    fn from(point: LandingPoint) -> Self {
        LandingInfo {
            latitude_deg: point.latitude_deg,
            longitude_deg: point.longitude_deg,
            distance_m: point.distance_m,
        }
    }
}

/// One dot of the circle picture: where a climb rate was measured, in metres from the
/// circle's centre.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DotInfo {
    pub east_m: f64,
    pub north_m: f64,
    pub climb_rate_mps: f64,
}

/// The picture of the last circle, for the user interface. Metres are relative to the
/// circle's centre, in the frame of the air (see [`flight_core::thermal`]).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CircleViewInfo {
    /// `false` while the picture is held after circling ended.
    pub circling: bool,
    /// Direction of flight through the air, degrees: "up" in the picture.
    pub heading_deg: f64,
    pub radius_m: f64,
    pub dots: Vec<DotInfo>,
    pub own_east_m: f64,
    pub own_north_m: f64,
    /// "none", "centred" or "shift".
    pub advice: &'static str,
    /// The shift, for "shift" only.
    pub shift_east_m: Option<f64>,
    pub shift_north_m: Option<f64>,
    pub mean_climb_mps: Option<f64>,
}

impl From<CircleView> for CircleViewInfo {
    fn from(view: CircleView) -> Self {
        let (advice, shift) = match view.advice {
            Advice::None => ("none", None),
            Advice::Centred => ("centred", None),
            Advice::Shift { east_m, north_m } => ("shift", Some((east_m, north_m))),
        };
        CircleViewInfo {
            circling: view.circling,
            heading_deg: view.heading_deg,
            radius_m: view.radius_m,
            dots: view
                .dots
                .iter()
                .map(|dot| DotInfo {
                    east_m: dot.east_m,
                    north_m: dot.north_m,
                    climb_rate_mps: dot.climb_rate_mps,
                })
                .collect(),
            own_east_m: view.own_east_m,
            own_north_m: view.own_north_m,
            advice,
            shift_east_m: shift.map(|(east_m, _)| east_m),
            shift_north_m: shift.map(|(_, north_m)| north_m),
            mean_climb_mps: view.mean_climb_mps,
        }
    }
}

/// A thermal of this flight, for the map.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThermalPointInfo {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub mean_climb_mps: f64,
    /// Seconds since its last counted circle.
    pub age_s: f64,
}

impl From<RememberedThermal> for ThermalPointInfo {
    fn from(thermal: RememberedThermal) -> Self {
        ThermalPointInfo {
            latitude_deg: thermal.latitude_deg,
            longitude_deg: thermal.longitude_deg,
            mean_climb_mps: thermal.mean_climb_mps,
            age_s: thermal.age_s,
        }
    }
}

/// "Back to the thermal": the thermal circled last.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BackInfo {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    /// Distance from the last fix.
    pub distance_m: f64,
    pub mean_climb_mps: f64,
}

/// The next thermal point in reach.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NextInfo {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    /// Distance from the last fix.
    pub distance_m: f64,
}

/// What the thermal assistant shows.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThermalInfo {
    /// The circle picture while circling and for the hold time after it.
    pub view: Option<CircleViewInfo>,
    pub back: Option<BackInfo>,
    /// The thermals of this flight, newest first.
    pub thermals: Vec<ThermalPointInfo>,
    /// The nearest thermal point in reach, while gliding with the thermal points on.
    pub next: Option<NextInfo>,
    /// Key of the layer the points of this flight come from; None on the ground.
    pub hotspot_layer: Option<String>,
}

/// One choice of the next thermal point, for the thread that makes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotspotQuery {
    /// Time of the fix (s).
    pub now_s: f64,
    /// Where the glider is (GPS altitude); `None` with a 2D fix: then the choice only
    /// notes that it could not run.
    pub position: Option<Position>,
    /// `None` while circling or without anything to compute the reach with.
    pub model: Option<GlideModel>,
    /// Height (m) above the ground the glider must arrive with at least.
    pub reserve_m: f64,
}

/// A point the choosing thread delivered, with the fix time (s) of the query it answers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotspotResult {
    pub point: Hotspot,
    pub fix_time_s: f64,
}

/// Work for the thread that chooses the next thermal point, in the order it arises. The
/// thread must get it in this order: a note belongs between the choices around it.
#[derive(Debug, Clone, PartialEq)]
pub enum HotspotJob {
    /// Forget everything (takeoff, landing, switched off); no points until the next
    /// [`HotspotJob::Points`].
    Reset,
    /// The points of this flight's layer. `Arc` shares the list without copying it.
    Points(Arc<Vec<Hotspot>>),
    /// A thermal of this flight was noted where the glider circled.
    OwnThermal {
        latitude_deg: f64,
        longitude_deg: f64,
    },
    /// The glider circles here now.
    Circling {
        now_s: f64,
        latitude_deg: f64,
        longitude_deg: f64,
    },
    Choose(HotspotQuery),
}

/// The layer of thermal points of the current flight.
#[derive(Debug, Clone)]
enum FlightLayer {
    /// Not chosen yet: at every fix in the air with the thermal points on, the first layer
    /// with a point near the takeoff is taken. Stays open while no layer has one, so that
    /// points handed over later in the flight are still used.
    Open,
    /// Chosen; kept for the rest of the flight.
    Fixed(HotspotLayer),
}

/// A snapshot of the engine state for the user interface.
///
/// `Serialize` lets the UI layer turn this into JSON; `rename_all` makes the field names
/// follow the JavaScript convention (`climbRateMps`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub running: bool,
    /// Seconds since the engine was started.
    pub uptime_s: f64,
    pub altitude_m: Option<f64>,
    pub climb_rate_mps: Option<f64>,
    /// Estimated accelerometer bias, for diagnostics.
    pub accel_bias_mps2: Option<f64>,
    /// `true` while a test climb rate overrides the sensors for the tone.
    pub test_tone: bool,
    /// The flight recording, if recording is on: the flight in the air, otherwise the
    /// session waiting for a takeoff (without a file name, its file is hidden).
    pub recording: Option<RecordingInfo>,
    /// Where the pilot is: waiting for a takeoff, in the air, or landed.
    pub flight: FlightInfo,
    pub fix: Option<FixInfo>,
    pub accel: SensorStats,
    pub pressure: SensorStats,
    pub gps: SensorStats,
    /// One line per summary interval, oldest first.
    pub summaries: Vec<String>,
    /// Path of the raw sensor log, if one is being written.
    pub log_file: Option<String>,
    /// Airspaces that warn right now, alarms first, then nearest first.
    pub airspace_warnings: Vec<AirspaceWarning>,
    /// Glide ratio over ground (distance per height lost); `None` unless flying
    /// straight, sinking, and high enough above the ground.
    pub glide_ratio: Option<f64>,
    /// Wind from the last circling; `None` until there is a usable estimate.
    pub wind: Option<WindInfo>,
    /// Filled by the engine loop (it needs the terrain search), never by the processor.
    pub landing: Option<LandingInfo>,
    /// The thermal assistant; `None` while it is switched off or not in the air.
    pub thermal: Option<ThermalInfo>,
    /// Phase ready or landed, and for the last 10 s no fix with 2 m/s or more over ground
    /// and no climb or sink of 0.7 m/s or more (also without any fix).
    pub ground_still: bool,
}

/// Phase of the flight, as the user interface receives it (`"ready"` ...).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FlightPhase {
    #[default]
    Ready,
    Airborne,
    Landed,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FlightInfo {
    pub phase: FlightPhase,
    /// Seconds since the takeoff while airborne; length of the last flight when landed.
    pub flight_s: Option<f64>,
}

/// One airspace warning, for the user interface.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AirspaceWarning {
    /// Index into the airspaces given to the engine; used to silence the warning.
    pub index: usize,
    pub name: String,
    /// Class from the file (`D`, `CTR`, `R`, …).
    pub class: String,
    /// [`flight_core::airspace::Category::name`].
    pub category: &'static str,
    /// `near` or `alarm`.
    pub level: &'static str,
    /// Horizontal distance to the border in metres, negative inside.
    pub horizontal_m: f64,
    /// Vertical distance in metres, 0 between the limits.
    pub vertical_m: f64,
    /// `below`, `above` or `between` the limits.
    pub vertical_side: &'static str,
    /// Limits as written in the file, e.g. `GND`, `FL95`, `4500 ft`.
    pub lower: String,
    pub upper: String,
    /// Seconds until flying in on the current course; 0 inside.
    pub entry_in_s: Option<f64>,
    pub acknowledged: bool,
}

impl AirspaceWarning {
    fn new(warning: &Warning, airspace: &Airspace) -> Self {
        let vertical = warning.vertical;
        let vertical_side = if vertical.to_lower_m > 0.0 {
            "below"
        } else if vertical.to_upper_m > 0.0 {
            "above"
        } else {
            "between"
        };
        AirspaceWarning {
            index: warning.index,
            name: airspace.name.clone(),
            class: airspace.class.clone(),
            category: airspace.category().name(),
            level: match warning.level {
                Level::Near => "near",
                Level::Alarm => "alarm",
            },
            horizontal_m: warning.horizontal_m,
            vertical_m: vertical.distance_m(),
            vertical_side,
            lower: airspace.lower.label(),
            upper: airspace.upper.label(),
            entry_in_s: warning.entry_in_s,
            acknowledged: warning.acknowledged,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixInfo {
    pub latitude_deg: f64,
    pub longitude_deg: f64,
    pub altitude_m: f64,
    pub fix_3d: bool,
    pub ground_speed_mps: Option<f64>,
    pub course_deg: Option<f64>,
    /// UTC time of the fix as `HH:MM:SS`.
    pub utc: String,
}

/// How regularly one sensor delivers.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SensorStats {
    /// Samples received since start.
    pub total: u64,
    /// Average rate during the last completed summary interval.
    pub rate_hz: f64,
    /// Longest pause between two samples during the last completed summary interval.
    pub max_gap_s: f64,
    /// Longest pause between two samples since start.
    pub longest_gap_s: f64,
    /// Seconds since the last sample arrived; `None` if none arrived yet.
    pub age_s: Option<f64>,
}

/// Bookkeeping behind [`SensorStats`].
#[derive(Debug, Default)]
struct Tracker {
    total: u64,
    last_time: Option<Timestamp>,
    last_arrival: Option<Instant>,
    longest_gap_s: f64,
    // Current, still running interval.
    interval_count: u32,
    interval_max_gap_s: f64,
    // Last completed interval.
    rate_hz: f64,
    max_gap_s: f64,
}

impl Tracker {
    fn record(&mut self, time: Timestamp) {
        if let Some(last) = self.last_time {
            let gap = time.seconds_since(last);
            self.interval_max_gap_s = self.interval_max_gap_s.max(gap);
            self.longest_gap_s = self.longest_gap_s.max(gap);
        }
        self.total += 1;
        self.interval_count += 1;
        self.last_time = Some(time);
        self.last_arrival = Some(Instant::now());
    }

    fn close_interval(&mut self, interval_s: f64) {
        self.rate_hz = if interval_s > 0.0 {
            f64::from(self.interval_count) / interval_s
        } else {
            0.0
        };
        self.max_gap_s = self.interval_max_gap_s;
        self.interval_count = 0;
        self.interval_max_gap_s = 0.0;
    }

    fn stats(&self) -> SensorStats {
        SensorStats {
            total: self.total,
            rate_hz: self.rate_hz,
            max_gap_s: self.max_gap_s,
            longest_gap_s: self.longest_gap_s,
            age_s: self.last_arrival.map(|at| at.elapsed().as_secs_f64()),
        }
    }
}

struct Logs {
    raw: BufWriter<File>,
    summary: BufWriter<File>,
    raw_path: String,
}

/// Records a flight (or the whole session) and keeps its IGC file up to date.
struct Recording {
    recorder: TrackRecorder,
    dir: PathBuf,
    /// The hidden file of the whole session rather than a flight.
    session: bool,
    /// Chosen when the first fix is saved, because the name contains the start time.
    path: Option<PathBuf>,
    /// Revision of the track that was last written.
    saved_revision: u64,
    error: Option<String>,
}

impl Recording {
    fn new(dir: &Path, session: bool) -> Self {
        Recording {
            recorder: TrackRecorder::new(FlightMeta::default()),
            dir: dir.to_owned(),
            session,
            path: None,
            saved_revision: 0,
            error: None,
        }
    }

    /// Writes the track to its file if it changed since the last save. The file on
    /// disk is always a complete, valid IGC file, at most one save interval behind
    /// (see [`flights::write_file`]).
    fn save(&mut self) -> io::Result<()> {
        let revision = self.recorder.revision();
        if revision == self.saved_revision {
            return Ok(());
        }
        let (Some(start), Some(file)) = (self.recorder.start(), self.recorder.to_igc()) else {
            return Ok(());
        };
        let path = match &self.path {
            Some(path) => path.clone(),
            None => {
                let name = if self.session {
                    flights::session_file_name(start)
                } else {
                    flightlog::file_name(start)
                };
                let path = flights::unused_path(&self.dir, &name);
                self.path = Some(path.clone());
                path
            }
        };
        flights::write_file(&path, &file)?;
        self.saved_revision = revision;
        Ok(())
    }

    /// Saved completely and without error.
    fn is_saved(&self) -> bool {
        self.error.is_none() && self.saved_revision == self.recorder.revision()
    }

    fn info(&self) -> RecordingInfo {
        RecordingInfo {
            file_name: self
                .path
                .as_ref()
                .filter(|_| !self.session)
                .and_then(|path| path.file_name())
                .map(|name| name.to_string_lossy().into_owned()),
            fix_count: self.recorder.fixes().len(),
            error: self.error.clone(),
        }
    }
}

/// Saves the recording and remembers the outcome. Returns a line for the log when a new
/// problem appears: reported once, not every few seconds; saving is retried anyway,
/// because the track is still in memory and the next attempt may succeed.
fn save_reporting(recording: &mut Recording) -> Option<String> {
    let error = recording.save().err().map(|error| error.to_string());
    let line = (error.is_some() && error != recording.error).then(|| {
        format!(
            "saving the flight failed: {}",
            error.as_deref().unwrap_or("")
        )
    });
    recording.error = error;
    line
}

pub struct Processor {
    control: ToneControl,
    filter: VarioFilter,
    test_climb_mps: Option<f64>,
    last_fix: Option<GpsFix>,
    /// Track points not yet handed out by [`Processor::take_track_points`].
    new_track_points: Vec<TrackPoint>,
    last_track_time: Option<Timestamp>,
    accel: Tracker,
    pressure: Tracker,
    gps: Tracker,
    summaries: VecDeque<String>,
    logs: Option<Logs>,
    /// Folder of the flights; `None` records nothing.
    flights_dir: Option<PathBuf>,
    /// The whole session in a hidden file, so that nothing is lost if no takeoff is
    /// detected (see [`Processor::finish_session`] and [`flights::recover_sessions`]).
    session: Option<Recording>,
    /// The flight in the air, from its takeoff on.
    flight: Option<Recording>,
    /// Flights that ended but are not saved yet; retried at every save.
    unsaved: Vec<Recording>,
    flights_recorded: usize,
    phase: FlightPhaseDetector,
    /// Pressure samples and fixes of the last [`BUFFER_S`], in the order they arrived:
    /// a flight starts with those from its (dated back) takeoff on.
    buffer: VecDeque<SensorEvent>,
    warner: Warner,
    /// Ground elevation for airspace limits and the glide. `Arc<dyn Terrain>` is a shared
    /// pointer to any type that implements the trait (decided at run time); `Arc` lets
    /// the engine loop's worker hold the same terrain.
    terrain: Arc<dyn Terrain>,
    glide: GlideEstimator,
    wind: WindEstimator,
    /// Silence the vario and the warning sound outside a flight ("Ton erst ab Start").
    tone_after_takeoff: bool,
    /// Age of the last fix in seconds, `None` before the first one. Hides the glide ratio
    /// once it is older than [`glide::MAX_GAP_S`].
    fix_age_s: Option<f64>,
    /// Time of the last fix, the "now" for the wind estimate.
    last_fix_time_s: Option<f64>,
    /// Landing query for the last fix, handed out once by `take_landing_query`.
    landing_query: Option<LandingQuery>,
    warnings: Vec<Warning>,
    /// Warning sound that overrides the real warnings, for testing the sound.
    test_alert: Option<Alert>,
    /// Circle picture and advice; fed once per fix while in the air.
    thermal: ThermalAssistant,
    /// Time of the last fix fed to the thermal assistant (a 3D fix in the air); `None`
    /// before the first one of a flight. Its age decides what the picture still shows
    /// while the GPS is lost or only 2D.
    thermal_fix_s: Option<f64>,
    /// The thermals of the current flight.
    thermal_memory: ThermalMemory,
    /// The thermal assistant is switched on.
    assistant_enabled: bool,
    /// Minutes "back to the thermal" is shown after the last circle; 0 turns it off.
    thermal_return_min: f64,
    /// The setting "Thermikpunkte".
    hotspots_enabled: bool,
    /// Height (m) above the ground a thermal point must be reached with.
    hotspot_reserve_m: f64,
    /// The layers to use, best first; taken over at a takeoff (see [`FlightLayer`]).
    hotspot_layers: Vec<HotspotLayer>,
    flight_layer: FlightLayer,
    /// Where the flight in the air took off; the layer is chosen around it.
    layer_anchor: Option<(f64, f64)>,
    /// Where the glider circled in a thermal of this flight (latitude, longitude of each
    /// counted circle), for the whole flight: the choosing thread gets them again when the
    /// thermal points are switched on later in the flight (it forgets them when they are
    /// switched off). Forgotten with the thermals (takeoff, landing, assistant off).
    own_thermal_places: Vec<(f64, f64)>,
    /// Glide performance measured in this flight, and the fix time it was measured at.
    performance: Option<(Performance, f64)>,
    /// Fix time of the last choice handed out.
    last_hotspot_query_s: Option<f64>,
    /// Work for the choosing thread not yet handed out by `take_hotspot_jobs`.
    hotspot_jobs: Vec<HotspotJob>,
    /// The point the choosing thread delivered last, if it may be shown.
    next_hotspot: Option<HotspotResult>,
    /// Time of the newest sample of any sensor: the clock of [`Self::ground_still`], which
    /// keeps running in a house where hardly a fix arrives.
    sensor_time_s: Option<f64>,
    /// Since when nothing has shown that Sky is moving: the time of the first sample, of
    /// the last fix with at least [`GROUND_STILL_SPEED_MPS`], or of the last sample with a
    /// climb or sink of at least [`GROUND_STILL_CLIMB_MPS`].
    still_since_s: Option<f64>,
}

impl Processor {
    pub fn new(control: ToneControl, settings: &VarioSettings) -> Self {
        control.set_settings(settings);
        let mut filter = VarioFilter::default();
        filter.set_damping(settings.damping_s);
        let mut thermal = ThermalAssistant::new(settings.circle_view_hold_s);
        thermal.set_climb_lag(climb_lag_s(settings.damping_s));
        Processor {
            control,
            filter,
            test_climb_mps: None,
            last_fix: None,
            new_track_points: Vec::new(),
            last_track_time: None,
            accel: Tracker::default(),
            pressure: Tracker::default(),
            gps: Tracker::default(),
            summaries: VecDeque::new(),
            logs: None,
            flights_dir: None,
            session: None,
            flight: None,
            unsaved: Vec::new(),
            flights_recorded: 0,
            phase: FlightPhaseDetector::new(settings.takeoff_speed_mps),
            buffer: VecDeque::new(),
            warner: Warner::new(Arc::new(Vec::new()), WarningSettings::default()),
            terrain: Arc::new(NoTerrain),
            glide: GlideEstimator::new(settings.glide_window_s),
            wind: WindEstimator::new(),
            tone_after_takeoff: settings.tone_after_takeoff,
            fix_age_s: None,
            last_fix_time_s: None,
            landing_query: None,
            warnings: Vec::new(),
            test_alert: None,
            thermal,
            thermal_fix_s: None,
            thermal_memory: ThermalMemory::new(),
            assistant_enabled: settings.assistant_enabled,
            thermal_return_min: settings.thermal_return_min,
            hotspots_enabled: settings.hotspots_enabled,
            hotspot_reserve_m: settings.hotspot_reserve_m,
            hotspot_layers: Vec::new(),
            flight_layer: FlightLayer::Open,
            layer_anchor: None,
            own_thermal_places: Vec::new(),
            performance: None,
            last_hotspot_query_s: None,
            hotspot_jobs: Vec::new(),
            next_hotspot: None,
            sensor_time_s: None,
            still_since_s: None,
        }
    }

    /// Plays this warning sound regardless of the airspaces; `None` returns to normal.
    pub fn set_test_alert(&mut self, alert: Option<Alert>) {
        if alert != self.test_alert {
            self.test_alert = alert;
            self.update_alert();
        }
    }

    /// Tells the processor how old the last GPS fix is (`None` if there was none), so that
    /// what depends on the position ends when the GPS is lost: the glide ratio and landing
    /// query after [`glide::MAX_GAP_S`], the airspace warnings after
    /// [`WARNING_GPS_TIMEOUT_S`]. Called with the sensor time of the other samples while
    /// they keep coming, and with the engine's own clock while nothing arrives at all.
    pub fn note_gps_age(&mut self, gps_age_s: Option<f64>) {
        self.fix_age_s = gps_age_s;
        if gps_age_s.is_none_or(|age| age > glide::MAX_GAP_S) {
            self.landing_query = None;
        }
        self.drop_hidden_hotspot();
        let stale = gps_age_s.is_none_or(|age| age > WARNING_GPS_TIMEOUT_S);
        if stale && !self.warnings.is_empty() {
            self.warnings.clear();
            self.update_alert();
            self.push_summary(format!(
                "airspace warnings ended: no GPS for {WARNING_GPS_TIMEOUT_S:.0} s"
            ));
        }
    }

    /// Age of the last GPS fix in seconds of the engine's own clock, if the engine runs
    /// at all; used by the engine thread when no samples arrive.
    pub fn gps_age_s(&self) -> Option<f64> {
        self.gps.stats().age_s
    }

    /// Replaces the airspaces to warn about. Current warnings end; the next GPS fix
    /// brings up the new ones.
    pub fn set_airspaces(&mut self, airspaces: Arc<Vec<Airspace>>) {
        let settings = self.warner.settings().clone();
        self.warner = Warner::new(airspaces, settings);
        self.warnings.clear();
        self.update_alert();
    }

    /// Sets where the ground elevation comes from.
    pub fn set_terrain(&mut self, terrain: Arc<dyn Terrain>) {
        self.terrain = terrain;
    }

    pub fn set_warning_settings(&mut self, settings: WarningSettings) {
        self.control.set_alert_volume(settings.volume);
        if !settings.enabled {
            self.warnings.clear();
        }
        self.warner.set_settings(settings);
        self.update_alert();
    }

    /// Silences a near warning until it ends (see [`Warner::acknowledge`]).
    pub fn acknowledge_warning(&mut self, index: usize) -> bool {
        let silenced = self.warner.acknowledge(index);
        if silenced {
            for warning in &mut self.warnings {
                if warning.index == index {
                    warning.acknowledged = true;
                }
            }
            self.update_alert();
        }
        silenced
    }

    fn check_airspaces(&mut self, fix: &GpsFix) {
        let reading = self.filter.reading();
        let warning_fix = Fix {
            time_s: fix.time.as_secs(),
            latitude_deg: fix.latitude_deg,
            longitude_deg: fix.longitude_deg,
            altitudes: Altitudes {
                msl_m: fix.fix_3d.then_some(fix.altitude_m),
                pressure_m: reading.map(|r| r.altitude_m),
                ground_m: self
                    .terrain
                    .elevation_m(fix.latitude_deg, fix.longitude_deg),
            },
            ground_speed_mps: fix.ground_speed_mps,
            course_deg: fix.course_deg,
            climb_mps: reading.map(|r| r.climb_rate_mps),
        };
        self.warnings = self.warner.update(&warning_fix);
        self.update_alert();
    }

    /// Plays the most urgent warning that is not silenced, or the test sound.
    fn update_alert(&self) {
        if let Some(alert) = self.test_alert {
            self.control.set_alert(alert);
            return;
        }
        // Banner and map still show the warnings; only the sound waits for the takeoff.
        if self.quiet_outside_flight() {
            self.control.set_alert(Alert::None);
            return;
        }
        let level = self
            .warnings
            .iter()
            .filter(|warning| !warning.acknowledged)
            .map(|warning| warning.level)
            .max();
        self.control.set_alert(match level {
            None => Alert::None,
            Some(Level::Near) => Alert::Near,
            Some(Level::Alarm) => Alert::Alarm,
        });
    }

    /// Starts writing `sensors-<name>.csv` (every sample) and `summary-<name>.txt` (one
    /// line per summary interval) into `dir`.
    pub fn open_logs(&mut self, dir: &Path, name: &str) -> io::Result<()> {
        std::fs::create_dir_all(dir)?;
        let raw_path = dir.join(format!("sensors-{name}.csv"));
        let mut raw = BufWriter::new(File::create(&raw_path)?);
        writeln!(
            raw,
            "# a,time_s,vertical_mps2 | p,time_s,pressure_pa | \
             g,time_s,utc,lat_deg,lon_deg,alt_m,speed_mps,course_deg,fix_3d"
        )?;
        let summary = BufWriter::new(File::create(dir.join(format!("summary-{name}.txt")))?);
        self.logs = Some(Logs {
            raw,
            summary,
            raw_path: raw_path.to_string_lossy().into_owned(),
        });
        Ok(())
    }

    /// Turns on flight recording into `dir`: each flight from its detected takeoff to
    /// its landing as an IGC file named after its first fix, and the whole session in a
    /// hidden file. Nothing is written before the first fix.
    pub fn record_flights(&mut self, dir: &Path) {
        self.flights_dir = Some(dir.to_owned());
        self.session = Some(Recording::new(dir, true));
    }

    /// Brings the files of the session and the flights up to date. Called regularly.
    pub fn save_flight(&mut self) {
        let lines: Vec<String> = self
            .session
            .iter_mut()
            .chain(self.flight.iter_mut())
            .chain(self.unsaved.iter_mut())
            .filter_map(save_reporting)
            .collect();
        // Finished flights are kept only until they are on disk.
        self.unsaved.retain(|flight| !flight.is_saved());
        for line in lines {
            self.push_summary(line);
        }
    }

    /// Ends the session ("Stopp"): a flight still in the air ends here, everything is
    /// saved. Then the session file goes if the session had its flights saved or did not
    /// move; a session that moved without any takeoff is kept as a flight marked
    /// [`flights::NO_TAKEOFF_MARK`]. If a flight could not be saved, the session file
    /// stays, and the next start deals with it ([`flights::recover_sessions`]).
    pub fn finish_session(&mut self) {
        if let Some(flight) = self.flight.take() {
            self.unsaved.push(flight);
        }
        self.save_flight();
        let Some(session) = self.session.take() else {
            return;
        };
        // No path: nothing was written, there was not a single fix.
        let Some(path) = session.path.clone() else {
            return;
        };
        if !self.unsaved.is_empty() {
            self.push_summary("session file kept: a flight could not be saved".to_owned());
            return;
        }
        let result = match session.recorder.to_igc() {
            Some(file) if self.flights_recorded == 0 && flights::moved(&file) => {
                flights::keep_session(&session.dir, &path, file)
                    .map(|name| format!("session without takeoff saved as {name}"))
            }
            _ => flights::remove_if_present(&path).map(|()| "session file removed".to_owned()),
        };
        let line = result.unwrap_or_else(|error| format!("session file: {error}"));
        self.push_summary(line);
    }

    /// Adds a line to the log shown in the app.
    pub fn note(&mut self, line: String) {
        self.push_summary(line);
    }

    /// Applies changed settings: thresholds and volume to the tone, damping to the
    /// filter (and its delay to the thermal assistant). Takes effect immediately, without
    /// restarting anything.
    pub fn set_settings(&mut self, settings: &VarioSettings) {
        self.control.set_settings(settings);
        self.filter.set_damping(settings.damping_s);
        self.glide.set_window(settings.glide_window_s);
        self.phase.set_takeoff_speed(settings.takeoff_speed_mps);
        self.tone_after_takeoff = settings.tone_after_takeoff;
        self.thermal.set_view_hold(settings.circle_view_hold_s);
        self.thermal.set_climb_lag(climb_lag_s(settings.damping_s));
        self.assistant_enabled = settings.assistant_enabled;
        self.thermal_return_min = settings.thermal_return_min;
        self.hotspots_enabled = settings.hotspots_enabled;
        self.hotspot_reserve_m = settings.hotspot_reserve_m;
        // Switched off, it forgets everything: switched on again it starts from nothing.
        if !settings.assistant_enabled {
            self.reset_thermals();
        }
        // The thermal points as well, also when only they are switched off; switched on
        // again in the air, they choose a layer at the next fix.
        if !settings.assistant_enabled || !settings.hotspots_enabled {
            self.reset_hotspots();
        }
        self.update_tone();
        self.update_alert();
    }

    /// Forgets the circle picture and the thermals (takeoff, landing, switched off).
    fn reset_thermals(&mut self) {
        self.thermal.reset();
        self.thermal_fix_s = None;
        self.thermal_memory.reset();
        self.own_thermal_places.clear();
    }

    /// Forgets everything about the thermal points of a flight (takeoff, landing,
    /// switched off), here and, through the reset job, in the choosing thread. Work not
    /// handed out yet belongs to what is forgotten.
    fn reset_hotspots(&mut self) {
        self.hotspot_jobs.clear();
        self.hotspot_jobs.push(HotspotJob::Reset);
        self.flight_layer = FlightLayer::Open;
        self.performance = None;
        self.last_hotspot_query_s = None;
        self.next_hotspot = None;
    }

    /// See [`crate::Engine::set_test_climb`].
    pub fn set_test_climb(&mut self, climb_rate_mps: Option<f64>) {
        self.test_climb_mps = climb_rate_mps;
        self.update_tone();
    }

    pub fn handle(&mut self, event: &SensorEvent) {
        let time_s = event.time().as_secs();
        // `is_none_or`: true without a value yet, else what the closure says.
        if self.sensor_time_s.is_none_or(|newest_s| time_s > newest_s) {
            self.sensor_time_s = Some(time_s);
        }
        self.still_since_s.get_or_insert(time_s);
        match event {
            SensorEvent::Accel(sample) => self.accel.record(sample.time),
            SensorEvent::Pressure(sample) => self.pressure.record(sample.time),
            SensorEvent::Gps(fix) => {
                self.gps.record(fix.time);
                self.last_fix = Some(*fix);
                self.add_track_point(fix);
            }
        }
        self.filter.handle(event);
        if self
            .filter
            .reading()
            .is_some_and(|reading| reading.climb_rate_mps.abs() >= GROUND_STILL_CLIMB_MPS)
        {
            self.still_since_s = Some(time_s);
        }
        if !matches!(event, SensorEvent::Accel(_)) {
            self.buffer.push_back(*event);
            let newest = event.time();
            while self
                .buffer
                .front()
                .is_some_and(|oldest| newest.seconds_since(oldest.time()) > BUFFER_S)
            {
                self.buffer.pop_front();
            }
        }
        // `flatten` skips the `None`s: only the recordings that exist get the event.
        for recording in [&mut self.session, &mut self.flight].into_iter().flatten() {
            recording.recorder.handle(event);
        }
        match event {
            SensorEvent::Gps(fix) => {
                self.check_airspaces(fix);
                self.update_glide_and_wind(fix);
                self.update_phase(fix);
                // After the phase: the fix of a takeoff is already the flight's first.
                self.update_thermal(fix);
                self.update_hotspots(fix);
            }
            // The other sensors keep running when the GPS fails: their time tells how
            // old the last fix is.
            _ => {
                let age = self
                    .last_fix
                    .map(|fix| event.time().seconds_since(fix.time));
                self.note_gps_age(age);
            }
        }
        self.update_tone();
        self.drop_hidden_hotspot();

        let written = match &mut self.logs {
            Some(logs) => write_raw(&mut logs.raw, event),
            None => Ok(()),
        };
        self.note_log_result(written);
    }

    /// Feeds the takeoff and landing detection; starts and ends flights.
    fn update_phase(&mut self, fix: &GpsFix) {
        let height_above_terrain_m = if fix.fix_3d {
            self.terrain
                .elevation_m(fix.latitude_deg, fix.longitude_deg)
                .map(|ground_m| fix.altitude_m - ground_m)
        } else {
            None
        };
        let sample = PhaseSample {
            time_s: fix.time.as_secs(),
            latitude_deg: fix.latitude_deg,
            longitude_deg: fix.longitude_deg,
            ground_speed_mps: fix.ground_speed_mps,
            climb_rate_mps: self.filter.reading().map(|reading| reading.climb_rate_mps),
            height_above_terrain_m,
        };
        match self.phase.push(sample) {
            Some(PhaseEvent::Takeoff {
                time_s,
                latitude_deg,
                longitude_deg,
            }) => {
                self.push_summary(format!(
                    "takeoff detected, {:.0} s ago",
                    sample.time_s - time_s
                ));
                self.start_flight(time_s);
                // Every flight starts without the circles and thermals of another, and
                // without its thermal points (ticked off, layer, glide performance).
                self.reset_thermals();
                self.reset_hotspots();
                self.layer_anchor = Some((latitude_deg, longitude_deg));
            }
            Some(PhaseEvent::Landing { time_s }) => {
                self.push_summary(format!(
                    "landing detected, {:.0} s ago",
                    sample.time_s - time_s
                ));
                self.end_flight(time_s);
                self.reset_thermals();
                self.reset_hotspots();
                self.layer_anchor = None;
            }
            None => return,
        }
        self.update_alert();
    }

    /// Opens the flight file with what was buffered since the takeoff at `time_s`.
    fn start_flight(&mut self, time_s: f64) {
        let Some(dir) = &self.flights_dir else {
            return;
        };
        let mut flight = Recording::new(dir, false);
        for event in &self.buffer {
            // Earlier pressure samples help to fill in the altitude of the first fixes.
            let wanted = match event {
                SensorEvent::Gps(fix) => fix.time.as_secs() >= time_s,
                _ => true,
            };
            if wanted {
                flight.recorder.handle(event);
            }
        }
        self.flight = Some(flight);
        self.flights_recorded += 1;
    }

    /// Ends the flight at the landing at `time_s`: the fixes after it are dropped.
    fn end_flight(&mut self, time_s: f64) {
        let Some(mut flight) = self.flight.take() else {
            return;
        };
        let landed = self.buffer.iter().find_map(|event| match event {
            SensorEvent::Gps(fix) if fix.time.as_secs() == time_s => Some(fix.utc),
            _ => None,
        });
        if let Some(utc) = landed {
            flight.recorder.truncate_after(utc);
        }
        self.unsaved.push(flight);
        self.save_flight();
    }

    /// Feeds the glide and wind estimators with a fix and prepares the landing query.
    fn update_glide_and_wind(&mut self, fix: &GpsFix) {
        self.fix_age_s = Some(0.0);
        let time_s = fix.time.as_secs();
        self.last_fix_time_s = Some(time_s);
        if let (Some(ground_speed_mps), Some(course_deg)) = (fix.ground_speed_mps, fix.course_deg) {
            self.wind.push(WindSample {
                time_s,
                ground_speed_mps,
                course_deg,
            });
        }
        // The vario's pressure altitude: its differences are accurate, which is all the
        // glide needs.
        if let Some(reading) = self.filter.reading() {
            self.glide.push(GlideSample {
                time_s,
                latitude_deg: fix.latitude_deg,
                longitude_deg: fix.longitude_deg,
                altitude_m: reading.altitude_m,
            });
        }
        self.landing_query = match (self.shown_glide(), fix.fix_3d) {
            (Some(glide), true) => Some(LandingQuery {
                latitude_deg: fix.latitude_deg,
                longitude_deg: fix.longitude_deg,
                altitude_m: fix.altitude_m,
                course_deg: glide.course_deg,
                glide_ratio: glide.ratio,
            }),
            _ => None,
        };
    }

    /// Feeds the thermal assistant and the memory of thermals with a fix: only in the air,
    /// only while switched on, only a 3D fix (a 2D position can be hundreds of metres
    /// off, far more than a circle) and only with a climb rate from the vario.
    fn update_thermal(&mut self, fix: &GpsFix) {
        if !self.assistant_enabled || self.phase.phase() != Phase::Airborne || !fix.fix_3d {
            return;
        }
        let Some(reading) = self.filter.reading() else {
            return;
        };
        let now_s = fix.time.as_secs();
        // Back after a longer time without a usable fix than the picture is held: the
        // picture is gone (see `thermal_info`), so the assistant starts from nothing; the
        // thermals stay.
        if self
            .thermal_fix_s
            .is_some_and(|last_s| now_s - last_s > self.thermal.view_hold_s())
        {
            self.thermal.reset();
        }
        self.thermal_fix_s = Some(now_s);
        // Any estimate helps, even one with a single star (without one the assistant takes
        // the drift from its own circle). Filtered here once, so that the memory and the
        // assistant get the same: a drift with NaN in it would spoil every place.
        let drift = self
            .wind
            .estimate(now_s)
            .map(Drift::from)
            .filter(|d| d.east_mps.is_finite() && d.north_mps.is_finite());
        let sample = ThermalSample {
            time_s: now_s,
            latitude_deg: fix.latitude_deg,
            longitude_deg: fix.longitude_deg,
            // The vario's pressure altitude: its differences are accurate, which is all
            // the mean climb of a thermal needs.
            altitude_m: reading.altitude_m,
            climb_rate_mps: reading.climb_rate_mps,
            ground_speed_mps: fix.ground_speed_mps,
            course_deg: fix.course_deg,
        };
        // The memory first moves its thermals to now, then takes the new circle.
        self.thermal_memory.advance(now_s, drift);
        if let Some(circle) = self.thermal.push(sample, drift) {
            // A thermal for the thermal points too: where the glider circled, at the time
            // of the circle. Unlike the memory's thermal it never drifts on with the wind,
            // because a thermal point near this place is the same lift. Kept also while the
            // points are off; once their layer is fixed the choosing thread has the earlier
            // ones (see `update_hotspots`) and gets each new one here.
            if self.thermal_memory.note_circle(circle) {
                self.own_thermal_places
                    .push((circle.latitude_deg, circle.longitude_deg));
                if self.hotspots_active() && matches!(self.flight_layer, FlightLayer::Fixed(_)) {
                    self.hotspot_jobs.push(HotspotJob::OwnThermal {
                        latitude_deg: circle.latitude_deg,
                        longitude_deg: circle.longitude_deg,
                    });
                }
            }
        }
        // Only with a layer: without points there is nothing to tick off, and the notes
        // would pile up for the whole flight (the choosing thread gets them only at a choice).
        if self.thermal.is_circling()
            && self.hotspots_active()
            && matches!(self.flight_layer, FlightLayer::Fixed(_))
        {
            self.hotspot_jobs.push(HotspotJob::Circling {
                now_s,
                latitude_deg: fix.latitude_deg,
                longitude_deg: fix.longitude_deg,
            });
        }
    }

    /// The thermal assistant and the thermal points are on, and the glider is in the air.
    fn hotspots_active(&self) -> bool {
        self.assistant_enabled && self.hotspots_enabled && self.phase.phase() == Phase::Airborne
    }

    /// Prepares the thermal points with a fix: notes whether the glider stands still,
    /// fixes the layer of the flight, remembers the glide performance, and hands out a
    /// choice at most once per [`HOTSPOT_INTERVAL_S`].
    ///
    /// A choice is handed out also while nothing may be shown — circling, or a 2D fix —
    /// but then without a glide model (or without a position): it checks no ground, it
    /// only lets the chooser tick off the points circled near and count how long it went
    /// without a full choice (after [`SHOWN_KEPT_S`] it forgets the point shown before).
    ///
    /// [`SHOWN_KEPT_S`]: flight_core::hotspots::SHOWN_KEPT_S
    fn update_hotspots(&mut self, fix: &GpsFix) {
        let now_s = fix.time.as_secs();
        self.update_ground_still(fix, now_s);
        if !self.hotspots_active() {
            return;
        }
        if let FlightLayer::Open = self.flight_layer {
            // Around the takeoff, also when switched on later in the flight. The takeoff is
            // always known in the air; the glider's place is only a fallback.
            let (latitude_deg, longitude_deg) = self
                .layer_anchor
                .unwrap_or((fix.latitude_deg, fix.longitude_deg));
            let layer = self
                .hotspot_layers
                .iter()
                .find(|layer| {
                    layer.points.iter().any(|point| {
                        geo::distance_m(
                            latitude_deg,
                            longitude_deg,
                            point.latitude_deg,
                            point.longitude_deg,
                        ) <= LAYER_RADIUS_M
                    })
                })
                .cloned();
            // No layer with a point near the takeoff (yet): the layer stays open, and a
            // list handed over later in the flight is looked at with the next fix.
            if let Some(layer) = layer {
                self.hotspot_jobs
                    .push(HotspotJob::Points(Arc::clone(&layer.points)));
                // The thermals circled so far in this flight, also before the points were
                // switched on (switching them off made the choosing thread forget them).
                for &(latitude_deg, longitude_deg) in &self.own_thermal_places {
                    self.hotspot_jobs.push(HotspotJob::OwnThermal {
                        latitude_deg,
                        longitude_deg,
                    });
                }
                self.flight_layer = FlightLayer::Fixed(layer);
            }
        }
        // No layer with points: nothing to choose from (yet).
        if !matches!(self.flight_layer, FlightLayer::Fixed(_)) {
            return;
        }
        self.remember_performance(now_s);

        // A fix time earlier than the last choice (the clock jumped back) starts anew.
        let due = self
            .last_hotspot_query_s
            .is_none_or(|last_s| now_s - last_s >= HOTSPOT_INTERVAL_S || now_s < last_s);
        if !due {
            return;
        }
        self.last_hotspot_query_s = Some(now_s);
        let position = fix.fix_3d.then_some(Position {
            latitude_deg: fix.latitude_deg,
            longitude_deg: fix.longitude_deg,
            altitude_m: fix.altitude_m,
        });
        let model = if fix.fix_3d && !self.thermal.is_circling() {
            self.glide_model(now_s)
        } else {
            None
        };
        self.hotspot_jobs.push(HotspotJob::Choose(HotspotQuery {
            now_s,
            position,
            model,
            reserve_m: self.hotspot_reserve_m,
        }));
    }

    /// The wind estimate at `now_s` as the movement of the air, if it is usable.
    fn drift_at(&self, now_s: f64) -> Option<Drift> {
        self.wind
            .estimate(now_s)
            .map(Drift::from)
            .filter(|d| d.east_mps.is_finite() && d.north_mps.is_finite())
    }

    /// Remembers the glider's performance from the shown glide, if there is one and a
    /// wind estimate: its sink, and its speed through the air (the velocity over ground
    /// along the glide's course minus the wind).
    fn remember_performance(&mut self, now_s: f64) {
        let (Some(glide), Some(drift)) = (self.shown_glide(), self.drift_at(now_s)) else {
            return;
        };
        if let Some(performance) = measured_performance(&glide, drift) {
            self.performance = Some((performance, now_s));
        }
    }

    /// How far the glider gets in each direction now (see [`glide_model_from`]).
    fn glide_model(&self, now_s: f64) -> Option<GlideModel> {
        glide_model_from(
            self.drift_at(now_s),
            self.shown_glide(),
            self.performance,
            now_s,
        )
    }

    /// Notes a fix that shows Sky moving. A fix without a speed shows nothing: in a house
    /// the phone delivers few fixes and none with a speed, and that must not keep the
    /// thermal points from being fetched.
    fn update_ground_still(&mut self, fix: &GpsFix, now_s: f64) {
        if fix
            .ground_speed_mps
            .is_some_and(|speed| speed >= GROUND_STILL_SPEED_MPS)
        {
            self.still_since_s = Some(now_s);
        }
    }

    /// What the thermal assistant shows: nothing while switched off or not in the air.
    ///
    /// While the last fix is older than [`glide::MAX_GAP_S`] or only 2D, the assistant
    /// gets nothing new: the picture is frozen as in the hold (not circling, no advice)
    /// and there is no way back to the thermal, rather than an arrow that no longer holds
    /// while the pilot keeps turning. Once the last fix the assistant got is older than
    /// the hold time, the picture is gone. The thermals on the map stay.
    fn thermal_info(&self) -> Option<ThermalInfo> {
        if !self.assistant_enabled || self.phase.phase() != Phase::Airborne {
            return None;
        }
        // Seconds since the last fix fed to the assistant: the age of the newest fix plus
        // how much older the fed one is (they differ while the fixes are 2D).
        let fed_age_s = match (self.fix_age_s, self.last_fix_time_s, self.thermal_fix_s) {
            (Some(age_s), Some(last_s), Some(fed_s)) => Some(age_s + last_s - fed_s),
            _ => None,
        };
        let fix_fresh = self.fix_age_s.is_some_and(|age| age <= glide::MAX_GAP_S);
        let fix_3d = self.last_fix.is_some_and(|fix| fix.fix_3d);
        let (view, back) = if fix_fresh && fix_3d {
            (self.thermal.view(), self.back_info())
        } else {
            let held = fed_age_s.is_some_and(|age| age <= self.thermal.view_hold_s());
            let view = self.thermal.view().filter(|_| held).map(|view| CircleView {
                circling: false,
                advice: Advice::None,
                ..view
            });
            (view, None)
        };
        Some(ThermalInfo {
            view: view.map(CircleViewInfo::from),
            back,
            thermals: self
                .thermal_memory
                .thermals()
                .into_iter()
                .map(ThermalPointInfo::from)
                .collect(),
            next: self.next_info(),
            hotspot_layer: self.hotspot_layer_key(),
        })
    }

    /// "Back to the thermal": the thermal circled last, unless the setting is off, the
    /// glider is circling, the thermal is older than the set time, or the glider is still
    /// at it.
    fn back_info(&self) -> Option<BackInfo> {
        if self.thermal_return_min <= 0.0 || self.thermal.is_circling() {
            return None;
        }
        let latest = self.thermal_memory.latest()?;
        if latest.age_s > self.thermal_return_min * 60.0 {
            return None;
        }
        let fix = self.last_fix?;
        let distance_m = geo::distance_m(
            fix.latitude_deg,
            fix.longitude_deg,
            latest.latitude_deg,
            latest.longitude_deg,
        );
        // `then_some` gives `Some(value)` if the condition holds, else `None`.
        (distance_m >= MIN_BACK_DISTANCE_M).then_some(BackInfo {
            latitude_deg: latest.latitude_deg,
            longitude_deg: latest.longitude_deg,
            distance_m,
            mean_climb_mps: latest.mean_climb_mps,
        })
    }

    /// The glide, unless it says nothing right now: not in the air (no takeoff detected,
    /// or landed), the last fix is older than [`glide::MAX_GAP_S`] or only 2D (its
    /// position can be hundreds of metres off), or it turned less than a whole window
    /// ago (right after circling the window would still hold part of the climb or the
    /// circles).
    fn shown_glide(&self) -> Option<Glide> {
        let fix_fresh = self.fix_age_s.is_some_and(|age| age <= glide::MAX_GAP_S);
        let fix_3d = self.last_fix.is_some_and(|fix| fix.fix_3d);
        if !fix_fresh || !fix_3d || self.phase.phase() != Phase::Airborne {
            return None;
        }
        let turned_recently = match (self.last_fix_time_s, self.wind.last_turn_s()) {
            (Some(now_s), Some(turn_s)) => now_s - turn_s < self.glide.window_s(),
            _ => false,
        };
        if turned_recently {
            return None;
        }
        self.glide.glide()
    }

    /// Hands out the landing query of the last fix, once. `Option::take` leaves `None`.
    pub fn take_landing_query(&mut self) -> Option<LandingQuery> {
        self.landing_query.take()
    }

    /// The layers of thermal points to use, best first. A flight in the air keeps its
    /// layer once it has one; a flight without one yet (no layer had a point near the
    /// takeoff) looks at the new list with the next fix.
    pub fn set_hotspot_layers(&mut self, layers: Vec<HotspotLayer>) {
        self.hotspot_layers = layers;
    }

    /// Hands out the work for the choosing thread since the last call, in order.
    pub fn take_hotspot_jobs(&mut self) -> Vec<HotspotJob> {
        std::mem::take(&mut self.hotspot_jobs)
    }

    /// Whether a thermal point may be shown right now: in the air with the thermal
    /// assistant and the thermal points on, not circling, with a fresh 3D fix (like the
    /// glide). The engine loop drops the choosing thread's result otherwise.
    pub fn shows_hotspots(&self) -> bool {
        let fix_fresh = self.fix_age_s.is_some_and(|age| age <= glide::MAX_GAP_S);
        let fix_3d = self.last_fix.is_some_and(|fix| fix.fix_3d);
        self.hotspots_active() && fix_fresh && fix_3d && !self.thermal.is_circling()
    }

    /// The point the choosing thread delivered. Kept only while a point may be shown and
    /// the result is fresh.
    pub fn set_next_hotspot(&mut self, result: Option<HotspotResult>) {
        self.next_hotspot = result.filter(|result| self.may_show(result));
    }

    /// Forgets the delivered point as soon as none may be shown or it is too old, so that
    /// it cannot come back when showing is allowed again before the next choice has arrived.
    fn drop_hidden_hotspot(&mut self) {
        if !self
            .next_hotspot
            .is_some_and(|result| self.may_show(&result))
        {
            self.next_hotspot = None;
        }
    }

    /// A point may be shown now (see [`Processor::shows_hotspots`]) and its result answers
    /// a fix at most [`HOTSPOT_RESULT_MAX_AGE_S`] older than the last one. A result from
    /// a later fix than the last (the clock jumped back) does not count either.
    fn may_show(&self, result: &HotspotResult) -> bool {
        let fresh = self.last_fix_time_s.is_some_and(|now_s| {
            (0.0..=HOTSPOT_RESULT_MAX_AGE_S).contains(&(now_s - result.fix_time_s))
        });
        fresh && self.shows_hotspots()
    }

    /// The point to show, with its distance from the last fix (the thread only delivers
    /// the point; the glider has moved on since).
    fn next_info(&self) -> Option<NextInfo> {
        let point = self.next_hotspot.filter(|r| self.may_show(r))?.point;
        let fix = self.last_fix?;
        Some(NextInfo {
            latitude_deg: point.latitude_deg,
            longitude_deg: point.longitude_deg,
            distance_m: geo::distance_m(
                fix.latitude_deg,
                fix.longitude_deg,
                point.latitude_deg,
                point.longitude_deg,
            ),
        })
    }

    /// Key of the layer of this flight, while the thermal points are on in the air.
    fn hotspot_layer_key(&self) -> Option<String> {
        match &self.flight_layer {
            FlightLayer::Fixed(layer) if self.hotspots_active() => Some(layer.key.clone()),
            _ => None,
        }
    }

    /// Phase ready or landed, and for the last [`GROUND_STILL_S`] of sensor time (counted
    /// from the first sample on) no fix with [`GROUND_STILL_SPEED_MPS`] or more and no
    /// climb or sink of [`GROUND_STILL_CLIMB_MPS`] or more. Fixes are not needed: a
    /// detected flight keeps its phase without them, and one not detected yet shows in
    /// the vario.
    fn ground_still(&self) -> bool {
        let quiet_long_enough = match (self.still_since_s, self.sensor_time_s) {
            (Some(since_s), Some(now_s)) => now_s - since_s >= GROUND_STILL_S,
            _ => false,
        };
        self.phase.phase() != Phase::Airborne && quiet_long_enough
    }

    fn add_track_point(&mut self, fix: &GpsFix) {
        let due = self
            .last_track_time
            .is_none_or(|last| fix.time.seconds_since(last) >= TRACK_INTERVAL_S);
        if due {
            self.last_track_time = Some(fix.time);
            self.new_track_points.push(TrackPoint {
                latitude_deg: fix.latitude_deg,
                longitude_deg: fix.longitude_deg,
                altitude_m: fix.altitude_m,
            });
        }
    }

    /// Hands out the track points (at most one per second) recorded since the last
    /// call. `std::mem::take` moves the list out and leaves an empty one behind.
    pub fn take_track_points(&mut self) -> Vec<TrackPoint> {
        std::mem::take(&mut self.new_track_points)
    }

    /// Closes the current statistics interval of `interval_s` seconds and records a
    /// summary line starting with `label` (usually the time of day).
    pub fn summarize(&mut self, interval_s: f64, label: &str) {
        for tracker in [&mut self.accel, &mut self.pressure, &mut self.gps] {
            tracker.close_interval(interval_s);
        }
        let part = |name: &str, tracker: &Tracker| {
            format!(
                "{name} {:5.1} Hz gap {:5.2} s",
                tracker.rate_hz, tracker.max_gap_s
            )
        };
        let vario = match self.filter.reading() {
            Some(reading) => format!(
                "alt {:6.1} m climb {:+5.2} m/s",
                reading.altitude_m, reading.climb_rate_mps
            ),
            None => "no vario reading".to_owned(),
        };
        let line = format!(
            "{label}  {} | {} | {} | {vario}",
            part("accel", &self.accel),
            part("baro", &self.pressure),
            part("gps", &self.gps),
        );

        let written = match &mut self.logs {
            Some(logs) => writeln!(logs.summary, "{line}")
                .and_then(|()| logs.summary.flush())
                .and_then(|()| logs.raw.flush()),
            None => Ok(()),
        };
        self.push_summary(line);
        self.note_log_result(written);
        self.save_flight();
    }

    /// Turns the tone and any warning off.
    pub fn silence(&mut self) {
        self.control.set_climb_rate(0.0);
        self.warnings.clear();
        self.update_alert();
    }

    pub fn status(&self, uptime_s: f64, running: bool) -> Status {
        let reading = self.filter.reading();
        Status {
            running,
            uptime_s,
            altitude_m: reading.map(|r| r.altitude_m),
            climb_rate_mps: reading.map(|r| r.climb_rate_mps),
            accel_bias_mps2: self.filter.accel_bias_mps2(),
            test_tone: self.test_climb_mps.is_some(),
            recording: self.recording_info(),
            flight: self.flight_info(),
            fix: self.last_fix.map(|fix| FixInfo {
                latitude_deg: fix.latitude_deg,
                longitude_deg: fix.longitude_deg,
                altitude_m: fix.altitude_m,
                fix_3d: fix.fix_3d,
                ground_speed_mps: fix.ground_speed_mps,
                course_deg: fix.course_deg,
                utc: format!(
                    "{:02}:{:02}:{:02}",
                    fix.utc.time.hour(),
                    fix.utc.time.minute(),
                    fix.utc.time.second()
                ),
            }),
            accel: self.accel.stats(),
            pressure: self.pressure.stats(),
            gps: self.gps.stats(),
            summaries: self.summaries.iter().cloned().collect(),
            log_file: self.logs.as_ref().map(|logs| logs.raw_path.clone()),
            airspace_warnings: self
                .warnings
                .iter()
                .filter_map(|warning| {
                    let airspace = self.warner.airspaces().get(warning.index)?;
                    Some(AirspaceWarning::new(warning, airspace))
                })
                .collect(),
            glide_ratio: self.shown_glide().map(|glide| glide.ratio),
            wind: self
                .last_fix_time_s
                .and_then(|now_s| self.wind.estimate(now_s))
                .map(|estimate| WindInfo {
                    from_deg: estimate.from_deg,
                    speed_mps: estimate.speed_mps,
                    stars: estimate.stars,
                }),
            landing: None,
            thermal: self.thermal_info(),
            ground_still: self.ground_still(),
        }
    }

    fn recording_info(&self) -> Option<RecordingInfo> {
        let mut info = self.flight.as_ref().or(self.session.as_ref())?.info();
        // A flight that could not be saved must not go unnoticed after its landing.
        if info.error.is_none() {
            info.error = self.unsaved.iter().find_map(|flight| flight.error.clone());
        }
        Some(info)
    }

    fn flight_info(&self) -> FlightInfo {
        let takeoff = self.phase.takeoff_time_s();
        match self.phase.phase() {
            Phase::Ready => FlightInfo::default(),
            Phase::Airborne => FlightInfo {
                phase: FlightPhase::Airborne,
                flight_s: self
                    .last_fix_time_s
                    .zip(takeoff)
                    .map(|(now, start)| now - start),
            },
            Phase::Landed => FlightInfo {
                phase: FlightPhase::Landed,
                flight_s: self
                    .phase
                    .landing_time_s()
                    .zip(takeoff)
                    .map(|(end, start)| end - start),
            },
        }
    }

    fn update_tone(&mut self) {
        let climb = self
            .test_climb_mps
            .or_else(|| self.filter.reading().map(|r| r.climb_rate_mps));
        if let Some(climb) = climb {
            self.control.set_climb_rate(climb);
        }
        // The test tone plays regardless, so it can be tried on the ground.
        self.control
            .set_vario_muted(self.test_climb_mps.is_none() && self.quiet_outside_flight());
    }

    /// "Ton erst ab Start" is on and the glider is not in the air.
    fn quiet_outside_flight(&self) -> bool {
        self.tone_after_takeoff && self.phase.phase() != Phase::Airborne
    }

    fn push_summary(&mut self, line: String) {
        if self.summaries.len() == MAX_SUMMARIES {
            self.summaries.pop_front();
        }
        self.summaries.push_back(line);
    }

    /// A failing log (disk full, ...) must never stop the vario: give up logging and
    /// leave a note instead.
    fn note_log_result(&mut self, result: io::Result<()>) {
        if let Err(error) = result {
            self.logs = None;
            self.push_summary(format!("logging stopped: {error}"));
        }
    }
}

/// The glider's performance in a glide, if it is worth remembering: its sink, and its
/// speed through the air (the velocity over ground along the glide's course minus the
/// movement of the air). `None` for a sink below [`MIN_PERFORMANCE_SINK_MPS`] or an
/// airspeed outside [`PERFORMANCE_AIRSPEED_MPS`].
fn measured_performance(glide: &Glide, drift: Drift) -> Option<Performance> {
    let course = glide.course_deg.to_radians();
    let air_east = glide.ground_speed_mps * course.sin() - drift.east_mps;
    let air_north = glide.ground_speed_mps * course.cos() - drift.north_mps;
    let airspeed_mps = air_east.hypot(air_north);
    // Comparisons with NaN are false: a glide with NaN in it is never remembered.
    let usable = glide.sink_mps >= MIN_PERFORMANCE_SINK_MPS
        && PERFORMANCE_AIRSPEED_MPS.contains(&airspeed_mps);
    usable.then_some(Performance {
        airspeed_mps,
        sink_mps: glide.sink_mps,
    })
}

/// How far the glider gets in each direction at `now_s`. With a wind estimate (`drift`):
/// the performance remembered at most [`PERFORMANCE_VALID_S`] ago (else a school
/// glider's) in that wind, its sink never below the school glider's. On top, in every
/// direction its ratio is never better than the school glider's in the same wind
/// (`hotspots::ratio_towards` takes the smaller of the two). Both together: a fast glide
/// or one through rising air can only make the reach smaller. Without a wind estimate:
/// only the glide just measured (`shown`), near its course. Else nothing.
fn glide_model_from(
    drift: Option<Drift>,
    shown: Option<Glide>,
    remembered: Option<(Performance, f64)>,
    now_s: f64,
) -> Option<GlideModel> {
    let Some(drift) = drift else {
        return shown.map(|glide| GlideModel::Measured {
            ratio: glide.ratio,
            course_deg: glide.course_deg,
        });
    };
    let performance = remembered
        .filter(|&(_, since_s)| (0.0..PERFORMANCE_VALID_S).contains(&(now_s - since_s)))
        .map_or(
            Performance {
                airspeed_mps: DEFAULT_AIRSPEED_MPS,
                sink_mps: DEFAULT_SINK_MPS,
            },
            // Sink never below the school glider's: a slow glide through rising air sinks
            // too little and would promise reach that is not there (the ratio limit in
            // `ratio_towards` alone only helps from the school glider's airspeed up).
            |(performance, _)| Performance {
                sink_mps: performance.sink_mps.max(DEFAULT_SINK_MPS),
                ..performance
            },
        );
    Some(GlideModel::Wind { performance, drift })
}

/// Seconds per circle of a typical thermalling paraglider (18°/s). The delay of the
/// damping depends on how fast the climb changes, which on a circle is the circle period.
const TYPICAL_CIRCLE_S: f64 = 20.0;

/// Delay of the vario's climb rate behind the GPS position in seconds, for the thermal
/// assistant (it places each climb where it was flown, not where it was read).
///
/// - The filter adds nothing worth counting: it moves the climb rate forward with every
///   accelerometer sample (50 per second), so its raw climb rate follows the true one
///   within one sample (fitted against the simulator: 0.00 s).
/// - The damping is an exponential average with the time constant `damping_s`. Around a
///   circle the climb rises and falls once per circle, like a wave of angular frequency
///   ω = 2π / circle period; an exponential average delays such a wave by
///   atan(ω · damping) / ω. That is about `damping_s` for short damping, but never more
///   than a quarter circle (5 s): 0.49 s for 0.5 s, 1.79 s for 2 s (fitted against the
///   simulator: 0.48 s and 1.76 s), 3.2 s for 5 s, 4.0 s for 10 s. Circles of 15 to 30 s
///   instead of [`TYPICAL_CIRCLE_S`] turn the advice by up to about 3° with 2 s of
///   damping, but up to about 20° with 10 s. Strong damping also flattens the climb
///   around the circle, so the advice then often says "centred".
///
/// Not in the simulator, to be settled in a real flight: the barometer's own delay on the
/// phone (the filter replays late samples, but the sensor may smooth inside), and how late
/// the phone delivers its fixes (a fix dated back to its measurement time meets a climb
/// rate read later, which works against this delay).
fn climb_lag_s(damping_s: f64) -> f64 {
    let omega = std::f64::consts::TAU / TYPICAL_CIRCLE_S;
    (omega * damping_s.max(0.0)).atan() / omega
}

fn write_raw(out: &mut impl Write, event: &SensorEvent) -> io::Result<()> {
    match event {
        SensorEvent::Accel(sample) => writeln!(
            out,
            "a,{:.4},{:.4}",
            sample.time.as_secs(),
            sample.vertical_mps2
        ),
        SensorEvent::Pressure(sample) => writeln!(
            out,
            "p,{:.4},{:.2}",
            sample.time.as_secs(),
            sample.pressure_pa
        ),
        SensorEvent::Gps(fix) => {
            let optional = |value: Option<f64>| value.map_or(String::new(), |v| format!("{v:.2}"));
            writeln!(
                out,
                "g,{:.4},{:02}{:02}{:02},{:.6},{:.6},{:.1},{},{},{}",
                fix.time.as_secs(),
                fix.utc.time.hour(),
                fix.utc.time.minute(),
                fix.utc.time.second(),
                fix.latitude_deg,
                fix.longitude_deg,
                fix.altitude_m,
                optional(fix.ground_speed_mps),
                optional(fix.course_deg),
                u8::from(fix.fix_3d),
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use flight_core::time::{Date, TimeOfDay, UtcDateTime};
    use sensor_sim::synthetic::{Segment, SyntheticFlight};
    use sensor_sim::{SimConfig, Simulation};
    use vario_audio::voice::VarioVoice;

    fn climb_simulation(seconds: f64) -> Simulation<sensor_sim::sources::SimGps> {
        let start = UtcDateTime::new(
            Date::new(2026, 7, 28).unwrap(),
            TimeOfDay::new(10, 0, 0).unwrap(),
        );
        Simulation::synthetic(
            SyntheticFlight::steady_climb(2.0, seconds),
            start,
            &SimConfig::default(),
        )
    }

    fn processor() -> (Processor, ToneControl) {
        // The tests of tone and warnings below fly from the first second; "Ton erst ab
        // Start" has tests of its own.
        let settings = VarioSettings {
            damping_s: 0.0,
            tone_after_takeoff: false,
            ..VarioSettings::default()
        };
        let control = ToneControl::new(&settings);
        (Processor::new(control.clone(), &settings), control)
    }

    /// Like [`processor`], with "Ton erst ab Start" on.
    fn quiet_processor() -> (Processor, ToneControl) {
        let settings = VarioSettings {
            damping_s: 0.0,
            ..VarioSettings::default()
        };
        let control = ToneControl::new(&settings);
        (Processor::new(control.clone(), &settings), control)
    }

    fn is_audible(control: &ToneControl) -> bool {
        let mut voice = VarioVoice::new(control.clone(), 48_000);
        let mut buffer = vec![0.0; 48_000];
        voice.render(&mut buffer);
        buffer.iter().any(|sample| sample.abs() > 0.1)
    }

    #[test]
    fn status_reflects_the_flight_and_the_sensor_rates() {
        let (mut processor, control) = processor();
        climb_simulation(20.0).run_fast(|event| processor.handle(&event));
        processor.summarize(20.0, "10:00:20");

        let status = processor.status(20.0, true);
        assert!((status.climb_rate_mps.unwrap() - 2.0).abs() < 0.05);
        assert!((status.altitude_m.unwrap() - 1540.0).abs() < 0.5);
        assert_eq!(status.accel.total, 1001);
        assert_eq!(status.pressure.total, 21);
        assert!((status.accel.rate_hz - 50.0).abs() < 0.1);
        assert!((status.accel.max_gap_s - 0.02).abs() < 1e-9);
        assert!((status.gps.max_gap_s - 1.0).abs() < 1e-9);
        assert!(status.gps.age_s.unwrap() < 5.0);

        let fix = status.fix.unwrap();
        assert_eq!(fix.utc, "10:00:20");
        assert_eq!(fix.ground_speed_mps, Some(10.0));

        // 36 km/h without terrain: a takeoff after 5 s, dated back to the first fix.
        assert_eq!(status.summaries.len(), 2);
        assert_eq!(status.summaries[0], "takeoff detected, 5 s ago");
        assert_eq!(
            status.summaries[1],
            "10:00:20  accel  50.0 Hz gap  0.02 s | baro   1.1 Hz gap  1.00 s | \
             gps   1.1 Hz gap  1.00 s | alt 1540.0 m climb +2.00 m/s"
        );
        assert!(is_audible(&control), "climbing at 2 m/s must beep");
    }

    #[test]
    fn track_has_one_point_per_second_and_is_handed_out_once() {
        let (mut processor, _) = processor();
        climb_simulation(20.0).run_fast(|event| processor.handle(&event));

        let points = processor.take_track_points();
        assert_eq!(points.len(), 21, "fixes at 0 s to 20 s");
        assert!((points[20].altitude_m - points[0].altitude_m - 40.0).abs() < 1.0);
        assert!(processor.take_track_points().is_empty());

        // Fixes arriving faster than 1 Hz are thinned out.
        let mut first_fix = None;
        climb_simulation(1.0).run_fast(|event| {
            if let SensorEvent::Gps(fix) = event {
                first_fix.get_or_insert(fix);
            }
        });
        let fix = first_fix.expect("the simulation delivers GPS fixes");
        for tenth in 0..25 {
            let time = Timestamp::from_secs(100.0 + f64::from(tenth) * 0.1);
            processor.handle(&SensorEvent::Gps(GpsFix { time, ..fix }));
        }
        assert_eq!(processor.take_track_points().len(), 3);
    }

    #[test]
    fn records_the_flight_as_an_igc_file_and_never_overwrites_one() {
        let dir = std::env::temp_dir().join(format!("vario-flight-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let (mut first, _) = processor();
        first.record_flights(&dir);
        first.save_flight();
        assert!(!dir.exists(), "nothing is written before the first fix");

        // Save half way through, as the engine does regularly, and again at the end.
        let mut half_way_saved = false;
        climb_simulation(20.0).run_fast(|event| {
            if event.time().as_secs() > 10.0 && !half_way_saved {
                first.save_flight();
                half_way_saved = true;
            }
            first.handle(&event);
        });
        first.save_flight();

        let info = first.status(20.0, true).recording.unwrap();
        assert_eq!(info.file_name.as_deref(), Some("2026-07-28-100000.igc"));
        assert_eq!(info.fix_count, 21);
        assert_eq!(info.error, None);
        first.finish_session();

        let text = std::fs::read_to_string(dir.join("2026-07-28-100000.igc")).unwrap();
        let file = flight_core::igc::IgcFile::parse(&text).unwrap();
        let summary = flightlog::summarize(&file).unwrap();
        assert_eq!(summary.fix_count, 21);
        assert_eq!(summary.duration_s, 20);
        assert_eq!(summary.max_altitude_m - summary.start_altitude_m, 40);
        let first = file.fixes().next().unwrap();
        assert!(
            (first.pressure_altitude_m - 1500).abs() <= 1,
            "pressure altitude recorded"
        );

        // A second flight starting in the same second gets a name of its own.
        let (mut second, _) = processor();
        second.record_flights(&dir);
        climb_simulation(8.0).run_fast(|event| second.handle(&event));
        second.finish_session();
        assert!(dir.join("2026-07-28-100000-2.igc").exists());
        assert_eq!(
            std::fs::read_dir(&dir).unwrap().count(),
            2,
            "no temporary files left"
        );

        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn test_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vario-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn simulate(flight: SyntheticFlight) -> Simulation<sensor_sim::sources::SimGps> {
        let start = UtcDateTime::new(
            Date::new(2026, 7, 28).unwrap(),
            TimeOfDay::new(10, 0, 0).unwrap(),
        );
        Simulation::synthetic(flight, start, &SimConfig::default())
    }

    /// Flat ground at 999 m; the flights below start with the phone 1 m above it.
    fn processor_over_flat_ground(dir: &Path) -> Processor {
        let (mut processor, _) = processor();
        processor.set_terrain(Arc::new(flight_core::terrain::FlatTerrain(999.0)));
        processor.record_flights(dir);
        processor
    }

    /// Standing 60 s at launch, 60 s climbing at 0.5 m/s (takeoff when 20 m above the
    /// ground, dated back to 59 s), 60 s sinking back down, landing at 180 s, 60 s
    /// standing.
    fn launch_and_landing() -> sensor_sim::synthetic::SyntheticFlightBuilder {
        SyntheticFlight::builder()
            .start(47.0, 11.0, 1000.0)
            .segment(Segment::on_ground(60.0, 0.0))
            .segment(Segment::straight(60.0, 0.5))
            .segment(Segment::straight(60.0, -0.5))
            .segment(Segment::on_ground(60.0, 0.0))
    }

    /// All file names in `dir`, hidden ones too, sorted; empty if there is no folder.
    fn files(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn fix_times(dir: &Path, name: &str) -> (TimeOfDay, TimeOfDay) {
        let text = std::fs::read_to_string(dir.join(name)).unwrap();
        let file = flight_core::igc::IgcFile::parse(&text).unwrap();
        (
            file.fixes().next().unwrap().time,
            file.fixes().last().unwrap().time,
        )
    }

    #[test]
    fn a_flight_is_recorded_from_launch_to_landing() {
        let dir = test_dir("flight-phases");
        let mut processor = processor_over_flat_ground(&dir);
        let mut phases = vec![FlightPhase::Ready];
        simulate(launch_and_landing().build()).run_fast(|event| {
            processor.handle(&event);
            let phase = processor.flight_info().phase;
            if phases.last() != Some(&phase) {
                phases.push(phase);
            }
        });
        assert_eq!(
            phases,
            [
                FlightPhase::Ready,
                FlightPhase::Airborne,
                FlightPhase::Landed
            ]
        );
        assert_eq!(processor.flight_info().flight_s, Some(121.0));
        // The session file exists until the session ends.
        assert_eq!(
            files(&dir),
            [".session-2026-07-28-100000.igc", "2026-07-28-100059.igc"]
        );

        processor.finish_session();
        assert_eq!(files(&dir), ["2026-07-28-100059.igc"]);
        assert_eq!(
            fix_times(&dir, "2026-07-28-100059.igc"),
            (
                TimeOfDay::new(10, 0, 59).unwrap(),
                TimeOfDay::new(10, 3, 0).unwrap()
            )
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn top_landing_and_relaunch_give_two_flights() {
        let dir = test_dir("flight-relaunch");
        let mut processor = processor_over_flat_ground(&dir);
        let flight = launch_and_landing()
            .segment(Segment::straight(60.0, 0.5))
            .build();
        simulate(flight).run_fast(|event| processor.handle(&event));
        assert_eq!(processor.flight_info().phase, FlightPhase::Airborne);
        // "Stopp" in the air ends the second flight there.
        processor.finish_session();
        assert_eq!(
            files(&dir),
            ["2026-07-28-100059.igc", "2026-07-28-100359.igc"]
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn standing_around_leaves_no_file() {
        let dir = test_dir("flight-standing");
        let mut processor = processor_over_flat_ground(&dir);
        let standing = SyntheticFlight::builder()
            .start(47.0, 11.0, 1000.0)
            .segment(Segment::on_ground(120.0, 0.0))
            .build();
        simulate(standing).run_fast(|event| processor.handle(&event));
        processor.save_flight();
        assert_eq!(files(&dir), [".session-2026-07-28-100000.igc"]);
        processor.finish_session();
        assert_eq!(files(&dir), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_that_moved_without_takeoff_is_kept_and_marked() {
        // Walking 360 m along flat ground: no takeoff, but maybe a flight that was not
        // detected; it is kept.
        let dir = test_dir("flight-walking");
        let mut processor = processor_over_flat_ground(&dir);
        let walking = SyntheticFlight::builder()
            .start(47.0, 11.0, 1000.0)
            .segment(Segment::on_ground(300.0, 1.2))
            .build();
        simulate(walking).run_fast(|event| processor.handle(&event));
        assert_eq!(processor.flight_info().phase, FlightPhase::Ready);
        processor.finish_session();
        let flights = flights::list(&dir).unwrap();
        assert_eq!(flights.len(), 1);
        assert_eq!(flights[0].file_name, "2026-07-28-100000.igc");
        assert!(!flights[0].takeoff_detected);
        assert_eq!(files(&dir), ["2026-07-28-100000.igc"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_tone_waits_for_the_takeoff_and_ends_with_the_landing() {
        let (mut processor, control) = quiet_processor();
        processor.set_terrain(Arc::new(flight_core::terrain::FlatTerrain(999.0)));
        let mut muted = vec![(FlightPhase::Ready, true)];
        simulate(launch_and_landing().build()).run_fast(|event| {
            processor.handle(&event);
            let now = (processor.flight_info().phase, control.vario_muted());
            if muted.last() != Some(&now) {
                muted.push(now);
            }
        });
        assert_eq!(
            muted,
            [
                (FlightPhase::Ready, true),
                (FlightPhase::Airborne, false),
                (FlightPhase::Landed, true)
            ]
        );
        // The test tone plays on the ground anyway.
        processor.set_test_climb(Some(2.5));
        assert!(!control.vario_muted());
        assert!(is_audible(&control));
        processor.set_test_climb(None);
        assert!(control.vario_muted());
        // Turning the setting off lets the vario sound on the ground at once.
        processor.set_settings(&VarioSettings {
            tone_after_takeoff: false,
            ..VarioSettings::default()
        });
        assert!(!control.vario_muted());
    }

    #[test]
    fn the_warning_sound_waits_for_the_takeoff_but_the_warning_shows() {
        // Standing at launch 1 m above flat ground, close to the CTR.
        let (mut processor, control) = quiet_processor();
        processor.set_terrain(Arc::new(flight_core::terrain::FlatTerrain(1499.0)));
        processor.set_airspaces(ctr_ahead());
        let standing = SyntheticFlight::builder()
            .segment(Segment::on_ground(30.0, 0.0))
            .build();
        simulate(standing).run_fast(|event| processor.handle(&event));
        assert_eq!(processor.flight_info().phase, FlightPhase::Ready);
        assert!(!processor.status(30.0, true).airspace_warnings.is_empty());
        assert_eq!(control.alert(), Alert::None);
        // The test buttons for the warning sound work on the ground.
        processor.set_test_alert(Some(Alert::Near));
        assert_eq!(control.alert(), Alert::Near);
        processor.set_test_alert(None);
        assert_eq!(control.alert(), Alert::None);
    }

    #[test]
    fn no_glide_ratio_before_the_takeoff() {
        // Gliding at 36 km/h, but the takeoff speed is set above that and there is no
        // terrain: no takeoff, so no glide ratio, although the glide itself is fine.
        let (mut processor, _) = processor();
        processor.set_settings(&VarioSettings {
            takeoff_speed_mps: 15.0,
            ..VarioSettings::default()
        });
        let glide = SyntheticFlight::builder()
            .segment(Segment::straight(60.0, -1.25))
            .build();
        simulate(glide).run_fast(|event| processor.handle(&event));
        assert_eq!(processor.flight_info().phase, FlightPhase::Ready);
        assert_eq!(processor.status(60.0, true).glide_ratio, None);
        assert_eq!(processor.take_landing_query(), None);
    }

    #[test]
    fn gaps_in_the_data_are_reported() {
        let (mut processor, _) = processor();
        climb_simulation(8.0).run_fast(|event| {
            // Drop everything between 3 s and 6 s, as if the app had been suspended.
            let t = event.time().as_secs();
            if !(3.0..6.0).contains(&t) {
                processor.handle(&event);
            }
        });
        processor.summarize(8.0, "x");
        let status = processor.status(8.0, true);
        assert!((status.accel.longest_gap_s - 3.02).abs() < 1e-6);
        assert!((status.pressure.longest_gap_s - 4.0).abs() < 1e-6);
    }

    #[test]
    fn changed_settings_take_effect_while_running() {
        let (mut processor, control) = processor();
        climb_simulation(10.0).run_fast(|event| processor.handle(&event));
        assert!(is_audible(&control), "climbing at 2 m/s beeps by default");

        // Raise the climb threshold above the current climb rate: silence.
        let mut settings = VarioSettings {
            climb_threshold_mps: 3.0,
            damping_s: 0.0,
            ..VarioSettings::default()
        };
        processor.set_settings(&settings);
        assert!(!is_audible(&control));

        settings.climb_threshold_mps = 0.2;
        processor.set_settings(&settings);
        assert!(is_audible(&control));
    }

    #[test]
    fn test_climb_overrides_the_sensors_for_the_tone_only() {
        let (mut processor, control) = processor();
        // Level flight: silent.
        let start = UtcDateTime::new(Date::new(2026, 7, 28).unwrap(), TimeOfDay::MIDNIGHT);
        let mut level = Simulation::synthetic(
            SyntheticFlight::steady_climb(0.0, 5.0),
            start,
            &SimConfig::default(),
        );
        level.run_fast(|event| processor.handle(&event));
        assert!(!is_audible(&control));

        processor.set_test_climb(Some(3.0));
        assert!(is_audible(&control));
        let status = processor.status(5.0, true);
        assert!(status.test_tone);
        assert!(
            status.climb_rate_mps.unwrap().abs() < 0.05,
            "display unaffected"
        );

        processor.set_test_climb(None);
        assert!(!is_audible(&control));
    }

    #[test]
    fn writes_raw_and_summary_logs() {
        let dir = std::env::temp_dir().join(format!("vario-engine-test-{}", std::process::id()));
        let (mut processor, _) = processor();
        processor.open_logs(&dir, "test").unwrap();
        climb_simulation(2.0).run_fast(|event| processor.handle(&event));
        processor.summarize(2.0, "10:00:02");

        let status = processor.status(2.0, true);
        let raw_path = status.log_file.unwrap();
        let raw = std::fs::read_to_string(&raw_path).unwrap();
        let summary = std::fs::read_to_string(dir.join("summary-test.txt")).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();

        let lines: Vec<&str> = raw.lines().collect();
        assert!(lines[0].starts_with('#'));
        assert_eq!(lines[1], "a,0.0000,0.0000");
        assert_eq!(lines[2], "p,0.0000,84555.99");
        assert_eq!(
            lines[3],
            "g,0.0000,100000,47.000000,11.000000,1500.0,10.00,0.00,1"
        );
        assert_eq!(lines.iter().filter(|l| l.starts_with("a,")).count(), 101);
        assert_eq!(lines.iter().filter(|l| l.starts_with("p,")).count(), 3);
        assert_eq!(lines.iter().filter(|l| l.starts_with("g,")).count(), 3);
        assert!(summary.starts_with("10:00:02  accel"));
    }

    /// A CTR whose southern edge lies about 620 m north of where the synthetic
    /// flights start (47.0 N 11.0 E, heading north at 10 m/s).
    fn ctr_ahead() -> Arc<Vec<Airspace>> {
        let text = b"AC D\nAY CTR\nAN Ahead CTR\nAL GND\nAH FL100\n\
            DP 47:00:20 N 010:50:00 E\nDP 47:00:20 N 011:10:00 E\n\
            DP 47:10:00 N 011:10:00 E\nDP 47:10:00 N 010:50:00 E\n";
        Arc::new(flight_core::airspace::parse(text).airspaces)
    }

    #[test]
    fn warns_and_alarms_when_flying_towards_an_airspace() {
        let (mut processor, control) = processor();
        processor.set_airspaces(ctr_ahead());
        let mut seen = Vec::new();
        climb_simulation(50.0).run_fast(|event| {
            processor.handle(&event);
            if matches!(event, SensorEvent::Gps(_)) {
                seen.push(control.alert());
            }
        });
        // Near from the start (closer than 1 km), alarm in the last seconds.
        assert_eq!(seen[1], Alert::Near);
        assert_eq!(*seen.last().unwrap(), Alert::Alarm);

        let status = processor.status(50.0, true);
        let warning = &status.airspace_warnings[0];
        assert_eq!(warning.name, "Ahead CTR");
        assert_eq!(warning.category, "ctr");
        assert_eq!(warning.level, "alarm");
        assert!(
            (100.0..140.0).contains(&warning.horizontal_m),
            "{warning:?}"
        );
        assert_eq!(warning.vertical_side, "between");
        assert_eq!(
            (warning.lower.as_str(), warning.upper.as_str()),
            ("GND", "FL100")
        );
        let entry = warning.entry_in_s.unwrap();
        assert!((10.0..=14.0).contains(&entry), "{entry}");

        processor.silence();
        assert_eq!(control.alert(), Alert::None);
    }

    #[test]
    fn silenced_and_disabled_warnings_do_not_sound() {
        let (mut processor, control) = processor();
        processor.set_airspaces(ctr_ahead());
        let mut simulation = climb_simulation(20.0);
        simulation.run_fast(|event| processor.handle(&event));
        assert_eq!(control.alert(), Alert::Near);

        assert!(processor.acknowledge_warning(0));
        assert_eq!(control.alert(), Alert::None);
        assert!(processor.status(20.0, true).airspace_warnings[0].acknowledged);

        processor.set_warning_settings(WarningSettings {
            enabled: false,
            ..WarningSettings::default()
        });
        assert!(processor.status(20.0, true).airspace_warnings.is_empty());

        // Without airspaces nothing warns either.
        let (mut processor, control) = self::processor();
        climb_simulation(20.0).run_fast(|event| processor.handle(&event));
        assert_eq!(control.alert(), Alert::None);
    }

    #[test]
    fn agl_limits_use_the_terrain() {
        // An RMZ up to 1000 ft (305 m) above ground around the start; the flight climbs
        // from 1500 m, so it is inside over ground at 1300 m and far above at 900 m.
        let text = b"AC RMZ\nAN Ground RMZ\nAL GND\nAH 1000ft AGL\n\
            DP 46:50:00 N 010:50:00 E\nDP 46:50:00 N 011:10:00 E\n\
            DP 47:10:00 N 011:10:00 E\nDP 47:10:00 N 010:50:00 E\n";
        let airspaces = Arc::new(flight_core::airspace::parse(text).airspaces);
        for (ground_m, expected) in [(1300.0, Alert::Alarm), (900.0, Alert::None)] {
            let (mut processor, control) = processor();
            processor.set_airspaces(Arc::clone(&airspaces));
            processor.set_terrain(Arc::new(flight_core::terrain::FlatTerrain(ground_m)));
            climb_simulation(10.0).run_fast(|event| processor.handle(&event));
            assert_eq!(control.alert(), expected, "ground {ground_m}");
        }
    }

    #[test]
    fn warnings_end_without_gps() {
        use flight_core::sensor::AccelSample;
        let (mut processor, control) = processor();
        processor.set_airspaces(ctr_ahead());
        climb_simulation(20.0).run_fast(|event| processor.handle(&event));
        assert_eq!(control.alert(), Alert::Near);
        // The accelerometer goes on, the GPS stays silent (last fix at 20 s).
        let accel = |t: f64| {
            SensorEvent::Accel(AccelSample {
                time: Timestamp::from_secs(t),
                vertical_mps2: 0.0,
            })
        };
        processor.handle(&accel(45.0));
        assert_eq!(control.alert(), Alert::Near, "25 s without GPS");
        processor.handle(&accel(51.0));
        assert_eq!(control.alert(), Alert::None, "31 s without GPS");
        let status = processor.status(51.0, true);
        assert!(status.airspace_warnings.is_empty());
        assert!(status.summaries.last().unwrap().contains("no GPS"));
    }

    #[test]
    fn test_alert_overrides_the_warnings() {
        let (mut processor, control) = processor();
        processor.set_test_alert(Some(Alert::Alarm));
        assert_eq!(control.alert(), Alert::Alarm);
        processor.set_airspaces(ctr_ahead());
        climb_simulation(5.0).run_fast(|event| processor.handle(&event));
        assert_eq!(control.alert(), Alert::Alarm, "test sound stays");
        processor.set_test_alert(None);
        assert_eq!(control.alert(), Alert::Near, "back to the real warning");
    }

    fn glide_flight(
        segments: Vec<sensor_sim::synthetic::Segment>,
        wind: Option<(f64, f64)>,
    ) -> Simulation<sensor_sim::sources::SimGps> {
        let mut builder = SyntheticFlight::builder().start(47.665, 11.526, 1700.0);
        if let Some((from, speed)) = wind {
            builder = builder.wind(from, speed);
        }
        for segment in segments {
            builder = builder.segment(segment);
        }
        let start = UtcDateTime::new(
            Date::new(2026, 7, 28).unwrap(),
            TimeOfDay::new(10, 0, 0).unwrap(),
        );
        Simulation::synthetic(builder.build(), start, &SimConfig::default())
    }

    #[test]
    fn straight_glide_shows_the_glide_ratio() {
        use sensor_sim::synthetic::Segment;
        let (mut processor, _control) = processor();
        glide_flight(vec![Segment::straight(30.0, -1.25)], None)
            .run_fast(|event| processor.handle(&event));
        let ratio = processor.status(30.0, true).glide_ratio.unwrap();
        assert!((ratio - 8.0).abs() < 0.5, "ratio {ratio}");
    }

    #[test]
    fn circling_hides_the_glide_ratio() {
        use sensor_sim::synthetic::Segment;
        let (mut processor, _control) = processor();
        glide_flight(vec![Segment::circling(60.0, -1.0, 20.0)], None).run_fast(|event| {
            processor.handle(&event);
            if let SensorEvent::Gps(fix) = event
                && fix.time.as_secs() > 25.0
            {
                assert_eq!(processor.status(0.0, true).glide_ratio, None);
            }
        });
    }

    #[test]
    fn low_above_the_terrain_hides_the_glide_ratio() {
        use flight_core::terrain::FlatTerrain;
        use sensor_sim::synthetic::Segment;
        for (ground_m, shown) in [(1690.0, false), (1000.0, true)] {
            let (mut processor, _control) = processor();
            processor.set_terrain(Arc::new(FlatTerrain(ground_m)));
            glide_flight(vec![Segment::straight(30.0, -1.25)], None)
                .run_fast(|event| processor.handle(&event));
            assert_eq!(
                processor.status(30.0, true).glide_ratio.is_some(),
                shown,
                "ground {ground_m}"
            );
        }
    }

    #[test]
    fn landing_query_follows_a_shown_glide_ratio() {
        use sensor_sim::synthetic::Segment;
        let (mut processor, _control) = processor();
        glide_flight(vec![Segment::straight(30.0, -1.25)], None)
            .run_fast(|event| processor.handle(&event));
        let query = processor.take_landing_query().unwrap();
        assert!((query.glide_ratio - 8.0).abs() < 0.5);
        assert_eq!(processor.take_landing_query(), None, "handed out once");

        let (mut processor, _control) = self::processor();
        glide_flight(vec![Segment::circling(40.0, -1.0, 20.0)], None)
            .run_fast(|event| processor.handle(&event));
        assert_eq!(processor.take_landing_query(), None);
    }

    #[test]
    fn wind_appears_after_circling_in_wind() {
        use sensor_sim::synthetic::Segment;
        let (mut processor, _control) = processor();
        glide_flight(
            vec![
                Segment::straight(30.0, -1.25),
                Segment::circling(80.0, 1.0, 20.0),
            ],
            Some((270.0, 4.0)),
        )
        .run_fast(|event| processor.handle(&event));
        let wind = processor.status(110.0, true).wind.unwrap();
        assert!(
            (wind.from_deg - 270.0).abs() < 10.0,
            "from {}",
            wind.from_deg
        );
        assert!(
            (wind.speed_mps - 4.0).abs() < 0.7,
            "speed {}",
            wind.speed_mps
        );
        assert!(wind.stars >= 1);
    }

    #[test]
    fn changed_glide_window_applies_at_once() {
        use sensor_sim::synthetic::Segment;
        let settings = VarioSettings {
            damping_s: 0.0,
            glide_window_s: 60.0,
            ..VarioSettings::default()
        };
        let control = ToneControl::new(&settings);
        let mut processor = Processor::new(control, &settings);
        glide_flight(
            vec![
                Segment::straight(60.0, -1.25),
                Segment::straight(20.0, -2.5),
            ],
            None,
        )
        .run_fast(|event| processor.handle(&event));
        let before = processor.status(80.0, true).glide_ratio.unwrap();
        assert!(before > 5.0 && before < 7.5, "60 s window: {before}");
        processor.set_settings(&VarioSettings {
            glide_window_s: 10.0,
            ..settings
        });
        let after = processor.status(80.0, true).glide_ratio.unwrap();
        assert!((after - 4.0).abs() < 0.5, "10 s window: {after}");
    }

    /// Glide ratio shown after each GPS fix of the flight, as (fix time, ratio).
    fn shown_ratios(
        processor: &mut Processor,
        flight: &mut Simulation<sensor_sim::sources::SimGps>,
    ) -> Vec<(f64, Option<f64>)> {
        let mut shown = Vec::new();
        flight.run_fast(|event| {
            processor.handle(&event);
            if let SensorEvent::Gps(fix) = event {
                shown.push((fix.time.as_secs(), processor.status(0.0, true).glide_ratio));
            }
        });
        shown
    }

    #[test]
    fn after_circling_the_glide_ratio_waits_for_a_whole_straight_window() {
        use sensor_sim::synthetic::Segment;
        // 60 s climbing in circles, then a straight glide at ratio 8 through the air.
        for wind in [None, Some((90.0, 7.0))] {
            let (mut processor, _control) = processor();
            let mut flight = glide_flight(
                vec![
                    Segment::circling(60.0, 2.0, 20.0),
                    Segment::straight(30.0, -1.25),
                ],
                wind,
            );
            let shown = shown_ratios(&mut processor, &mut flight);
            let (end_s, end) = *shown.last().unwrap();
            let end = end.unwrap_or_else(|| panic!("{wind:?}: nothing at {end_s} s"));
            if wind.is_none() {
                assert!((end - 8.0).abs() < 0.5, "end {end}");
            }
            for (time_s, ratio) in shown {
                if time_s < 80.0 {
                    assert_eq!(ratio, None, "{wind:?} at {time_s} s");
                } else if let Some(ratio) = ratio {
                    assert!(
                        (ratio - end).abs() < 0.5,
                        "{wind:?} at {time_s} s: {ratio} vs {end}"
                    );
                }
            }
        }
    }

    #[test]
    fn course_jitter_after_circling_does_not_hide_the_glide_ratio_for_long() {
        use sensor_sim::synthetic::Segment;
        // After the circles the GPS course jumps ±3° every second (6°/s, above the turn
        // rate of the wind estimator); the positions stay those of a straight glide.
        let (mut processor, _control) = processor();
        let mut shown = Vec::new();
        let mut jitter = 3.0;
        glide_flight(
            vec![
                Segment::circling(60.0, 2.0, 20.0),
                Segment::straight(60.0, -1.25),
            ],
            None,
        )
        .run_fast(|event| {
            let event = match event {
                SensorEvent::Gps(fix) if fix.time.as_secs() > 61.0 => {
                    jitter = -jitter;
                    SensorEvent::Gps(GpsFix {
                        course_deg: fix.course_deg.map(|c| (c + jitter).rem_euclid(360.0)),
                        ..fix
                    })
                }
                other => other,
            };
            processor.handle(&event);
            if let SensorEvent::Gps(fix) = event {
                shown.push((fix.time.as_secs(), processor.status(0.0, true).glide_ratio));
            }
        });
        // One window (20 s) after the circling plus a few seconds, the glide is back.
        for (time_s, ratio) in shown.into_iter().filter(|(t, _)| *t >= 85.0) {
            let ratio = ratio.unwrap_or_else(|| panic!("nothing at {time_s} s"));
            assert!((ratio - 8.0).abs() < 0.5, "at {time_s} s: {ratio}");
        }
    }

    #[test]
    fn circling_while_sinking_in_strong_wind_hides_the_glide_ratio() {
        use sensor_sim::synthetic::Segment;
        // The wind is stronger than the airspeed: the ground track hardly curls up.
        let (mut processor, _control) = processor();
        let mut flight = glide_flight(
            vec![Segment::circling(120.0, -1.0, 20.0)],
            Some((0.0, 12.0)),
        );
        for (time_s, ratio) in shown_ratios(&mut processor, &mut flight) {
            assert_eq!(ratio, None, "at {time_s} s");
        }
        assert_eq!(processor.take_landing_query(), None);
    }

    #[test]
    fn losing_the_gps_hides_the_glide_ratio_after_three_seconds() {
        use flight_core::sensor::AccelSample;
        use sensor_sim::synthetic::Segment;
        let (mut processor, _control) = processor();
        let mut last_fix_s = 0.0;
        glide_flight(vec![Segment::straight(30.0, -1.25)], None).run_fast(|event| {
            if let SensorEvent::Gps(fix) = &event {
                last_fix_s = fix.time.as_secs();
            }
            processor.handle(&event);
        });
        assert!(processor.status(0.0, true).glide_ratio.is_some());
        assert!(processor.take_landing_query().is_some());

        // Only the accelerometer goes on.
        let accel = |t: f64| {
            SensorEvent::Accel(AccelSample {
                time: Timestamp::from_secs(t),
                vertical_mps2: 0.0,
            })
        };
        processor.handle(&accel(last_fix_s + 2.5));
        assert!(
            processor.status(0.0, true).glide_ratio.is_some(),
            "2.5 s without GPS"
        );
        processor.handle(&accel(last_fix_s + 3.5));
        assert_eq!(
            processor.status(0.0, true).glide_ratio,
            None,
            "3.5 s without GPS"
        );
        assert_eq!(processor.take_landing_query(), None);

        // The engine loop reports the age by its own clock when no sample arrives at all.
        let (mut processor, _control) = self::processor();
        glide_flight(vec![Segment::straight(30.0, -1.25)], None)
            .run_fast(|event| processor.handle(&event));
        processor.note_gps_age(Some(1.0));
        assert!(processor.status(0.0, true).glide_ratio.is_some());
        processor.note_gps_age(Some(3.5));
        assert_eq!(processor.status(0.0, true).glide_ratio, None);
    }

    #[test]
    fn a_2d_fix_hides_the_glide_ratio() {
        use flight_core::terrain::FlatTerrain;
        use sensor_sim::synthetic::Segment;
        let (mut processor, _control) = processor();
        processor.set_terrain(Arc::new(FlatTerrain(1000.0)));
        glide_flight(vec![Segment::straight(30.0, -1.25)], None).run_fast(|event| {
            let event = match event {
                SensorEvent::Gps(fix) => SensorEvent::Gps(GpsFix {
                    fix_3d: false,
                    ..fix
                }),
                other => other,
            };
            processor.handle(&event);
        });
        assert_eq!(processor.status(30.0, true).glide_ratio, None);
        assert_eq!(processor.take_landing_query(), None);
    }

    /// Radius in metres of the circles of [`thermal_flight`]: 8 m/s airspeed, 20 s per
    /// circle, so 8 · 20 / 2π.
    const CIRCLE_RADIUS_M: f64 = 8.0 * 20.0 / std::f64::consts::TAU;

    /// Like [`thermal_flight`], with the glide after the thermal lasting `glide_s`.
    fn thermal_flight_builder(
        wind_mps: f64,
        glide_s: f64,
    ) -> sensor_sim::synthetic::SyntheticFlightBuilder {
        use sensor_sim::synthetic::Thermal;
        // Heading north, a right circle has its centre `CIRCLE_RADIUS_M` east of where it
        // starts (300 m north of the start, in the frame of the air).
        SyntheticFlight::builder()
            .wind(270.0, wind_mps)
            .segment(Segment::straight(30.0, -1.0))
            .segment(Segment::circling(100.0, -1.0, 20.0))
            .segment(Segment::straight(glide_s, -1.0))
            .thermal(Thermal {
                north_m: 300.0,
                east_m: CIRCLE_RADIUS_M + 20.0,
                peak_mps: 3.0,
                radius_m: 50.0,
            })
    }

    /// 30 s glide north, 100 s of right circles whose centre lies 20 m west of the core
    /// of a thermal (peak 3 m/s on -1 m/s, radius 50 m), 120 s glide. Wind from the west.
    fn thermal_flight(wind_mps: f64) -> SyntheticFlight {
        thermal_flight_builder(wind_mps, 120.0).build()
    }

    /// All sensor events of a flight, in the order they arrive.
    fn events(flight: SyntheticFlight) -> Vec<SensorEvent> {
        let mut events = Vec::new();
        simulate(flight).run_fast(|event| events.push(event));
        events
    }

    /// Feeds the events after `from_s` up to and including `to_s`.
    fn feed(processor: &mut Processor, events: &[SensorEvent], from_s: f64, to_s: f64) {
        for event in events {
            let t = event.time().as_secs();
            if t > from_s && t <= to_s {
                processor.handle(event);
            }
        }
    }

    /// Flies `flight` up to `seconds` and returns the status there.
    fn run_until(processor: &mut Processor, flight: SyntheticFlight, seconds: f64) -> Status {
        feed(processor, &events(flight), f64::NEG_INFINITY, seconds);
        processor.status(seconds, true)
    }

    /// Like [`processor`], with the damping and the thermal settings given.
    fn thermal_processor(damping_s: f64, return_min: f64) -> Processor {
        let settings = VarioSettings {
            damping_s,
            thermal_return_min: return_min,
            ..VarioSettings::default()
        };
        Processor::new(ToneControl::new(&settings), &settings)
    }

    /// Direction (degrees true, 0..360) of the advised shift.
    fn shift_bearing_deg(view: &CircleViewInfo) -> f64 {
        let (east, north) = (view.shift_east_m.unwrap(), view.shift_north_m.unwrap());
        east.atan2(north).to_degrees().rem_euclid(360.0)
    }

    fn assert_shift_east(status: &Status, label: &str) {
        let view = status.thermal.as_ref().unwrap().view.as_ref().unwrap();
        assert!(view.circling, "{label}");
        assert_eq!(view.advice, "shift", "{label}: {view:?}");
        let bearing = shift_bearing_deg(view);
        assert!((bearing - 90.0).abs() <= 25.0, "{label}: bearing {bearing}");
    }

    #[test]
    fn no_thermal_info_on_the_ground() {
        let (mut processor, _) = processor();
        let standing = SyntheticFlight::builder()
            .segment(Segment::on_ground(60.0, 0.0))
            .build();
        assert_eq!(run_until(&mut processor, standing, 60.0).thermal, None);

        // The thermal flight, then standing: the landing (60 s calm without terrain)
        // ends the assistant.
        let (mut processor, _) = self::processor();
        let flight = thermal_flight_builder(0.0, 30.0)
            .segment(Segment::on_ground(90.0, 0.0))
            .build();
        let all = events(flight);
        feed(&mut processor, &all, f64::NEG_INFINITY, 150.0);
        assert!(processor.status(150.0, true).thermal.is_some());
        feed(&mut processor, &all, 150.0, 250.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Landed);
        assert_eq!(processor.status(250.0, true).thermal, None);
        // The landing reset both (the status would hide them anyway).
        assert_eq!(processor.thermal.view(), None);
        assert!(processor.thermal_memory.thermals().is_empty());

        // Never in the air (takeoff speed above the airspeed): never fed.
        let (mut processor, _) = self::processor();
        processor.set_settings(&VarioSettings {
            takeoff_speed_mps: 15.0,
            ..VarioSettings::default()
        });
        run_until(&mut processor, thermal_flight(0.0), 120.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Ready);
        assert_eq!(processor.thermal.view(), None);
        assert!(processor.thermal_memory.thermals().is_empty());
    }

    #[test]
    fn the_circle_view_appears_while_circling_and_advises_towards_the_core() {
        for wind in [0.0, 4.0] {
            let (mut processor, _) = processor();
            let status = run_until(&mut processor, thermal_flight(wind), 100.0);
            assert_shift_east(&status, &format!("wind {wind}"));
            let view = status.thermal.unwrap().view.unwrap();
            assert!(
                (15..=25).contains(&view.dots.len()),
                "wind {wind}: {} dots",
                view.dots.len()
            );
            for dot in &view.dots {
                assert!(dot.east_m.is_finite() && dot.north_m.is_finite());
                assert!(dot.climb_rate_mps.is_finite());
            }
            assert!(view.radius_m.is_finite() && view.heading_deg.is_finite());
        }
    }

    #[test]
    fn the_advice_holds_for_every_damping() {
        for damping_s in [0.0, 0.5, 2.0, 5.0] {
            let mut processor = thermal_processor(damping_s, 5.0);
            let status = run_until(&mut processor, thermal_flight(0.0), 100.0);
            assert_shift_east(&status, &format!("damping {damping_s}"));
        }
        // 10 s of damping also flattens the climb around the circle (here to a spread of
        // about 0.3 m/s, below the 0.5 m/s of an advice): "centred" is then right, but a
        // shift must never point elsewhere.
        let mut processor = thermal_processor(10.0, 5.0);
        let status = run_until(&mut processor, thermal_flight(0.0), 100.0);
        let view = status.thermal.unwrap().view.unwrap();
        match view.advice {
            "centred" => {}
            "shift" => {
                let bearing = shift_bearing_deg(&view);
                assert!(
                    (bearing - 90.0).abs() <= 25.0,
                    "damping 10: bearing {bearing}"
                );
            }
            other => panic!("damping 10: advice {other}"),
        }
        // The damping changed while running: the lag follows it. (Left at the 0 s of the
        // start, the advice would point about 120°, outside the tolerance.)
        let mut processor = thermal_processor(0.0, 5.0);
        processor.set_settings(&VarioSettings {
            damping_s: 2.0,
            ..VarioSettings::default()
        });
        let status = run_until(&mut processor, thermal_flight(0.0), 100.0);
        assert_shift_east(&status, "damping 2.0 set later");
    }

    #[test]
    fn the_view_holds_and_then_the_tiles_come_back() {
        let (mut processor, _) = processor();
        let all = events(thermal_flight(0.0));
        feed(&mut processor, &all, f64::NEG_INFINITY, 145.0);
        let view = processor.status(145.0, true).thermal.unwrap().view.unwrap();
        assert!(!view.circling);
        assert_eq!(view.advice, "none");
        assert_eq!((view.shift_east_m, view.shift_north_m), (None, None));
        feed(&mut processor, &all, 145.0, 165.0);
        assert_eq!(processor.status(165.0, true).thermal.unwrap().view, None);
    }

    /// The view of a status; panics without one.
    fn view_at(processor: &Processor, label: &str) -> CircleViewInfo {
        let thermal = processor.status(0.0, true).thermal;
        let thermal = thermal.unwrap_or_else(|| panic!("{label}: no thermal info"));
        thermal.view.unwrap_or_else(|| panic!("{label}: no view"))
    }

    /// Frozen without advice: what the picture shows while the GPS gives nothing usable.
    fn assert_frozen(processor: &Processor, label: &str) {
        let view = view_at(processor, label);
        assert!(!view.circling, "{label}");
        assert_eq!(view.advice, "none", "{label}");
        assert_eq!(
            (view.shift_east_m, view.shift_north_m),
            (None, None),
            "{label}"
        );
        assert_eq!(
            processor.status(0.0, true).thermal.unwrap().back,
            None,
            "{label}"
        );
    }

    /// 30 s glide north, then 200 s of right circles beside the core of
    /// [`thermal_flight`], in calm air.
    fn long_thermal_flight() -> SyntheticFlight {
        use sensor_sim::synthetic::Thermal;
        SyntheticFlight::builder()
            .segment(Segment::straight(30.0, -1.0))
            .segment(Segment::circling(200.0, -1.0, 20.0))
            .thermal(Thermal {
                north_m: 300.0,
                east_m: CIRCLE_RADIUS_M + 20.0,
                peak_mps: 3.0,
                radius_m: 50.0,
            })
            .build()
    }

    #[test]
    fn losing_the_gps_while_circling_ends_the_advice_and_then_the_picture() {
        let (mut processor, _) = processor();
        let all = events(long_thermal_flight());
        feed(&mut processor, &all, f64::NEG_INFINITY, 100.0);
        assert_shift_east(&processor.status(100.0, true), "before");
        let thermals = processor.status(100.0, true).thermal.unwrap().thermals;
        assert!(!thermals.is_empty());

        // From 100 s on only the vario's sensors go on.
        let others: Vec<SensorEvent> = all
            .iter()
            .filter(|event| !matches!(event, SensorEvent::Gps(_)))
            .copied()
            .collect();
        feed(&mut processor, &others, 100.0, 102.5);
        assert_eq!(view_at(&processor, "2.5 s").advice, "shift");
        feed(&mut processor, &others, 102.5, 103.5);
        assert_frozen(&processor, "3.5 s without GPS");
        // The hold time (20 s) after the last fix: still there, frozen; then gone.
        feed(&mut processor, &others, 103.5, 120.0);
        assert_frozen(&processor, "20 s without GPS");
        feed(&mut processor, &others, 120.0, 121.0);
        let thermal = processor.status(121.0, true).thermal.unwrap();
        assert_eq!(thermal.view, None, "21 s without GPS");
        assert_eq!(
            thermal.thermals.len(),
            thermals.len(),
            "the map keeps its thermals"
        );

        // The engine loop's own clock, when no sample arrives at all: the same.
        let (mut processor, _) = self::processor();
        feed(&mut processor, &all, f64::NEG_INFINITY, 100.0);
        processor.note_gps_age(Some(3.5));
        assert_frozen(&processor, "3.5 s by the engine's clock");
        processor.note_gps_age(Some(21.0));
        assert_eq!(processor.status(0.0, true).thermal.unwrap().view, None);
    }

    #[test]
    fn fixes_that_turn_2d_end_the_advice_at_once_and_then_the_picture() {
        let (mut processor, _) = processor();
        let all: Vec<SensorEvent> = events(long_thermal_flight())
            .into_iter()
            .map(|event| match event {
                SensorEvent::Gps(fix) if fix.time.as_secs() > 100.0 => SensorEvent::Gps(GpsFix {
                    fix_3d: false,
                    ..fix
                }),
                other => other,
            })
            .collect();
        feed(&mut processor, &all, f64::NEG_INFINITY, 100.0);
        assert_shift_east(&processor.status(100.0, true), "before");
        feed(&mut processor, &all, 100.0, 101.0);
        assert_frozen(&processor, "the first 2D fix");
        feed(&mut processor, &all, 101.0, 120.0);
        assert_frozen(&processor, "20 s of 2D fixes");
        feed(&mut processor, &all, 120.0, 121.0);
        assert_eq!(processor.status(121.0, true).thermal.unwrap().view, None);
    }

    #[test]
    fn after_a_gps_outage_the_assistant_starts_again_without_the_old_dots() {
        let (mut processor, _) = processor();
        // No fixes from 100 s to 125 s (longer than the hold time of 20 s).
        let all: Vec<SensorEvent> = events(long_thermal_flight())
            .into_iter()
            .filter(|event| match event {
                SensorEvent::Gps(fix) => !(100.0..125.0).contains(&fix.time.as_secs()),
                _ => true,
            })
            .collect();
        feed(&mut processor, &all, f64::NEG_INFINITY, 124.0);
        assert_eq!(processor.status(124.0, true).thermal.unwrap().view, None);

        // Back at 125 s: the picture after 270° (15 s), the advice after a full circle
        // (20 s), both from the fixes after the gap only.
        let mut first_advice_s = None;
        for event in all.iter().filter(|event| event.time().as_secs() >= 125.0) {
            processor.handle(event);
            let t = event.time().as_secs();
            if t > 170.0 {
                break;
            }
            // Looked at after each fix (the other sensors come before the fix of a second).
            if !matches!(event, SensorEvent::Gps(_)) {
                continue;
            }
            let Some(view) = processor.status(t, true).thermal.unwrap().view else {
                assert!(t < 125.0 + 15.0, "no picture at {t} s");
                continue;
            };
            assert!(t >= 125.0 + 14.0, "a picture at {t} s");
            if view.advice != "none" && first_advice_s.is_none() {
                first_advice_s = Some(t);
                // One circle of dots after the gap, none from before it.
                assert!(view.dots.len() <= 21, "{} dots at {t} s", view.dots.len());
            }
        }
        let first = first_advice_s.expect("advice again");
        assert!(
            (125.0 + 19.0..=125.0 + 22.0).contains(&first),
            "first advice at {first} s"
        );
        assert_shift_east(&processor.status(170.0, true), "after the outage");
    }

    #[test]
    fn in_wind_the_advice_points_at_the_core_before_the_wind_is_known() {
        // The GPS speed jumps by ±3 m/s from fix to fix after the takeoff glide: the wind
        // estimate rejects every circle (the velocities fit no circle), so `status.wind`
        // stays empty. The assistant takes the drift from its own circle.
        let (mut processor, _) = processor();
        let mut jump = 3.0;
        let mut checked = 0;
        for event in events(thermal_flight(4.0)) {
            let event = match event {
                SensorEvent::Gps(fix) if fix.time.as_secs() > 30.0 => {
                    jump = -jump;
                    SensorEvent::Gps(GpsFix {
                        ground_speed_mps: fix.ground_speed_mps.map(|speed| speed + jump),
                        ..fix
                    })
                }
                other => other,
            };
            processor.handle(&event);
            let t = event.time().as_secs();
            if matches!(event, SensorEvent::Gps(_)) && (55.0..=130.0).contains(&t) {
                let status = processor.status(t, true);
                assert_eq!(status.wind, None, "{t} s");
                assert_shift_east(&status, &format!("{t} s"));
                checked += 1;
            }
        }
        assert!(checked >= 70, "{checked} fixes checked");
    }

    #[test]
    fn back_to_the_thermal_shows_after_leaving_and_ends_after_the_set_time() {
        let (mut processor, _) = processor();
        let thermal = run_until(&mut processor, thermal_flight(0.0), 145.0)
            .thermal
            .unwrap();
        let back = thermal.back.unwrap();
        assert!(back.distance_m > 50.0, "{back:?}");
        assert!(back.mean_climb_mps > 0.5, "{back:?}");
        assert_eq!(thermal.thermals.len(), 1);

        // Two minutes: shown until 120 s after the last circle (130 s), then gone; the
        // point on the map stays.
        let mut processor = thermal_processor(0.0, 2.0);
        let all = events(thermal_flight_builder(0.0, 200.0).build());
        feed(&mut processor, &all, f64::NEG_INFINITY, 245.0);
        assert!(
            processor
                .status(245.0, true)
                .thermal
                .unwrap()
                .back
                .is_some()
        );
        feed(&mut processor, &all, 245.0, 255.0);
        let thermal = processor.status(255.0, true).thermal.unwrap();
        assert_eq!(thermal.back, None);
        assert_eq!(thermal.thermals.len(), 1);

        // Switched off: never shown.
        let mut processor = thermal_processor(0.0, 0.0);
        for event in events(thermal_flight(0.0)) {
            processor.handle(&event);
            if let Some(thermal) = processor.status(0.0, true).thermal {
                assert_eq!(thermal.back, None, "at {} s", event.time().as_secs());
            }
        }
    }

    #[test]
    fn the_thermal_point_drifts_with_the_wind() {
        let (mut processor, _) = processor();
        let all = events(thermal_flight(4.0));
        feed(&mut processor, &all, f64::NEG_INFINITY, 150.0);
        let before = processor.status(150.0, true).thermal.unwrap().thermals[0].clone();
        feed(&mut processor, &all, 150.0, 200.0);
        let after = processor.status(200.0, true).thermal.unwrap().thermals[0].clone();
        let east_m = (after.longitude_deg - before.longitude_deg).to_radians()
            * flight_core::geo::EARTH_RADIUS_M
            * before.latitude_deg.to_radians().cos();
        let speed = east_m / 50.0;
        assert!((speed - 4.0).abs() <= 0.5, "{speed} m/s east");
    }

    #[test]
    fn switching_the_assistant_off_and_on_starts_from_nothing() {
        let (mut processor, _) = processor();
        let all = events(thermal_flight(0.0));
        feed(&mut processor, &all, f64::NEG_INFINITY, 100.0);
        let on = VarioSettings {
            damping_s: 0.0,
            tone_after_takeoff: false,
            ..VarioSettings::default()
        };
        assert!(
            processor
                .status(100.0, true)
                .thermal
                .unwrap()
                .view
                .is_some()
        );

        processor.set_settings(&VarioSettings {
            assistant_enabled: false,
            ..on
        });
        assert_eq!(processor.status(100.0, true).thermal, None);
        // While off, nothing is fed.
        feed(&mut processor, &all, 100.0, 105.0);
        assert_eq!(processor.thermal.view(), None);

        processor.set_settings(&on);
        let thermal = processor.status(105.0, true).thermal.unwrap();
        assert_eq!(thermal.view, None);
        assert!(thermal.thermals.is_empty());
        // Circling on, the picture needs 270° again: none of the old dots come back.
        feed(&mut processor, &all, 105.0, 115.0);
        assert_eq!(processor.status(115.0, true).thermal.unwrap().view, None);
    }

    #[test]
    fn a_second_flight_starts_without_the_thermals_of_the_first() {
        let (mut processor, _) = processor();
        // The thermal flight, 120 s standing (landing after 60 s calm), a second launch.
        let flight = thermal_flight_builder(0.0, 30.0)
            .segment(Segment::on_ground(120.0, 0.0))
            .segment(Segment::straight(30.0, -1.0))
            .build();
        let all = events(flight);
        feed(&mut processor, &all, f64::NEG_INFINITY, 150.0);
        assert_eq!(
            processor
                .status(150.0, true)
                .thermal
                .unwrap()
                .thermals
                .len(),
            1
        );
        feed(&mut processor, &all, 150.0, 270.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Landed);
        assert!(processor.thermal_memory.thermals().is_empty(), "landing");
        // Something left in the memory on the ground is gone with the next takeoff.
        processor
            .thermal_memory
            .note_circle(flight_core::thermal::CircleSummary {
                time_s: 260.0,
                latitude_deg: 47.0,
                longitude_deg: 11.0,
                altitude_m: 1500.0,
                mean_climb_mps: 2.0,
            });

        feed(&mut processor, &all, 270.0, 310.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Airborne);
        let thermal = processor.status(310.0, true).thermal.unwrap();
        assert!(thermal.thermals.is_empty(), "{thermal:?}");
        assert_eq!(thermal.back, None);
        assert_eq!(thermal.view, None);
    }

    #[test]
    fn the_wind_estimate_is_unchanged_by_the_assistant() {
        let (mut with, _) = processor();
        let mut without = thermal_processor(0.0, 5.0);
        without.set_settings(&VarioSettings {
            damping_s: 0.0,
            assistant_enabled: false,
            ..VarioSettings::default()
        });
        let wind_with = run_until(&mut with, thermal_flight(4.0), 120.0).wind;
        let wind_without = run_until(&mut without, thermal_flight(4.0), 120.0).wind;
        assert!(wind_with.is_some());
        assert_eq!(wind_with, wind_without);
    }

    // ---- Thermal points ----

    /// Stands in for the engine loop and the choosing thread: carries out the processor's
    /// jobs at once, in order, with the state the thread holds, and hands the result
    /// back as the loop does.
    struct ChooserLoop {
        state: crate::hotspot_worker::HotspotState,
        terrain: flight_core::terrain::FlatTerrain,
        result: Option<HotspotResult>,
        /// The thread hangs: jobs are taken but never answered, the last result stays.
        hung: bool,
    }

    impl ChooserLoop {
        fn new(ground_m: f64) -> Self {
            ChooserLoop {
                state: crate::hotspot_worker::HotspotState::new(),
                terrain: flight_core::terrain::FlatTerrain(ground_m),
                result: None,
                hung: false,
            }
        }

        fn step(&mut self, processor: &mut Processor) {
            for job in processor.take_hotspot_jobs() {
                if self.hung {
                    continue;
                }
                if job == HotspotJob::Reset {
                    self.result = None;
                }
                if let Some(point) = self.state.apply(job, &self.terrain) {
                    self.result = point;
                }
            }
            if processor.shows_hotspots() {
                processor.set_next_hotspot(self.result);
            } else {
                self.result = None;
                processor.set_next_hotspot(None);
            }
        }
    }

    /// Settings of the thermal point tests: thermal assistant and thermal points on.
    fn hotspot_settings() -> VarioSettings {
        VarioSettings {
            damping_s: 0.0,
            tone_after_takeoff: false,
            hotspots_enabled: true,
            ..VarioSettings::default()
        }
    }

    /// A processor with these settings over flat ground at `ground_m`, with these layers.
    fn hotspot_processor(
        settings: &VarioSettings,
        ground_m: f64,
        layers: Vec<HotspotLayer>,
    ) -> Processor {
        let mut processor = Processor::new(ToneControl::new(settings), settings);
        processor.set_terrain(Arc::new(flight_core::terrain::FlatTerrain(ground_m)));
        processor.set_hotspot_layers(layers);
        processor
    }

    fn layer(key: &str, points: Vec<Hotspot>) -> HotspotLayer {
        HotspotLayer {
            key: key.to_owned(),
            points: Arc::new(points),
        }
    }

    /// A thermal point `north_m` and `east_m` from a fix.
    fn point_from(fix: &GpsFix, north_m: f64, east_m: f64) -> Hotspot {
        let (latitude_deg, longitude_deg) =
            geo::offset_position(fix.latitude_deg, fix.longitude_deg, north_m, east_m);
        Hotspot {
            latitude_deg,
            longitude_deg,
            probability: 0.3,
        }
    }

    /// The last fix of `events` at or before `time_s`.
    fn fix_at(events: &[SensorEvent], time_s: f64) -> GpsFix {
        events
            .iter()
            .filter_map(|event| match event {
                SensorEvent::Gps(fix) if fix.time.as_secs() <= time_s => Some(*fix),
                _ => None,
            })
            // The last one: `next_back` takes it from the end, without walking the list.
            .next_back()
            .expect("a fix")
    }

    fn sim_events(mut simulation: Simulation<sensor_sim::sources::SimGps>) -> Vec<SensorEvent> {
        let mut events = Vec::new();
        simulation.run_fast(|event| events.push(event));
        events
    }

    /// Feeds the events after `from_s` up to and including `to_s`, with the engine loop's
    /// step after each fix.
    fn fly(
        processor: &mut Processor,
        chooser: &mut ChooserLoop,
        events: &[SensorEvent],
        from_s: f64,
        to_s: f64,
    ) {
        for event in events {
            let t = event.time().as_secs();
            if t > from_s && t <= to_s {
                processor.handle(event);
                if matches!(event, SensorEvent::Gps(_)) {
                    chooser.step(processor);
                }
            }
        }
    }

    fn next_of(processor: &Processor) -> Option<NextInfo> {
        processor.status(0.0, true).thermal.and_then(|t| t.next)
    }

    fn assert_next_is(processor: &Processor, point: &Hotspot, label: &str) -> NextInfo {
        let next = next_of(processor).unwrap_or_else(|| panic!("{label}: no point"));
        assert_eq!(
            (next.latitude_deg, next.longitude_deg),
            (point.latitude_deg, point.longitude_deg),
            "{label}"
        );
        next
    }

    fn has_choice(jobs: &[HotspotJob]) -> bool {
        jobs.iter().any(|job| matches!(job, HotspotJob::Choose(_)))
    }

    /// 60 s straight glide north at ratio 8 from 1700 m, 1000 m above the ground.
    fn sixty_s_glide() -> Vec<SensorEvent> {
        sim_events(glide_flight(vec![Segment::straight(60.0, -1.25)], None))
    }

    #[test]
    fn a_reachable_point_is_shown_in_the_glide() {
        let all = sixty_s_glide();
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let mut processor = hotspot_processor(
            &hotspot_settings(),
            700.0,
            vec![layer("jul_10", vec![target])],
        );
        let mut chooser = ChooserLoop::new(700.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
        let next = assert_next_is(&processor, &target, "60 s");
        assert!((next.distance_m - 2000.0).abs() <= 50.0, "{next:?}");
        let thermal = processor.status(60.0, true).thermal.unwrap();
        assert_eq!(thermal.hotspot_layer.as_deref(), Some("jul_10"));
    }

    #[test]
    fn no_point_on_the_ground_while_circling_or_with_the_setting_off() {
        // Standing at launch (the ground 1 m below): nothing is chosen, nothing shown.
        let standing = sim_events(glide_flight(vec![Segment::on_ground(60.0, 0.0)], None));
        let target = point_from(&fix_at(&standing, 0.0), 2000.0, 0.0);
        let layers = || vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 1699.0, layers());
        let mut chooser = ChooserLoop::new(1699.0);
        for event in &standing {
            processor.handle(event);
            assert!(!has_choice(&processor.take_hotspot_jobs()));
            assert_eq!(processor.status(0.0, true).thermal, None);
        }
        chooser.step(&mut processor);
        assert_eq!(processor.status(60.0, true).thermal, None);

        // A glide, then circling: the point goes while circling.
        let all = sim_events(glide_flight(
            vec![
                Segment::straight(60.0, -1.25),
                Segment::circling(60.0, -1.0, 20.0),
            ],
            None,
        ));
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let layers = || vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers());
        let mut chooser = ChooserLoop::new(700.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
        assert_next_is(&processor, &target, "before circling");
        let mut circling_fixes = 0;
        for event in all.iter().filter(|e| e.time().as_secs() > 60.0) {
            processor.handle(event);
            if matches!(event, SensorEvent::Gps(_)) {
                chooser.step(&mut processor);
                if processor.thermal.is_circling() {
                    circling_fixes += 1;
                    let t = event.time().as_secs();
                    assert_eq!(next_of(&processor), None, "circling at {t} s");
                }
            }
        }
        assert!(circling_fixes >= 40, "{circling_fixes} fixes circling");

        // The setting off: never a choice, never a point, no layer.
        let all = sixty_s_glide();
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        for settings in [
            VarioSettings {
                hotspots_enabled: false,
                ..hotspot_settings()
            },
            VarioSettings {
                assistant_enabled: false,
                ..hotspot_settings()
            },
        ] {
            let layers = vec![layer("jul_10", vec![target])];
            let mut processor = hotspot_processor(&settings, 700.0, layers);
            let mut chooser = ChooserLoop::new(700.0);
            for event in &all {
                processor.handle(event);
                assert!(!has_choice(&processor.take_hotspot_jobs()));
                chooser.step(&mut processor);
                if let Some(thermal) = processor.status(0.0, true).thermal {
                    assert_eq!(thermal.next, None);
                    assert_eq!(thermal.hotspot_layer, None);
                }
            }
            assert_eq!(processor.flight_info().phase, FlightPhase::Airborne);
        }
    }

    #[test]
    fn without_a_wind_estimate_only_points_near_the_course_are_shown() {
        let all = sixty_s_glide();
        let end = fix_at(&all, 60.0);
        for (target, shown) in [
            (point_from(&end, 2000.0, 0.0), true),
            (point_from(&end, 0.0, 2000.0), false),
        ] {
            let layers = vec![layer("jul_10", vec![target])];
            let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers);
            let mut chooser = ChooserLoop::new(700.0);
            fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
            assert_eq!(processor.status(60.0, true).wind, None);
            assert_eq!(next_of(&processor).is_some(), shown, "{target:?}");
        }
    }

    /// 30 s glide north, 80 s circling at +1 m/s, 40 s glide, in wind from the west; from
    /// 1700 m over ground at 1100 m.
    fn circling_in_wind(wind_mps: f64) -> Vec<SensorEvent> {
        sim_events(glide_flight(
            vec![
                Segment::straight(30.0, -1.25),
                Segment::circling(80.0, 1.0, 20.0),
                Segment::straight(40.0, -1.25),
            ],
            Some((270.0, wind_mps)),
        ))
    }

    #[test]
    fn with_a_wind_estimate_a_point_against_strong_wind_is_not_shown() {
        // A point 2 km upwind of where the flight in strong wind ends.
        let target = point_from(&fix_at(&circling_in_wind(6.0), 150.0), 0.0, -2000.0);
        for (wind_mps, shown) in [(0.0, true), (6.0, false)] {
            let all = circling_in_wind(wind_mps);
            let layers = vec![layer("jul_10", vec![target])];
            let mut processor = hotspot_processor(&hotspot_settings(), 1100.0, layers);
            let mut chooser = ChooserLoop::new(1100.0);
            fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 150.0);
            let status = processor.status(150.0, true);
            assert!(status.wind.is_some(), "wind {wind_mps}: no estimate");
            let next = status.thermal.unwrap().next;
            assert_eq!(next.is_some(), shown, "wind {wind_mps}: {next:?}");
        }
    }

    #[test]
    fn switching_the_points_off_in_flight_removes_the_point_at_once() {
        let all = sim_events(glide_flight(vec![Segment::straight(90.0, -1.25)], None));
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let layers = vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers);
        let mut chooser = ChooserLoop::new(700.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
        assert_next_is(&processor, &target, "on");

        processor.set_settings(&VarioSettings {
            hotspots_enabled: false,
            ..hotspot_settings()
        });
        let thermal = processor.status(60.0, true).thermal.unwrap();
        assert_eq!(thermal.next, None, "at once");
        assert_eq!(thermal.hotspot_layer, None);
        fly(&mut processor, &mut chooser, &all, 60.0, 65.0);
        assert_eq!(next_of(&processor), None, "while off");

        processor.set_settings(&hotspot_settings());
        fly(&mut processor, &mut chooser, &all, 65.0, 70.0);
        assert_next_is(&processor, &target, "on again");
    }

    /// Two flights north from 47° N 11° E over ground at 999 m, with a landing between:
    /// 30 s standing, 70 s climbing at 8 m/s (takeoff), 50 s glide at ratio 8 (100 s to
    /// 150 s), 62 s down at 8 m/s, 60 s standing (landing), the same climb and a 40 s glide
    /// (342 s to 382 s).
    fn two_flights() -> Vec<SensorEvent> {
        sim_events(simulate(
            SyntheticFlight::builder()
                .start(47.0, 11.0, 1000.0)
                .segment(Segment::on_ground(30.0, 0.0))
                .segment(Segment::straight(70.0, 8.0))
                .segment(Segment::straight(50.0, -1.25))
                .segment(Segment::straight(62.0, -8.0))
                .segment(Segment::on_ground(60.0, 0.0))
                .segment(Segment::straight(70.0, 8.0))
                .segment(Segment::straight(40.0, -1.25))
                .build(),
        ))
    }

    #[test]
    fn the_layer_is_fixed_at_takeoff() {
        let all = two_flights();
        let start = fix_at(&all, 0.0);
        // A has no point within 15 km of the takeoff, B has one ahead of the first glide.
        let far = point_from(&start, 100_000.0, 0.0);
        let p = point_from(&start, 3000.0, 0.0);
        // C, given in flight: a point the first glide would take at once (it is much
        // nearer than P), and one ahead of the second glide.
        let q1 = point_from(&start, 2000.0, 0.0);
        let q2 = point_from(&start, 4400.0, 0.0);

        let layers = vec![layer("A", vec![far]), layer("B", vec![p])];
        let mut processor = hotspot_processor(&hotspot_settings(), 999.0, layers);
        let mut chooser = ChooserLoop::new(999.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 140.0);
        assert_next_is(&processor, &p, "first glide");
        let layer_of =
            |processor: &Processor| processor.status(0.0, true).thermal.unwrap().hotspot_layer;
        assert_eq!(layer_of(&processor).as_deref(), Some("B"));

        processor.set_hotspot_layers(vec![layer("C", vec![q1, q2])]);
        fly(&mut processor, &mut chooser, &all, 140.0, 148.0);
        assert_next_is(&processor, &p, "after the new list");
        assert_eq!(layer_of(&processor).as_deref(), Some("B"));

        fly(&mut processor, &mut chooser, &all, 148.0, 270.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Landed);
        assert_eq!(processor.status(270.0, true).thermal, None);
        fly(&mut processor, &mut chooser, &all, 270.0, 382.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Airborne);
        assert_eq!(layer_of(&processor).as_deref(), Some("C"));
        assert_next_is(&processor, &q2, "second glide");
    }

    #[test]
    fn a_point_of_a_chooser_that_stopped_answering_goes_after_5_s() {
        let all = sim_events(glide_flight(vec![Segment::straight(90.0, -1.25)], None));
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let layers = vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers);
        let mut chooser = ChooserLoop::new(700.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
        assert_next_is(&processor, &target, "answering");
        let answered_s = chooser.result.unwrap().fix_time_s;
        assert!(answered_s > 59.0, "{answered_s}");

        // From now on the thread answers nothing; its last result stands.
        chooser.hung = true;
        fly(&mut processor, &mut chooser, &all, 60.0, answered_s + 5.0);
        assert_next_is(&processor, &target, "5 s after the last answer");
        fly(
            &mut processor,
            &mut chooser,
            &all,
            answered_s + 5.0,
            answered_s + 6.0,
        );
        assert_eq!(next_of(&processor), None, "6 s after the last answer");
        fly(&mut processor, &mut chooser, &all, answered_s + 6.0, 75.0);
        assert_eq!(next_of(&processor), None, "later");

        // It answers again: the point is back.
        chooser.hung = false;
        fly(&mut processor, &mut chooser, &all, 75.0, 80.0);
        assert_next_is(&processor, &target, "answering again");
    }

    #[test]
    fn layers_that_arrive_after_a_takeoff_without_points_are_used() {
        let all = sixty_s_glide();
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let far = point_from(&fix_at(&all, 0.0), 100_000.0, 0.0);
        // Nothing near the takeoff: no list at all, or one with a point far away.
        for before in [Vec::new(), vec![layer("far", vec![far])]] {
            let mut processor = hotspot_processor(&hotspot_settings(), 700.0, before);
            let mut chooser = ChooserLoop::new(700.0);
            fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 30.0);
            assert_eq!(processor.flight_info().phase, FlightPhase::Airborne);
            let thermal = processor.status(30.0, true).thermal.unwrap();
            assert_eq!(thermal.hotspot_layer, None);
            assert_eq!(thermal.next, None);

            // The stored points reach the engine in the air (the app hands them over
            // without the ground): the flight takes them.
            processor.set_hotspot_layers(vec![layer("jul_10", vec![target])]);
            fly(&mut processor, &mut chooser, &all, 30.0, 60.0);
            assert_next_is(&processor, &target, "after the list came");
            let thermal = processor.status(60.0, true).thermal.unwrap();
            assert_eq!(thermal.hotspot_layer.as_deref(), Some("jul_10"));
        }
    }

    #[test]
    fn circling_is_noted_only_while_the_flight_has_a_layer() {
        let all = sim_events(glide_flight(
            vec![
                Segment::straight(30.0, -1.25),
                Segment::circling(60.0, -1.0, 20.0),
            ],
            None,
        ));
        let circling_notes = |processor: &mut Processor| {
            let mut notes = 0;
            for event in &all {
                processor.handle(event);
                notes += processor
                    .take_hotspot_jobs()
                    .iter()
                    .filter(|job| matches!(job, HotspotJob::Circling { .. }))
                    .count();
            }
            notes
        };
        // No points anywhere: nothing piles up.
        let mut without = hotspot_processor(&hotspot_settings(), 700.0, Vec::new());
        assert_eq!(circling_notes(&mut without), 0);
        // With a layer they are noted (they tick points off).
        let near = point_from(&fix_at(&all, 0.0), 2000.0, 0.0);
        let mut with = hotspot_processor(
            &hotspot_settings(),
            700.0,
            vec![layer("jul_10", vec![near])],
        );
        assert!(circling_notes(&mut with) >= 40);
    }

    /// Two flights north from 47° N 11° E over ground at 999 m, each with two circles in
    /// calm air (a wind estimate, so the reach holds in every direction): 30 s standing,
    /// 70 s climbing at 8 m/s, 40 s circling (100 s to 140 s), 100 s glide at ratio 8 (to
    /// 240 s), 54 s down, 60 s standing (landing), the same climb and circles, 30 s glide
    /// (464 s to 494 s).
    fn two_flights_with_circles() -> Vec<SensorEvent> {
        sim_events(simulate(
            SyntheticFlight::builder()
                .start(47.0, 11.0, 1000.0)
                .segment(Segment::on_ground(30.0, 0.0))
                .segment(Segment::straight(70.0, 8.0))
                .segment(Segment::circling(40.0, 0.0, 20.0))
                .segment(Segment::straight(100.0, -1.25))
                .segment(Segment::straight(54.0, -8.0))
                .segment(Segment::on_ground(60.0, 0.0))
                .segment(Segment::straight(70.0, 8.0))
                .segment(Segment::circling(40.0, 0.0, 20.0))
                .segment(Segment::straight(30.0, -1.25))
                .build(),
        ))
    }

    #[test]
    fn a_second_flight_starts_without_ticked_off_points() {
        let all = two_flights_with_circles();
        // 200 m east of the first glide: passed (and ticked off) at about 190 s.
        let target = point_from(&fix_at(&all, 0.0), 1200.0, 200.0);
        let layers = vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 999.0, layers);
        let mut chooser = ChooserLoop::new(999.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 160.0);
        assert!(processor.status(160.0, true).wind.is_some());
        assert_next_is(&processor, &target, "before passing");
        // Once passed, it stays away, although it is again farther than 300 m and in
        // reach (the glide goes on to 240 s).
        for event in all
            .iter()
            .filter(|e| (160.0..=240.0).contains(&e.time().as_secs()))
        {
            processor.handle(event);
            if matches!(event, SensorEvent::Gps(_)) {
                chooser.step(&mut processor);
            }
        }
        let fix = processor.last_fix.unwrap();
        let away = geo::distance_m(
            fix.latitude_deg,
            fix.longitude_deg,
            target.latitude_deg,
            target.longitude_deg,
        );
        assert!(away > 400.0, "{away} m away");
        assert_eq!(next_of(&processor), None, "after passing");

        // The second flight, within the 10 minutes, starts without the tick.
        fly(&mut processor, &mut chooser, &all, 240.0, 494.0);
        assert_eq!(processor.flight_info().phase, FlightPhase::Airborne);
        assert!(processor.phase.takeoff_time_s().unwrap() > 300.0);
        assert_next_is(&processor, &target, "second flight");
    }

    /// [`thermal_flight_builder`] in 2 m/s wind from the west, with or without the
    /// thermal (without it the circles sink at 1 m/s and leave no thermal).
    fn thermal_flight_with(lift: bool) -> SyntheticFlight {
        if lift {
            return thermal_flight_builder(2.0, 120.0).build();
        }
        SyntheticFlight::builder()
            .wind(270.0, 2.0)
            .segment(Segment::straight(30.0, -1.0))
            .segment(Segment::circling(100.0, -1.0, 20.0))
            .segment(Segment::straight(120.0, -1.0))
            .build()
    }

    #[test]
    fn a_point_at_a_thermal_of_this_flight_is_not_shown() {
        // The circles start about 300 m north of the start and 60 m east of it (the wind,
        // 2 m/s from the west, carried the glider); the first full circle in the thermal
        // is noted about 140 m east of the start. P lies 290 m west of the start, so about
        // 430 m from where the glider circled, but more than 300 m from every circle and
        // from the track. The remembered thermal drifts on to the east, away from P (more
        // than 500 m): P must be kept out by the place of the circles, not by the drifted
        // thermal. Q lies farther out (about 890 m from the circles).
        let start = fix_at(&events(thermal_flight_with(true)), 0.0);
        let p = point_from(&start, 300.0, -290.0);
        let q = point_from(&start, 300.0, -750.0);
        for (lift, expected) in [(false, p), (true, q)] {
            let layers = vec![layer("jul_10", vec![p, q])];
            let mut processor = hotspot_processor(&hotspot_settings(), 900.0, layers);
            let mut chooser = ChooserLoop::new(900.0);
            let all = events(thermal_flight_with(lift));
            fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 200.0);
            let thermal = processor.status(200.0, true).thermal.unwrap();
            assert_eq!(thermal.thermals.is_empty(), !lift);
            if lift {
                let drifted = &thermal.thermals[0];
                let apart = geo::distance_m(
                    drifted.latitude_deg,
                    drifted.longitude_deg,
                    p.latitude_deg,
                    p.longitude_deg,
                );
                assert!(apart > 500.0, "the drifted thermal is {apart} m from P");
            }
            assert_next_is(&processor, &expected, &format!("lift {lift}"));
        }
    }

    #[test]
    fn a_thermal_of_this_flight_stays_known_when_the_points_are_switched_on_later() {
        // As above with lift: P lies about 430 m from where the glider circled (30 s to
        // 130 s), Q farther out. The thermal is known for the whole flight, also to points
        // switched off and on again after the circles, or on only after them (found by the
        // desktop self-test: switching off forgot the thermals, and P came back).
        let start = fix_at(&events(thermal_flight_with(true)), 0.0);
        let p = point_from(&start, 300.0, -290.0);
        let q = point_from(&start, 300.0, -750.0);
        let off = VarioSettings {
            hotspots_enabled: false,
            ..hotspot_settings()
        };
        for (label, first) in [("off and on again", hotspot_settings()), ("on later", off)] {
            let layers = vec![layer("jul_10", vec![p, q])];
            let mut processor = hotspot_processor(&first, 900.0, layers);
            let mut chooser = ChooserLoop::new(900.0);
            let all = events(thermal_flight_with(true));
            fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 150.0);
            processor.set_settings(&off);
            fly(&mut processor, &mut chooser, &all, 150.0, 155.0);
            processor.set_settings(&hotspot_settings());
            fly(&mut processor, &mut chooser, &all, 155.0, 200.0);
            assert_next_is(&processor, &q, label);
        }
        // Switching the assistant off forgets the thermals (and so does a new flight).
        let layers = vec![layer("jul_10", vec![p, q])];
        let mut processor = hotspot_processor(&hotspot_settings(), 900.0, layers);
        let mut chooser = ChooserLoop::new(900.0);
        let all = events(thermal_flight_with(true));
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 150.0);
        processor.set_settings(&VarioSettings {
            assistant_enabled: false,
            ..hotspot_settings()
        });
        fly(&mut processor, &mut chooser, &all, 150.0, 155.0);
        processor.set_settings(&hotspot_settings());
        fly(&mut processor, &mut chooser, &all, 155.0, 200.0);
        assert_next_is(&processor, &p, "assistant off and on again");
    }

    #[test]
    fn ground_still_needs_ten_slow_seconds_and_is_false_in_flight() {
        let all = sim_events(simulate(
            SyntheticFlight::builder()
                .segment(Segment::on_ground(30.0, 0.0))
                .segment(Segment::on_ground(20.0, 3.0))
                .segment(Segment::straight(40.0, -1.0))
                .segment(Segment::on_ground(90.0, 0.0))
                .build(),
        ));
        let mut processor = hotspot_processor(&hotspot_settings(), 0.0, Vec::new());
        // No terrain: takeoff by speed, landing after 60 s calm.
        processor.set_terrain(Arc::new(NoTerrain));
        let mut still = Vec::new();
        for event in &all {
            processor.handle(event);
            if let SensorEvent::Gps(fix) = event {
                let status = processor.status(0.0, true);
                still.push((fix.time.as_secs(), status.flight.phase, status.ground_still));
            }
        }
        for (t, phase, ground_still) in still {
            let expected = match t {
                // Standing: after 10 s.
                t if t < 9.5 => false,
                t if t < 30.0 => true,
                // Walking at 3 m/s, then the flight.
                t if t < 140.0 => false,
                // Standing after the landing: from the landing on (60 s calm).
                _ => phase == FlightPhase::Landed,
            };
            assert_eq!(ground_still, expected, "{t} s, {phase:?}");
            if phase == FlightPhase::Airborne {
                assert!(!ground_still, "{t} s");
            }
        }
        assert_eq!(processor.flight_info().phase, FlightPhase::Landed);
        assert!(processor.status(0.0, true).ground_still);
        // Losing the GPS on the ground changes nothing.
        processor.note_gps_age(Some(3.5));
        assert!(processor.status(0.0, true).ground_still);
    }

    /// In a house: the pressure sensor runs, a fix comes once a minute and has no speed.
    #[test]
    fn ground_still_needs_no_fix_and_no_speed() {
        let all = sim_events(simulate(
            SyntheticFlight::builder()
                .segment(Segment::on_ground(200.0, 0.0))
                .build(),
        ));
        let mut processor = hotspot_processor(&hotspot_settings(), 0.0, Vec::new());
        let mut fixes = 0;
        for event in &all {
            let t = event.time().as_secs();
            match event {
                SensorEvent::Gps(fix) if t < 100.0 => {
                    // No fix at all in the first 100 s.
                    let _ = fix;
                    continue;
                }
                SensorEvent::Gps(fix) if (t as u64).is_multiple_of(60) => {
                    fixes += 1;
                    processor.handle(&SensorEvent::Gps(GpsFix {
                        ground_speed_mps: None,
                        course_deg: None,
                        ..*fix
                    }));
                }
                SensorEvent::Gps(_) => continue,
                other => processor.handle(other),
            }
            let still = processor.status(0.0, true).ground_still;
            assert_eq!(still, t >= 10.0, "{t} s");
        }
        assert!(fixes >= 1);
    }

    /// Started in the air (or at launch) before the GPS has its first fix: no takeoff can
    /// be detected, but the vario shows the sink.
    #[test]
    fn ground_still_stays_false_in_a_flight_before_the_first_fix() {
        let all = sim_events(simulate(
            SyntheticFlight::builder()
                .segment(Segment::straight(120.0, -1.0))
                .build(),
        ));
        let mut processor = hotspot_processor(&hotspot_settings(), 0.0, Vec::new());
        let mut checked = 0;
        for event in all.iter().filter(|e| !matches!(e, SensorEvent::Gps(_))) {
            processor.handle(event);
            assert_eq!(processor.flight_info().phase, FlightPhase::Ready);
            assert!(
                !processor.status(0.0, true).ground_still,
                "{} s",
                event.time().as_secs()
            );
            checked += 1;
        }
        assert!(checked > 100);
    }

    /// A flight that lost its GPS stays a flight: no request for thermal points.
    #[test]
    fn ground_still_stays_false_in_a_flight_without_fixes() {
        let all = sim_events(simulate(
            SyntheticFlight::builder()
                .segment(Segment::on_ground(20.0, 0.0))
                .segment(Segment::straight(120.0, -1.0))
                .build(),
        ));
        let mut processor = hotspot_processor(&hotspot_settings(), 0.0, Vec::new());
        processor.set_terrain(Arc::new(NoTerrain));
        for event in &all {
            let t = event.time().as_secs();
            // From 60 s on the GPS is gone; the other sensors go on.
            if t >= 60.0 && matches!(event, SensorEvent::Gps(_)) {
                continue;
            }
            processor.handle(event);
            if t >= 60.0 {
                assert_eq!(
                    processor.flight_info().phase,
                    FlightPhase::Airborne,
                    "{t} s"
                );
                assert!(!processor.status(0.0, true).ground_still, "{t} s");
            }
        }
    }

    #[test]
    fn the_gps_lost_or_2d_removes_the_point() {
        use flight_core::sensor::AccelSample;
        let all = sixty_s_glide();
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let layers = || vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers());
        let mut chooser = ChooserLoop::new(700.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
        assert_next_is(&processor, &target, "before");
        let last_fix_s = processor.last_fix.unwrap().time.as_secs();

        // Only the accelerometer goes on.
        let accel = |t: f64| {
            SensorEvent::Accel(AccelSample {
                time: Timestamp::from_secs(t),
                vertical_mps2: 0.0,
            })
        };
        processor.handle(&accel(last_fix_s + 2.5));
        chooser.step(&mut processor);
        assert_next_is(&processor, &target, "2.5 s without GPS");
        processor.handle(&accel(last_fix_s + 3.5));
        assert_eq!(next_of(&processor), None, "3.5 s without GPS");
        chooser.step(&mut processor);
        assert_eq!(
            next_of(&processor),
            None,
            "3.5 s without GPS, after the loop"
        );

        // The engine's own clock, when no sample arrives at all: the same.
        let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers());
        let mut chooser = ChooserLoop::new(700.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 60.0);
        assert_next_is(&processor, &target, "before");
        processor.note_gps_age(Some(3.5));
        assert_eq!(next_of(&processor), None, "3.5 s by the engine's clock");

        // Fixes that turn 2D: gone with the first one.
        let all_2d: Vec<SensorEvent> = all
            .iter()
            .map(|event| match event {
                SensorEvent::Gps(fix) if fix.time.as_secs() > 50.0 => SensorEvent::Gps(GpsFix {
                    fix_3d: false,
                    ..*fix
                }),
                other => *other,
            })
            .collect();
        let mut processor = hotspot_processor(&hotspot_settings(), 700.0, layers());
        let mut chooser = ChooserLoop::new(700.0);
        fly(
            &mut processor,
            &mut chooser,
            &all_2d,
            f64::NEG_INFINITY,
            50.0,
        );
        assert!(next_of(&processor).is_some(), "before the 2D fixes");
        for event in all_2d.iter().filter(|e| e.time().as_secs() > 50.0) {
            processor.handle(event);
            if let SensorEvent::Gps(fix) = event {
                assert_eq!(next_of(&processor), None, "2D at {} s", fix.time.as_secs());
                chooser.step(&mut processor);
                assert_eq!(next_of(&processor), None, "2D at {} s", fix.time.as_secs());
            }
        }
    }

    /// A glide of 12 m/s over ground with ratio 8 on this course.
    fn glide_on(course_deg: f64, sink_mps: f64) -> Glide {
        Glide {
            ratio: 8.0,
            course_deg,
            ground_speed_mps: 12.0,
            sink_mps,
        }
    }

    /// The air moving east at 4 m/s (wind from the west).
    const EAST_4: Drift = Drift {
        east_mps: 4.0,
        north_mps: 0.0,
    };

    fn airspeed_of(glide: &Glide) -> Option<f64> {
        measured_performance(glide, EAST_4).map(|p| p.airspeed_mps)
    }

    #[test]
    fn the_remembered_airspeed_is_the_ground_velocity_minus_the_wind() {
        // Downwind: 12 m/s over ground is 8 m/s through the air.
        let downwind = airspeed_of(&glide_on(90.0, 1.0)).unwrap();
        assert!((downwind - 8.0).abs() < 1e-9, "{downwind}");
        // Upwind: 12 m/s over ground is 16 m/s through the air.
        let upwind = airspeed_of(&glide_on(270.0, 1.0)).unwrap();
        assert!((upwind - 16.0).abs() < 1e-9, "{upwind}");
        // Across: crabbing, sqrt(12² + 4²).
        let across = airspeed_of(&glide_on(0.0, 1.0)).unwrap();
        assert!((across - 160f64.sqrt()).abs() < 1e-9, "{across}");
        let sink = measured_performance(&glide_on(90.0, 1.3), EAST_4)
            .unwrap()
            .sink_mps;
        assert_eq!(sink, 1.3);
    }

    #[test]
    fn only_a_plausible_glide_is_remembered() {
        // Sink: 0.5 m/s is enough, less is not.
        assert!(airspeed_of(&glide_on(90.0, 0.5)).is_some());
        assert_eq!(airspeed_of(&glide_on(90.0, 0.49)), None);
        assert_eq!(airspeed_of(&glide_on(90.0, f64::NAN)), None);
        // Airspeed: 5 to 20 m/s.
        let ground = |speed: f64, course_deg: f64| Glide {
            ground_speed_mps: speed,
            ..glide_on(course_deg, 1.0)
        };
        assert!(airspeed_of(&ground(9.0, 90.0)).is_some(), "5 m/s");
        assert_eq!(airspeed_of(&ground(8.9, 90.0)), None, "4.9 m/s");
        assert!(airspeed_of(&ground(16.0, 270.0)).is_some(), "20 m/s");
        assert_eq!(airspeed_of(&ground(16.1, 270.0)), None, "20.1 m/s");
    }

    #[test]
    fn the_glide_model_uses_the_remembered_performance_for_30_minutes() {
        let defaults = Performance {
            airspeed_mps: 10.0,
            sink_mps: 1.2,
        };
        // Sinking faster than the school glider, so it is used as measured (see
        // `a_remembered_performance_never_reaches_farther_than_the_school_glider`).
        let measured = measured_performance(&glide_on(90.0, 1.3), EAST_4).unwrap();
        let wind = |performance| {
            Some(GlideModel::Wind {
                performance,
                drift: EAST_4,
            })
        };
        let remembered = Some((measured, 100.0));
        let at = |now_s| glide_model_from(Some(EAST_4), None, remembered, now_s);
        assert_eq!(at(100.0), wind(measured));
        assert_eq!(at(100.0 + 1799.0), wind(measured));
        assert_eq!(at(100.0 + 1801.0), wind(defaults));
        // Nothing remembered yet: the school glider.
        assert_eq!(
            glide_model_from(Some(EAST_4), None, None, 0.0),
            wind(defaults)
        );

        // Without a wind estimate: the glide just measured, or nothing.
        let shown = glide_on(45.0, 1.25);
        assert_eq!(
            glide_model_from(None, Some(shown), remembered, 200.0),
            Some(GlideModel::Measured {
                ratio: 8.0,
                course_deg: 45.0
            })
        );
        assert_eq!(glide_model_from(None, None, remembered, 200.0), None);
    }

    #[test]
    fn a_remembered_performance_never_reaches_farther_than_the_school_glider() {
        // Into a headwind of 5 m/s (the air moves east, the point lies west).
        let headwind = Drift {
            east_mps: 5.0,
            north_mps: 0.0,
        };
        let upwind = |sink_mps: f64| {
            let remembered = Performance {
                airspeed_mps: DEFAULT_AIRSPEED_MPS,
                sink_mps,
            };
            let model = glide_model_from(Some(headwind), None, Some((remembered, 0.0)), 10.0)
                .expect("a model");
            flight_core::hotspots::ratio_towards(&model, 270.0).expect("a ratio")
        };
        let school = upwind(DEFAULT_SINK_MPS);
        // 10 m/s through the air, 5 m/s over ground, sinking 1.2 m/s: about 4.2.
        assert!((school - 5.0 / 1.2).abs() < 1e-9, "{school}");
        // A glide through rising air (0.6 m/s) would promise 8.3: the school glider counts.
        // So does a fast glide: 13 m/s through the air would give (13 - 5) / 1.2 = 6.7.
        let fast = glide_model_from(
            Some(headwind),
            None,
            Some((
                Performance {
                    airspeed_mps: 13.0,
                    sink_mps: 1.2,
                },
                0.0,
            )),
            10.0,
        )
        .unwrap();
        assert_eq!(
            flight_core::hotspots::ratio_towards(&fast, 270.0),
            Some(school)
        );
        assert_eq!(upwind(0.6), school);
        assert_eq!(upwind(0.5), school);
        // A glider sinking faster reaches less.
        assert!(upwind(2.0) < school, "{}", upwind(2.0));
        assert!((upwind(2.0) - 2.5).abs() < 1e-9);
    }

    #[test]
    fn a_slow_glide_through_rising_air_counts_with_the_school_glider_sink() {
        // Below the school glider's 10 m/s the ratio limit alone is not enough: a slow
        // glide sinking too little must still count with 1.2 m/s sink.
        let ratio_upwind = |airspeed_mps: f64, sink_mps: f64, headwind_mps: f64| {
            let drift = Drift {
                east_mps: headwind_mps,
                north_mps: 0.0,
            };
            let remembered = Performance {
                airspeed_mps,
                sink_mps,
            };
            let model = glide_model_from(Some(drift), None, Some((remembered, 0.0)), 10.0)
                .expect("a model");
            flight_core::hotspots::ratio_towards(&model, 270.0).expect("a ratio")
        };
        // 7 m/s, 0.6 m/s sink, 5 m/s headwind: (7 - 5) / 1.2, not (7 - 5) / 0.6 = 3.3.
        let slow = ratio_upwind(7.0, 0.6, 5.0);
        assert!((slow - 2.0 / 1.2).abs() < 1e-9, "{slow}");
        // 5 m/s, 0.5 m/s sink, 3 m/s headwind: (5 - 3) / 1.2, not 4.0.
        let slower = ratio_upwind(5.0, 0.5, 3.0);
        assert!((slower - 2.0 / 1.2).abs() < 1e-9, "{slower}");
        // A fast glide stays at the school glider's ratio.
        let fast = ratio_upwind(13.0, 1.2, 5.0);
        assert!((fast - 5.0 / 1.2).abs() < 1e-9, "{fast}");
    }

    #[test]
    fn a_glide_sinking_too_little_keeps_the_performance_remembered_before() {
        // Circles in calm air (a wind estimate), a glide sinking at 1.25 m/s (remembered),
        // then 60 s sinking only 0.2 m/s: the glide is shown, but not remembered.
        let all = sim_events(glide_flight(
            vec![
                Segment::straight(30.0, -1.25),
                Segment::circling(80.0, 1.0, 20.0),
                Segment::straight(40.0, -1.25),
                Segment::straight(60.0, -0.2),
            ],
            None,
        ));
        let target = point_from(&fix_at(&all, 150.0), 2000.0, 0.0);
        let layers = vec![layer("jul_10", vec![target])];
        let mut processor = hotspot_processor(&hotspot_settings(), 1100.0, layers);
        let mut chooser = ChooserLoop::new(1100.0);
        fly(&mut processor, &mut chooser, &all, f64::NEG_INFINITY, 150.0);
        let (before, since_s) = processor.performance.expect("remembered");
        assert!((before.sink_mps - 1.25).abs() < 0.1, "{before:?}");
        assert!((before.airspeed_mps - 10.0).abs() < 0.5, "{before:?}");
        assert!(since_s > 140.0, "{since_s}");

        fly(&mut processor, &mut chooser, &all, 150.0, 210.0);
        assert!(processor.status(210.0, true).glide_ratio.is_some());
        let (after, since_s) = processor.performance.unwrap();
        // The window (20 s) still held some of the faster sink until about 175 s; after
        // that nothing new was remembered.
        assert!(since_s < 180.0, "remembered at {since_s} s: {after:?}");
        assert!(after.sink_mps >= 0.5, "{after:?}");
    }

    /// The events of `events` with every time multiplied by `factor`.
    fn scaled(events: &[SensorEvent], factor: f64) -> Vec<SensorEvent> {
        let at = |time: Timestamp| Timestamp::from_secs(time.as_secs() * factor);
        events
            .iter()
            .map(|event| match *event {
                SensorEvent::Accel(sample) => {
                    SensorEvent::Accel(flight_core::sensor::AccelSample {
                        time: at(sample.time),
                        ..sample
                    })
                }
                SensorEvent::Pressure(sample) => {
                    SensorEvent::Pressure(flight_core::sensor::PressureSample {
                        time: at(sample.time),
                        ..sample
                    })
                }
                SensorEvent::Gps(fix) => SensorEvent::Gps(GpsFix {
                    time: at(fix.time),
                    ..fix
                }),
            })
            .collect()
    }

    #[test]
    fn a_choice_on_every_fix_also_when_the_fixes_come_a_little_early() {
        // Fixes 0.98 s apart instead of 1 s.
        let all = scaled(&sixty_s_glide(), 0.98);
        let target = point_from(&fix_at(&all, 60.0), 2000.0, 0.0);
        let mut processor = hotspot_processor(
            &hotspot_settings(),
            700.0,
            vec![layer("jul_10", vec![target])],
        );
        let mut choices_per_fix = Vec::new();
        for event in &all {
            processor.handle(event);
            if let SensorEvent::Gps(fix) = event {
                let jobs = processor.take_hotspot_jobs();
                let choices = jobs
                    .iter()
                    .filter(|job| matches!(job, HotspotJob::Choose(_)))
                    .count();
                choices_per_fix.push((fix.time.as_secs(), choices));
            }
        }
        // From the first choice (the takeoff) on, one choice per fix.
        let first = choices_per_fix.iter().position(|&(_, n)| n > 0).unwrap();
        assert!(choices_per_fix[first].0 < 10.0, "{choices_per_fix:?}");
        for &(t, n) in &choices_per_fix[first..] {
            assert_eq!(n, 1, "fix at {t} s");
        }
    }
}
