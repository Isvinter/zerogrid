//! Brings the stored values of tours up to date: computes them anew for tours
//! stored under older rules, and fills in terrain elevation where the maps
//! of this device cover a tour. See "Nachrechnen" in
//! `docs/superpowers/specs/2026-12-10-statistik-design.md`.

use core_maps::{InstalledRegion, Layer};
use core_storage::TrackRecord;
use core_track::{
    Activity, EnergyBlocks, SECTION_RULES_VERSION, StatsParams, TourValues, Track, TrackStats,
    compute_section_stats, section_blocks, tour_values,
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::AppError;
use crate::app::{App, Inner, now_ms};
use crate::regions::Maps;

/// Terrain elevation replaces receiver elevation only if it is known for this
/// share of the points; a mix of both sources would invent ascent.
const DEM_MIN_COVERAGE: f64 = 0.99;
/// Terrain elevation read along a track is rough in its own way: on a road
/// across a slope a few metres sideways are a few metres up or down. Smoothing
/// over twice the distance used for receiver elevation evens that out
/// (calibrated on the real tracks, see docs/ALGORITHMEN.md).
const DEM_SMOOTH_FACTOR: f64 = 2.0;

/// What [`App::dem_stats`] gives: the statistics of a track and of each of
/// its sections, and the energy blocks of each section, all by terrain elevation.
pub(crate) type TerrainValues = (TrackStats, Vec<TrackStats>, Vec<Option<EnergyBlocks>>);

/// What [`App::refresh_tour_values`] did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct ValuesRefresh {
    /// Tours whose values were computed anew under the current rules.
    pub recomputed: u32,
    /// Tours of older rules whose values were only completed to the current
    /// ones (energy blocks added, every other value kept).
    pub upgraded: u32,
    /// Tours that got terrain values.
    pub terrain: u32,
    /// Tours left for later: their points are not here, they are being
    /// recorded, they cannot be read, or their values could not be stored.
    pub waiting: u32,
    /// Tours whose terrain elevation could not be read. They keep (or get)
    /// their values without it and are not read again until the maps of this
    /// device change.
    pub failed: u32,
}

/// What became of one tour.
enum Outcome {
    Waiting,
    /// Its stored values are up to date; only marked as checked.
    Marked {
        failed: bool,
    },
    Written {
        recomputed: bool,
        upgraded: bool,
        terrain: bool,
        failed: bool,
    },
    /// It changed meanwhile; a later pass takes it.
    Skipped,
}

/// A tour that is to be checked, as it is stored.
enum Stored {
    /// Its values are of newer rules. They stay as they are, whatever this build can read of
    /// them: computing them anew here would send them back and forth with the newer build
    /// without end.
    OfNewerRules,
    /// It is being recorded, or its points are not here or cannot be read.
    Waiting,
    Here(Box<(TrackRecord, Track)>),
}

/// The values a tour should have, see [`App::current_values`].
struct Current {
    values: TourValues,
    /// Computed anew.
    recomputed: bool,
    /// Values of older rules completed to the current ones.
    upgraded: bool,
    /// Terrain values (or terrain energy blocks) filled in.
    terrain: bool,
    /// The terrain elevation could not be read.
    failed: bool,
}

fn stored(inner: &Inner, id: Uuid) -> Result<Stored, AppError> {
    let storage = &inner.storage;
    if matches!(storage.sections_of_newer_rules(id), Ok(true)) {
        return Ok(Stored::OfNewerRules);
    }
    if inner.recording_track() == Some(id) || crate::sync::points_not_here(storage, id)? {
        return Ok(Stored::Waiting);
    }
    Ok(match (storage.track(id), storage.load_track(id)) {
        (Ok(record), Ok(track)) => Stored::Here(Box::new((record, track))),
        _ => Stored::Waiting,
    })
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
            (
                inner.storage.scope(),
                inner.storage.tours_to_check(stamp, SECTION_RULES_VERSION)?,
            )
        };
        let mut done = ValuesRefresh::default();
        let mut changed = false;
        let mut failure = None;
        for id in ids {
            let outcome = match self.refresh_tour(id, scope, stamp) {
                Ok(Some(outcome)) => outcome,
                // Another account was opened: its tours are not ours to check.
                Ok(None) => break,
                Err(e) => {
                    failure = Some(e);
                    break;
                }
            };
            match outcome {
                Outcome::Waiting => done.waiting += 1,
                Outcome::Written {
                    recomputed,
                    upgraded,
                    terrain,
                    failed,
                } => {
                    done.recomputed += u32::from(recomputed);
                    done.upgraded += u32::from(upgraded);
                    done.terrain += u32::from(terrain);
                    done.failed += u32::from(failed);
                    changed = true;
                }
                Outcome::Marked { failed } => done.failed += u32::from(failed),
                Outcome::Skipped => {}
            }
        }
        // Tours written before an error go up without waiting for another change.
        if changed {
            self.shared.changed_locally();
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(done),
        }
    }

    /// Whether a tour of the open account that had no values has some by now, or gets them
    /// from [`App::refresh_tour_values`]. Not if that leaves it alone, as with values of newer
    /// rules in a shape this build cannot read, or stores none; nor if its points cannot be
    /// read, whatever is stored, nor for a flight. As slow as the refresh of this one tour,
    /// whose values nobody knows before.
    pub fn has_values_coming(&self, id: Uuid) -> Result<bool, AppError> {
        let stamp = terrain_stamp(&self.shared.maps);
        let (record, track) = {
            let inner = self.shared.inner();
            if let Ok(record) = inner.storage.track(id) {
                let segments = inner.storage.segment_counts()?.get(&id).copied();
                let fits = segments.zip(record.sections.as_ref());
                if fits.is_some_and(|(segments, sections)| sections.fits(segments)) {
                    let is_tour = record.activity != Activity::Flight;
                    return Ok(is_tour && inner.storage.load_track(id).is_ok());
                }
            }
            let to_check = inner.storage.tours_to_check(stamp, SECTION_RULES_VERSION)?;
            if !to_check.contains(&id) {
                return Ok(false);
            }
            match stored(&inner, id)? {
                Stored::Here(tour) => *tour,
                Stored::OfNewerRules | Stored::Waiting => return Ok(false),
            }
        };
        Ok(self.current_values(&record, &track).values.is_sound())
    }

    /// Checks one tour; `None` if the scope of the app changed.
    fn refresh_tour(
        &self,
        id: Uuid,
        scope: core_storage::Scope,
        stamp: i64,
    ) -> Result<Option<Outcome>, AppError> {
        let (record, track) = {
            let mut inner = self.shared.inner();
            if inner.storage.scope() != scope {
                return Ok(None);
            }
            match stored(&inner, id)? {
                Stored::OfNewerRules => {
                    inner.storage.set_sections_checked(id, stamp)?;
                    return Ok(Some(Outcome::Marked { failed: false }));
                }
                // The others go on.
                Stored::Waiting => return Ok(Some(Outcome::Waiting)),
                Stored::Here(tour) => *tour,
            }
        };
        let Current {
            values,
            recomputed,
            upgraded,
            terrain,
            failed,
        } = self.current_values(&record, &track);
        // Unsound values are never stored: JSON would turn a NaN into `null`
        // and leave the values unreadable, or the terrain values missing, for good.
        let sound = values.is_sound();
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
        if !sound {
            inner.storage.set_sections_checked(id, stamp)?;
            return Ok(Some(Outcome::Waiting));
        }
        if unchanged {
            inner.storage.set_sections_checked(id, stamp)?;
            return Ok(Some(Outcome::Marked { failed }));
        }
        inner
            .storage
            .set_tour_values(id, &values, stamp, now_ms())?;
        Ok(Some(Outcome::Written {
            recomputed,
            upgraded,
            terrain,
            failed,
        }))
    }

    /// The values a tour should have: the stored ones if they fit its
    /// segments, those of older rules completed to the current ones (every
    /// value kept, see [`core_track::TourSections::upgrade`]), else computed
    /// anew; with terrain values filled in if there are none yet and the maps
    /// cover the tour, or only the terrain energy blocks if the terrain values
    /// are there without them.
    fn current_values(&self, record: &TrackRecord, track: &Track) -> Current {
        let segments = track.segments.len();
        let (stored, upgraded) = match (&record.stats, &record.sections) {
            (Some(stats), Some(sections)) if sections.fits(segments) => (
                Some(TourValues {
                    stats: stats.clone(),
                    sections: sections.clone(),
                }),
                false,
            ),
            (Some(stats), Some(sections)) if sections.needs_upgrade(segments) => {
                let mut sections = sections.clone();
                if sections.upgrade(&section_blocks(track, StatsParams::for_activity)) {
                    (
                        Some(TourValues {
                            stats: stats.clone(),
                            sections,
                        }),
                        true,
                    )
                } else {
                    (None, false)
                }
            }
            _ => (None, false),
        };
        let recomputed = stored.is_none();
        let mut values = stored.unwrap_or_else(|| tour_values(track));
        let (mut terrain, mut failed) = (false, false);
        // Terrain values already there stay: devices with other maps would
        // otherwise push theirs back and forth. Only their energy blocks are
        // added where they lack.
        let has_terrain = values.sections.has_terrain();
        if !has_terrain || values.sections.lacks_terrain_energy() {
            match self.dem_stats(track, true) {
                Ok(Some((_, sections, energy))) => {
                    if has_terrain {
                        let before = values.sections.clone();
                        terrain = values.sections.add_terrain_energy(&energy)
                            && values.sections != before;
                    } else {
                        terrain = values.sections.set_terrain(&sections, &energy);
                    }
                }
                Ok(None) => {}
                // Without terrain values until the maps change; counted for Base to tell.
                Err(_) => failed = true,
            }
        }
        Current {
            values,
            recomputed,
            upgraded,
            terrain,
            failed,
        }
    }

    /// Statistics of a track and its sections with the elevations taken from the
    /// terrain model, and the energy blocks of its sections from the same
    /// elevations (left out, as `None` per section, unless `with_blocks`);
    /// `None` unless the model covers the track.
    pub(crate) fn dem_stats(
        &self,
        track: &Track,
        with_blocks: bool,
    ) -> Result<Option<TerrainValues>, AppError> {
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
        let (total, sections) = compute_section_stats(&corrected, params);
        let energy = match with_blocks {
            true => section_blocks(&corrected, params),
            false => vec![None; sections.len()],
        };
        Ok(Some((total, sections, energy)))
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
