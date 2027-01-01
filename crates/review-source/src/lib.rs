//! Gathers what the review of a year is made of: from the tours and flights of the
//! open account and the photo folders of the same owner. Nothing is changed, neither
//! in a database nor in a folder.

use std::collections::BTreeSet;
use std::fmt;

use core_app::{App, AppError};
use core_book::LocalTime;
use core_book::review::{Away, Out, ReviewInput};
use core_storage::Scope;
use photo_library::{Library, LibraryError};
use time::Date;
use uuid::Uuid;

pub use ground::Maps;

use folders::Folders;
use missing::Missing;
use people::People;
use tours::Reader;

mod around;
mod folders;
mod ground;
mod missing;
mod people;
mod photos;
#[cfg(test)]
mod tests;
mod tours;
mod way;

/// What a review is to be made of.
#[derive(Clone, PartialEq, Eq)]
pub struct Asked {
    /// The first and the last day.
    pub from: Date,
    pub to: Date,
    /// Tours with their photos.
    pub tours: bool,
    pub flights: bool,
    /// `None`: all photo folders.
    pub folders: Option<Vec<Uuid>>,
    /// Folders whose photos all count as taken outdoors.
    pub always_outdoor: BTreeSet<Uuid>,
}

/// Without the days and which folders, which are private.
impl fmt::Debug for Asked {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Asked")
            .field("tours", &self.tours)
            .field("flights", &self.flights)
            .field("folders", &self.folders.as_ref().map(Vec::len))
            .field("always_outdoor", &self.always_outdoor.len())
            .finish_non_exhaustive()
    }
}

/// Without anything private: neither names nor paths.
#[derive(Debug, thiserror::Error)]
pub enum SourceError {
    #[error("nobody is signed in")]
    NotSignedIn,
    #[error("the account changed meanwhile")]
    AccountChanged,
    #[error("the tours and flights cannot be read")]
    App(#[source] AppError),
    #[error("the photo folders cannot be read")]
    Library(#[from] LibraryError),
    /// With [`core_maps::MapsError::code`]; the error itself names a path.
    #[error("the installed maps cannot be read ({0})")]
    Maps(&'static str),
}

/// Everything of the period. `zone` gives the computer's offset in minutes at a UTC
/// time; it holds for a recording unless its photos say another one.
pub fn gather(
    app: &App,
    library: &Library,
    asked: &Asked,
    zone: &dyn Fn(i64) -> i32,
) -> Result<ReviewInput, SourceError> {
    gather_while(app, library, asked, zone, &|| {})
}

/// With what happens `meanwhile`, for tests.
fn gather_while(
    app: &App,
    library: &Library,
    asked: &Asked,
    zone: &dyn Fn(i64) -> i32,
    meanwhile: &dyn Fn(),
) -> Result<ReviewInput, SourceError> {
    let of_tours = app.tour_photos()?;
    let scope = of_tours.scope;
    let owner = match scope {
        Scope::Unowned => None,
        Scope::Owner(user) => Some(user),
        Scope::Nobody => return Err(SourceError::NotSignedIn),
    };
    let mut missing = Missing::default();
    let folders = Folders::read(library, owner)?;
    let people = People::read(library, owner, &of_tours, zone)?;
    let labels = of_tours.photos.iter();
    let labels = labels.filter_map(|(photo, _)| Some((photo.media, photo.label.clone()?)));
    let labels = labels.collect();
    let reader = Reader {
        app,
        asked,
        zone,
        folders: &folders,
    };
    let mut recorded = reader.read(&of_tours, &mut missing)?;
    let around = reader.around(&recorded.tours)?;
    let found = photos::merged(recorded.photos, labels, &folders, library, owner, asked)?;
    let (mut photos, mut away) =
        photos::chosen(found, &recorded.ways, &people, asked, &mut missing);
    photos::take_to(&mut recorded.away, &mut photos, &mut away);
    missing.folders = folders.away(asked);
    meanwhile();
    // Neither of the last account nor of the next one.
    if app.photo_changes().0 != scope {
        return Err(SourceError::AccountChanged);
    }
    let unlabelled = photos.iter().filter(|photo| photo.offer.shows.is_none());
    Ok(ReviewInput {
        unlabelled: unlabelled.count(),
        tours: recorded.tours,
        flights: recorded.flights,
        photos,
        away: Away {
            photos: away,
            recordings: recorded.away,
        },
        around,
        out: Out::default(),
        problems: missing.told(),
    })
}

impl Asked {
    fn has(&self, day: Date) -> bool {
        (self.from..=self.to).contains(&day)
    }

    /// Whether some of the time between two in UTC may be in the period, whatever the
    /// clocks showed there.
    fn may_have(&self, (begin, end): (i64, i64)) -> bool {
        let first = self.from.previous_day().unwrap_or(self.from);
        let last = self.to.next_day().unwrap_or(self.to);
        LocalTime(begin).date() <= last && first <= LocalTime(end).date()
    }

    fn has_folder(&self, folder: &Uuid) -> bool {
        let chosen = self.folders.as_ref();
        chosen.is_none_or(|chosen| chosen.contains(folder))
    }
}

impl From<AppError> for SourceError {
    fn from(error: AppError) -> Self {
        match error {
            // Somebody was signed in at first.
            AppError::NotSignedIn => SourceError::AccountChanged,
            error => SourceError::App(error),
        }
    }
}
