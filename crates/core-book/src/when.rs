//! The time as a clock on the spot showed it. The book knows no time zones.

use serde::{Deserialize, Serialize};
use time::{Date, Duration, Month};

const MINUTE_MS: i64 = 60_000;
const DAY_MS: i64 = 24 * 60 * MINUTE_MS;

/// Milliseconds since 1970 as a clock on the spot showed them (UTC plus offset).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct LocalTime(pub i64);

impl LocalTime {
    pub fn from_utc(ms: i64, offset_min: i32) -> Self {
        LocalTime(ms.saturating_add(i64::from(offset_min) * MINUTE_MS))
    }

    /// The day; far outside the calendar its first or last one.
    pub fn date(self) -> Date {
        let days = self.0.div_euclid(DAY_MS);
        let beyond = if days < 0 { Date::MIN } else { Date::MAX };
        Date::from_calendar_date(1970, Month::January, 1)
            .ok()
            .and_then(|epoch| epoch.checked_add(Duration::days(days)))
            .unwrap_or(beyond)
    }

    /// Hours and minutes, as "07:10".
    pub fn clock(self) -> String {
        let minutes = self.0.rem_euclid(DAY_MS) / MINUTE_MS;
        format!("{:02}:{:02}", minutes / 60, minutes % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_local_time_is_utc_plus_the_offset() {
        // 2013-07-13 23:30:00 UTC, two hours ahead: already the 14th.
        let time = LocalTime::from_utc(1_373_758_200_000, 120);
        assert_eq!(time.clock(), "01:30");
        assert_eq!(time.date().to_string(), "2013-07-14");
    }

    #[test]
    fn a_time_before_1970_has_the_day_before() {
        let time = LocalTime(-60_000);
        assert_eq!(time.clock(), "23:59");
        assert_eq!(time.date().to_string(), "1969-12-31");
    }
}
