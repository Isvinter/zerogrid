//! What a calendar would be made of, asked for whenever the form changes.

use std::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use core_book::calendar::shows_people;
use serde::Serialize;
use uuid::Uuid;

use crate::book_models::{ModelSettings, ModelState};
use crate::library::offers::Offers;

/// A month with fewer photos is told: a sheet has up to three, and there is to be some
/// choice.
const THIN: usize = 4;
/// Asking for the models can take seconds.
const MODELS_HOLD: Duration = Duration::from_secs(20);

#[derive(PartialEq, Serialize)]
pub struct CalendarCheck {
    pub(super) photos: usize,
    /// How many of them show people, as far as is known.
    pub(super) with_people: usize,
    /// The months, 1 to 12, that have few photos, and how many, in the order of the
    /// sheets.
    pub(super) thin: Vec<(u8, usize)>,
    pub(super) unlabelled: usize,
    /// Folders the photos are to be from that are not connected.
    pub(super) away: Vec<Uuid>,
    pub(super) models: ModelState,
}

/// Without how many photos of which month there are.
impl fmt::Debug for CalendarCheck {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("CalendarCheck")
            .field("photos", &self.photos)
            .field("models", &self.models)
            .finish_non_exhaustive()
    }
}

/// The models as they were when they were last asked for.
#[derive(Default)]
pub(super) struct LastModels(Mutex<Option<(Instant, ModelSettings, ModelState)>>);

impl LastModels {
    /// Of several that ask at once the first asks Ollama, the others wait for it.
    pub(super) fn now(&self, settings: &ModelSettings) -> ModelState {
        let mut last = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((at, of, state)) = &*last
            && of == settings
            && at.elapsed() < MODELS_HOLD
        {
            return state.clone();
        }
        let state = ModelState::now(settings);
        // From now, as asking takes a while.
        *last = Some((Instant::now(), settings.clone(), state.clone()));
        state
    }
}

/// `first`: the month of the first sheet.
pub(super) fn check(first: u8, offers: Offers, models: ModelState) -> CalendarCheck {
    let Offers {
        photos,
        away,
        unlabelled,
    } = offers;
    let mut in_month = [0; 12];
    for photo in &photos {
        in_month[usize::from(u8::from(photo.taken.date().month())) - 1] += 1;
    }
    let first = usize::from(first.clamp(1, 12)) - 1;
    let months = (first..first + 12).map(|month| month % 12);
    let thin = months.filter(|month| in_month[*month] < THIN);
    CalendarCheck {
        photos: photos.len(),
        with_people: photos.iter().filter(|photo| shows_people(photo)).count(),
        thin: thin
            .map(|month| (month as u8 + 1, in_month[month]))
            .collect(),
        unlabelled,
        away,
        models,
    }
}
