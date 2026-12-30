//! The days of a month, with holidays, birthdays and days of one's own.

use std::collections::BTreeSet;
use std::fmt;

use serde::{Deserialize, Serialize};
use time::{Date, Month, Weekday};
use uuid::Uuid;

use super::{Holidays, holidays};

/// A birthday or another day that somebody entered.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnDay {
    /// Nil for a new one: it gets an id where the list is stored.
    #[serde(default)]
    pub id: Uuid,
    /// The name, for a birthday.
    pub text: String,
    pub month: u8,
    pub day: u8,
    pub kind: OwnKind,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OwnKind {
    Birthday {
        born: Option<i32>,
    },
    Yearly,
    /// Only in this year.
    Once(i32),
}

/// Without day and text, which are private.
impl fmt::Debug for OwnDay {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("OwnDay")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

/// Without the year, which is private.
impl fmt::Debug for OwnKind {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            OwnKind::Birthday { .. } => "Birthday",
            OwnKind::Yearly => "Yearly",
            OwnKind::Once(_) => "Once",
        })
    }
}

/// What the strip of a month shows.
#[derive(Clone, PartialEq, Eq)]
pub struct Sheet {
    pub year: i32,
    pub month: u8,
    pub days: Vec<Cell>,
    /// By day, a holiday before the days of one's own.
    pub entries: Vec<DayEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub day: u8,
    pub weekday: Weekday,
    /// A Sunday or a holiday.
    pub free: bool,
    /// Has a birthday or another day of one's own.
    pub marked: bool,
}

#[derive(Clone, PartialEq, Eq)]
pub struct DayEntry {
    pub day: u8,
    pub text: String,
    /// `None`: a holiday.
    pub own: Option<Uuid>,
}

/// Without the entries, which are private.
impl fmt::Debug for Sheet {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("Sheet")
            .field("year", &self.year)
            .field("month", &self.month)
            .field("days", &self.days.len())
            .field("entries", &self.entries.len())
            .finish()
    }
}

/// Without day and text, which are private.
impl fmt::Debug for DayEntry {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("DayEntry")
            .field("own", &self.own)
            .finish_non_exhaustive()
    }
}

/// `hidden`: ids of own days this calendar does not show.
pub fn sheet(
    year: i32,
    month: u8,
    of: &Holidays,
    own: &[OwnDay],
    hidden: &BTreeSet<Uuid>,
) -> Sheet {
    let mut sheet = Sheet {
        year,
        month,
        days: Vec::new(),
        entries: Vec::new(),
    };
    let Ok(of_year) = Month::try_from(month) else {
        return sheet;
    };
    let dates = (1..=31).map_while(|day| Date::from_calendar_date(year, of_year, day).ok());
    sheet.days = dates
        .map(|date| Cell {
            day: date.day(),
            weekday: date.weekday(),
            free: date.weekday() == Weekday::Sunday,
            marked: false,
        })
        .collect();
    let Some(last) = sheet.days.last().map(|cell| cell.day) else {
        return sheet;
    };

    for (date, name) in holidays(year, of) {
        if date.month() == of_year {
            sheet.entries.push(DayEntry {
                day: date.day(),
                text: name.to_owned(),
                own: None,
            });
        }
    }
    for own in own {
        if own.month != month || hidden.contains(&own.id) {
            continue;
        }
        if let Some(text) = own.text_in(year) {
            sheet.entries.push(DayEntry {
                // The 29th of February is the 28th in most years. A day its month
                // never has, as the 31st of April, is its last one.
                day: own.day.clamp(1, last),
                text,
                own: Some(own.id),
            });
        }
    }
    // Stable: the holiday stays first, the others in the order of the list.
    sheet.entries.sort_by_key(|entry| entry.day);
    for cell in &mut sheet.days {
        for entry in sheet.entries.iter().filter(|entry| entry.day == cell.day) {
            match entry.own {
                Some(_) => cell.marked = true,
                None => cell.free = true,
            }
        }
    }
    sheet
}

impl OwnDay {
    /// `None` in a year that does not have it.
    fn text_in(&self, year: i32) -> Option<String> {
        match self.kind {
            OwnKind::Birthday { born: Some(born) } if born < year => {
                let age = i64::from(year) - i64::from(born);
                Some(format!("{} wird {age}", self.text))
            }
            OwnKind::Birthday { .. } => Some(format!("Geburtstag {}", self.text)),
            OwnKind::Once(only) if only != year => None,
            OwnKind::Yearly | OwnKind::Once(_) => Some(self.text.clone()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Land;
    use super::*;

    const EMMA: Uuid = Uuid::from_u128(1);
    const PAUL: Uuid = Uuid::from_u128(2);

    fn own(id: Uuid, text: &str, (month, day): (u8, u8), kind: OwnKind) -> OwnDay {
        OwnDay {
            id,
            text: text.to_owned(),
            month,
            day,
            kind,
        }
    }

    fn emma(born: Option<i32>) -> OwnDay {
        own(EMMA, "Emma", (8, 21), OwnKind::Birthday { born })
    }

    fn plain(year: i32, month: u8, own: &[OwnDay]) -> Sheet {
        sheet(year, month, &Holidays::default(), own, &BTreeSet::new())
    }

    fn entries(sheet: &Sheet) -> Vec<(u8, &str)> {
        let entries = sheet.entries.iter();
        entries.map(|e| (e.day, e.text.as_str())).collect()
    }

    fn days(sheet: &Sheet, which: fn(&Cell) -> bool) -> Vec<u8> {
        let days = sheet.days.iter().filter(|cell| which(cell));
        days.map(|cell| cell.day).collect()
    }

    #[test]
    fn february_2028_has_29_days_from_a_tuesday() {
        let sheet = plain(2028, 2, &[]);
        assert_eq!((sheet.year, sheet.month), (2028, 2));
        assert_eq!(days(&sheet, |_| true), (1..=29).collect::<Vec<_>>());
        assert_eq!(sheet.days[0].weekday, Weekday::Tuesday);
        assert_eq!(sheet.days[28].weekday, Weekday::Tuesday);
        assert_eq!(days(&sheet, |cell| cell.free), [6, 13, 20, 27]);
        assert_eq!(sheet.entries, []);
    }

    #[test]
    fn every_month_has_its_length() {
        let lengths = |year| (1..=12).map(move |month| plain(year, month, &[]).days.len());
        let of_2027 = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
        assert!(lengths(2027).eq(of_2027));
        assert_eq!(lengths(2028).sum::<usize>(), 366);
    }

    #[test]
    fn a_holiday_is_free_and_named_but_not_marked() {
        let of = Holidays {
            land: Some(Land::Bayern),
            regional: BTreeSet::new(),
        };
        let sheet = sheet(2028, 6, &of, &[], &BTreeSet::new());
        assert_eq!(
            entries(&sheet),
            [
                (4, "Pfingstsonntag"),
                (5, "Pfingstmontag"),
                (15, "Fronleichnam")
            ]
        );
        assert!(sheet.entries.iter().all(|entry| entry.own.is_none()));
        assert_eq!(days(&sheet, |cell| cell.free), [4, 5, 11, 15, 18, 25]);
        assert!(days(&sheet, |cell| cell.marked).is_empty());
    }

    #[test]
    fn a_birthday_tells_the_age_only_after_the_year_of_birth() {
        for (born, text) in [
            (Some(2025), "Emma wird 3"),
            (Some(2027), "Emma wird 1"),
            (Some(2028), "Geburtstag Emma"),
            (Some(2029), "Geburtstag Emma"),
            (None, "Geburtstag Emma"),
        ] {
            let sheet = plain(2028, 8, &[emma(born)]);
            assert_eq!(entries(&sheet), [(21, text)]);
            assert_eq!(sheet.entries[0].own, Some(EMMA));
            assert_eq!(days(&sheet, |cell| cell.marked), [21]);
            // A Monday; a birthday is no holiday.
            assert!(!sheet.days[20].free);
        }
        assert_eq!(plain(2028, 7, &[emma(None)]).entries, []);
    }

    #[test]
    fn the_29th_of_february_is_the_28th_in_other_years() {
        let born = Some(2024);
        let leap = [
            own(EMMA, "Emma", (2, 29), OwnKind::Birthday { born }),
            own(PAUL, "Schalttag", (2, 29), OwnKind::Yearly),
        ];
        let sheet = plain(2027, 2, &leap);
        assert_eq!(entries(&sheet), [(28, "Emma wird 3"), (28, "Schalttag")]);
        assert_eq!(days(&sheet, |cell| cell.marked), [28]);
        let sheet = plain(2028, 2, &leap);
        assert_eq!(entries(&sheet), [(29, "Emma wird 4"), (29, "Schalttag")]);
    }

    #[test]
    fn a_day_no_year_has_is_moved_rather_than_lost() {
        for (day, shown) in [(31, 30), (0, 1)] {
            let sheet = plain(2028, 4, &[own(EMMA, "Fest", (4, day), OwnKind::Yearly)]);
            assert_eq!(entries(&sheet), [(shown, "Fest")]);
        }
    }

    #[test]
    fn a_day_is_there_every_year_or_only_once() {
        let once = [own(PAUL, "Einschulung", (8, 26), OwnKind::Once(2028))];
        let yearly = [own(PAUL, "Hochzeitstag", (8, 26), OwnKind::Yearly)];
        for year in 2027..=2029 {
            assert_eq!(
                plain(year, 8, &once).entries.len(),
                usize::from(year == 2028)
            );
            assert_eq!(entries(&plain(year, 8, &yearly)), [(26, "Hochzeitstag")]);
        }
        assert_eq!(entries(&plain(2028, 8, &once)), [(26, "Einschulung")]);
    }

    #[test]
    fn a_hidden_day_is_gone_with_its_dot() {
        let list = [emma(None), own(PAUL, "Paul", (8, 3), OwnKind::Yearly)];
        let hidden = [EMMA].into();
        let sheet = sheet(2028, 8, &Holidays::default(), &list, &hidden);
        assert_eq!(entries(&sheet), [(3, "Paul")]);
        assert_eq!(days(&sheet, |cell| cell.marked), [3]);
    }

    #[test]
    fn a_day_keeps_all_its_entries_the_holiday_first() {
        let of = Holidays {
            land: Some(Land::Saarland),
            regional: BTreeSet::new(),
        };
        let list = [
            own(PAUL, "Paul", (8, 15), OwnKind::Birthday { born: None }),
            own(EMMA, "Sommerfest", (8, 15), OwnKind::Yearly),
            own(Uuid::from_u128(3), "Oma", (8, 2), OwnKind::Yearly),
        ];
        let sheet = sheet(2028, 8, &of, &list, &BTreeSet::new());
        assert_eq!(
            entries(&sheet),
            [
                (2, "Oma"),
                (15, "Mariä Himmelfahrt"),
                (15, "Geburtstag Paul"),
                (15, "Sommerfest"),
            ]
        );
        assert!(sheet.days[14].free && sheet.days[14].marked);
    }

    #[test]
    fn a_month_that_does_not_exist_has_no_days() {
        for (year, month) in [(2028, 0), (2028, 13), (i32::MAX, 1)] {
            let sheet = plain(
                year,
                month,
                &[own(EMMA, "Emma", (month, 1), OwnKind::Yearly)],
            );
            assert!(sheet.days.is_empty() && sheet.entries.is_empty());
        }
    }

    #[test]
    fn debug_shows_nothing_private() {
        let born = Some(1958);
        let list = [
            own(EMMA, "Emma", (8, 21), OwnKind::Birthday { born }),
            own(PAUL, "Einschulung", (8, 21), OwnKind::Once(2028)),
        ];
        let sheet = plain(2028, 8, &list);
        let shown = format!("{list:?} {:?}", sheet.entries);
        for private in ["Emma", "Einschulung", "1958", "2028", "21", "70"] {
            assert!(!shown.contains(private), "{private} in {shown}");
        }
        let shown = format!("{sheet:?}");
        assert_eq!(
            shown,
            "Sheet { year: 2028, month: 8, days: 31, entries: 2 }"
        );
    }

    #[test]
    fn own_days_are_stored_by_their_names() {
        for (kind, json) in [
            (
                OwnKind::Birthday { born: Some(2025) },
                r#"{"birthday":{"born":2025}}"#,
            ),
            (OwnKind::Yearly, r#""yearly""#),
            (OwnKind::Once(2028), r#"{"once":2028}"#),
        ] {
            let day = own(EMMA, "Emma", (8, 21), kind);
            let stored = serde_json::to_string(&day).unwrap();
            assert_eq!(
                stored,
                format!(r#"{{"id":"{EMMA}","text":"Emma","month":8,"day":21,"kind":{json}}}"#)
            );
            assert_eq!(serde_json::from_str::<OwnDay>(&stored).unwrap(), day);
        }
    }
}
