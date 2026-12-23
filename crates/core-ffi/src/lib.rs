//! The core of the app as the mobile apps see it, through UniFFI.
//!
//! A thin wrapper around [`core_app::App`]: types the bindings can carry,
//! errors as stable codes. No logic of its own.

use std::fmt;
use std::path::Path;
use std::sync::Arc;

use core_app::{
    App, AppError, AppKind, AppListener, GuideStatus, LiveEnd, LiveStatus, RecordingStatus,
    SyncError, SyncStatus,
};
use core_location::{Fix, SourceStatus};
use core_maps::{Contours, Layer, StyleOptions, TilePath};
use core_storage::StorageError;

mod account;
mod attachments;
mod body;
mod calls;
mod guide;
mod live;
mod media;
mod messages;
mod pack;
mod plan;
mod search;
mod share;
mod stats;
mod sync;
mod track;
mod transfer;
mod wake;

pub use account::{AccountStatus, ScannedCode};
pub use attachments::{
    AttachmentInfo, PointInput, PreviewMediaInfo, SentMessageTourInfo, TakenOverInfo,
    TourPreviewInfo,
};
pub use body::{BodyFieldsInfo, BodyInfo};
pub use calls::{
    CallAccess, CallInfo, CallListener, CallMediaEvent, CallMediaOrder, CallPhaseInfo,
};
pub use guide::{GuidanceInfo, TurnInfo};
pub use live::{LiveInfo, LivePositionInfo};
pub use media::{MediaInput, MediaItem};
pub use messages::{ChatInfo, MessageContact, MessageInfo, message_text_ok};
pub use pack::{
    PackGear, PackGearInput, PackGroup, PackItem, PackListInfo, PackListSummaryInfo, PackModule,
    PackModuleInput, PackModuleItem, PackModuleState, PackOverviewInfo, PackRemoved,
    PackSportState, PackWeight,
};
pub use plan::{
    ElevationSample, EngineFailure, LatLon, LegInput, OptionInfo, OptionValue, PlanInput, PlanLeg,
    PlanResult, PlanTotals, ProfileChoice, SavedRoute, StageSummary, ValhallaEngine,
    failed_leg_color, leg_can_connect_straight, plan_add_waypoint, plan_empty, plan_move_waypoint,
    plan_remove_waypoint, plan_set_last_leg, plan_set_leg, plan_split_leg, plan_toggle_stage_end,
};
pub use search::{KnownPosition, RouteStart, SearchHit, SearchResults};
pub use share::{ImportedRoute, RegionEntry, RegionList, RemoteRouteEntry};
pub use stats::{
    StatsBar, StatsMilestone, StatsQuery, StatsRecord, StatsSpan, StatsSport, StatsSums, TourStats,
    ValuesRefreshInfo,
};
pub use sync::{SyncInfo, UnsyncedInfo};
pub use track::{
    FixInput, LineVertex, RecordingInfo, RestSettings, TourEnergyInfo, TrackSection, TrackSummary,
    TrackView, TripInfo,
};
pub use transfer::{
    PairedBaseInfo, SendObserver, SendProgressInfo, SendSummaryInfo, SentTourInfo, TourToSendInput,
    TourTransferInfo,
};

uniffi::setup_scaffolding!();

/// What the app is told about from inside the core.
#[uniffi::export(with_foreign)]
pub trait CoreListener: Send + Sync {
    /// A background operation failed.
    fn on_error(&self, message: String);
    /// Download progress of a region, in bytes.
    fn on_region_progress(&self, region: String, done: u64, total: u64);
    /// The recording changed: its state with the points added since the last call.
    fn on_recording(&self, status: RecordingInfo);
    /// The guidance changed: its status on start and whenever a fix changes
    /// it; `None` when it ends. Calls come in the order of the changes, under
    /// an internal lock: do not call into the guidance synchronously from
    /// inside it, not even `guidance_status` (it may deadlock with another
    /// thread); hand the status over to another thread instead.
    fn on_guidance(&self, status: Option<GuidanceInfo>);
    /// The synchronisation changed: its phase or problem, or the progress of
    /// a running round. Called from a background thread, with no lock held.
    fn on_sync(&self, status: SyncInfo);
    /// A round took these tours (ids) from the server: changed, new, deleted,
    /// or their files arrived. Called from a background thread.
    fn on_tours_changed(&self, tracks: Vec<String>);
    /// A round took these routes (ids) from the server: changed, new, deleted,
    /// or their plan arrived. Called from a background thread, with no lock held.
    fn on_routes_changed(&self, routes: Vec<String>);
    /// A round took gear, packing modules or packing lists from the server
    /// (changed, new or deleted); read again what is shown of them. A list
    /// deleted with its route comes by `on_routes_changed`. Called from a
    /// background thread, with no lock held.
    fn on_pack_changed(&self);
    /// A round took messages or contacts from the server, or the server
    /// refused one of one's own messages; read again what is shown of them
    /// (conversations, the open conversation, the unread count). Called from
    /// a background thread, with no lock held.
    fn on_messages_changed(&self);
    /// The own live position began, was reported, could not be reported or
    /// ended: its state, `None` once it is no longer sent. `ended` says why
    /// then: `stopped`, `over`, `silent` (the server took no report for twelve
    /// hours), `elsewhere` (another device of the account sends now),
    /// `no_recipient` or `signed_out`; empty otherwise. `None` with an empty
    /// word says only that the server knows of the end (see `live_ending`).
    /// Calls come in the order of the changes, from any thread, with no lock
    /// held.
    fn on_live(&self, status: Option<LiveInfo>, ended: String);
    /// Something changed in what `live_positions` gives; read it again. Called
    /// from any thread, with no lock held.
    fn on_live_positions(&self);
    /// The body data of the account changed: saved here, opened with the
    /// password or taken from the server in a round; read them and the energy
    /// of the open tours again. Called from any thread, with no lock held.
    fn on_body_changed(&self);
}

/// A failure, with a stable code for a translated message. The codes of the
/// accounts are those Base uses.
#[derive(Debug, uniffi::Error)]
pub enum CoreError {
    Failed {
        code: String,
        message: String,
    },
    /// `claim_needed`: entries without owner would become the account's;
    /// ask first, then call again with `claim`.
    ClaimNeeded {
        tours: u64,
        routes: u64,
        flights: u64,
        gear: u64,
        modules: u64,
        message: String,
    },
    /// `too_many_attempts`: the account waits this many seconds.
    TooManyAttempts {
        retry_after_s: u64,
        message: String,
    },
    /// `route_not_shown`: "save" was asked for a route on screen that is not
    /// the planned one (a plan asked there was dropped, or a round put a
    /// newer plan in its place). Nothing was written.
    PlanNotShown {
        message: String,
    },
}

impl CoreError {
    /// The stable code of the failure.
    pub fn code(&self) -> &str {
        match self {
            CoreError::Failed { code, .. } => code,
            CoreError::ClaimNeeded { .. } => "claim_needed",
            CoreError::TooManyAttempts { .. } => "too_many_attempts",
            CoreError::PlanNotShown { .. } => "route_not_shown",
        }
    }

    fn message(&self) -> &str {
        match self {
            CoreError::Failed { message, .. }
            | CoreError::ClaimNeeded { message, .. }
            | CoreError::TooManyAttempts { message, .. }
            | CoreError::PlanNotShown { message } => message,
        }
    }
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message())
    }
}

impl std::error::Error for CoreError {}

impl From<AppError> for CoreError {
    fn from(error: AppError) -> Self {
        let message = error.to_string();
        match error {
            AppError::ClaimNeeded(counts) => CoreError::ClaimNeeded {
                tours: counts.tours,
                routes: counts.routes,
                flights: counts.flights,
                gear: counts.gear,
                modules: counts.modules,
                message,
            },
            AppError::Sync(SyncError::TooManyAttempts { retry_after_s }) => {
                CoreError::TooManyAttempts {
                    retry_after_s,
                    message,
                }
            }
            AppError::PlanNotShown => CoreError::PlanNotShown { message },
            error => CoreError::Failed {
                code: code_of(&error).into(),
                message,
            },
        }
    }
}

/// The code the app knows `e` by, the same as in Base. Every variant is
/// named, so that a new one cannot go without a code: the accounts and the
/// server have codes of their own here, the rest keep those of the core.
fn code_of(e: &AppError) -> &'static str {
    match e {
        AppError::Storage(StorageError::NoOwner) | AppError::NotSignedIn => "not_signed_in",
        AppError::Storage(StorageError::OtherOwner) => "other_account_entry",
        AppError::ClaimNeeded(_) => "claim_needed",
        AppError::OtherAccountOnDevice => "other_account_on_device",
        AppError::NoServerAddress => "no_server_address",
        AppError::AccountGone => "account_gone",
        AppError::AccountDisabled => "account_disabled",
        AppError::WrongPassword => "wrong_password",
        AppError::NoLocalPassword => "no_local_password",
        AppError::Sync(e) => sync_code(e),
        // Unlike Base, a missing entry keeps the code `storage` the app
        // already knows it by.
        AppError::Storage(_)
        | AppError::Gpx(_)
        | AppError::Track(_)
        | AppError::Location(_)
        | AppError::Maps(_)
        | AppError::Routing(_)
        | AppError::RoutePlan(_)
        | AppError::RouteImport(_)
        | AppError::NoRoutePlanned
        | AppError::PlanNotShown
        | AppError::NoCatalog
        | AppError::NoRecording
        | AppError::RecordingActive
        | AppError::NothingInterrupted
        | AppError::ActivityRequired
        | AppError::FlightActivity
        | AppError::FlightInvalid(_)
        | AppError::FlightRecording(_)
        | AppError::FlightTooLarge
        | AppError::FlightQuestionChanged
        | AppError::FlightFile(_)
        | AppError::FlightExportFolder
        | AppError::InvalidSection
        | AppError::InvalidMedia
        | AppError::MediaFile(_)
        | AppError::MediaNoSpace(_)
        | AppError::MediaEntry(_)
        | AppError::ExportNoSpace
        | AppError::Export(_)
        | AppError::TourPackage(_)
        | AppError::SearchCategory(_)
        | AppError::Transfer(_)
        | AppError::PublishNoServer
        | AppError::PublishUnreachable
        | AppError::PublishNotAServer
        | AppError::PublishWrongKey
        | AppError::PublishServerNewer
        | AppError::PublishNoSpace { .. }
        | AppError::PublishRegionChanged(_)
        | AppError::PublishRejected(_)
        | AppError::PublishCancelled
        | AppError::PublishEmptyRegion
        | AppError::PublishVersionBlocked
        | AppError::NotFetchedYet
        | AppError::Pack(_)
        | AppError::PackListUnreadable
        | AppError::MessageText
        | AppError::NoSuchContact
        | AppError::LiveUnsupported
        | AppError::LiveCancelled
        | AppError::CallsUnsupported
        | AppError::CallRunning
        | AppError::AttachmentTooLarge
        | AppError::AttachmentNotHere
        | AppError::AttachmentDamaged
        | AppError::NotATakeover
        | AppError::NotAPicture(_)
        | AppError::PictureTool(_)
        | AppError::Body(_)
        | AppError::BodyDamaged => e.code(),
    }
}

/// What the account server answered.
fn sync_code(e: &SyncError) -> &'static str {
    match e {
        SyncError::BadAddress => "bad_address",
        SyncError::Unreachable => "unreachable",
        SyncError::NotAServer => "not_a_server",
        SyncError::AccountsOff => "accounts_off",
        SyncError::WrongCredentials => "wrong_credentials",
        SyncError::InvalidCode => "invalid_code",
        SyncError::ExpiredCode => "expired_code",
        SyncError::WeakPassword => "weak_password",
        SyncError::TooManyAttempts { .. } => "too_many_attempts",
        SyncError::SignedOut => "signed_out",
        SyncError::Disabled => "disabled",
        SyncError::NotFound => "server_not_found",
        SyncError::Unsupported => "server_unsupported",
        SyncError::WrongTopic => "wrong_topic",
        // The account calls never end like this; the sync round names them itself.
        SyncError::Server(_)
        | SyncError::NoSync
        | SyncError::ClockAhead
        | SyncError::ChecksumMismatch
        | SyncError::ServerFull
        | SyncError::TooLarge
        | SyncError::Cancelled
        | SyncError::LocalFile
        | SyncError::LiveEnded
        | SyncError::NoRecipient
        | SyncError::DeviceFull => "server_error",
    }
}

impl From<core_maps::MapsError> for CoreError {
    fn from(error: core_maps::MapsError) -> Self {
        CoreError::Failed {
            code: error.code().into(),
            message: error.to_string(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TileData {
    pub data: Vec<u8>,
    pub mime: String,
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RegionSummary {
    pub id: String,
    pub name: String,
    pub version: String,
    pub enabled: bool,
    /// Space the region takes on disk.
    pub bytes: u64,
}

/// The installed regions.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MapOverview {
    pub regions: Vec<RegionSummary>,
    /// West, south, east, north; `None` if nothing is installed.
    pub bounds: Option<Vec<f64>>,
    pub attribution: Vec<String>,
}

/// Hands the core's notifications to the app.
struct Listener(Arc<dyn CoreListener>);

impl AppListener for Listener {
    fn on_position(&self, _fix: &Fix) {}
    fn on_recording(&self, status: &RecordingStatus) {
        self.0.on_recording(track::recording_info(status));
    }
    fn on_guidance(&self, status: Option<&GuideStatus>) {
        self.0.on_guidance(status.map(guide::guidance_info));
    }
    fn on_source_status(&self, _status: &SourceStatus) {}
    fn on_error(&self, message: &str) {
        self.0.on_error(message.into());
    }
    fn on_region_progress(&self, progress: &core_maps::Progress) {
        self.0
            .on_region_progress(progress.region.clone(), progress.done, progress.total);
    }
    fn on_sync(&self, status: &SyncStatus) {
        self.0.on_sync(sync::sync_info(status));
    }
    fn on_sync_tours(&self, tracks: &[uuid::Uuid]) {
        self.0
            .on_tours_changed(tracks.iter().map(ToString::to_string).collect());
    }
    fn on_sync_routes(&self, routes: &[uuid::Uuid]) {
        self.0
            .on_routes_changed(routes.iter().map(ToString::to_string).collect());
    }
    fn on_sync_pack(&self) {
        self.0.on_pack_changed();
    }
    fn on_sync_messages(&self, _chats: &[uuid::Uuid]) {
        self.0.on_messages_changed();
    }
    fn on_live(&self, status: Option<&LiveStatus>, ended: Option<LiveEnd>) {
        self.0
            .on_live(status.cloned().map(LiveInfo::from), live::end_name(ended));
    }
    fn on_live_positions(&self) {
        self.0.on_live_positions();
    }
    fn on_body_changed(&self) {
        self.0.on_body_changed();
    }
}

#[derive(uniffi::Object)]
pub struct CoreApp {
    pub(crate) app: App,
    /// Which sending `pause_sending` and `cancel_sending` mean.
    pub(crate) transfer: transfer::Gate,
}

#[uniffi::export]
impl CoreApp {
    /// Opens the core with its data in `data_dir` (database `outdoor.sqlite`,
    /// regions in `regions/`), creating what is missing.
    #[uniffi::constructor]
    pub fn open(data_dir: String, listener: Arc<dyn CoreListener>) -> Result<Arc<Self>, CoreError> {
        let db = Path::new(&data_dir).join("outdoor.sqlite");
        let app = App::open(&db, Arc::new(Listener(listener)))?;
        // The account of this phone, if any, is open from the start. No round
        // runs before the app calls `sync_resume`.
        app.set_app_kind(AppKind::Trail);
        app.resume_account()?;
        Ok(Arc::new(CoreApp {
            app,
            transfer: transfer::Gate::default(),
        }))
    }

    pub fn overview(&self) -> Result<MapOverview, CoreError> {
        let overview = self.app.map_overview();
        Ok(MapOverview {
            regions: overview
                .regions
                .into_iter()
                .filter_map(|region| {
                    region.installed_version.map(|version| RegionSummary {
                        id: region.id,
                        name: region.name,
                        version,
                        enabled: region.enabled,
                        bytes: region.size,
                    })
                })
                .collect(),
            bounds: overview.installed_bounds.map(Vec::from),
            attribution: overview.attribution,
        })
    }

    /// Installs a region package from a directory with `manifest.json` and its
    /// files. The files are verified and moved; a broken package is left as it is.
    pub fn install_local_region(&self, package_dir: String) -> Result<RegionSummary, CoreError> {
        let region = self.app.install_local_region(Path::new(&package_dir))?;
        Ok(RegionSummary {
            id: region.manifest.id,
            name: region.manifest.name,
            version: region.manifest.version,
            enabled: region.enabled,
            bytes: region.bytes,
        })
    }

    /// A map tile, `path` like `/basemap/14/8700/5720`; `None` if no region has it.
    pub fn tile(&self, path: String) -> Result<Option<TileData>, CoreError> {
        let tile: TilePath = path.parse().map_err(|()| CoreError::Failed {
            code: "tile_path".into(),
            message: format!("not a tile path: {path}"),
        })?;
        let found = self.app.map_tile(tile.layer, tile.z, tile.x, tile.y)?;
        Ok(found.map(|tile| TileData {
            data: tile.data,
            mime: tile.mime.into(),
        }))
    }

    /// A style of `styles/` filled for the installed regions, with tile and
    /// font URLs under `tiles_base`. Contour lines come from the packages;
    /// without any, the style has none. `dark` gives the black OLED variant.
    pub fn offline_style(
        &self,
        style_json: String,
        tiles_base: String,
        dark: bool,
    ) -> Result<String, CoreError> {
        let overview = self.app.map_overview();
        let options = StyleOptions {
            tiles_base: &tiles_base,
            bounds: overview.installed_bounds,
            attribution: &overview.attribution,
            appearance: if dark {
                core_maps::Appearance::Dark
            } else {
                core_maps::Appearance::Light
            },
            contours: if self.app.map_has_layer(Layer::Contours) {
                Contours::Tiles
            } else {
                Contours::Omit
            },
        };
        Ok(core_maps::offline_style(&style_json, &options)?)
    }
}
