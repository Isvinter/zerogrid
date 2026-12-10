//! Brings the stored values of tours up to date: computes them anew for tours
//! stored under older rules, and fills in terrain elevation where the maps
//! of this device cover a tour. See "Nachrechnen" in
//! `docs/superpowers/specs/2026-12-10-statistik-design.md`.

use core_maps::{InstalledRegion, Layer};
use core_storage::TrackRecord;
use core_track::{StatsParams, TourValues, Track, TrackStats, compute_section_stats, tour_values};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, now_ms};
use crate::regions::Maps;

/// Terrain elevation replaces receiver elevation only if it is known for this
/// share of the points; a mix of both sources would invent ascent.
const DEM_MIN_COVERAGE: f64 = 0.99;
/// Terrain elevation read along a track is rough in its own way: on a road
/// across a slope a few metres sideways are a few metres up or down. Smoothing
/// over twice the distance used for receiver elevation evens that out
/// (calibrated on the real tracks, see docs/ALGORITHMEN.md).
const DEM_SMOOTH_FACTOR: f64 = 2.0;

/// What [`App::refresh_tour_values`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ValuesRefresh {
    /// Tours whose values were computed anew under the current rules.
    pub recomputed: u32,
    /// Tours that got terrain values.
    pub terrain: u32,
    /// Tours left for later: their points are not here, they are being
    /// recorded, or they cannot be read.
    pub waiting: u32,
}

/// What became of one tour.
enum Outcome {
    Waiting,
    /// Its stored values are up to date; only marked as checked.
    Marked,
    Written {
        recomputed: bool,
        terrain: bool,
    },
    /// It changed meanwhile; a later pass takes it.
    Skipped,
}

impl App {
    /// Brings the stored values of the account's tours up to date. Safe to
    /// call often: a second run without news writes nothing.
    ///
    /// Works tour by tour and holds the app's lock only to read and to write
    /// one, so that a recording goes on meanwhile.
    pub fn refresh_tour_values(&self) -> Result<ValuesRefresh, AppError> {
        let stamp = terrain_stamp(&self.shared.maps);
        let (scope, ids) = {
            let inner = self.shared.inner();
            (inner.storage.scope(), inner.storage.tours_to_check(stamp)?)
        };
        let mut done = ValuesRefresh::default();
        let mut changed = false;
        for id in ids {
            let outcome = self.refresh_tour(id, scope, stamp)?;
            match outcome {
                Some(Outcome::Waiting) => done.waiting += 1,
                Some(Outcome::Written {
                    recomputed,
                    terrain,
                }) => {
                    done.recomputed += u32::from(recomputed);
                    done.terrain += u32::from(terrain);
                    changed = true;
                }
                Some(Outcome::Marked | Outcome::Skipped) => {}
                // Another account was opened: its tours are not ours to check.
                None => break,
            }
        }
        if changed {
            self.shared.changed_locally();
        }
        Ok(done)
    }

    /// Checks one tour; `None` if the scope of the app changed.
    fn refresh_tour(
        &self,
        id: Uuid,
        scope: core_storage::Scope,
        stamp: i64,
    ) -> Result<Option<Outcome>, AppError> {
        let (record, track) = {
            let inner = self.shared.inner();
            if inner.storage.scope() != scope {
                return Ok(None);
            }
            if inner.recording_track() == Some(id)
                || crate::sync::points_not_here(&inner.storage, id)?
            {
                return Ok(Some(Outcome::Waiting));
            }
            // A damaged tour waits; the others go on.
            match (inner.storage.track(id), inner.storage.load_track(id)) {
                (Ok(record), Ok(track)) => (record, track),
                _ => return Ok(Some(Outcome::Waiting)),
            }
        };
        let Ok((values, recomputed, terrain)) = self.current_values(&record, &track) else {
            return Ok(Some(Outcome::Waiting));
        };
        let unchanged = record.stats.as_ref() == Some(&values.stats)
            && record.sections.as_ref() == Some(&values.sections);

        let mut inner = self.shared.inner();
        if inner.storage.scope() != scope {
            return Ok(None);
        }
        // Changed in between: its mark is gone, a later pass takes it. A round
        // that takes the server's state keeps `rev`, so all of it is compared.
        let same = inner.storage.track(id).ok().as_ref() == Some(&record)
            && inner.storage.load_track(id).ok().as_ref() == Some(&track);
        if inner.recording_track() == Some(id) || !same {
            return Ok(Some(Outcome::Skipped));
        }
        if unchanged {
            inner.storage.set_sections_checked(id, stamp)?;
            return Ok(Some(Outcome::Marked));
        }
        inner
            .storage
            .set_tour_values(id, &values, stamp, now_ms())?;
        Ok(Some(Outcome::Written {
            recomputed,
            terrain,
        }))
    }

    /// The values a tour should have: the stored ones if they fit its
    /// segments, else computed anew; with terrain values filled in if there
    /// are none yet and the maps cover the tour. Whether they were computed
    /// anew, and whether terrain values were filled in.
    fn current_values(
        &self,
        record: &TrackRecord,
        track: &Track,
    ) -> Result<(TourValues, bool, bool), AppError> {
        let stored = match (&record.stats, &record.sections) {
            (Some(stats), Some(sections)) if sections.fits(track.segments.len()) => {
                Some(TourValues {
                    stats: stats.clone(),
                    sections: sections.clone(),
                })
            }
            _ => None,
        };
        let recomputed = stored.is_none();
        let mut values = stored.unwrap_or_else(|| tour_values(track));
        let mut terrain = false;
        // Terrain values already there stay: devices with other maps would
        // otherwise push theirs back and forth.
        if !values.sections.has_terrain()
            && let Some((_, sections)) = self.dem_stats(track)?
        {
            terrain = values.sections.set_terrain(&sections);
        }
        Ok((values, recomputed, terrain))
    }

    /// Statistics of a track and its sections with the elevations taken from the
    /// terrain model; `None` unless the model covers the track.
    pub(crate) fn dem_stats(
        &self,
        track: &Track,
    ) -> Result<Option<(TrackStats, Vec<TrackStats>)>, AppError> {
        let store = self.shared.maps.store();
        let mut corrected = track.clone();
        let (mut total, mut known) = (0usize, 0usize);
        for point in corrected.segments.iter_mut().flat_map(|s| &mut s.points) {
            point.ele = store.elevation(point.lat, point.lon)?.map(f64::from);
            total += 1;
            known += usize::from(point.ele.is_some());
        }
        if total == 0 || (known as f64) < DEM_MIN_COVERAGE * total as f64 {
            return Ok(None);
        }
        let params = |activity| {
            let base = StatsParams::for_activity(activity);
            StatsParams {
                ele_smooth_m: base.ele_smooth_m * DEM_SMOOTH_FACTOR,
                ..base
            }
        };
        Ok(Some(compute_section_stats(&corrected, params)))
    }
}

/// What this device knows of terrain: a hash over the enabled installed
/// regions with elevation tiles, by id, build and the checksum of their
/// elevation file. Changes when such a region is installed, replaced,
/// removed, switched on or off; the same after a restart.
fn terrain_stamp(maps: &Maps) -> i64 {
    stamp_of(&maps.store().installed())
}

fn stamp_of(regions: &[InstalledRegion]) -> i64 {
    let dem_file = Layer::Dem.file_name();
    let mut hasher = Sha256::new();
    // `installed` is ordered by id.
    for region in regions.iter().filter(|r| r.enabled) {
        let manifest = &region.manifest;
        let Some(dem) = manifest.files.iter().find(|f| f.name == dem_file) else {
            continue;
        };
        for part in [&manifest.id, &manifest.version, &dem.sha256] {
            hasher.update(part.as_bytes());
            hasher.update([0]);
        }
    }
    let digest = hasher.finalize();
    let mut first = [0u8; 8];
    first.copy_from_slice(&digest[..8]);
    i64::from_le_bytes(first)
}
