//! The energy of a tour as it is shown: from the stored building blocks of
//! its sections, the body data of the account and the extra load of the
//! tour (formulas in `core_track::energy`). The number is made anew each
//! time and never stored or synchronised; the extra load goes only to the
//! other devices of the account.

use core_storage::{MAX_EXTRA_LOAD_G, Storage, StorageError, TrackRecord};
use core_track::{
    Activity, BodyError, BodyProfile, SECTION_RULES_VERSION, SectionValues, has_model, kcal,
    round_kcal, round_kj, tour_energy,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::app::now_ms;
use crate::{App, AppError};

/// Whether a tour shows an energy number, and why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnergyStatus {
    /// The number is there.
    Value,
    /// The body data of the account are missing, incomplete or cannot be read.
    NoBody,
    /// No section has an activity whose energy is estimated.
    NoModel,
    /// The building blocks are missing still: the values are of older rules
    /// or wait for the points.
    Waiting,
    /// The values are of the current rules, but no section has building
    /// blocks, nor will it get any: a bike tour without times, for example.
    Unavailable,
    /// A tour taken over from somebody else that does not count here.
    NotCounted,
}

/// The energy of a tour, rounded for display. Every number is an estimate
/// above rest ("netto"), except `gross_kcal`, which includes the basal
/// metabolism.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct TourEnergyView {
    pub status: EnergyStatus,
    pub net_kcal: Option<f64>,
    pub net_kj: Option<f64>,
    pub gross_kcal: Option<f64>,
    /// Net kcal per section, in the order of the sections of the tour;
    /// `None` for a rest and a section without a value.
    pub sections: Vec<Option<f64>>,
    /// A section that is not a rest has no value while another has one.
    pub partial: bool,
    pub extra_load_g: Option<u32>,
    /// A section has an activity with a model: the extra load can be given.
    pub asks_load: bool,
    /// The activity of the first section that is not a rest and has a model:
    /// the one an extra load is preset by. `Some` exactly when `asks_load`.
    pub load_activity: Option<Activity>,
}

/// The numbers follow from the body data: they stay out of logs.
impl std::fmt::Debug for TourEnergyView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TourEnergyView")
            .field("status", &self.status)
            .field("partial", &self.partial)
            .field("asks_load", &self.asks_load)
            .field("load_activity", &self.load_activity)
            .finish_non_exhaustive()
    }
}

impl TourEnergyView {
    fn without(
        status: EnergyStatus,
        segments: usize,
        extra_load_g: Option<u32>,
        load_activity: Option<Activity>,
    ) -> Self {
        TourEnergyView {
            status,
            net_kcal: None,
            net_kj: None,
            gross_kcal: None,
            sections: vec![None; segments],
            partial: false,
            extra_load_g,
            asks_load: load_activity.is_some(),
            load_activity,
        }
    }
}

/// The body data of the storage's scope if they are complete; data that
/// cannot be read count as none.
pub(crate) fn complete_body(storage: &Storage) -> Result<Option<BodyProfile>, StorageError> {
    match storage.body() {
        Ok(row) => Ok(row.map(|row| row.profile).filter(BodyProfile::is_complete)),
        Err(e) if e.is_damage() => Ok(None),
        Err(e) => Err(e),
    }
}

/// The energy of the tour `record`, which has `segments` sections here.
pub(crate) fn energy_view(
    storage: &Storage,
    record: &TrackRecord,
    segments: usize,
) -> Result<TourEnergyView, StorageError> {
    let load = record.extra_load_g;
    if record.taken_from.is_some() && !record.counts {
        return Ok(TourEnergyView::without(
            EnergyStatus::NotCounted,
            segments,
            load,
            None,
        ));
    }
    // Values that do not belong to the sections here say nothing about them.
    let fitting = record
        .sections
        .as_ref()
        .filter(|s| s.sections.len() == segments);
    // Values of older rules get their blocks later; current ones have theirs.
    let current = fitting.is_some_and(|s| s.v >= SECTION_RULES_VERSION);
    let values: Option<&[SectionValues]> = fitting.map(|s| s.sections.as_slice());
    let load_activity = match values {
        Some(values) => values
            .iter()
            .find(|s| !s.rest && has_model(s.activity))
            .map(|s| s.activity),
        None => Some(record.activity).filter(|a| has_model(*a)),
    };
    let Some(load_activity) = load_activity else {
        return Ok(TourEnergyView::without(
            EnergyStatus::NoModel,
            segments,
            load,
            None,
        ));
    };
    let Some(profile) = complete_body(storage)? else {
        return Ok(TourEnergyView::without(
            EnergyStatus::NoBody,
            segments,
            load,
            Some(load_activity),
        ));
    };
    let waiting =
        TourEnergyView::without(EnergyStatus::Waiting, segments, load, Some(load_activity));
    let Some(values) = values else {
        return Ok(waiting);
    };
    let energy = tour_energy(values, &profile, load.unwrap_or(0));
    let Some(total) = energy.total else {
        return Ok(match current {
            true => TourEnergyView::without(
                EnergyStatus::Unavailable,
                segments,
                load,
                Some(load_activity),
            ),
            false => waiting,
        });
    };
    let shown = |j: f64| round_kcal(kcal(j));
    Ok(TourEnergyView {
        status: EnergyStatus::Value,
        net_kcal: Some(shown(total.net_j)),
        net_kj: Some(round_kj(total.net_j / 1000.0)),
        gross_kcal: Some(shown(total.gross_j)),
        sections: values
            .iter()
            .zip(&energy.sections)
            .map(|(section, e)| match section.rest {
                true => None,
                false => e.map(|e| shown(e.net_j)),
            })
            .collect(),
        partial: energy.partial,
        extra_load_g: load,
        asks_load: true,
        load_activity: Some(load_activity),
    })
}

impl App {
    /// The energy of a tour as it is shown; for a flight with
    /// [`EnergyStatus::NoModel`]. Needs no points.
    pub fn tour_energy(&self, track: Uuid) -> Result<TourEnergyView, AppError> {
        let inner = self.shared.inner();
        let record = inner.storage.track(track)?;
        let segments = inner.storage.segment_ids(track)?.len();
        Ok(energy_view(&inner.storage, &record, segments)?)
    }

    /// Sets the extra load carried on a tour in grams; `None` and 0 for
    /// none. Above 100 kg: [`AppError::Body`], nothing changes. Not for
    /// flights ([`AppError::FlightActivity`]) nor the tour being recorded
    /// ([`AppError::RecordingActive`]). Works without the points; the other
    /// devices of the account follow.
    pub fn set_tour_extra_load(
        &self,
        track: Uuid,
        grams: Option<u32>,
    ) -> Result<TourEnergyView, AppError> {
        let grams = grams.filter(|g| *g > 0);
        if grams.is_some_and(|g| g > MAX_EXTRA_LOAD_G) {
            return Err(BodyError::ExtraLoad.into());
        }
        let changed = {
            let mut inner = self.shared.inner();
            if inner.recording_track() == Some(track) {
                return Err(AppError::RecordingActive);
            }
            let record = inner.storage.track(track)?;
            if record.activity == Activity::Flight {
                return Err(AppError::FlightActivity);
            }
            let changed = record.extra_load_g != grams;
            if changed {
                inner.storage.set_extra_load(track, grams, now_ms())?;
            }
            changed
        };
        if changed {
            self.shared.changed_locally();
        }
        self.tour_energy(track)
    }
}
