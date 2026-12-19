//! User settings.

use thiserror::Error;

/// Everything the user can adjust about the vario.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VarioSettings {
    /// Climb tone starts above this climb rate in m/s.
    pub climb_threshold_mps: f64,
    /// Sink tone starts below this (negative) climb rate in m/s.
    pub sink_threshold_mps: f64,
    /// Tone volume from 0.0 (silent) to 1.0.
    pub volume: f64,
    /// Averaging time of the displayed and audible climb rate in seconds. 0 turns
    /// averaging off; larger values are calmer but react later.
    pub damping_s: f64,
    /// Time window in seconds over which the glide ratio is averaged. One of
    /// [`GLIDE_WINDOWS_S`].
    pub glide_window_s: f64,
    /// Keep the vario and the airspace warning sound silent until a takeoff is detected,
    /// like "Auto Silent" on the Flymaster.
    pub tone_after_takeoff: bool,
    /// Speed over ground that starts a flight where the terrain is unknown, in m/s.
    pub takeoff_speed_mps: f64,
    /// The thermal assistant: circle picture, "back to the thermal", thermals on the map.
    pub assistant_enabled: bool,
    /// Seconds the circle picture stays after circling ended. One of
    /// [`CIRCLE_VIEW_HOLDS_S`].
    pub circle_view_hold_s: f64,
    /// Minutes "back to the thermal" is shown after its last circle; 0 turns it off.
    /// One of [`THERMAL_RETURNS_MIN`].
    pub thermal_return_min: f64,
    /// Show thermal points from kk7 (known thermal spots) on the map and as a
    /// target on the instruments. Off by default: it needs the network.
    pub hotspots_enabled: bool,
    /// Height in metres that should be left above the ground at a thermal point
    /// when arriving there. One of [`HOTSPOT_RESERVES_M`].
    pub hotspot_reserve_m: f64,
}

/// Allowed takeoff speeds in m/s (about 4 to 54 km/h).
pub const TAKEOFF_SPEED_RANGE_MPS: std::ops::RangeInclusive<f64> = 1.0..=15.0;

/// The glide windows the user can choose from, in seconds.
pub const GLIDE_WINDOWS_S: [f64; 4] = [10.0, 20.0, 30.0, 60.0];

/// The times the circle picture can stay after circling ended, in seconds.
pub const CIRCLE_VIEW_HOLDS_S: [f64; 4] = [10.0, 20.0, 30.0, 60.0];

/// The times "back to the thermal" can be shown after the last circle, in minutes;
/// 0 turns it off.
pub const THERMAL_RETURNS_MIN: [f64; 4] = [0.0, 2.0, 5.0, 10.0];

/// The reserve heights above a thermal point the user can choose from, in metres:
/// from tight (100) to cautious (300).
pub const HOTSPOT_RESERVES_M: [f64; 4] = [100.0, 150.0, 200.0, 300.0];

impl Default for VarioSettings {
    fn default() -> Self {
        VarioSettings {
            climb_threshold_mps: 0.2,
            sink_threshold_mps: -2.5,
            volume: 0.8,
            damping_s: 0.5,
            glide_window_s: 20.0,
            tone_after_takeoff: true,
            takeoff_speed_mps: crate::flight_phase::DEFAULT_TAKEOFF_SPEED_MPS,
            assistant_enabled: true,
            circle_view_hold_s: 20.0,
            thermal_return_min: 5.0,
            hotspots_enabled: false,
            hotspot_reserve_m: 150.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Error)]
pub enum SettingsError {
    #[error("the sink threshold must be below the climb threshold")]
    ThresholdsOverlap,
    #[error("the volume must be between 0 and 1")]
    VolumeOutOfRange,
    #[error("the damping must be between 0 and 10 seconds")]
    DampingOutOfRange,
    #[error("the glide window must be 10, 20, 30 or 60 seconds")]
    GlideWindowInvalid,
    #[error("the takeoff speed must be between 1 and 15 m/s")]
    TakeoffSpeedInvalid,
    #[error("the circle picture hold time must be 10, 20, 30 or 60 seconds")]
    CircleViewHoldInvalid,
    #[error("the time for back to the thermal must be 0, 2, 5 or 10 minutes")]
    ThermalReturnInvalid,
    #[error("the reserve height at a thermal point must be 100, 150, 200 or 300 metres")]
    HotspotReserveInvalid,
    #[error("settings must be finite numbers")]
    NotFinite,
    #[error("line {line} of the settings file is not `name = value`")]
    Malformed { line: usize },
}

impl VarioSettings {
    /// Checks that the values make sense together.
    pub fn validate(&self) -> Result<(), SettingsError> {
        let values = [
            self.climb_threshold_mps,
            self.sink_threshold_mps,
            self.volume,
            self.damping_s,
            self.glide_window_s,
            self.takeoff_speed_mps,
            self.circle_view_hold_s,
            self.thermal_return_min,
            self.hotspot_reserve_m,
        ];
        if values.iter().any(|value| !value.is_finite()) {
            return Err(SettingsError::NotFinite);
        }
        if self.sink_threshold_mps >= self.climb_threshold_mps {
            return Err(SettingsError::ThresholdsOverlap);
        }
        if !(0.0..=1.0).contains(&self.volume) {
            return Err(SettingsError::VolumeOutOfRange);
        }
        if !(0.0..=10.0).contains(&self.damping_s) {
            return Err(SettingsError::DampingOutOfRange);
        }
        if !GLIDE_WINDOWS_S.contains(&self.glide_window_s) {
            return Err(SettingsError::GlideWindowInvalid);
        }
        if !TAKEOFF_SPEED_RANGE_MPS.contains(&self.takeoff_speed_mps) {
            return Err(SettingsError::TakeoffSpeedInvalid);
        }
        if !CIRCLE_VIEW_HOLDS_S.contains(&self.circle_view_hold_s) {
            return Err(SettingsError::CircleViewHoldInvalid);
        }
        if !THERMAL_RETURNS_MIN.contains(&self.thermal_return_min) {
            return Err(SettingsError::ThermalReturnInvalid);
        }
        if !HOTSPOT_RESERVES_M.contains(&self.hotspot_reserve_m) {
            return Err(SettingsError::HotspotReserveInvalid);
        }
        Ok(())
    }
}

// The settings file is plain text, one `name = value` per line. That keeps this crate
// free of a serialization dependency and the file readable and editable by hand.
const KEY_CLIMB: &str = "climb_threshold_mps";
const KEY_SINK: &str = "sink_threshold_mps";
const KEY_VOLUME: &str = "volume";
const KEY_DAMPING: &str = "damping_s";
const KEY_GLIDE_WINDOW: &str = "glide_window_s";
const KEY_TONE_AFTER_TAKEOFF: &str = "tone_after_takeoff";
const KEY_TAKEOFF_SPEED: &str = "takeoff_speed_mps";
const KEY_ASSISTANT: &str = "assistant_enabled";
const KEY_CIRCLE_VIEW_HOLD: &str = "circle_view_hold_s";
const KEY_THERMAL_RETURN: &str = "thermal_return_min";
const KEY_HOTSPOTS: &str = "hotspots_enabled";
const KEY_HOTSPOT_RESERVE: &str = "hotspot_reserve_m";

impl VarioSettings {
    /// The settings as the text of a settings file. Read it back with
    /// [`VarioSettings::from_text`].
    pub fn to_text(&self) -> String {
        format!(
            "# ZeroGrid Sky settings\n\
             {KEY_CLIMB} = {}\n{KEY_SINK} = {}\n{KEY_VOLUME} = {}\n{KEY_DAMPING} = {}\n\
             {KEY_GLIDE_WINDOW} = {}\n{KEY_TONE_AFTER_TAKEOFF} = {}\n{KEY_TAKEOFF_SPEED} = {}\n\
             {KEY_ASSISTANT} = {}\n{KEY_CIRCLE_VIEW_HOLD} = {}\n{KEY_THERMAL_RETURN} = {}\n\
             {KEY_HOTSPOTS} = {}\n{KEY_HOTSPOT_RESERVE} = {}\n",
            self.climb_threshold_mps,
            self.sink_threshold_mps,
            self.volume,
            self.damping_s,
            self.glide_window_s,
            self.tone_after_takeoff,
            self.takeoff_speed_mps,
            self.assistant_enabled,
            self.circle_view_hold_s,
            self.thermal_return_min,
            self.hotspots_enabled,
            self.hotspot_reserve_m
        )
    }

    /// Parses the text of a settings file.
    ///
    /// Values missing from the text keep their defaults and unknown names are ignored,
    /// so files written by older or newer versions of the app still load. The result
    /// is validated.
    pub fn from_text(text: &str) -> Result<Self, SettingsError> {
        let mut settings = VarioSettings::default();
        for (index, line) in text.lines().enumerate() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let malformed = SettingsError::Malformed { line: index + 1 };
            let (key, value) = line.split_once('=').ok_or(malformed)?;
            let value = value.trim();
            // `str::parse` picks what to parse into from the type it must return.
            let number = || value.parse::<f64>().map_err(|_| malformed);
            match key.trim() {
                KEY_CLIMB => settings.climb_threshold_mps = number()?,
                KEY_SINK => settings.sink_threshold_mps = number()?,
                KEY_VOLUME => settings.volume = number()?,
                KEY_DAMPING => settings.damping_s = number()?,
                KEY_GLIDE_WINDOW => settings.glide_window_s = number()?,
                KEY_TONE_AFTER_TAKEOFF => {
                    settings.tone_after_takeoff = value.parse().map_err(|_| malformed)?;
                }
                KEY_TAKEOFF_SPEED => settings.takeoff_speed_mps = number()?,
                KEY_ASSISTANT => {
                    settings.assistant_enabled = value.parse().map_err(|_| malformed)?;
                }
                KEY_CIRCLE_VIEW_HOLD => settings.circle_view_hold_s = number()?,
                KEY_THERMAL_RETURN => settings.thermal_return_min = number()?,
                KEY_HOTSPOTS => {
                    settings.hotspots_enabled = value.parse().map_err(|_| malformed)?;
                }
                KEY_HOTSPOT_RESERVE => settings.hotspot_reserve_m = number()?,
                _ => {}
            }
        }
        settings.validate()?;
        Ok(settings)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_round_trip_keeps_all_values() {
        let settings = VarioSettings {
            climb_threshold_mps: 0.35,
            sink_threshold_mps: -3.1,
            volume: 0.45,
            damping_s: 1.25,
            glide_window_s: 60.0,
            tone_after_takeoff: false,
            takeoff_speed_mps: 5.5,
            assistant_enabled: false,
            circle_view_hold_s: 60.0,
            thermal_return_min: 0.0,
            hotspots_enabled: true,
            hotspot_reserve_m: 100.0,
        };
        assert_eq!(VarioSettings::from_text(&settings.to_text()), Ok(settings));
    }

    #[test]
    fn a_file_without_the_assistant_values_loads_with_their_defaults() {
        // Text as the version before the thermal assistant wrote it: 7 keys.
        let old = "# ZeroGrid Sky settings\n\
                   climb_threshold_mps = 0.35\nsink_threshold_mps = -3.1\nvolume = 0.45\n\
                   damping_s = 1.25\nglide_window_s = 60\ntone_after_takeoff = false\n\
                   takeoff_speed_mps = 5.5\n";
        let parsed = VarioSettings::from_text(old).unwrap();
        assert!(parsed.assistant_enabled);
        assert_eq!(parsed.circle_view_hold_s, 20.0);
        assert_eq!(parsed.thermal_return_min, 5.0);
        assert_eq!(parsed.volume, 0.45);
    }

    #[test]
    fn other_hold_and_return_times_are_rejected() {
        assert_eq!(
            VarioSettings::from_text("circle_view_hold_s = 25.0"),
            Err(SettingsError::CircleViewHoldInvalid)
        );
        assert_eq!(
            VarioSettings::from_text("thermal_return_min = 3.0"),
            Err(SettingsError::ThermalReturnInvalid)
        );
        assert_eq!(
            VarioSettings::from_text("assistant_enabled = maybe"),
            Err(SettingsError::Malformed { line: 1 })
        );
    }

    #[test]
    fn missing_and_unknown_entries_fall_back_to_defaults() {
        let parsed = VarioSettings::from_text("volume = 0.3\nfuture_option = 7\n\n# note\n");
        assert_eq!(
            parsed,
            Ok(VarioSettings {
                volume: 0.3,
                ..VarioSettings::default()
            })
        );
        assert_eq!(VarioSettings::from_text(""), Ok(VarioSettings::default()));
    }

    #[test]
    fn broken_text_is_an_error() {
        assert_eq!(
            VarioSettings::from_text("volume = 0.3\nnonsense\n"),
            Err(SettingsError::Malformed { line: 2 })
        );
        assert_eq!(
            VarioSettings::from_text("volume = loud"),
            Err(SettingsError::Malformed { line: 1 })
        );
        assert_eq!(
            VarioSettings::from_text("volume = 2"),
            Err(SettingsError::VolumeOutOfRange)
        );
    }

    #[test]
    fn glide_window_must_be_one_of_the_choices() {
        assert_eq!(VarioSettings::default().glide_window_s, 20.0);
        let odd = VarioSettings {
            glide_window_s: 15.0,
            ..VarioSettings::default()
        };
        assert_eq!(odd.validate(), Err(SettingsError::GlideWindowInvalid));
        // Older files without the entry keep the default.
        assert_eq!(
            VarioSettings::from_text("volume = 0.3")
                .unwrap()
                .glide_window_s,
            20.0
        );
    }

    #[test]
    fn takeoff_settings_have_flymaster_like_defaults() {
        let defaults = VarioSettings::default();
        assert!(defaults.tone_after_takeoff);
        assert!((defaults.takeoff_speed_mps * 3.6 - 15.0).abs() < 1e-9);
        // Older files without the entries keep the defaults.
        let old = VarioSettings::from_text("volume = 0.3\nglide_window_s = 30").unwrap();
        assert!(old.tone_after_takeoff);
        assert_eq!(old.takeoff_speed_mps, defaults.takeoff_speed_mps);
    }

    #[test]
    fn takeoff_settings_are_checked() {
        for speed in [0.0, 0.5, 100.0] {
            assert_eq!(
                VarioSettings::from_text(&format!("takeoff_speed_mps = {speed}")),
                Err(SettingsError::TakeoffSpeedInvalid)
            );
        }
        assert_eq!(
            VarioSettings::from_text("tone_after_takeoff = maybe"),
            Err(SettingsError::Malformed { line: 1 })
        );
        assert!(
            !VarioSettings::from_text("tone_after_takeoff = false")
                .unwrap()
                .tone_after_takeoff
        );
    }

    #[test]
    fn thermal_point_settings_have_their_defaults() {
        let defaults = VarioSettings::default();
        assert!(!defaults.hotspots_enabled);
        assert_eq!(defaults.hotspot_reserve_m, 150.0);
    }

    #[test]
    fn hotspot_reserve_accepts_only_the_listed_heights() {
        for reserve in HOTSPOT_RESERVES_M {
            let settings = VarioSettings {
                hotspot_reserve_m: reserve,
                ..VarioSettings::default()
            };
            assert_eq!(settings.validate(), Ok(()));
        }
        let odd = VarioSettings {
            hotspot_reserve_m: 120.0,
            ..VarioSettings::default()
        };
        assert_eq!(odd.validate(), Err(SettingsError::HotspotReserveInvalid));
        let nan = VarioSettings {
            hotspot_reserve_m: f64::NAN,
            ..VarioSettings::default()
        };
        assert_eq!(nan.validate(), Err(SettingsError::NotFinite));
        assert_eq!(
            VarioSettings::from_text("hotspot_reserve_m = 120"),
            Err(SettingsError::HotspotReserveInvalid)
        );
        assert_eq!(
            VarioSettings::from_text("hotspots_enabled = maybe"),
            Err(SettingsError::Malformed { line: 1 })
        );
    }

    #[test]
    fn thermal_point_settings_survive_the_text_round_trip() {
        let settings = VarioSettings {
            hotspots_enabled: true,
            hotspot_reserve_m: 300.0,
            ..VarioSettings::default()
        };
        assert_eq!(VarioSettings::from_text(&settings.to_text()), Ok(settings));
    }

    #[test]
    fn a_file_without_the_thermal_point_values_loads_with_their_defaults() {
        // Text as the version before the thermal points wrote it: 10 keys.
        let old = "# ZeroGrid Sky settings\n\
                   climb_threshold_mps = 0.35\nsink_threshold_mps = -3.1\nvolume = 0.45\n\
                   damping_s = 1.25\nglide_window_s = 60\ntone_after_takeoff = false\n\
                   takeoff_speed_mps = 5.5\nassistant_enabled = false\n\
                   circle_view_hold_s = 30\nthermal_return_min = 2\n";
        let parsed = VarioSettings::from_text(old).unwrap();
        assert!(!parsed.hotspots_enabled);
        assert_eq!(parsed.hotspot_reserve_m, 150.0);
        assert_eq!(parsed.volume, 0.45);
        assert_eq!(parsed.thermal_return_min, 2.0);
    }

    #[test]
    fn defaults_are_valid() {
        assert_eq!(VarioSettings::default().validate(), Ok(()));
    }

    #[test]
    fn rejects_inconsistent_values() {
        let defaults = VarioSettings::default();
        let overlapping = VarioSettings {
            sink_threshold_mps: 0.5,
            ..defaults
        };
        assert_eq!(
            overlapping.validate(),
            Err(SettingsError::ThresholdsOverlap)
        );
        let loud = VarioSettings {
            volume: 1.5,
            ..defaults
        };
        assert_eq!(loud.validate(), Err(SettingsError::VolumeOutOfRange));
        let slow = VarioSettings {
            damping_s: -1.0,
            ..defaults
        };
        assert_eq!(slow.validate(), Err(SettingsError::DampingOutOfRange));
        let nan = VarioSettings {
            volume: f64::NAN,
            ..defaults
        };
        assert_eq!(nan.validate(), Err(SettingsError::NotFinite));
    }
}
