use core_app::{AppError, OwnedCounts, SyncError};
use core_book::calendar::{CalendarEditError, DayError};
use core_book::review::ReviewEditError;
use core_book::{BookError, EditError, StoreError};
use core_storage::StorageError;
use photo_library::LibraryError;
use serde::Serialize;

/// What a first sign-in would take over.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Claim {
    #[serde(flatten)]
    pub entries: OwnedCounts,
    /// Photo folders, which the core knows nothing of.
    pub folders: usize,
    /// Persons with a name that were recognised on photos; as the folders.
    pub persons: usize,
    /// Photo calendars and the days in the list of birthdays; as the folders.
    pub calendars: usize,
    pub own_days: usize,
    /// Whether that list cannot be read; it would stay without an account.
    pub days_unread: bool,
    /// Reviews of a year; as the folders.
    pub reviews: usize,
}

impl From<OwnedCounts> for Claim {
    fn from(entries: OwnedCounts) -> Self {
        Self {
            entries,
            folders: 0,
            persons: 0,
            calendars: 0,
            own_days: 0,
            days_unread: false,
            reviews: 0,
        }
    }
}

/// Error as the frontend sees it: a stable code for translation plus details.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: &'static str,
    pub message: String,
    /// With `claim_needed`: what a first sign-in would take over.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub claim: Option<Box<Claim>>,
    /// With `too_many_attempts`: seconds until the next try.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_after_s: Option<u64>,
    /// With `book_too_long`, `calendar_too_long` and `review_too_long`: the most
    /// characters there may be.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub most: Option<usize>,
    /// With `review_nothing`: what may be the reason, in German for the user.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
}

impl From<AppError> for CommandError {
    fn from(e: AppError) -> Self {
        let mut error = Self::new(code_of(&e), e.to_string());
        match e {
            AppError::ClaimNeeded(counts) => error.claim = Some(Box::new(counts.into())),
            AppError::Sync(SyncError::TooManyAttempts { retry_after_s }) => {
                error.retry_after_s = Some(retry_after_s);
            }
            _ => {}
        }
        error
    }
}

/// The code the page knows `e` by. Every variant is named, so that a new one
/// cannot go without a code of its own: the accounts and the server have
/// codes for the page here, the rest keep those of the core.
fn code_of(e: &AppError) -> &'static str {
    match e {
        // Not trouble with the database: the page reads its list again.
        AppError::Storage(StorageError::NotFound(_)) => "not_found",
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
        | AppError::Pack(_)
        | AppError::PackListUnreadable
        | AppError::NotFetchedYet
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
        | SyncError::WrongTopic
        | SyncError::DeviceFull => "server_error",
    }
}

impl From<region_builder::BuildError> for CommandError {
    fn from(e: region_builder::BuildError) -> Self {
        Self::new(e.code(), e.to_string())
    }
}

impl From<StoreError> for CommandError {
    fn from(e: StoreError) -> Self {
        let code = match &e {
            StoreError::Gone => "not_found",
            StoreError::Damaged => "book_damaged",
            StoreError::Newer => "book_newer",
            StoreError::Finished => "book_finished",
            StoreError::Book(_) => return Self::book(),
            StoreError::Edit(e) => return Self::from(*e),
            StoreError::CalendarEdit(CalendarEditError::NotHere) => "calendar_not_here",
            StoreError::CalendarEdit(CalendarEditError::Changed) => "calendar_changed",
            StoreError::CalendarEdit(CalendarEditError::NoOther) => "calendar_no_other",
            StoreError::CalendarEdit(CalendarEditError::Crop) => "calendar_crop",
            StoreError::CalendarEdit(CalendarEditError::NoProposal) => "calendar_no_proposal",
            // Not that of the list, whose text says so.
            StoreError::ReviewEdit(ReviewEditError::NotHere) => "review_not_in_book",
            StoreError::ReviewEdit(ReviewEditError::Changed) => "review_changed",
            StoreError::ReviewEdit(ReviewEditError::NoOther) => "review_no_other",
            StoreError::ReviewEdit(ReviewEditError::Crop) => "review_crop",
            StoreError::ReviewEdit(ReviewEditError::NoProposal) => "review_no_proposal",
            // Nobody sees it: then Base gathers what is missing and changes it again.
            StoreError::ReviewEdit(ReviewEditError::NotTold) => "io",
            StoreError::NoSpace => "calendar_no_space",
            StoreError::DaysDamaged => "days_damaged",
            StoreError::DaysNewer => "days_newer",
            StoreError::Days(DayError::Text) => "day_text",
            StoreError::Days(DayError::Date) => "day_date",
            StoreError::Days(DayError::Year) => "day_year",
            StoreError::Days(DayError::TooMany) => "days_too_many",
            StoreError::Io(_) => "io",
        };
        Self::new(code, e.to_string())
    }
}

impl From<LibraryError> for CommandError {
    fn from(e: LibraryError) -> Self {
        let code = match e {
            LibraryError::Nested => "folder_nested",
            LibraryError::NoFolder => "folder_missing",
            // Not trouble with the database: the page reads its list again.
            LibraryError::NotFound => "not_found",
            LibraryError::Moved => "folder_moved",
            LibraryError::Foreign => "library_broken",
            LibraryError::SchemaTooNew { .. } => "library_newer",
            LibraryError::BadName => "person_name",
            LibraryError::FacesOff => "faces_off",
            // SQLITE_CORRUPT and SQLITE_NOTADB; the extended codes say more above them.
            LibraryError::Database { code: Some(code) } if matches!(code & 0xff, 11 | 26) => {
                "library_broken"
            }
            LibraryError::Database { .. } | LibraryError::Unwritable(_) => "storage",
        };
        Self::new(code, e.to_string())
    }
}

impl From<EditError> for CommandError {
    fn from(e: EditError) -> Self {
        let code = match e {
            EditError::NotHere => "book_not_here",
            EditError::LastPhoto => "book_last_photo",
            EditError::LastSpread => "book_last_spread",
            EditError::NoOther => "book_no_other",
            EditError::TooLong(_) => "book_too_long",
        };
        let mut error = Self::new(code, e.to_string());
        if let EditError::TooLong(most) = e {
            error.most = Some(most);
        }
        error
    }
}

impl From<BookError> for CommandError {
    fn from(e: BookError) -> Self {
        match e {
            // Its text has names and places of the tours in it.
            BookError::NoContent(_) => Self::new("book_empty", "there is nothing for a book"),
            BookError::Flight(_) => Self::new("book_flight", "a flight cannot be in a book"),
            BookError::Folder(_) | BookError::Tour(_) => {
                Self::new("book_tour", "a tour cannot be read")
            }
            BookError::Picture(_) | BookError::Typeset(_) => Self::book(),
            BookError::Io(_) => Self::new("io", e.to_string()),
        }
    }
}

impl CommandError {
    /// The pages of a book cannot be made. The reason is left out: it can have
    /// the heading of a day in it.
    fn book() -> Self {
        Self::new("book_pages", "the pages cannot be made")
    }

    /// A photo cannot be copied into a book.
    pub fn photo(e: BookError) -> Self {
        match e {
            BookError::Picture(_) => Self::new("book_photo", "the photo cannot be read"),
            e => e.into(),
        }
    }

    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            claim: None,
            retry_after_s: None,
            most: None,
            reasons: Vec::new(),
        }
    }

    /// A background task of a command did not run to completion.
    pub fn task(e: &dyn std::fmt::Display) -> Self {
        Self::new("unknown", e.to_string())
    }

    /// The share server cannot listen on `port`, mostly because it is taken.
    pub fn share(port: u16, e: &std::io::Error) -> Self {
        Self::new("share", format!("Port {port}: {e}"))
    }

    /// Pairing needs sharing that runs.
    pub fn share_off() -> Self {
        Self::new("share_off", "the share is off")
    }

    /// Pairing needs an address to show.
    pub fn no_address() -> Self {
        Self::new("share_no_address", "no home network address")
    }

    /// Base cannot receive tours: the receiver could not be made.
    pub fn unavailable(reason: &str) -> Self {
        Self::new("transfer_unavailable", reason)
    }

    pub fn io(path: &str, e: &std::io::Error) -> Self {
        Self::new("io", format!("{path}: {e}"))
    }
}

pub type CommandResult<T> = Result<T, CommandError>;

#[cfg(test)]
mod tests {
    use super::*;
    use core_pack::PackError;

    #[test]
    fn what_is_gone_can_be_told_from_other_trouble() {
        let code = |e: StorageError| CommandError::from(AppError::from(e)).code;
        assert_eq!(code(StorageError::NotFound(uuid::Uuid::nil())), "not_found");
        assert_eq!(code(StorageError::Corrupt(String::new())), "storage");
    }

    #[test]
    fn pack_errors_have_their_own_codes() {
        let code = |e: PackError| CommandError::from(AppError::from(e)).code;
        assert_eq!(code(PackError::NameEmpty), "pack_name_empty");
        assert_eq!(code(PackError::NameTooLong), "pack_name_long");
        assert_eq!(code(PackError::Weight), "pack_weight");
        assert_eq!(code(PackError::Count), "pack_count");
        assert_eq!(code(PackError::Elevation), "pack_elevation");
        assert_eq!(code(PackError::TooManyItems), "pack_too_many");
    }

    #[test]
    fn an_edit_that_is_refused_has_a_code() {
        let json = |e: EditError| {
            // As it comes out of the store.
            serde_json::to_value(CommandError::from(StoreError::from(e))).unwrap()
        };
        assert_eq!(json(EditError::NotHere)["code"], "book_not_here");
        assert_eq!(json(EditError::LastPhoto)["code"], "book_last_photo");
        assert_eq!(json(EditError::LastSpread)["code"], "book_last_spread");
        assert_eq!(
            json(EditError::NoOther),
            serde_json::json!({
                "code": "book_no_other",
                "message": "this spread would look as before",
            })
        );
        assert_eq!(
            json(EditError::TooLong(120)),
            serde_json::json!({
                "code": "book_too_long",
                "message": "the text is longer than 120 characters",
                "most": 120,
            })
        );
    }

    #[test]
    fn pictures_that_cannot_be_sent_have_codes() {
        let code = |e: AppError| CommandError::from(e).code;
        assert_eq!(code(AppError::NotAPicture(String::new())), "not_a_picture");
        assert_eq!(code(AppError::PictureTool(String::new())), "picture_tool");
    }

    #[test]
    fn pack_list_unreadable_has_its_code() {
        let e = CommandError::from(AppError::PackListUnreadable);
        assert_eq!(e.code, "pack_list_unreadable");
    }

    #[test]
    fn the_numbers_go_with_the_code() {
        let counts = OwnedCounts {
            tours: 3,
            routes: 2,
            flights: 1,
            gear: 5,
            modules: 4,
        };
        let claim = serde_json::to_value(CommandError::from(AppError::ClaimNeeded(counts)));
        assert_eq!(
            claim.unwrap(),
            serde_json::json!({
                "code": "claim_needed",
                "message": "3 tours, 2 routes, 1 flights, 5 pieces of gear and 4 modules would be taken over",
                "claim": { "tours": 3, "routes": 2, "flights": 1, "gear": 5, "modules": 4, "folders": 0, "persons": 0, "calendars": 0, "own_days": 0, "days_unread": false, "reviews": 0 },
            })
        );
        let wait = AppError::Sync(SyncError::TooManyAttempts { retry_after_s: 30 });
        let wait = serde_json::to_value(CommandError::from(wait)).unwrap();
        assert_eq!(wait["code"], "too_many_attempts");
        assert_eq!(wait["retryAfterS"], 30);
        // Other errors look as before.
        let other = serde_json::to_value(CommandError::from(AppError::NoRecording)).unwrap();
        assert_eq!(
            other,
            serde_json::json!({ "code": "no_recording", "message": "no recording is in progress" })
        );
    }
}
