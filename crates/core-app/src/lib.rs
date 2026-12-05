//! Application services: the one place where location, recording, storage and
//! GPX come together. User interfaces (the Tauri shell now, native mobile apps
//! later) call [`App`] and render what it reports through [`AppListener`].

mod accounts;
mod app;
mod error;
mod flights;
mod guide;
mod media;
mod package;
mod photos;
mod plan;
mod publish;
mod receive;
mod regions;
mod routes;
mod search;
mod search_routes;
mod share;
mod sync;
mod tour_import;
mod transfer;

pub use accounts::{AccountInfo, AccountsOverview, SessionState, SignIn, Unlocked};
pub use app::{
    App, AppListener, LinePoint, RecordingPhase, RecordingStatus, SectionDetail, TrackDetail,
};
pub use core_storage::OwnedCounts;
pub use core_sync::error::SyncError;
pub use core_sync::wire::{AppKind, DeviceInfo as AccountDevice};
pub use error::{AppError, TransferError};
pub use flights::{
    FLIGHTS_DIR, FlightChange, FlightDetail, FlightEntry, FlightImport, FlightMode,
    FlightProfilePoint, FlightQuestion, MAX_IGC_BYTES, RecordingInfo, StartValue, ToursOverview,
    recording_id,
};
pub use guide::{
    Guide, GuideParams, GuidePhase, GuideStatus, HintParams, HintStage, LegKind, LegSpan, LineTurn,
    NextWaypoint, OffNetwork, Projection, Remaining, RouteLine, TurnHint, WayBack, WayBackRouter,
    WayBackTarget,
};
pub use media::{FileState, MediaDetail, MediaInput};
pub use package::{
    Elevation, MediaInfo, PACKAGE_FORMAT, PACKAGE_VERSION, SectionInfo, TourInfo, TourManifest,
    notes_markdown, package_path, tour_manifest,
};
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
pub use tour_import::{ImportMode, TourImport};
pub use transfer::{
    PairedBase, SectionMark, SendControl, SendPhase, SendProgress, SendStatus, SendSummary,
    SentTour, TourMarks, TourToSend, TourTransfer, wire,
};
