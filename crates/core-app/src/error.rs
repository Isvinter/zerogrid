use flight_core::flight_recording::RecordingError;
use thiserror::Error;

/// Errors of application services.
#[derive(Debug, Error)]
pub enum AppError {
    #[error(transparent)]
    Storage(#[from] core_storage::StorageError),
    #[error(transparent)]
    Gpx(#[from] core_gpx::GpxError),
    #[error(transparent)]
    Track(#[from] core_track::TrackError),
    #[error(transparent)]
    Location(#[from] core_location::LocationError),
    #[error(transparent)]
    Maps(#[from] core_maps::MapsError),
    #[error(transparent)]
    Routing(#[from] core_routing::RoutingError),
    #[error("stored route cannot be read: {0}")]
    RoutePlan(String),
    #[error("route cannot be taken over: {0}")]
    RouteImport(String),
    #[error("no route is planned")]
    NoRoutePlanned,
    #[error("no map catalog is configured")]
    NoCatalog,
    #[error("no recording is in progress")]
    NoRecording,
    #[error("a recording is already in progress")]
    RecordingActive,
    #[error("there is no interrupted recording")]
    NothingInterrupted,
    #[error("the file does not say which activity the track is; choose one")]
    ActivityRequired,
    #[error("this is only possible with tours, not with flights")]
    FlightActivity,
    #[error("the flight cannot be stored or changed like this: {0}")]
    FlightInvalid(&'static str),
    #[error(transparent)]
    FlightRecording(#[from] RecordingError),
    #[error("the file is too large for a flight")]
    FlightTooLarge,
    #[error("the question whether it is the same flight has changed")]
    FlightQuestionChanged,
    /// It cannot be read or written, or is not the one that was imported.
    #[error("flight file: {0}")]
    FlightFile(String),
    #[error("exports cannot go into the folder of the original flight files")]
    FlightExportFolder,
    #[error("no such section, or a rest, whose activity cannot be set")]
    InvalidSection,
    #[error("a photo or note needs a fitting kind, source, file and text")]
    InvalidMedia,
    #[error("media file: {0}")]
    MediaFile(String),
    /// Like `MediaFile`, because the disk is full.
    #[error("media file: {0}")]
    MediaNoSpace(String),
    /// Like `MediaFile`, because of what is in the package.
    #[error("media file: {0}")]
    MediaEntry(String),
    #[error("not enough free space for the package")]
    ExportNoSpace,
    #[error("the export cannot be written: {0}")]
    Export(String),
    #[error("not a tour package: {0}")]
    TourPackage(String),
    #[error("unknown search category: {0}")]
    SearchCategory(String),
    #[error(transparent)]
    Transfer(#[from] TransferError),
}

/// Why pairing with Base, or sending a tour to it, failed. Carries no details,
/// so that no key can end up in a message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum TransferError {
    #[error("Base cannot be reached")]
    Unreachable,
    #[error("the connection to Base was interrupted")]
    Interrupted,
    #[error("not paired with Base")]
    NotPaired,
    #[error("another Base answered")]
    WrongBase,
    #[error("Base speaks another version of the protocol")]
    Version,
    #[error("not enough free space on Base")]
    BaseFull,
    #[error("Base rejected the request")]
    Rejected,
    #[error("another transfer is in progress")]
    Busy,
    #[error("not a pairing code")]
    PairCode,
    #[error("the pairing code has expired")]
    PairExpired,
    #[error("the pairing code was already used by another device")]
    PairUsed,
    #[error("internal error of the transfer")]
    Internal,
}

impl TransferError {
    /// Stable identifier, like [`AppError::code`].
    pub fn code(&self) -> &'static str {
        match self {
            TransferError::Unreachable => "transfer_unreachable",
            TransferError::Interrupted => "transfer_interrupted",
            TransferError::NotPaired => "transfer_not_paired",
            TransferError::WrongBase => "transfer_wrong_base",
            TransferError::Version => "transfer_version",
            TransferError::BaseFull => "transfer_base_full",
            TransferError::Rejected => "transfer_rejected",
            TransferError::Busy => "transfer_busy",
            TransferError::PairCode => "transfer_pair_code",
            TransferError::PairExpired => "transfer_pair_expired",
            TransferError::PairUsed => "transfer_pair_used",
            TransferError::Internal => "transfer_internal",
        }
    }
}

impl AppError {
    /// Stable identifier, used by user interfaces to pick a translated message.
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Storage(_) => "storage",
            AppError::Gpx(_) => "gpx",
            AppError::Track(_) => "track",
            AppError::Location(_) => "location",
            AppError::Maps(e) => e.code(),
            AppError::Routing(e) => match e {
                core_routing::RoutingError::TooFewWaypoints => "route_too_few_waypoints",
                core_routing::RoutingError::NoRoute(_) => "route_not_found",
                core_routing::RoutingError::Unavailable(_) => "routing_unavailable",
                core_routing::RoutingError::Incompatible { .. } => "routing_incompatible",
                _ => "routing",
            },
            AppError::RoutePlan(_) => "route_plan",
            AppError::RouteImport(_) => "route_import",
            AppError::NoRoutePlanned => "no_route_planned",
            AppError::NoCatalog => "no_catalog",
            AppError::NoRecording => "no_recording",
            AppError::RecordingActive => "recording_active",
            AppError::NothingInterrupted => "nothing_interrupted",
            AppError::ActivityRequired => "activity_required",
            AppError::FlightActivity => "flight_activity",
            AppError::FlightInvalid(_) => "flight_invalid",
            AppError::FlightRecording(RecordingError::NoDate) => "flight_no_date",
            AppError::FlightRecording(RecordingError::TooFewPoints) => "flight_too_few_points",
            AppError::FlightTooLarge => "flight_too_large",
            AppError::FlightQuestionChanged => "flight_question_changed",
            AppError::FlightFile(_) => "flight_file",
            AppError::FlightExportFolder => "flight_export_folder",
            AppError::InvalidSection => "invalid_section",
            AppError::InvalidMedia => "invalid_media",
            AppError::MediaFile(_) | AppError::MediaNoSpace(_) | AppError::MediaEntry(_) => {
                "media_file"
            }
            AppError::ExportNoSpace => "export_no_space",
            AppError::Export(_) => "export_failed",
            AppError::TourPackage(_) => "tour_package",
            AppError::SearchCategory(_) => "search_category",
            AppError::Transfer(e) => e.code(),
        }
    }
}
