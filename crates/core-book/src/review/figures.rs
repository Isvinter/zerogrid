//! How numbers and days are written in the review of a year.

use time::Date;

use super::nouns::listed;
use crate::texts::{day_and_month, period as with_years};

/// More days than these are not listed one by one.
const DAYS_LISTED: usize = 10;
/// Less says nothing.
const LEAST_M: f64 = 10.0;

/// "8,2 km", from 100 km on without the part behind the comma.
pub(super) fn way(metres: f64) -> Option<String> {
    if !metres.is_finite() || metres < LEAST_M {
        return None;
    }
    // Below it would read "0,0 km".
    if metres < 50.0 {
        return Some(format!("{} m", metres.round() as i64));
    }
    let tenths = (metres / 100.0).round() as i64;
    Some(match (tenths / 10, tenths % 10) {
        (100.., _) => format!("{} km", thousands((metres / 1000.0).round() as i64)),
        (whole, 0) => format!("{whole} km"),
        (whole, tenth) => format!("{whole},{tenth} km"),
    })
}

/// "1.050", to be followed by what it is.
pub(super) fn climb(metres: f64) -> Option<String> {
    (metres.is_finite() && metres >= LEAST_M).then(|| thousands(metres.round() as i64))
}

/// "2 h 15 min"
pub(super) fn time(seconds: u64) -> Option<String> {
    let minutes = (seconds + 30) / 60;
    match (minutes / 60, minutes % 60) {
        (0, 0) => None,
        (0, minutes) => Some(format!("{minutes} min")),
        (hours, 0) => Some(format!("{hours} h")),
        (hours, minutes) => Some(format!("{hours} h {minutes} min")),
    }
}

/// "1.050"
pub(super) fn thousands(number: i64) -> String {
    let digits = number.unsigned_abs().to_string();
    let mut told = String::from(if number < 0 { "-" } else { "" });
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            told.push('.');
        }
        told.push(digit);
    }
    told
}

/// "4. Mai", "4. bis 9. Mai", "30. April bis 2. Mai"; with the years if they are two.
pub(super) fn period(first: Date, last: Date) -> String {
    if first == last {
        day_and_month(first)
    } else if first.year() != last.year() {
        with_years(first, last)
    } else if first.month() != last.month() {
        format!("{} bis {}", day_and_month(first), day_and_month(last))
    } else {
        format!("{}. bis {}", first.day(), day_and_month(last))
    }
}

/// "30. April, 2. und 3. Mai"; of many only how many, and between which.
pub(super) fn days(days: &[Date]) -> String {
    if let [first, .., last] = days
        && days.len() > DAYS_LISTED
    {
        // Not "vom … bis": they are not one after the other.
        let [first, last] = [*first, *last].map(day_and_month);
        return format!("{} Tage zwischen {first} und {last}", days.len());
    }
    let next = days.iter().skip(1).map(Some).chain([None]);
    let told = days.iter().zip(next).map(|(day, next)| {
        let goes_on = next.is_some_and(|next| next.month() == day.month());
        match goes_on {
            true => format!("{}.", day.day()),
            false => day_and_month(*day),
        }
    });
    listed(&told.collect::<Vec<_>>())
}

#[cfg(test)]
mod tests;
