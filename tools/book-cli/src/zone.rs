//! The time zone of this computer.

use jiff::Timestamp;
use jiff::tz::TimeZone;

pub struct Zone(TimeZone);

impl Zone {
    /// From `TZ` or `/etc/localtime`; if neither can be read UTC, and `false`.
    pub fn of_this_computer() -> (Zone, bool) {
        match TimeZone::try_system() {
            Ok(zone) if !zone.is_unknown() => (Zone(zone), true),
            _ => (Zone(TimeZone::UTC), false),
        }
    }

    /// How far its clocks are ahead of UTC at a time, in minutes.
    pub fn offset_min(&self, ms: i64) -> i32 {
        Timestamp::from_millisecond(ms).map_or(0, |time| self.0.to_offset(time).seconds() / 60)
    }

    /// "13.07.2013"
    pub fn date(&self, ms: i64) -> String {
        match Timestamp::from_millisecond(ms) {
            Ok(time) => {
                let date = self.0.to_datetime(time).date();
                format!("{:02}.{:02}.{:04}", date.day(), date.month(), date.year())
            }
            Err(_) => NO_DATE.to_owned(),
        }
    }
}

pub const NO_DATE: &str = "ohne Datum";
