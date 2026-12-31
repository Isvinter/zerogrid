//! The statistics of the current account: its tours and flights fed to
//! `core-stats`. See "Rechnen der Statistik" in
//! `docs/superpowers/specs/2026-12-10-statistik-design.md`.
//!
//! Every read goes through the scope of the storage; signed out there is
//! nothing. A tour or flight that cannot be read is left out.

use std::collections::HashSet;

use core_stats::{Before, FlightInput, FlightStatistics, Query, TourInput, TourStatistics};
use core_storage::{Storage, StorageError};
use core_track::{Activity, BodyProfile, kcal, tour_energy};
use flight_core::flight_data::FlightData;
use serde::Serialize;
use uuid::Uuid;

use crate::app::now_ms;
use crate::energy::complete_body;
use crate::flights::{StartValue, entry, start_value};
use crate::{App, AppError};

/// The statistics of the tours, and how many wait for their values.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TourStatisticsView {
    #[serde(flatten)]
    pub statistics: TourStatistics,
    /// Finished tours that have no usable section values yet.
    pub waiting: u32,
    /// Complete body data that can be read are there: without them no
    /// energy is counted.
    pub body: bool,
}

/// Where the statistics of the account begin, for the choice of periods.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct StatisticsExtent {
    /// Earliest start of a section of a tour that counts.
    pub first_tour_ms: Option<i64>,
    /// Earliest takeoff of a counted flight with a time.
    pub first_flight_ms: Option<i64>,
    /// Earliest day of a counted flight entered by hand.
    pub first_flight_day: Option<String>,
    /// The account has a counted flight or a start value.
    pub has_flights: bool,
}

impl App {
    /// The statistics of the account's tours (flights left out) for `query`.
    pub fn tour_statistics(&self, query: &Query) -> Result<TourStatisticsView, AppError> {
        let inner = self.shared.inner();
        let body = complete_body(&inner.storage)?;
        let (tours, waiting) = counted_tours(&inner.storage, body.as_ref())?;
        Ok(TourStatisticsView {
            statistics: core_stats::tour_statistics(&tours, query),
            waiting,
            body: body.is_some(),
        })
    }

    /// The statistics of the account's confirmed flights and its start value
    /// for `query`.
    pub fn flight_statistics(&self, query: &Query) -> Result<FlightStatistics, AppError> {
        let mut inner = self.shared.inner();
        let before = before(&mut inner.storage)?;
        let flights = counted_flights(&inner.storage)?;
        Ok(core_stats::flight_statistics(&flights, before, query))
    }

    /// The tours as [`App::tour_statistics`] counts them, without energy: for sums
    /// over a choice of them.
    pub fn tour_inputs(&self) -> Result<Vec<TourInput>, AppError> {
        Ok(counted_tours(&self.shared.inner().storage, None)?.0)
    }

    /// The flights as [`App::flight_statistics`] counts them, without the start value.
    pub fn flight_inputs(&self) -> Result<Vec<FlightInput>, AppError> {
        Ok(counted_flights(&self.shared.inner().storage)?)
    }

    pub fn statistics_extent(&self) -> Result<StatisticsExtent, AppError> {
        let mut inner = self.shared.inner();
        let before = before(&mut inner.storage)?;
        let (tours, _) = counted_tours(&inner.storage, None)?;
        let flights = counted_flights(&inner.storage)?;
        let first_tour_ms = tours
            .iter()
            .flat_map(|tour| &tour.sections)
            .filter_map(|section| section.start_ms)
            .filter(|ms| *ms > 0)
            .min();
        Ok(StatisticsExtent {
            first_tour_ms,
            first_flight_ms: flights.iter().filter_map(|f| f.at_ms).min(),
            first_flight_day: flights
                .iter()
                .filter(|f| f.at_ms.is_none())
                .filter_map(|f| f.day.clone())
                .min(),
            has_flights: !flights.is_empty()
                || before.flights > 0
                || before.minutes.is_some_and(|m| m > 0),
        })
    }

    /// Sets whether a tour taken over from a message counts in statistics
    /// and records; the other devices of the account follow.
    /// [`AppError::NotATakeover`] for an own tour, which always counts.
    pub fn set_track_counts(&self, track: Uuid, counts: bool) -> Result<(), AppError> {
        {
            let mut inner = self.shared.inner();
            let record = inner.storage.track(track)?;
            if record.taken_from.is_none() {
                return Err(AppError::NotATakeover);
            }
            if record.counts == counts {
                return Ok(());
            }
            inner.storage.set_track_counts(track, counts, now_ms())?;
        }
        self.shared.changed_locally();
        Ok(())
    }
}

/// The tours whose section values fit their sections, and the number of
/// the other finished tours: they wait for [`App::refresh_tour_values`].
/// Those taken over from others are in neither unless the user counts them.
/// With `body` each section carries its net energy, unrounded, made from
/// its stored blocks, the body data and the extra load of the tour; no
/// points are read.
fn counted_tours(
    storage: &Storage,
    body: Option<&BodyProfile>,
) -> Result<(Vec<TourInput>, u32), StorageError> {
    let segments = storage.segment_counts()?;
    let mut tours = Vec::new();
    let mut waiting = 0;
    for track in storage.readable_tracks()? {
        if track.activity == Activity::Flight || !track.counts {
            continue;
        }
        let fits = |n: &usize| track.sections.as_ref().is_some_and(|s| s.fits(*n));
        match (segments.get(&track.id).is_some_and(fits), track.sections) {
            (true, Some(sections)) => {
                let energy_kcal = body.map_or_else(Vec::new, |profile| {
                    let load = track.extra_load_g.unwrap_or(0);
                    tour_energy(&sections.sections, profile, load)
                        .sections
                        .iter()
                        .map(|e| e.map(|e| kcal(e.net_j)))
                        .collect()
                });
                tours.push(TourInput {
                    id: track.id,
                    name: track.name,
                    sections: sections.sections,
                    energy_kcal,
                });
            }
            _ => waiting += 1,
        }
    }
    Ok((tours, waiting))
}

/// The confirmed flights. Those whose row or recording cannot be read are
/// left out; one whose flight data cannot be read counts without it.
fn counted_flights(storage: &Storage) -> Result<Vec<FlightInput>, StorageError> {
    let listed: HashSet<_> = storage
        .readable_tracks()?
        .into_iter()
        .filter(|track| track.activity == Activity::Flight)
        .map(|track| track.id)
        .collect();
    let recordings = storage.readable_recordings()?;
    let mut flights = Vec::new();
    for row in storage.readable_flights()? {
        if !row.confirmed || !listed.contains(&row.track_id) {
            continue;
        }
        let Ok(entry) = entry(&row, &recordings) else {
            continue;
        };
        // Times entered by hand: only the day and the duration count.
        let (at_ms, day, data) = match entry.date {
            Some(day) => (None, Some(day), None),
            None => {
                let data = row.data_json.as_deref();
                let data = data.and_then(|json| serde_json::from_str::<FlightData>(json).ok());
                (entry.start_ms, None, data)
            }
        };
        let site = entry.takeoff_site;
        flights.push(FlightInput {
            id: entry.id,
            label: site.clone().unwrap_or_default(),
            at_ms,
            day,
            duration_s: entry.duration_s,
            max_altitude_m: data.as_ref().and_then(|d| d.max_altitude_m),
            path_m: data.as_ref().map(|d| d.distance_m),
            max_climb_mps: data.as_ref().and_then(|d| d.max_climb_mps),
            min_climb_mps: data.as_ref().and_then(|d| d.min_climb_mps),
            site,
        });
    }
    Ok(flights)
}

/// The account's start value; a damaged one is the default, as in the list.
fn before(storage: &mut Storage) -> Result<Before, StorageError> {
    let value = match start_value(storage) {
        Err(e) if e.is_damage() => StartValue::default(),
        read => read?,
    };
    Ok(Before {
        flights: value.flights,
        minutes: value.minutes,
    })
}
