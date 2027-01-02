//! Days and values as they are written on the pages of a review. What would read as
//! nothing is `None`.

use time::Date;

use super::naming::span;
use super::writing::BETWEEN;
use crate::texts::{day_and_month, period as with_years};

/// From the first to the last of some days: "3. – 8. August"; empty without a day.
pub fn days_line(days: impl IntoIterator<Item = Date>) -> String {
    let ends = days.into_iter().fold(None, |ends, day| match ends {
        None => Some((day, day)),
        Some((first, last)) => Some((day.min(first), day.max(last))),
    });
    ends.map_or(String::new(), |(first, last)| span(first, last))
}

/// The same with the year: "3. – 8. August 2030"; if they are two, with both as above.
pub(super) fn days_line_with_year(days: impl IntoIterator<Item = Date>) -> String {
    let days: Vec<Date> = days.into_iter().collect();
    let Some((first, last)) = days.iter().min().zip(days.iter().max()) else {
        return String::new();
    };
    match first.year() == last.year() {
        true => format!("{} {}", span(*first, *last), first.year()),
        false => span(*first, *last),
    }
}

/// "4. Mai", "4. bis 9. Mai", "30. April bis 2. Mai", for a sentence; with the years if
/// they are two.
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

/// What there is of the values, in a line.
pub(super) fn line(values: impl IntoIterator<Item = Option<String>>) -> String {
    let values: Vec<String> = values.into_iter().flatten().collect();
    values.join(BETWEEN)
}

/// "1 Tour", "1.200 Touren".
pub(super) fn count(n: usize, one: &str, many: &str) -> Option<String> {
    (n > 0).then(|| format!("{} {}", grouped(n as u64), if n == 1 { one } else { many }))
}

/// "12,3" or "12" below 100 km, else "1.234".
pub(super) fn kilometres(m: f64) -> Option<String> {
    let tenths = rounded(m / 100.0)?;
    Some(match tenths {
        ..1000 if tenths % 10 == 0 => grouped(tenths / 10),
        ..1000 => format!("{},{}", tenths / 10, tenths % 10),
        // Not from the tenths, which would round twice.
        _ => grouped(rounded(m / 1000.0)?),
    })
}

/// "12,3 km"
pub(super) fn distance(m: f64) -> Option<String> {
    Some(format!("{} km", kilometres(m)?))
}

/// "1.234", to be followed by what it is.
pub(super) fn climb(m: f64) -> Option<String> {
    Some(grouped(rounded(m)?))
}

/// "1.234 Hm"
pub(super) fn ascent(m: f64) -> Option<String> {
    Some(format!("{} Hm", climb(m)?))
}

/// Above the sea: "3.012 m".
pub(super) fn height(m: f64) -> Option<String> {
    Some(format!("{} m", grouped(rounded(m)?)))
}

/// "4:05 h"
pub(super) fn duration(seconds: u64) -> Option<String> {
    let minutes = (seconds + 30) / 60;
    (minutes > 0).then(|| format!("{}:{:02} h", grouped(minutes / 60), minutes % 60))
}

/// `None` for what is nothing, or no number.
fn rounded(value: f64) -> Option<u64> {
    let whole = value.round();
    (whole.is_finite() && whole >= 1.0).then_some(whole as u64)
}

/// "1.234.567"
fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut grouped = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            grouped.push('.');
        }
        grouped.push(digit);
    }
    grouped
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testing::date;

    #[test]
    fn numbers_are_german() {
        let told = |value: Option<String>| value.unwrap_or_default();
        for (m, expected) in [
            (0.0, ""),
            (49.0, ""),
            (50.0, "0,1 km"),
            (4_960.0, "5 km"),
            (12_340.0, "12,3 km"),
            (99_940.0, "99,9 km"),
            (99_960.0, "100 km"),
            (100_499.0, "100 km"),
            (1_234_400.0, "1.234 km"),
            (f64::NAN, ""),
        ] {
            assert_eq!(told(distance(m)), expected, "{m}");
        }
        for (m, expected) in [(0.4, ""), (0.5, "1 Hm"), (1_234_567.4, "1.234.567 Hm")] {
            assert_eq!(told(ascent(m)), expected, "{m}");
        }
        assert_eq!(told(height(3012.4)), "3.012 m");
        assert_eq!(told(height(-3.0)), "");
        for (seconds, expected) in [(29, ""), (30, "0:01 h"), (14_700, "4:05 h")] {
            assert_eq!(told(duration(seconds)), expected);
        }
        assert_eq!(count(0, "Tour", "Touren"), None);
        assert_eq!(told(count(1, "Tour", "Touren")), "1 Tour");
        assert_eq!(told(count(1200, "Tour", "Touren")), "1.200 Touren");
    }

    #[test]
    fn days_are_told_from_the_first_to_the_last() {
        assert_eq!(days_line([]), "");
        assert_eq!(days_line([date(8, 3)]), "3. August");
        let days = [date(8, 5), date(8, 3), date(8, 8)];
        assert_eq!(days_line(days), "3. – 8. August");
        assert_eq!(days_line([date(7, 30), date(8, 2)]), "30. Juli – 2. August");
        let next = date(1, 2).replace_year(2031).unwrap();
        let over = days_line([date(12, 30), next]);
        assert_eq!(over, "30. Dezember 2030 – 2. Januar 2031");
    }

    #[test]
    fn a_period_can_be_said() {
        assert_eq!(period(date(5, 4), date(5, 4)), "4. Mai");
        assert_eq!(period(date(5, 4), date(5, 9)), "4. bis 9. Mai");
        assert_eq!(period(date(4, 30), date(5, 2)), "30. April bis 2. Mai");
        let next = date(1, 2).replace_year(2031).unwrap();
        let over = period(date(12, 30), next);
        assert_eq!(over, "30. Dezember 2030 bis 2. Januar 2031");
    }

    #[test]
    fn a_line_has_what_there_is() {
        assert_eq!(line([distance(0.0), ascent(0.0)]), "");
        let values = [distance(5000.0), None, ascent(100.0)];
        assert_eq!(line(values), "5 km · 100 Hm");
    }
}
