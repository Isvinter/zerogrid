use core_storage::{OwnedCounts, StorageError};
use core_sync::error::SyncError;
pub use core_transfer::TransferError;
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
    /// "Save" was asked for a route on screen that is not the planned one:
    /// a plan asked there was dropped, or a round put a newer plan in its
    /// place. Nothing was written.
    #[error("the planned route is not the one shown; nothing was saved")]
    PlanNotShown,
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
    #[error("no server is set up for publishing")]
    PublishNoServer,
    #[error("the server cannot be reached")]
    PublishUnreachable,
    #[error("no ZeroGrid server answers at this address")]
    PublishNotAServer,
    #[error("the server does not accept the key")]
    PublishWrongKey,
    #[error("the server has a newer version of the region")]
    PublishServerNewer,
    #[error("not enough space on the server: {needed_bytes} bytes needed, {free_bytes} free")]
    PublishNoSpace { needed_bytes: u64, free_bytes: u64 },
    /// The file differs from what the manifest of the installed region says.
    #[error("the region changed on disk: {0}")]
    PublishRegionChanged(String),
    /// The names of the files the server would not take.
    #[error("the server rejected {}", .0.join(", "))]
    PublishRejected(Vec<String>),
    #[error("publishing was cancelled")]
    PublishCancelled,
    #[error("the region has no files to publish")]
    PublishEmptyRegion,
    /// Another package of this version is still kept on the server, until it
    /// deletes it after its waiting time.
    #[error("the server still keeps another package of this version")]
    PublishVersionBlocked,
    /// The entries without owner would become those of the account; the
    /// user has to agree first.
    #[error(
        "{} tours, {} routes, {} flights, {} pieces of gear and {} modules would be taken over",
        .0.tours, .0.routes, .0.flights, .0.gear, .0.modules
    )]
    ClaimNeeded(OwnedCounts),
    #[error("another account is signed in on this device")]
    OtherAccountOnDevice,
    #[error("no server address is set")]
    NoServerAddress,
    #[error("no account is signed in")]
    NotSignedIn,
    /// The server signed this device out of the account.
    #[error("this device was signed out at the server")]
    AccountGone,
    #[error("the account is disabled")]
    AccountDisabled,
    #[error("wrong password")]
    WrongPassword,
    /// The server cannot be reached, and the password was never checked on
    /// this device.
    #[error("the password cannot be checked without the server")]
    NoLocalPassword,
    #[error(transparent)]
    Sync(SyncError),
    /// The points of this tour are not on this device yet.
    #[error("the points of this tour are not on this device yet")]
    NotFetchedYet,
    /// Gear or a packing module was refused by its rules; nothing was written.
    #[error(transparent)]
    Pack(#[from] core_pack::PackError),
    /// The stored packing list cannot be read or is of a newer format; it is
    /// neither shown nor changed, only deleted.
    #[error("the packing list was written by a newer version or is damaged")]
    PackListUnreadable,
    /// A message needs 1 to 4000 characters once spaces at both ends are
    /// left out; nothing was stored.
    #[error("a message needs 1 to 4000 characters")]
    MessageText,
    /// Messages go only to a contact the server lists; nothing was stored.
    #[error("no such contact")]
    NoSuchContact,
    /// The server is older than the live position; nothing has begun.
    #[error("the server cannot pass on a live position")]
    LiveUnsupported,
    /// The live position was stopped, or started anew, while the server was
    /// still asked for this start; nothing has begun.
    #[error("the live position was stopped or started anew meanwhile")]
    LiveCancelled,
    /// The server connects no calls, or is reached by `https`; nothing has
    /// begun.
    #[error("the server cannot connect calls")]
    CallsUnsupported,
    /// A call rings or runs already; it goes on.
    #[error("there is a call already")]
    CallRunning,
    /// Larger than any server takes; nothing was stored.
    #[error("the file is too large to be sent")]
    AttachmentTooLarge,
    /// The points of a tour or the plan of a route, its own or one in a
    /// message, are not on this device yet.
    #[error("what is to be sent or shown is not on this device yet")]
    AttachmentNotHere,
    /// The tour or route in a message cannot be read; nothing was stored.
    #[error("what the message carries is damaged")]
    AttachmentDamaged,
    /// Only a tour or route in a message of another account is taken over,
    /// and only such a tour can be left out of the statistics.
    #[error("this is no tour or route taken from somebody else")]
    NotATakeover,
    /// What was chosen to be sent as a picture is none, or cannot be read as
    /// one; nothing was stored.
    #[error("this is not a picture: {0}")]
    NotAPicture(String),
    /// The program that converts pictures (ffmpeg) does not run here.
    #[error("the pictures cannot be converted: {0}")]
    PictureTool(String),
    /// A body value out of range; nothing was stored. Names the field, never the value.
    #[error(transparent)]
    Body(#[from] core_track::BodyError),
    /// The stored body data cannot be read; they are not overwritten.
    #[error("the stored body data cannot be read")]
    BodyDamaged,
}

impl AppError {
    /// Stable identifier, used by user interfaces to pick a translated message.
    pub fn code(&self) -> &'static str {
        match self {
            AppError::Storage(StorageError::NoOwner) => "account_not_signed_in",
            AppError::Storage(StorageError::OtherOwner) => "other_account_entry",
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
            AppError::PlanNotShown => "route_not_shown",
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
            AppError::PublishNoServer => "publish_no_server",
            AppError::PublishUnreachable => "publish_unreachable",
            AppError::PublishNotAServer => "publish_not_a_server",
            AppError::PublishWrongKey => "publish_wrong_key",
            AppError::PublishServerNewer => "publish_server_newer",
            AppError::PublishNoSpace { .. } => "publish_no_space",
            AppError::PublishRegionChanged(_) => "publish_region_changed",
            AppError::PublishRejected(_) => "publish_rejected",
            AppError::PublishCancelled => "publish_cancelled",
            AppError::PublishEmptyRegion => "publish_empty_region",
            AppError::PublishVersionBlocked => "publish_version_blocked",
            AppError::ClaimNeeded(_) => "account_claim_needed",
            AppError::OtherAccountOnDevice => "account_other_on_device",
            AppError::NoServerAddress => "account_no_server",
            AppError::NotSignedIn => "account_not_signed_in",
            AppError::AccountGone => "account_gone",
            AppError::AccountDisabled => "account_disabled",
            AppError::WrongPassword => "account_wrong_password",
            AppError::NoLocalPassword => "account_no_local_password",
            AppError::Sync(e) => sync_code(e),
            AppError::NotFetchedYet => "not_fetched_yet",
            AppError::Pack(e) => e.code(),
            AppError::PackListUnreadable => "pack_list_unreadable",
            AppError::MessageText => "message_text",
            AppError::NoSuchContact => "no_such_contact",
            AppError::LiveUnsupported => "live_unsupported",
            AppError::LiveCancelled => "live_cancelled",
            AppError::CallsUnsupported => "calls_unsupported",
            AppError::CallRunning => "call_running",
            AppError::AttachmentTooLarge => "attachment_too_large",
            AppError::AttachmentNotHere => "attachment_not_here",
            AppError::AttachmentDamaged => "attachment_damaged",
            AppError::NotATakeover => "not_a_takeover",
            AppError::NotAPicture(_) => "not_a_picture",
            AppError::PictureTool(_) => "picture_tool",
            AppError::Body(e) => match e {
                core_track::BodyError::BirthYear => "body_birth_year",
                core_track::BodyError::Height => "body_height",
                core_track::BodyError::Weight => "body_weight",
                core_track::BodyError::Bike => "body_bike",
                core_track::BodyError::ExtraLoad => "body_extra_load",
            },
            AppError::BodyDamaged => "body_damaged",
        }
    }
}

/// Codes of what the server answered: `sync_` and the kind.
fn sync_code(error: &SyncError) -> &'static str {
    match error {
        SyncError::BadAddress => "sync_bad_address",
        SyncError::Unreachable => "sync_unreachable",
        SyncError::NotAServer => "sync_not_a_server",
        SyncError::AccountsOff => "sync_accounts_off",
        SyncError::WrongCredentials => "sync_wrong_credentials",
        SyncError::InvalidCode => "sync_invalid_code",
        SyncError::ExpiredCode => "sync_expired_code",
        SyncError::WeakPassword => "sync_weak_password",
        SyncError::TooManyAttempts { .. } => "sync_too_many_attempts",
        SyncError::SignedOut => "sync_signed_out",
        SyncError::Disabled => "sync_disabled",
        SyncError::NotFound => "sync_not_found",
        SyncError::Unsupported => "sync_unsupported",
        SyncError::Server(_) => "sync_server",
        SyncError::NoSync => "sync_no_sync",
        SyncError::ClockAhead => "sync_clock_ahead",
        SyncError::ChecksumMismatch => "sync_checksum_mismatch",
        SyncError::ServerFull => "sync_server_full",
        SyncError::TooLarge => "sync_too_large",
        SyncError::Cancelled => "sync_cancelled",
        SyncError::LocalFile => "sync_local_file",
        SyncError::DeviceFull => "sync_device_full",
        SyncError::LiveEnded => "sync_live_ended",
        SyncError::NoRecipient => "sync_no_recipient",
        SyncError::WrongTopic => "sync_wrong_topic",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// apps/base/ui/src/publish.ts reads the numbers and the file names out of
    /// these messages: change both together.
    #[test]
    fn publish_messages_the_ui_reads_stay_as_they_are() {
        let no_space = AppError::PublishNoSpace {
            needed_bytes: 1234,
            free_bytes: 56,
        };
        assert_eq!(
            no_space.to_string(),
            "not enough space on the server: 1234 bytes needed, 56 free"
        );
        let rejected = AppError::PublishRejected(vec!["a.pmtiles".into(), "b.pmtiles".into()]);
        assert_eq!(
            rejected.to_string(),
            "the server rejected a.pmtiles, b.pmtiles"
        );
    }
}
