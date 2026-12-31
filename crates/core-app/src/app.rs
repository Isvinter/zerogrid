use std::ops::{Deref, DerefMut};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock, RwLockReadGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_gpx::{GpxDocument, write_gpx};
use core_location::{Fix, FixSink, LocationConfig, LocationSource, SourceStatus};
use core_storage::{Scope, Storage, TrackRecord, TrackState};
use core_track::{
    Activity, Recorder, RecorderState, RestParams, SegmentReason, StatsParams, Track, TrackStats,
    compute_section_stats, tour_values,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AppError;
use crate::energy::{TourEnergyView, energy_view};
use crate::flights::{self, FlightDetail, files};
use crate::gpx_import::{read_tracks, typed};
use crate::guide::{ActiveGuide, GuideStatus};
use crate::live::{LiveEnd, LiveStatus};
use crate::media::{MediaDetail, media_details, not_held, remove_media_files};
use crate::receive::{IdLocks, ImportQueue, TransferEvent};
use crate::sync::SyncStatus;
use crate::trip::{GuidanceTrip, take_fix};

/// Recording updates are sent to the listener at most this often.
const UPDATE_INTERVAL: Duration = Duration::from_millis(250);
/// A fix is recorded if it follows the previous one after at least this share of
/// the activity's interval; receivers do not tick with millisecond precision.
pub(crate) const INTERVAL_TOLERANCE: f64 = 0.8;
/// After this long without a fix kept, the recording goes on in a new
/// segment: the gap counts neither as distance nor as time moving. Not during a
/// rest, when a throttled receiver may stay silent for minutes.
pub(crate) const GAP_MS: i64 = 120_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RecordingPhase {
    Idle,
    Recording,
    Paused,
}

/// A point of the track being recorded, for drawing the live line.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LinePoint {
    pub segment: usize,
    pub lon: f64,
    pub lat: f64,
}

/// State of the current recording.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RecordingStatus {
    pub phase: RecordingPhase,
    pub track_id: Option<Uuid>,
    /// Activity of the running section.
    pub activity: Option<Activity>,
    /// Whether a rest has been detected and not yet ended (see
    /// [`App::set_rest_detection`]). The listener is told at once when this changes.
    pub resting: bool,
    /// Statistics of the track so far, the sum of its sections.
    pub stats: Option<TrackStats>,
    /// Points recorded since the previous update sent to the listener.
    pub appended: Vec<LinePoint>,
}

/// A tour [`App::retag_activity`] changed or would change.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Retagged {
    pub id: Uuid,
    /// Empty for a tour without a name.
    pub name: String,
    /// Sections changed.
    pub sections: usize,
    /// Whether the activity the tour is listed with changed.
    pub track: bool,
    /// The new name, if the old one ended in the name of the old activity.
    pub new_name: Option<String>,
}

/// A stored track with its geometry.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackDetail {
    pub record: TrackRecord,
    /// One list of `[lon, lat]` positions per segment.
    pub line: Vec<Vec<[f64; 2]>>,
    /// Statistics with elevation from the terrain model of the installed
    /// regions instead of the receiver; `None` unless the model covers the
    /// track, and for flights.
    pub dem_stats: Option<TrackStats>,
    /// The sections (segments) of the track, in the order of `line`.
    pub sections: Vec<SectionDetail>,
    /// Its photos and notes, by time.
    pub media: Vec<MediaDetail>,
    /// `None` for a tour.
    pub flight: Option<FlightDetail>,
    /// False while the points of the server's state of a synchronised tour
    /// are not on this device yet; `line` is then empty or outdated.
    pub points_here: bool,
    /// The estimated energy of the tour; made anew, never stored.
    pub energy: TourEnergyView,
}

/// A section of a stored track: a segment with its own activity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionDetail {
    /// Position among the segments, as in [`TrackDetail::line`].
    pub index: usize,
    pub activity: Activity,
    /// Why it began; [`SegmentReason::Rest`] for a rest.
    pub reason: SegmentReason,
    /// Time of its first fix; 0 without fixes.
    pub start_ms: i64,
    /// Time of the first fix of the next section if that continues this one
    /// ([`SegmentReason::continues_previous`]), else of its own last fix.
    pub end_ms: i64,
    /// Its statistics; with terrain elevation if [`TrackDetail::dem_stats`] is given.
    pub stats: TrackStats,
}

/// Receives what happens inside the app. Called from arbitrary threads; must not block.
pub trait AppListener: Send + Sync {
    fn on_position(&self, fix: &Fix);
    fn on_recording(&self, status: &RecordingStatus);
    fn on_source_status(&self, status: &SourceStatus);
    /// A background operation failed, e.g. a fix could not be stored.
    fn on_error(&self, message: &str);
    /// Download progress of a map region.
    fn on_region_progress(&self, _progress: &core_maps::Progress) {}
    /// Guidance along the planned route: its status on start and whenever a
    /// fix changes it; `None` when it ends. Told in the order of the changes;
    /// must not start or stop the guidance or take in a fix (see `guide/app.rs`).
    fn on_guidance(&self, _status: Option<&GuideStatus>) {}
    /// Something happened while receiving tours (see [`crate::Receiver`]).
    /// Called without any lock held.
    fn on_transfer(&self, _event: &TransferEvent) {}
    /// The state of the synchronisation changed. Called without any lock held.
    fn on_sync(&self, _status: &SyncStatus) {}
    /// A round took these tours from the server (changed, new, deleted or files arrived).
    fn on_sync_tours(&self, _tracks: &[Uuid]) {}
    /// A round took these routes from the server (changed, new, deleted or their plan arrived).
    /// The planned route may have been replaced: see `App::planned_route` and `App::loaded_route`.
    fn on_sync_routes(&self, _routes: &[Uuid]) {}
    /// A round took gear, packing modules or packing lists from the server
    /// (changed, new or deleted); told once after such a round, without any
    /// lock held. A list deleted with its route is told by `on_sync_routes`.
    fn on_sync_pack(&self) {}
    /// A round took messages or read marks of these conversations (their
    /// chat ids, see `core_sync::chat::chat_id`), or changed the contacts
    /// (then the list may be empty); told once after such a round, without
    /// any lock held.
    fn on_sync_messages(&self, _chats: &[Uuid]) {}
    /// The own live position began, goes on after the app was opened again, or
    /// changed (`status`), or it is over (`None`, and why). Also once the
    /// server knows of every end (see `App::live_ending`): then with the
    /// state as it is, mostly `None` without a reason. Told at every change,
    /// in the order of the changes, without any lock held.
    fn on_live(&self, _status: Option<&LiveStatus>, _ended: Option<LiveEnd>) {}
    /// What `App::live_positions` returns changed: who is seen, a position, or
    /// when one ends; also when the last one is gone. That positions grow
    /// older is not told. Called without any lock held.
    fn on_live_positions(&self) {}
    /// The body data of the open account changed: saved here
    /// (`App::save_body`), opened with the password
    /// (`App::give_body_password`) or taken from the server in a round. The
    /// energy of tours may differ now. Told without any lock held.
    fn on_body_changed(&self) {}
}

/// The application. One instance per database.
pub struct App {
    pub(crate) shared: Arc<Shared>,
}

pub(crate) struct Shared {
    inner: Mutex<Inner>,
    /// The folder of the database; media files are named relative to it.
    pub(crate) data_dir: PathBuf,
    pub(crate) maps: crate::regions::Maps,
    pub(crate) routing: crate::routes::Routing,
    /// Separate from `inner`: stopping a source joins its thread, which may be
    /// waiting for `inner` to deliver a fix.
    source: Mutex<Option<Box<dyn LocationSource>>>,
    pub(crate) listener: Arc<dyn AppListener>,
    /// Guidance along the planned route; see `guide/app.rs` for the locking.
    pub(crate) guide: Mutex<Option<ActiveGuide>>,
    /// Held while a fix is taken in by the guide, so that fixes are taken in
    /// one after the other; `guide` stays free meanwhile.
    pub(crate) guide_turn: Mutex<()>,
    /// Taken while `guide` is still held and kept until the listener was
    /// told, so that it hears of the guides in the order `guide` saw them.
    pub(crate) guide_told: Mutex<()>,
    /// Numbers the guides started; a fix taken in by an older one is dropped.
    pub(crate) guide_generation: AtomicU64,
    /// Counts the changes of the scope of the storage, which happen under
    /// `inner`; a pairing code made before the last one is void.
    pub(crate) scope_changes: AtomicU64,
    /// See `receive/uploads.rs`.
    pub(crate) upload_locks: IdLocks,
    /// See `receive/import.rs`.
    pub(crate) imports: ImportQueue,
    /// See `transfer/send.rs`.
    pub(crate) sending: crate::transfer::Sending,
    /// Read by whoever has `.part` files in the media folder, written while
    /// leftover ones are deleted. Taken before `inner`, never while a lock is
    /// held.
    pub(crate) media_parts: RwLock<()>,
    /// See `flights/files.rs`. Taken before `inner`, never while it is held.
    flight_files: Mutex<()>,
    /// Runs the rounds of synchronisation; see `sync/runner.rs` for the locking.
    pub(crate) sync: crate::sync::Runner,
    /// What the rounds learnt of each account's messages in this program run.
    pub(crate) chats: crate::sync::ChatMemo,
    /// The own live position; see `live/mod.rs` for the locking.
    pub(crate) live: crate::live::Live,
    /// Voice calls; see `calls/mod.rs` for the locking.
    pub(crate) calls: crate::calls::Calls,
    /// Called once, when an import has written everything but not committed it.
    #[cfg(test)]
    pub(crate) before_commit: Mutex<Option<BeforeCommit>>,
    /// Called once, when the import of a flight has looked for its recording
    /// and written its file, but not begun its transaction.
    #[cfg(test)]
    pub(crate) before_flight: Mutex<Option<Box<dyn FnOnce() + Send>>>,
    /// Called once instead of making a known original last.
    #[cfg(test)]
    pub(crate) instead_of_lasting: Mutex<Option<LastingHook>>,
}

#[cfg(test)]
pub(crate) type BeforeCommit = Box<dyn FnOnce(&mut Storage) + Send>;
#[cfg(test)]
pub(crate) type LastingHook = Box<dyn FnOnce() -> Result<(), AppError> + Send>;

pub(crate) struct Inner {
    /// Its scope is whose entries the app sees, see `accounts.rs`.
    pub(crate) storage: Storage,
    pub(crate) account_state: crate::accounts::AccountState,
    pub(crate) last_fix: Option<Fix>,
    recording: Option<ActiveRecording>,
    /// Rest detection for recordings; off unless the app turns it on.
    rest_detection: Option<RestParams>,
    /// Trip figures of a running guidance, kept apart from the recording and
    /// never stored; see `trip.rs`.
    pub(crate) guidance_trip: Option<GuidanceTrip>,
}

struct ActiveRecording {
    track_id: Uuid,
    recorder: Recorder,
    /// Database segment that receives points, and the recorder segment it mirrors.
    segment: Option<(usize, Uuid)>,
    /// The last database segment that received a point: the section photos and
    /// notes taken now belong to. `None` before the first point.
    last_stored_segment: Option<Uuid>,
    last_recorded_ms: Option<i64>,
    /// Points not yet announced to the listener.
    pending: Vec<LinePoint>,
    last_update: Option<Instant>,
}

impl ActiveRecording {
    fn new(
        track_id: Uuid,
        mut recorder: Recorder,
        rest: Option<RestParams>,
        last_stored_segment: Option<Uuid>,
    ) -> Self {
        recorder.set_rest_detection(rest);
        Self {
            track_id,
            recorder,
            segment: None,
            last_stored_segment,
            last_recorded_ms: None,
            pending: Vec::new(),
            last_update: None,
        }
    }

    /// Current status; hands over the points collected since the last call.
    fn status(&mut self) -> RecordingStatus {
        self.last_update = Some(Instant::now());
        RecordingStatus {
            phase: match self.recorder.state() {
                RecorderState::Recording => RecordingPhase::Recording,
                RecorderState::Paused => RecordingPhase::Paused,
                RecorderState::Stopped => RecordingPhase::Idle,
            },
            track_id: Some(self.track_id),
            activity: Some(self.recorder.activity()),
            resting: self.recorder.resting(),
            stats: Some(compute_section_stats(self.recorder.track(), StatsParams::for_activity).0),
            appended: std::mem::take(&mut self.pending),
        }
    }
}

/// Flights are never recorded, chosen for a tour or put into a package.
pub(crate) fn no_flight(activity: Activity) -> Result<(), AppError> {
    match activity {
        Activity::Flight => Err(AppError::FlightActivity),
        _ => Ok(()),
    }
}

const IDLE: RecordingStatus = RecordingStatus {
    phase: RecordingPhase::Idle,
    track_id: None,
    activity: None,
    resting: false,
    stats: None,
    appended: Vec::new(),
};

/// Moves the clock of every app of this process, for tests of a device
/// whose clock is wrong; see [`crate::testing`].
pub(crate) static CLOCK_OFFSET_MS: AtomicI64 = AtomicI64::new(0);

pub(crate) fn now_ms() -> i64 {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    now.saturating_add(CLOCK_OFFSET_MS.load(Ordering::Relaxed))
}

pub(crate) fn line_of(track: &Track) -> Vec<Vec<[f64; 2]>> {
    track
        .segments
        .iter()
        .map(|s| s.points.iter().map(|p| [p.lon, p.lat]).collect())
        .collect()
}

/// [`Shared::inner`] whose storage sees another scope until this is dropped.
pub(crate) struct ScopedInner<'a> {
    guard: MutexGuard<'a, Inner>,
    /// The scope to restore; `None` if it was not changed.
    old: Option<Scope>,
}

impl ScopedInner<'_> {
    /// Sees `scope` from now on, until dropped.
    pub(crate) fn act_as(&mut self, scope: Scope) {
        let old = self.guard.storage.scope();
        self.old.get_or_insert(old);
        self.guard.storage.set_scope(scope);
    }

    /// The scope of the app, whatever this one sees: whose entries are open.
    pub(crate) fn app_scope(&self) -> Scope {
        self.old.unwrap_or_else(|| self.guard.storage.scope())
    }
}

impl Deref for ScopedInner<'_> {
    type Target = Inner;

    fn deref(&self) -> &Inner {
        &self.guard
    }
}

impl DerefMut for ScopedInner<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        &mut self.guard
    }
}

impl Drop for ScopedInner<'_> {
    fn drop(&mut self) {
        if let Some(old) = self.old {
            self.guard.storage.set_scope(old);
        }
    }
}

impl Shared {
    pub(crate) fn inner(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Like `inner`, seeing the entries of `scope` while it is held, such as
    /// those of the owner of a device that sends something; `None` is the
    /// scope of the app. Nobody else sees the change: it is undone before
    /// the lock is free.
    pub(crate) fn inner_as(&self, scope: Option<Scope>) -> ScopedInner<'_> {
        let mut inner = ScopedInner {
            guard: self.inner(),
            old: None,
        };
        if let Some(scope) = scope {
            inner.act_as(scope);
        }
        inner
    }

    /// Held by whoever reads or changes the files of flights or the rows of
    /// their recordings, see `flights/files.rs`. A panic leaves no more behind
    /// than a crash.
    pub(crate) fn flight_files(&self) -> MutexGuard<'_, ()> {
        let files = self.flight_files.lock();
        files.unwrap_or_else(PoisonError::into_inner)
    }

    /// Held by whoever has `.part` files in the media folder, see `media_parts`.
    pub(crate) fn keep_media_parts(&self) -> RwLockReadGuard<'_, ()> {
        let parts = self.media_parts.read();
        parts.unwrap_or_else(PoisonError::into_inner)
    }

    fn handle_fix(&self, fix: Fix) {
        let (update, error) = {
            let mut inner = self.inner();
            inner.last_fix = Some(fix);
            if let Some(trip) = &mut inner.guidance_trip {
                trip.add(&fix);
            }
            match inner.record(fix) {
                Ok(update) => (update, None),
                Err(e) => (None, Some(format!("could not store position: {e}"))),
            }
        };
        self.live.fix(&fix);
        self.listener.on_position(&fix);
        if let Some(status) = update {
            self.listener.on_recording(&status);
        }
        if let Some(message) = error {
            self.listener.on_error(&message);
        }
        self.guide_fix(&fix);
    }
}

impl Inner {
    /// The track being recorded, if any.
    pub(crate) fn recording_track(&self) -> Option<Uuid> {
        self.recording.as_ref().map(|rec| rec.track_id)
    }

    /// The track being recorded and the segment a photo or note taken now
    /// belongs to (`None`: the whole track).
    pub(crate) fn recording_media_target(&self) -> Option<(Uuid, Option<Uuid>)> {
        self.recording
            .as_ref()
            .map(|rec| (rec.track_id, rec.last_stored_segment))
    }

    /// Statistics of the track being recorded so far.
    pub(crate) fn recording_stats(&self) -> Option<TrackStats> {
        self.recording
            .as_ref()
            .map(|rec| compute_section_stats(rec.recorder.track(), StatsParams::for_activity).0)
    }

    /// Adds a fix to the active recording. Returns a status if one is due.
    fn record(&mut self, fix: Fix) -> Result<Option<RecordingStatus>, AppError> {
        let Some(rec) = &mut self.recording else {
            return Ok(None);
        };
        let was_resting = rec.recorder.resting();
        if !take_fix(&mut rec.recorder, &mut rec.last_recorded_ms, &fix) {
            return Ok(None);
        }
        let point = fix.to_track_point();
        let index = rec.recorder.current_segment();
        let segment_id = match rec.segment {
            Some((i, id)) if i == index => id,
            _ => {
                let segment = &rec.recorder.track().segments[index];
                let id = self.storage.begin_segment(
                    rec.track_id,
                    segment.activity.unwrap_or(rec.recorder.activity()),
                    segment.reason,
                    now_ms(),
                )?;
                rec.segment = Some((index, id));
                id
            }
        };
        self.storage.append_point(segment_id, &point)?;
        rec.last_stored_segment = Some(segment_id);
        rec.pending.push(LinePoint {
            segment: index,
            lon: fix.lon,
            lat: fix.lat,
        });
        // A rest beginning or ending is told at once: the app throttles the receiver.
        let due = rec.recorder.resting() != was_resting
            || rec
                .last_update
                .is_none_or(|t| t.elapsed() >= UPDATE_INTERVAL);
        Ok(due.then(|| rec.status()))
    }

    /// Finishes a track: caches its statistics and takes the activity of its
    /// first section, or deletes it if it has neither points nor photos and notes.
    fn finish(&mut self, id: Uuid, track: &Track) -> Result<Option<TrackRecord>, AppError> {
        let now = now_ms();
        if track.segments.iter().all(|s| s.points.is_empty())
            && self.storage.list_media(id)?.is_empty()
        {
            self.storage.delete_track(id, now)?;
            return Ok(None);
        }
        self.store_stats(id, track, now)?;
        self.storage
            .set_track_state(id, TrackState::Finished, now)?;
        Ok(Some(self.storage.track(id)?))
    }

    /// The track whose activity is to be changed: not the one being recorded,
    /// a flight, or one whose points are not here.
    pub(crate) fn changeable_track(&self, id: Uuid) -> Result<Track, AppError> {
        if self.recording_track() == Some(id) {
            return Err(AppError::RecordingActive);
        }
        if self.storage.track(id)?.activity == Activity::Flight {
            return Err(AppError::FlightActivity);
        }
        not_without_points(&self.storage, id)?;
        Ok(self.storage.load_track(id)?)
    }

    /// Gives all sections of `track` but rests, and the track itself, the
    /// activity and the statistics that go with it: all of it or nothing.
    pub(crate) fn give_activity(
        &mut self,
        id: Uuid,
        mut track: Track,
        activity: Activity,
    ) -> Result<(), AppError> {
        let now = now_ms();
        let changed = self.storage.transaction(|storage| {
            for (seq, segment) in track.segments.iter_mut().enumerate() {
                if segment.is_rest() || segment.activity == Some(activity) {
                    continue;
                }
                storage.set_segment_activity(id, seq, activity, now)?;
                segment.activity = Some(activity);
            }
            // Rest sections keep theirs; without sections the track takes it all the same.
            track.activity = Some(activity);
            let values = tour_values(&track);
            storage.set_track_activity(id, first_activity(&track), &values, now)
        });
        changed.map_err(|aborted| aborted.error.into())
    }

    /// Stores the statistics of a track, the sum of its sections, and the activity
    /// of its first section as that of the track.
    fn store_stats(&mut self, id: Uuid, track: &Track, now: i64) -> Result<(), AppError> {
        self.storage
            .set_track_activity(id, first_activity(track), &tour_values(track), now)?;
        Ok(())
    }
}

/// Values computed from the points a device does not hold would be wrong:
/// [`AppError::NotFetchedYet`] while they are missing.
fn not_without_points(storage: &Storage, id: Uuid) -> Result<(), AppError> {
    if crate::sync::points_not_here(storage, id)? {
        return Err(AppError::NotFetchedYet);
    }
    Ok(())
}

/// Activity of the first section of a track, the one the track is listed with.
fn first_activity(track: &Track) -> Activity {
    track.segment_activity(0)
}

/// The sections of a track with the statistics computed for them.
fn sections_of(track: &Track, stats: Vec<TrackStats>) -> Vec<SectionDetail> {
    let first_time = |i: usize| {
        track
            .segments
            .get(i)
            .and_then(|s| s.points.iter().find_map(|p| p.time_ms))
    };
    track
        .segments
        .iter()
        .zip(stats)
        .enumerate()
        .map(|(i, (segment, stats))| {
            let own_end = segment.points.iter().rev().find_map(|p| p.time_ms);
            let joined_end = track
                .segments
                .get(i + 1)
                .filter(|next| next.reason.continues_previous())
                .and_then(|_| first_time(i + 1));
            SectionDetail {
                index: i,
                activity: track.segment_activity(i),
                reason: segment.reason,
                start_ms: first_time(i).unwrap_or(0),
                end_ms: joined_end.or(own_end).unwrap_or(0),
                stats,
            }
        })
        .collect()
}

struct SinkAdapter(Arc<Shared>);

impl FixSink for SinkAdapter {
    fn on_fix(&self, fix: Fix) {
        self.0.handle_fix(fix);
    }

    fn on_status(&self, status: SourceStatus) {
        self.0.listener.on_source_status(&status);
    }
}

impl App {
    /// Opens the database at `db_path`, creating or migrating it as needed.
    /// Map regions are kept in the directory `regions` next to the database,
    /// definitions of regions built on this device in `region-defs`.
    pub fn open(db_path: &Path, listener: Arc<dyn AppListener>) -> Result<Self, AppError> {
        let data_dir = db_path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(data_dir.join(crate::media::MEDIA_DIR))
            .map_err(|e| AppError::MediaFile(format!("cannot create the media folder: {e}")))?;
        let regions_dir = data_dir.join("regions");
        let definitions_dir = data_dir.join("region-defs");
        let mut storage = Storage::open(db_path)?;
        // With accounts on the device, nobody is signed in after opening.
        if !storage.list_accounts()?.is_empty() {
            storage.set_scope(Scope::Nobody);
        }
        let kept_live = crate::live::Kept::read(&storage)?;
        let inner = Inner {
            storage,
            account_state: crate::accounts::AccountState::default(),
            last_fix: None,
            recording: None,
            rest_detection: None,
            guidance_trip: None,
        };
        let maps = crate::regions::Maps::open(&regions_dir, &definitions_dir)?;
        let app = Self {
            shared: Arc::new_cyclic(|shared| Shared {
                inner: Mutex::new(inner),
                data_dir: data_dir.to_path_buf(),
                maps,
                routing: crate::routes::Routing::default(),
                source: Mutex::new(None),
                listener,
                guide: Mutex::new(None),
                guide_turn: Mutex::new(()),
                guide_told: Mutex::new(()),
                guide_generation: AtomicU64::new(0),
                scope_changes: AtomicU64::new(0),
                upload_locks: IdLocks::default(),
                imports: ImportQueue::default(),
                sending: crate::transfer::Sending::default(),
                media_parts: RwLock::default(),
                flight_files: Mutex::default(),
                sync: crate::sync::Runner::new(shared.clone()),
                chats: crate::sync::ChatMemo::default(),
                live: crate::live::Live::new(shared.clone(), kept_live),
                calls: crate::calls::Calls::new(shared.clone()),
                #[cfg(test)]
                before_commit: Mutex::default(),
                #[cfg(test)]
                before_flight: Mutex::default(),
                #[cfg(test)]
                instead_of_lasting: Mutex::default(),
            }),
        };
        app.shared.clean_outbox();
        app.shared.sweep_flight_files();
        app.shared.settle_flights();
        Ok(app)
    }

    // --- location ---------------------------------------------------------

    /// Replaces the position source and starts it.
    pub fn set_location_source(&self, mut source: Box<dyn LocationSource>) -> Result<(), AppError> {
        self.stop_location_source();
        source.start(
            LocationConfig::default(),
            Arc::new(SinkAdapter(Arc::clone(&self.shared))),
        )?;
        *self.source() = Some(source);
        Ok(())
    }

    pub fn stop_location_source(&self) {
        let source = self.source().take();
        if let Some(mut source) = source {
            source.stop();
        }
    }

    fn source(&self) -> MutexGuard<'_, Option<Box<dyn LocationSource>>> {
        self.shared
            .source
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Entry point for fixes that do not come from a [`LocationSource`], such as
    /// a native location service on a mobile platform.
    pub fn handle_fix(&self, fix: Fix) {
        self.shared.handle_fix(fix);
    }

    pub fn last_position(&self) -> Option<Fix> {
        self.shared.inner().last_fix
    }

    // --- recording --------------------------------------------------------

    pub fn start_recording(&self, activity: Activity) -> Result<RecordingStatus, AppError> {
        no_flight(activity)?;
        let status = {
            let mut inner = self.shared.inner();
            if inner.recording.is_some() {
                return Err(AppError::RecordingActive);
            }
            // A recording left open by a crash would stay open forever once a
            // new one exists; keep it as a finished track.
            if let Some(open) = inner.storage.open_recording()? {
                let track = inner.storage.load_track(open.id)?;
                inner.finish(open.id, &track)?;
            }
            let id = inner
                .storage
                .create_track(None, activity, TrackState::Recording, now_ms())?;
            let rest = inner.rest_detection;
            let rec = inner.recording.insert(ActiveRecording::new(
                id,
                Recorder::start(activity),
                rest,
                None,
            ));
            rec.status()
        };
        self.shared.listener.on_recording(&status);
        Ok(status)
    }

    pub fn pause_recording(&self) -> Result<RecordingStatus, AppError> {
        self.change_state(TrackState::Paused, Recorder::pause)
    }

    pub fn resume_recording(&self) -> Result<RecordingStatus, AppError> {
        self.change_state(TrackState::Recording, Recorder::resume)
    }

    /// Switches the activity of the running recording: the next fix begins a new
    /// section with it, recorded at its interval. Ends a rest.
    pub fn switch_recording_activity(
        &self,
        activity: Activity,
    ) -> Result<RecordingStatus, AppError> {
        no_flight(activity)?;
        let status = {
            let mut inner = self.shared.inner();
            let rec = inner.recording.as_mut().ok_or(AppError::NoRecording)?;
            rec.recorder.switch_activity(activity);
            rec.status()
        };
        self.shared.listener.on_recording(&status);
        Ok(status)
    }

    /// Turns rest detection on with `params`, or off with `None` (the default).
    /// Applies at once to the running recording and to every recording started or
    /// continued later by this instance; it is not stored.
    /// A rest in progress ends with the change: the next fix begins a
    /// [`SegmentReason::RestEnd`] section, and the listener is told.
    pub fn set_rest_detection(&self, params: Option<RestParams>) {
        let status = {
            let mut inner = self.shared.inner();
            if inner.rest_detection == params {
                return;
            }
            inner.rest_detection = params;
            let Some(rec) = &mut inner.recording else {
                return;
            };
            let was_resting = rec.recorder.resting();
            if was_resting {
                rec.recorder.break_segment(SegmentReason::RestEnd);
            }
            rec.recorder.set_rest_detection(params);
            // Keep the points still owed to the listener for the next update.
            was_resting.then(|| {
                let pending = rec.pending.clone();
                let status = rec.status();
                rec.pending = pending;
                RecordingStatus {
                    appended: Vec::new(),
                    ..status
                }
            })
        };
        if let Some(status) = status {
            self.shared.listener.on_recording(&status);
        }
    }

    fn change_state(
        &self,
        state: TrackState,
        transition: fn(&mut Recorder) -> Result<(), core_track::TrackError>,
    ) -> Result<RecordingStatus, AppError> {
        let status = {
            let mut inner = self.shared.inner();
            let inner = &mut *inner;
            let rec = inner.recording.as_mut().ok_or(AppError::NoRecording)?;
            transition(&mut rec.recorder)?;
            inner
                .storage
                .set_track_state(rec.track_id, state, now_ms())?;
            rec.status()
        };
        self.shared.listener.on_recording(&status);
        Ok(status)
    }

    /// Ends the recording. Returns the finished track, or `None` if nothing was
    /// recorded (the empty track is discarded).
    pub fn stop_recording(&self) -> Result<Option<TrackRecord>, AppError> {
        let (record, last_points) = {
            let mut inner = self.shared.inner();
            let mut rec = inner.recording.take().ok_or(AppError::NoRecording)?;
            rec.recorder.stop()?;
            let record = inner.finish(rec.track_id, rec.recorder.track())?;
            (record, std::mem::take(&mut rec.pending))
        };
        self.shared.changed_locally();
        self.shared.listener.on_recording(&RecordingStatus {
            appended: last_points,
            ..IDLE
        });
        Ok(record)
    }

    pub fn recording_status(&self) -> RecordingStatus {
        let mut inner = self.shared.inner();
        match &mut inner.recording {
            // Do not consume the points still owed to the listener.
            Some(rec) => {
                let pending = rec.pending.clone();
                let status = rec.status();
                rec.pending = pending;
                RecordingStatus {
                    appended: Vec::new(),
                    ..status
                }
            }
            None => IDLE,
        }
    }

    /// Geometry of the track being recorded: `[lon, lat]` positions per segment.
    pub fn recording_line(&self) -> Vec<Vec<[f64; 2]>> {
        self.shared
            .inner()
            .recording
            .as_ref()
            .map(|rec| line_of(rec.recorder.track()))
            .unwrap_or_default()
    }

    /// A recording that was in progress when the app last ended, if any.
    pub fn interrupted_recording(&self) -> Result<Option<TrackRecord>, AppError> {
        let inner = self.shared.inner();
        let open = inner.storage.open_recording()?;
        Ok(open.filter(|t| {
            inner
                .recording
                .as_ref()
                .is_none_or(|rec| rec.track_id != t.id)
        }))
    }

    /// Continues the interrupted recording in a new segment.
    pub fn continue_interrupted(&self) -> Result<RecordingStatus, AppError> {
        let status = {
            let mut inner = self.shared.inner();
            if inner.recording.is_some() {
                return Err(AppError::RecordingActive);
            }
            let record = inner
                .storage
                .open_recording()?
                .ok_or(AppError::NothingInterrupted)?;
            let mut track = inner.storage.load_track(record.id)?;
            inner
                .storage
                .set_track_state(record.id, TrackState::Recording, now_ms())?;
            // The recorder takes the activity of the last section for the track's;
            // sections stored without one keep the track's.
            for i in 0..track.segments.len() {
                track.segments[i].activity = Some(track.segment_activity(i));
            }
            let last = track
                .segments
                .iter()
                .rposition(|s| !s.points.is_empty())
                .map_or(record.activity, |i| track.segment_activity(i));
            // Photos and notes taken before the next fix go to the last stored section.
            let last_stored = track
                .segments
                .iter()
                .rposition(|s| !s.points.is_empty())
                .and_then(|i| {
                    inner
                        .storage
                        .segment_ids(record.id)
                        .map(|ids| ids.get(i).copied())
                        .transpose()
                })
                .transpose()?;
            let rest = inner.rest_detection;
            let recorder = Recorder::continue_from(track, last);
            let rec = inner.recording.insert(ActiveRecording::new(
                record.id,
                recorder,
                rest,
                last_stored,
            ));
            rec.status()
        };
        self.shared.listener.on_recording(&status);
        Ok(status)
    }

    /// Finishes the interrupted recording with the points it has.
    pub fn finish_interrupted(&self) -> Result<Option<TrackRecord>, AppError> {
        let mut inner = self.shared.inner();
        let open = inner.storage.open_recording()?;
        let record = open
            .filter(|t| {
                inner
                    .recording
                    .as_ref()
                    .is_none_or(|rec| rec.track_id != t.id)
            })
            .ok_or(AppError::NothingInterrupted)?;
        let track = inner.storage.load_track(record.id)?;
        let finished = inner.finish(record.id, &track)?;
        self.shared.changed_locally();
        Ok(finished)
    }

    // --- tracks -----------------------------------------------------------

    /// The finished tracks; the one being recorded and an interrupted one are not among them.
    pub fn list_tracks(&self) -> Result<Vec<TrackRecord>, AppError> {
        Ok(self.shared.inner().storage.list_tracks()?)
    }

    pub fn track_detail(&self, id: Uuid) -> Result<TrackDetail, AppError> {
        let (record, media, flight, track, points_here, energy) = {
            let inner = self.shared.inner();
            let track = inner.storage.load_track(id)?;
            let record = inner.storage.track(id)?;
            let energy = energy_view(&inner.storage, &record, track.segments.len())?;
            (
                record,
                media_details(&inner.storage, &self.shared.data_dir, id)?,
                flights::flight_detail(&inner.storage, id, &track)?,
                track,
                !crate::sync::points_not_here(&inner.storage, id)?,
                energy,
            )
        };
        // Up in the air, the elevation of the terrain is not that of the track.
        let terrain = match record.activity {
            Activity::Flight => None,
            _ => self.dem_stats(&track, false)?,
        };
        let (dem_stats, section_stats) = match terrain {
            Some((total, sections, _)) => (Some(total), sections),
            None => (
                None,
                compute_section_stats(&track, StatsParams::for_activity).1,
            ),
        };
        Ok(TrackDetail {
            record,
            line: line_of(&track),
            dem_stats,
            sections: sections_of(&track, section_stats),
            media,
            flight,
            points_here,
            energy,
        })
    }

    /// The points of a track with their times and elevations, section by section.
    pub fn track_points(&self, id: Uuid) -> Result<Track, AppError> {
        Ok(self.shared.inner().storage.load_track(id)?)
    }

    /// The IDs of a track's sections, in the order of [`TrackDetail::sections`].
    pub fn section_ids(&self, id: Uuid) -> Result<Vec<Uuid>, AppError> {
        Ok(self.shared.inner().storage.segment_ids(id)?)
    }

    /// Sets the activity of a finished track, such as the one chosen after
    /// recording: of all its sections but rests, and of the track. Computes its
    /// statistics anew with that activity's values. Not while its points are
    /// not on this device: [`AppError::NotFetchedYet`].
    pub fn set_track_activity(
        &self,
        id: Uuid,
        activity: Activity,
    ) -> Result<TrackRecord, AppError> {
        no_flight(activity)?;
        let mut inner = self.shared.inner();
        let track = inner.changeable_track(id)?;
        inner.give_activity(id, track, activity)?;
        self.shared.changed_locally();
        Ok(inner.storage.track(id)?)
    }

    /// Changes `from` to `to` in every finished tour the current account sees:
    /// in each section that has `from`, and so in the tour if it is listed
    /// with `from`. Rests, sections of another activity, flights and a running
    /// recording are left alone. Statistics are computed anew. A tour listed
    /// with `from` whose name ends in the German name of `from`, as Trail
    /// names a recording ("2026-12-09 13:24 Rad"), gets the name of `to`
    /// there. With `apply` false nothing changes; the answer is what would.
    /// If the points of a tour concerned are not on this device yet:
    /// [`AppError::NotFetchedYet`], and nothing changes.
    ///
    /// For a one-time correction (see `examples/retag_activity.rs`), unlike
    /// [`App::set_track_activity`], which overwrites the sections of a tour.
    pub fn retag_activity(
        &self,
        from: Activity,
        to: Activity,
        apply: bool,
    ) -> Result<Vec<Retagged>, AppError> {
        if from == Activity::Flight {
            return Err(AppError::FlightActivity);
        }
        no_flight(to)?;
        let mut inner = self.shared.inner();
        let recording = inner.recording_track();
        let now = now_ms();
        let mut done = Vec::new();
        if from == to {
            return Ok(done);
        }
        // Looked at first, so that a tour whose points are missing refuses
        // the whole change before any of it is made.
        let mut planned = Vec::new();
        for record in inner.storage.list_tracks()? {
            if record.activity == Activity::Flight || Some(record.id) == recording {
                continue;
            }
            if crate::sync::points_not_here(&inner.storage, record.id)? {
                // What is known of its sections without the points.
                let stored = record.sections.as_ref().is_some_and(|values| {
                    let mut sections = values.sections.iter();
                    sections.any(|s| !s.rest && s.activity == from)
                });
                if record.activity == from || stored {
                    return Err(AppError::NotFetchedYet);
                }
                continue;
            }
            let track = inner.storage.load_track(record.id)?;
            let sections: Vec<usize> = (0..track.segments.len())
                .filter(|&seq| {
                    !track.segments[seq].is_rest() && track.segment_activity(seq) == from
                })
                .collect();
            // The stored activity of the tour as well: a run cut off between
            // the sections and the tour left it behind.
            let listed = first_activity(&track) == from || record.activity == from;
            if sections.is_empty() && !listed {
                continue;
            }
            let old_end = format!(" {}", from.german_name());
            let new_name = record
                .name
                .as_deref()
                .filter(|_| listed)
                .and_then(|name| name.strip_suffix(&old_end))
                .map(|start| format!("{start} {}", to.german_name()));
            planned.push((record, track, sections, listed, new_name));
        }
        for (record, mut track, sections, listed, new_name) in planned {
            if apply {
                // All of a tour or nothing of it.
                let changed = inner.storage.transaction(|storage| {
                    for &seq in &sections {
                        storage.set_segment_activity(record.id, seq, to, now)?;
                        track.segments[seq].activity = Some(to);
                    }
                    if track.activity == Some(from) {
                        // What sections without an activity of their own fall back to.
                        track.activity = Some(to);
                    }
                    let values = tour_values(&track);
                    storage.set_track_activity(record.id, first_activity(&track), &values, now)?;
                    if let Some(name) = &new_name {
                        storage.rename_track(record.id, name, now)?;
                    }
                    Ok::<_, AppError>(())
                });
                changed.map_err(|aborted| aborted.error)?;
            }
            done.push(Retagged {
                id: record.id,
                name: record.name.unwrap_or_default(),
                sections: sections.len(),
                track: listed,
                new_name,
            });
        }
        if apply && !done.is_empty() {
            self.shared.changed_locally();
        }
        Ok(done)
    }

    /// Sets the activity of one section of a finished track and computes the
    /// statistics anew. A rest has none of its own: [`AppError::InvalidSection`],
    /// as for an index beyond the sections. Not while its points are not on
    /// this device: [`AppError::NotFetchedYet`].
    pub fn set_section_activity(
        &self,
        id: Uuid,
        index: usize,
        activity: Activity,
    ) -> Result<TrackDetail, AppError> {
        no_flight(activity)?;
        {
            let mut inner = self.shared.inner();
            if inner.recording_track() == Some(id) {
                return Err(AppError::RecordingActive);
            }
            if inner.storage.track(id)?.activity == Activity::Flight {
                return Err(AppError::FlightActivity);
            }
            not_without_points(&inner.storage, id)?;
            let mut track = inner.storage.load_track(id)?;
            match track.segments.get(index) {
                Some(segment) if !segment.is_rest() => {}
                _ => return Err(AppError::InvalidSection),
            }
            let now = now_ms();
            inner
                .storage
                .set_segment_activity(id, index, activity, now)?;
            track.segments[index].activity = Some(activity);
            inner.store_stats(id, &track, now)?;
        }
        self.shared.changed_locally();
        self.track_detail(id)
    }

    /// Not for flights that are not confirmed: [`AppError::FlightInvalid`].
    pub fn rename_track(&self, id: Uuid, name: &str) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        let renamed = inner.storage.transaction(|storage| {
            flights::edited(storage, id)?;
            Ok::<_, AppError>(storage.rename_track(id, name, now_ms())?)
        });
        renamed.map_err(|aborted| aborted.error)?;
        self.shared.changed_locally();
        Ok(())
    }

    /// Deletes a track with its photos and notes and their files, the original
    /// files of a flight, and what is stored for sending it; not the one being
    /// recorded, which would be lost on stopping. If it is being sent, that
    /// ends by itself soon.
    pub fn delete_track(&self, id: Uuid) -> Result<(), AppError> {
        let _files = self.shared.flight_files();
        let mut inner = self.shared.inner();
        if inner.recording_track() == Some(id) {
            return Err(AppError::RecordingActive);
        }
        // Lasting: the files must not be gone if the track comes back after a
        // power failure.
        let data_dir = &self.shared.data_dir;
        let (media, recordings) = flights::settled(data_dir, &mut inner.storage, |storage| {
            let files = (storage.list_media(id)?, storage.recording_ids_of(id)?);
            storage.delete_track(id, now_ms())?;
            storage.delete_transfer_sent_for(id)?;
            // Their files are fetched again if the tour lives again.
            for media in &files.0 {
                not_held(storage, media.id)?;
            }
            Ok(files)
        })?;
        remove_media_files(&self.shared.data_dir, &media);
        files::remove_unused(&self.shared.data_dir, &mut inner.storage, &recordings);
        self.shared.delete_package(id);
        self.shared.changed_locally();
        Ok(())
    }

    /// Imports every track of a GPX document. `activity` overrides the type named
    /// in the file and is required if the file names none.
    pub fn import_gpx(
        &self,
        xml: &str,
        activity: Option<Activity>,
    ) -> Result<Vec<TrackRecord>, AppError> {
        let tracks = read_tracks(xml, activity)?;
        let mut inner = self.shared.inner();
        let mut records = Vec::new();
        for (track, activity) in tracks {
            let values = tour_values(&typed(&track, activity));
            let id = inner
                .storage
                .import_track(&track, activity, &values, now_ms())?;
            records.push(inner.storage.track(id)?);
        }
        self.shared.changed_locally();
        Ok(records)
    }

    /// Serialises a stored track as GPX 1.1; not flights, whose original is
    /// the IGC file: [`AppError::FlightActivity`]. A tour whose points are
    /// not on this device yet:
    /// [`AppError::NotFetchedYet`].
    pub fn export_gpx(&self, id: Uuid) -> Result<String, AppError> {
        let track = {
            let inner = self.shared.inner();
            let track = inner.storage.load_track(id)?;
            if crate::sync::points_not_here(&inner.storage, id)? {
                return Err(AppError::NotFetchedYet);
            }
            track
        };
        if track.activity == Some(Activity::Flight) {
            return Err(AppError::FlightActivity);
        }
        Ok(write_gpx(&GpxDocument {
            name: track.name.clone(),
            waypoints: Vec::new(),
            tracks: vec![track],
        })?)
    }
}

impl Drop for App {
    fn drop(&mut self) {
        // The source's thread holds a reference to the shared state; stop it so
        // both can go away. So does the thread of synchronisation.
        // Those of the live position and of calls hold one only for moments.
        self.stop_location_source();
        self.shared.live.close();
        self.shared.calls.close();
        self.shared.sync.close();
    }
}
