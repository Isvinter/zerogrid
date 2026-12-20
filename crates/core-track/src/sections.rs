//! Per-section values of a tour, stored next to the tour and aggregated into
//! statistics.

use serde::{Deserialize, Serialize};

use crate::{
    Activity, EnergyBlocks, StatsParams, Track, TrackStats, compute_section_stats, has_model,
    section_blocks,
};

/// Version of the rules that produce [`SectionValues`]. Raise it when the numbers
/// change meaning, so that stored values are recomputed.
pub const SECTION_RULES_VERSION: u32 = 2;

/// Values of one section (segment) of a tour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionValues {
    /// Effective activity of the section.
    pub activity: Activity,
    pub rest: bool,
    /// Time of the first fix that has one.
    pub start_ms: Option<i64>,
    pub distance_m: f64,
    /// Ascent by the receiver's elevation.
    pub ascent_m: f64,
    pub descent_m: f64,
    /// Ascent by terrain data, once computed.
    #[serde(default)]
    pub dem_ascent_m: Option<f64>,
    #[serde(default)]
    pub dem_descent_m: Option<f64>,
    pub total_time_s: f64,
    pub moving_time_s: f64,
    pub max_speed_mps: f64,
    pub max_ele_m: Option<f64>,
    /// Energy building blocks by the receiver's elevation (rules 2 on).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub energy: Option<EnergyBlocks>,
    /// Energy building blocks by terrain data, once computed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dem_energy: Option<EnergyBlocks>,
}

/// The section values of a tour, with the rules version they were made under.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TourSections {
    pub v: u32,
    pub sections: Vec<SectionValues>,
}

/// Total and section statistics of a tour.
#[derive(Debug, Clone, PartialEq)]
pub struct TourValues {
    pub stats: TrackStats,
    pub sections: TourSections,
}

impl TourValues {
    /// Whether all numbers can be stored and counted as they are: every
    /// section sound and the totals finite. JSON knows no NaN; one would be
    /// stored as `null` and leave the values unreadable.
    pub fn is_sound(&self) -> bool {
        let s = &self.stats;
        [
            s.distance_m,
            s.ascent_m,
            s.descent_m,
            s.max_speed_mps,
            s.avg_moving_speed_mps,
            s.avg_total_speed_mps,
            s.total_time_s,
            s.moving_time_s,
        ]
        .into_iter()
        .all(f64::is_finite)
            && s.min_ele_m.is_none_or(f64::is_finite)
            && s.max_ele_m.is_none_or(f64::is_finite)
            && self.sections.sections.iter().all(SectionValues::is_sound)
    }

    /// Default statistics and no sections, under the current rules: the
    /// values of a track without points, such as a flight.
    pub fn empty() -> TourValues {
        TourValues {
            stats: TrackStats::default(),
            sections: TourSections {
                v: SECTION_RULES_VERSION,
                sections: Vec::new(),
            },
        }
    }
}

/// Total and section values from one computation, without terrain values.
pub fn tour_values(track: &Track) -> TourValues {
    let (stats, per_section) = compute_section_stats(track, StatsParams::for_activity);
    let energy = section_blocks(track, StatsParams::for_activity);
    let sections = track
        .segments
        .iter()
        .zip(&per_section)
        .zip(energy)
        .enumerate()
        .map(|(i, ((segment, s), energy))| SectionValues {
            activity: track.segment_activity(i),
            rest: segment.is_rest(),
            start_ms: segment.points.iter().find_map(|p| p.time_ms),
            distance_m: s.distance_m,
            ascent_m: s.ascent_m,
            descent_m: s.descent_m,
            dem_ascent_m: None,
            dem_descent_m: None,
            total_time_s: s.total_time_s,
            moving_time_s: s.moving_time_s,
            max_speed_mps: s.max_speed_mps,
            max_ele_m: s.max_ele_m,
            energy,
            dem_energy: None,
        })
        .collect();
    TourValues {
        stats,
        sections: TourSections {
            v: SECTION_RULES_VERSION,
            sections,
        },
    }
}

impl TourSections {
    /// Sets the terrain ascent/descent and energy blocks of every section from
    /// `dem` and `energy`, the per-section results of a terrain computation;
    /// false if a length differs.
    pub fn set_terrain(&mut self, dem: &[TrackStats], energy: &[Option<EnergyBlocks>]) -> bool {
        if dem.len() != self.sections.len() || energy.len() != self.sections.len() {
            return false;
        }
        for ((section, d), e) in self.sections.iter_mut().zip(dem).zip(energy) {
            section.dem_ascent_m = Some(d.ascent_m);
            section.dem_descent_m = Some(d.descent_m);
            section.dem_energy = *e;
        }
        true
    }

    /// Whether the values come from older rules but still have one entry per
    /// segment, so that [`TourSections::upgrade`] can complete them instead of
    /// computing them anew.
    pub fn needs_upgrade(&self, segments: usize) -> bool {
        self.v < SECTION_RULES_VERSION && self.sections.len() == segments
    }

    /// Brings values of older rules to the current ones by adding the energy
    /// blocks by the receiver's elevation (`energy`, one per section). Every
    /// other value stays as it is, terrain values included. False if the
    /// lengths differ.
    #[must_use]
    pub fn upgrade(&mut self, energy: &[Option<EnergyBlocks>]) -> bool {
        if energy.len() != self.sections.len() {
            return false;
        }
        for (section, e) in self.sections.iter_mut().zip(energy) {
            section.energy = *e;
        }
        self.v = SECTION_RULES_VERSION;
        true
    }

    /// Whether a section with an energy model has terrain ascent but no energy
    /// blocks by terrain yet (values of older rules, before or after
    /// [`TourSections::upgrade`]).
    pub fn lacks_terrain_energy(&self) -> bool {
        self.sections.iter().any(|s| {
            !s.rest && has_model(s.activity) && s.dem_ascent_m.is_some() && s.dem_energy.is_none()
        })
    }

    /// Fills in the terrain energy blocks of the sections that have none, from
    /// `energy` (one per section); present ones stay. Returns whether the
    /// lengths fit (false: nothing changed), not whether a value changed; a
    /// caller that needs to know compares the values itself.
    #[must_use]
    pub fn add_terrain_energy(&mut self, energy: &[Option<EnergyBlocks>]) -> bool {
        if energy.len() != self.sections.len() {
            return false;
        }
        for (section, e) in self.sections.iter_mut().zip(energy) {
            section.dem_energy = section.dem_energy.or(*e);
        }
        true
    }

    /// Whether every non-rest section has both terrain values.
    pub fn has_terrain(&self) -> bool {
        self.sections
            .iter()
            .all(|s| s.rest || (s.dem_ascent_m.is_some() && s.dem_descent_m.is_some()))
    }

    /// Whether the values come from the current rules or newer ones and have
    /// one entry per segment. Values of older rules are to be computed anew;
    /// those of newer rules are taken as they are (see [`RulesVersion`]).
    pub fn fits(&self, segments: usize) -> bool {
        self.v >= SECTION_RULES_VERSION && self.sections.len() == segments
    }
}

/// The rules version of stored section values alone: readable also when the
/// rest is not, since values of newer rules may have another shape.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct RulesVersion {
    pub v: u32,
}

impl RulesVersion {
    /// Whether the values come from rules newer than this build's. Such values
    /// are kept and passed on as they are, never computed anew or completed
    /// here: an older build that did would send its own values back and forth
    /// with the newer one without end.
    pub fn is_newer(self) -> bool {
        self.v > SECTION_RULES_VERSION
    }
}

impl SectionValues {
    /// Ascent by terrain data if present, else by the receiver.
    pub fn ascent(&self) -> f64 {
        self.dem_ascent_m.unwrap_or(self.ascent_m)
    }

    /// Descent by terrain data if present, else by the receiver.
    pub fn descent(&self) -> f64 {
        self.dem_descent_m.unwrap_or(self.descent_m)
    }

    /// Energy blocks by terrain data if present, else by the receiver.
    pub fn blocks(&self) -> Option<EnergyBlocks> {
        self.dem_energy.or(self.energy)
    }

    /// Time that was not spent moving.
    pub fn pause_s(&self) -> f64 {
        (self.total_time_s - self.moving_time_s).max(0.0)
    }

    /// Whether all numbers are finite and not negative.
    pub fn is_sound(&self) -> bool {
        let ok = |x: f64| x.is_finite() && x >= 0.0;
        [
            self.distance_m,
            self.ascent_m,
            self.descent_m,
            self.total_time_s,
            self.moving_time_s,
            self.max_speed_mps,
        ]
        .into_iter()
        .all(ok)
            && self.dem_ascent_m.is_none_or(ok)
            && self.dem_descent_m.is_none_or(ok)
            && self.max_ele_m.is_none_or(f64::is_finite)
            && self.energy.is_none_or(|e| e.is_sound())
            && self.dem_energy.is_none_or(|e| e.is_sound())
    }
}
