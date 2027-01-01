//! Application services: the one place where location, recording, storage and
//! GPX come together. User interfaces (the Tauri shell now, native mobile apps
//! later) call [`App`] and render what it reports through [`AppListener`].

mod account_setting;
mod accounts;
mod app;
mod attachments;
mod body;
mod calls;
mod energy;
mod error;
mod farewell;
mod flights;
mod gpx_import;
mod guide;
mod live;
mod media;
mod messages;
mod outdoor_folders;
mod pack;
mod pack_list;
mod package;
mod photo_labels;
mod photos;
mod plan;
mod publish;
mod receive;
mod regions;
mod routes;
mod search;
mod search_routes;
mod share;
mod statistics;
mod sync;
mod takeover;
mod tour_check;
mod tour_import;
mod tour_path;
mod tour_values;
mod transfer;
mod trip;
mod wake;

pub use accounts::{AccountInfo, AccountsOverview, SessionState, SignIn, Unlocked};
pub use app::{
    App, AppListener, LinePoint, RecordingPhase, RecordingStatus, Retagged, SectionDetail,
    TrackDetail,
};
// `SentTour` is the one of `transfer` (sent to a Base at home).
pub use attachments::{AttachmentFile, AttachmentView, PlacePoint, SentTour as SentTourMessage};
pub use body::{BodyState, BodySync};
pub use calls::{CallEnd, CallObserver, CallPhase, CallView, MediaEvent, MediaOrder};
pub use core_storage::{
    MediaKind, MediaSource, OwnedCounts, PhotoLabel, SyncBacklog, SyncState, Unsynced,
};
pub use core_sync::call::TurnAccess;
pub use core_sync::error::SyncError;
pub use core_sync::wire::{AppKind, DeviceInfo as AccountDevice};
pub use energy::{EnergyStatus, TourEnergyView};
pub use error::{AppError, TransferError};
pub use flights::{
    FLIGHTS_DIR, FlightChange, FlightDetail, FlightEntry, FlightImport, FlightMode,
    FlightProfilePoint, FlightQuestion, MAX_IGC_BYTES, RecordingInfo, StartValue, ToursOverview,
    flight_id_of, recording_id,
};
pub use gpx_import::GpxImport;
pub use guide::{
    Guide, GuideParams, GuidePhase, GuideStatus, HintParams, HintStage, LegKind, LegSpan, LineTurn,
    NextWaypoint, OffNetwork, Projection, Remaining, RouteLine, TurnHint, WayBack, WayBackRouter,
    WayBackTarget,
};
pub use live::{LiveEnd, LivePosition, LiveStatus};
pub use media::{FileState, MediaDetail, MediaInput};
pub use messages::{ChatSummary, Contact, MessageState, MessageView};
pub use pack::{GearView, ModuleView, PackOverview};
pub use pack_list::{PackListSummary, PackListView};
pub use package::{
    Elevation, MediaInfo, PACKAGE_FORMAT, PACKAGE_VERSION, SectionInfo, TourInfo, TourManifest,
    notes_markdown, package_path, tour_manifest,
};
pub use photo_labels::{PhotoRange, PhotosByLabel, TourPhotos};
pub use photos::picture_ext;
pub use plan::{
    KnownPosition, Leg, LegError, LegSpec, MAX_POSITION_AGE_S, PlanRequest, RoutePlan, RoutePoint,
    RouteStart, Stage, Totals,
};
pub use publish::{
    PublishOverview, PublishPhase, PublishProgress, PublishState, PublishTarget, PublishedRegion,
    ServerOnlyRegion, ServerProblem,
};
pub use receive::{
    Authorized, DeviceInfo, ItemKind, Pairing, Question, QuestionKind, Receiver, ReceiverOptions,
    Reply, SignedHead, TransferEvent,
};
pub use regions::{MapOverview, RegionInfo, RegionState, RegionsOverview};
pub use routes::{ProfileInfo, RouterFactory};
pub use search::{SearchHit, SearchResults};
pub use search_routes::{ROUTE_LIMIT_M, RouteFrom};
pub use share::{
    ImportOutcome, ImportedRoute, RemoteRoute, RemoteRouteState, SharedRoute, SharedRouteInfo,
};
pub use statistics::{StatisticsExtent, TourStatisticsView};
pub use sync::{SyncPhase, SyncProblem, SyncStatus};
pub use takeover::{PreviewMedia, TakenKind, TakenOver, TourPreview};
pub use tour_check::{SportsChanged, Suspect, TourCheck};
pub use tour_import::{ImportMode, TourImport};
pub use tour_path::TourPath;
pub use tour_values::ValuesRefresh;
pub use transfer::{
    PairedBase, SectionMark, SendControl, SendPhase, SendProgress, SendStatus, SendSummary,
    SentTour, TourMarks, TourToSend, TourTransfer, wire,
};
pub use trip::{TripSource, TripStatus};

/// Switches for tests of this crate and of the apps; not part of the API.
#[doc(hidden)]
pub mod testing {
    use core_sync::round::{Policy, Report, RoundError};
    use uuid::Uuid;

    use crate::App;
    pub use crate::calls::CallTiming;
    pub use crate::live::LiveTiming;
    pub use crate::sync::SyncTiming;

    /// One round for the account `user` with its stored access, on the
    /// caller's thread, whoever is signed in; files above `max_file_bytes`
    /// count as too large.
    pub fn sync_round(
        app: &App,
        user: Uuid,
        policy: Policy,
        max_file_bytes: u64,
    ) -> Result<Report, RoundError> {
        crate::sync::round_by_hand(app, user, policy, max_file_bytes, None)
    }

    /// Like [`sync_round`], with a server that delivers messages but says it
    /// takes none with attachments.
    pub fn sync_round_without_attachments(app: &App, user: Uuid) -> Result<Report, RoundError> {
        let policy = Policy { large_files: true };
        let max = core_sync::store::MAX_FILE_BYTES;
        crate::sync::round_by_hand_to(app, user, policy, max, None, Some(false))
    }

    /// Opens an account of this device without its password, for tests and
    /// for tools run by hand on a database (`examples/retag_activity.rs`):
    /// who has the database file has its entries anyway. Never for an app.
    pub fn open_account(app: &App, user: Uuid) -> Result<(), crate::AppError> {
        app.open_unchecked(user)
    }

    /// What the terrain model makes of `track`: statistics and, with
    /// `with_blocks`, the energy blocks of its sections.
    pub fn terrain_values(
        app: &App,
        track: &core_track::Track,
        with_blocks: bool,
    ) -> Result<Option<crate::tour_values::TerrainValues>, crate::AppError> {
        app.dem_stats(track, with_blocks)
    }

    /// With `true`, the app starts no round by itself.
    pub fn set_sync_manual(app: &App, manual: bool) {
        crate::sync::set_manual(app, manual);
    }

    /// Whether the app asked itself for a round since the last call (a
    /// local change, or points kept by a round); forgets it.
    pub fn take_sync_asked(app: &App) -> bool {
        crate::sync::take_asked(app)
    }

    /// How long the app waits for what before and between rounds.
    pub fn set_sync_timing(app: &App, timing: SyncTiming) {
        crate::sync::set_timing(app, timing);
    }

    /// When the app reports its live position and looks for those of others.
    pub fn set_live_timing(app: &App, timing: LiveTiming) {
        app.shared.live.set_timing(timing);
    }

    /// How long calls wait for what.
    pub fn set_call_timing(app: &App, timing: CallTiming) {
        app.shared.calls.set_timing(timing);
    }

    /// Moves the clock of every app of this process by `offset_ms`.
    pub fn set_clock_offset_ms(offset_ms: i64) {
        crate::app::CLOCK_OFFSET_MS.store(offset_ms, std::sync::atomic::Ordering::Relaxed);
    }
}
