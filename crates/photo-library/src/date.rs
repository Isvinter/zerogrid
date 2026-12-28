//! The day in the name of a photo, where its data say no time.

use time::{Date, Month, OffsetDateTime};

/// The day in names such as `IMG-20240512-WA0003.jpg`, `PXL_20240512_143000123.jpg`,
/// `Screenshot_20240512143000.png` or `2024-05-12 14.30.jpg`: eight digits in a
/// row, alone or with a time right behind, or parted as in the last one. `None`
/// for days before 1990 and after tomorrow: such digits are another number.
pub(crate) fn day_of_name(name: &str) -> Option<Date> {
    let bytes = name.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        let digits = digits_at(bytes, at);
        if let Some(day) = day_at(bytes, at, digits) {
            return Some(day);
        }
        at += digits.max(1);
    }
    None
}

fn digits_at(bytes: &[u8], at: usize) -> usize {
    let rest = bytes.get(at..).unwrap_or_default();
    rest.iter().take_while(|b| b.is_ascii_digit()).count()
}

/// The day that begins at `at`, where `digits` stand in a row.
fn day_at(bytes: &[u8], at: usize, digits: usize) -> Option<Date> {
    let (month, day) = match digits {
        8 => (at + 4, at + 6),
        // Up to seconds, or milliseconds.
        14 | 17 => {
            // As text of the same length these compare as the numbers do.
            let below = |from: usize, limit: &[u8]| {
                let part = bytes.get(at + from..at + from + 2);
                part.is_some_and(|part| part < limit)
            };
            if !(below(8, b"24") && below(10, b"60") && below(12, b"60")) {
                return None;
            }
            (at + 4, at + 6)
        }
        4 => {
            let parting = *bytes.get(at + 4)?;
            let same = bytes.get(at + 7) == Some(&parting);
            let two = digits_at(bytes, at + 5) == 2 && digits_at(bytes, at + 8) == 2;
            if !(same && two && b"-_.".contains(&parting)) {
                return None;
            }
            (at + 5, at + 8)
        }
        _ => return None,
    };
    let number = |from: usize, len: usize| {
        let digits = bytes.get(from..from + len)?;
        Some(digits.iter().fold(0, |n, b| n * 10 + u16::from(b - b'0')))
    };
    let month = Month::try_from(u8::try_from(number(month, 2)?).ok()?).ok()?;
    let day = u8::try_from(number(day, 2)?).ok()?;
    let date = Date::from_calendar_date(i32::from(number(at, 4)?), month, day).ok()?;
    let tomorrow = OffsetDateTime::now_utc().date().next_day()?;
    (date.year() >= 1990 && date <= tomorrow).then_some(date)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn days_in_names() {
        let found = Some("2024-05-12");
        for (name, day) in [
            ("IMG-20240512-WA0003.jpg", found),
            ("IMG_20240512_143000.jpg", found),
            ("PXL_20240512_143000123.MP.jpg", found),
            ("2024-05-12 14.30.00.jpg", found),
            ("Screenshot_20240512143000.png", found),
            ("Übung 2024_05_12.webp", found),
            ("00012 IMG-20240512.jpg", found),
            ("IMG-20240231-WA1.jpg", None),
            ("20240512240000.jpg", None),
            ("20240512146000.jpg", None),
            ("20240512143060123.jpg", None),
            ("DSC01234567.jpg", None),
            ("IMG_19891231.jpg", None),
            ("1715512345678.jpg", None),
            ("2024-05-123.jpg", None),
            ("2024", None),
            ("", None),
        ] {
            let read = day_of_name(name).map(|day| day.to_string());
            assert_eq!(read.as_deref(), day, "{name}");
        }
    }

    #[test]
    fn a_day_after_tomorrow_is_none() {
        let today = OffsetDateTime::now_utc().date();
        let name = |days: i64| {
            let day = today + time::Duration::days(days);
            format!(
                "{}{:02}{:02}.jpg",
                day.year(),
                u8::from(day.month()),
                day.day()
            )
        };
        assert_eq!(day_of_name(&name(0)), Some(today));
        // Three, as the day may change while this runs.
        assert_eq!(day_of_name(&name(3)), None);
    }
}
