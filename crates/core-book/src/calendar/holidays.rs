//! The holidays of the German Länder, computed by their rules without the net.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};
use time::{Date, Duration, Month, Weekday};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Land {
    BadenWuerttemberg,
    Bayern,
    Berlin,
    Brandenburg,
    Bremen,
    Hamburg,
    Hessen,
    MecklenburgVorpommern,
    Niedersachsen,
    NordrheinWestfalen,
    RheinlandPfalz,
    Saarland,
    Sachsen,
    SachsenAnhalt,
    SchleswigHolstein,
    Thueringen,
}

/// Holidays of only a part of a Land.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Regional {
    MariaeHimmelfahrt,
    Friedensfest,
    Fronleichnam,
}

impl Land {
    pub const ALL: [Land; 16] = [
        Land::BadenWuerttemberg,
        Land::Bayern,
        Land::Berlin,
        Land::Brandenburg,
        Land::Bremen,
        Land::Hamburg,
        Land::Hessen,
        Land::MecklenburgVorpommern,
        Land::Niedersachsen,
        Land::NordrheinWestfalen,
        Land::RheinlandPfalz,
        Land::Saarland,
        Land::Sachsen,
        Land::SachsenAnhalt,
        Land::SchleswigHolstein,
        Land::Thueringen,
    ];

    pub fn german(self) -> &'static str {
        match self {
            Land::BadenWuerttemberg => "Baden-Württemberg",
            Land::Bayern => "Bayern",
            Land::Berlin => "Berlin",
            Land::Brandenburg => "Brandenburg",
            Land::Bremen => "Bremen",
            Land::Hamburg => "Hamburg",
            Land::Hessen => "Hessen",
            Land::MecklenburgVorpommern => "Mecklenburg-Vorpommern",
            Land::Niedersachsen => "Niedersachsen",
            Land::NordrheinWestfalen => "Nordrhein-Westfalen",
            Land::RheinlandPfalz => "Rheinland-Pfalz",
            Land::Saarland => "Saarland",
            Land::Sachsen => "Sachsen",
            Land::SachsenAnhalt => "Sachsen-Anhalt",
            Land::SchleswigHolstein => "Schleswig-Holstein",
            Land::Thueringen => "Thüringen",
        }
    }

    /// What holds only in parts of it, with whether it is ticked at first.
    pub fn regional(self) -> &'static [(Regional, bool)] {
        match self {
            Land::Bayern => &[
                (Regional::MariaeHimmelfahrt, true),
                (Regional::Friedensfest, false),
            ],
            Land::Sachsen | Land::Thueringen => &[(Regional::Fronleichnam, false)],
            _ => &[],
        }
    }
}

/// Which holidays a calendar shows.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holidays {
    /// `None`: no holidays at all.
    pub land: Option<Land>,
    /// Those not of this Land are kept, but do nothing.
    pub regional: BTreeSet<Regional>,
}

/// Easter Sunday, by the Gregorian rule of Meeus, Jones and Butcher.
pub fn easter(year: i32) -> Date {
    let golden = year.rem_euclid(19);
    let (century, of_century) = (year.div_euclid(100), year.rem_euclid(100));
    let moon_shift = (century - (century + 8).div_euclid(25) + 1).div_euclid(3);
    // Days from the 21st of March to the full moon, and from the day after it to
    // a Sunday.
    let moon = (19 * golden + century - century.div_euclid(4) - moon_shift + 15).rem_euclid(30);
    let sunday = (32 + 2 * century.rem_euclid(4) + 2 * of_century.div_euclid(4)
        - moon
        - of_century.rem_euclid(4))
    .rem_euclid(7);
    let too_late = (golden + 11 * moon + 22 * sunday).div_euclid(451);
    let days = moon + sunday - 7 * too_late;
    on(year, Month::March, 22).saturating_add(Duration::days(i64::from(days)))
}

/// By day. Easter Sunday and Whit Sunday are named in every Land, though only
/// Brandenburg has them by law: people look for them on a wall calendar.
pub fn holidays(year: i32, of: &Holidays) -> Vec<(Date, &'static str)> {
    use Land::*;

    let Some(land) = of.land else {
        return Vec::new();
    };
    let ticked = |regional| {
        let known = land.regional().iter().any(|(known, _)| *known == regional);
        known && of.regional.contains(&regional)
    };
    let easter = easter(year);
    let from_easter = |days| easter.saturating_add(Duration::days(days));

    let mut list = vec![
        (on(year, Month::January, 1), "Neujahr"),
        (from_easter(-2), "Karfreitag"),
        (easter, "Ostersonntag"),
        (from_easter(1), "Ostermontag"),
        (on(year, Month::May, 1), "Tag der Arbeit"),
        (from_easter(39), "Christi Himmelfahrt"),
        (from_easter(49), "Pfingstsonntag"),
        (from_easter(50), "Pfingstmontag"),
        (on(year, Month::October, 3), "Tag der Deutschen Einheit"),
        (on(year, Month::December, 25), "1. Weihnachtstag"),
        (on(year, Month::December, 26), "2. Weihnachtstag"),
    ];
    if matches!(land, BadenWuerttemberg | Bayern | SachsenAnhalt) {
        list.push((on(year, Month::January, 6), "Heilige Drei Könige"));
    }
    if matches!(land, Berlin | MecklenburgVorpommern) {
        list.push((on(year, Month::March, 8), "Frauentag"));
    }
    if ticked(Regional::Fronleichnam)
        || matches!(
            land,
            BadenWuerttemberg | Bayern | Hessen | NordrheinWestfalen | RheinlandPfalz | Saarland
        )
    {
        list.push((from_easter(60), "Fronleichnam"));
    }
    if ticked(Regional::Friedensfest) {
        list.push((on(year, Month::August, 8), "Friedensfest"));
    }
    if land == Saarland || ticked(Regional::MariaeHimmelfahrt) {
        list.push((on(year, Month::August, 15), "Mariä Himmelfahrt"));
    }
    if land == Thueringen {
        list.push((on(year, Month::September, 20), "Weltkindertag"));
    }
    if matches!(
        land,
        Brandenburg
            | Bremen
            | Hamburg
            | MecklenburgVorpommern
            | Niedersachsen
            | Sachsen
            | SachsenAnhalt
            | SchleswigHolstein
            | Thueringen
    ) {
        list.push((on(year, Month::October, 31), "Reformationstag"));
    }
    if matches!(
        land,
        BadenWuerttemberg | Bayern | NordrheinWestfalen | RheinlandPfalz | Saarland
    ) {
        list.push((on(year, Month::November, 1), "Allerheiligen"));
    }
    if land == Sachsen {
        let wednesday = on(year, Month::November, 23).prev_occurrence(Weekday::Wednesday);
        list.push((wednesday, "Buß- und Bettag"));
    }
    for (once, month, day, only, name) in ONCE {
        if once == year && only == land {
            list.push((on(year, month, day), name));
        }
    }
    // Far outside the calendar, where `on` finds no day.
    list.retain(|(date, _)| date.year() == year);
    list.sort_by_key(|(date, _)| *date);
    list
}

/// Holidays by law in a single year.
const ONCE: [(i32, Month, u8, Land, &str); 1] = [(
    2028,
    Month::June,
    17,
    Land::Berlin,
    "Jahrestag des Volksaufstands",
)];

/// The day; the last of all where the calendar has none.
fn on(year: i32, month: Month, day: u8) -> Date {
    Date::from_calendar_date(year, month, day).unwrap_or(Date::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Month, day and name.
    type Listed = (u8, u8, &'static str);

    fn of(land: Land, regional: &[Regional]) -> Holidays {
        Holidays {
            land: Some(land),
            regional: regional.iter().copied().collect(),
        }
    }

    fn listed(year: i32, of: &Holidays) -> Vec<Listed> {
        holidays(year, of)
            .into_iter()
            .map(|(date, name)| {
                assert_eq!(date.year(), year, "{name}");
                (u8::from(date.month()), date.day(), name)
            })
            .collect()
    }

    fn day_of(year: i32, of: &Holidays, name: &str) -> Option<(u8, u8)> {
        listed(year, of)
            .into_iter()
            .find(|(_, _, n)| *n == name)
            .map(|(month, day, _)| (month, day))
    }

    #[test]
    fn easter_is_on_the_known_days() {
        for (year, month, day) in [
            // The earliest and the latest there can be.
            (1818, 3, 22),
            (1943, 4, 25),
            // The two exceptions of the rule of Gauss.
            (1954, 4, 18),
            (1981, 4, 19),
            (2026, 4, 5),
            (2027, 3, 28),
            (2028, 4, 16),
            (2029, 4, 1),
            (2030, 4, 21),
            (2031, 4, 13),
            (2032, 3, 28),
            (2033, 4, 17),
            (2034, 4, 9),
            (2035, 3, 25),
        ] {
            let date = easter(year);
            let found = (date.year(), u8::from(date.month()), date.day());
            assert_eq!(found, (year, month, day));
        }
    }

    #[test]
    fn every_land_has_its_holidays_in_2026() {
        const EVERYWHERE: [Listed; 11] = [
            (1, 1, "Neujahr"),
            (4, 3, "Karfreitag"),
            (4, 5, "Ostersonntag"),
            (4, 6, "Ostermontag"),
            (5, 1, "Tag der Arbeit"),
            (5, 14, "Christi Himmelfahrt"),
            (5, 24, "Pfingstsonntag"),
            (5, 25, "Pfingstmontag"),
            (10, 3, "Tag der Deutschen Einheit"),
            (12, 25, "1. Weihnachtstag"),
            (12, 26, "2. Weihnachtstag"),
        ];
        const KINGS: Listed = (1, 6, "Heilige Drei Könige");
        const WOMEN: Listed = (3, 8, "Frauentag");
        const CORPUS: Listed = (6, 4, "Fronleichnam");
        const MARY: Listed = (8, 15, "Mariä Himmelfahrt");
        const CHILDREN: Listed = (9, 20, "Weltkindertag");
        const REFORM: Listed = (10, 31, "Reformationstag");
        const SAINTS: Listed = (11, 1, "Allerheiligen");
        const REPENT: Listed = (11, 18, "Buß- und Bettag");
        let table: [(Land, usize, &[Listed]); 16] = [
            (Land::BadenWuerttemberg, 14, &[KINGS, CORPUS, SAINTS]),
            (Land::Bayern, 14, &[KINGS, CORPUS, SAINTS]),
            (Land::Berlin, 12, &[WOMEN]),
            (Land::Brandenburg, 12, &[REFORM]),
            (Land::Bremen, 12, &[REFORM]),
            (Land::Hamburg, 12, &[REFORM]),
            (Land::Hessen, 12, &[CORPUS]),
            (Land::MecklenburgVorpommern, 13, &[WOMEN, REFORM]),
            (Land::Niedersachsen, 12, &[REFORM]),
            (Land::NordrheinWestfalen, 13, &[CORPUS, SAINTS]),
            (Land::RheinlandPfalz, 13, &[CORPUS, SAINTS]),
            (Land::Saarland, 14, &[CORPUS, MARY, SAINTS]),
            (Land::Sachsen, 13, &[REFORM, REPENT]),
            (Land::SachsenAnhalt, 13, &[KINGS, REFORM]),
            (Land::SchleswigHolstein, 12, &[REFORM]),
            (Land::Thueringen, 13, &[CHILDREN, REFORM]),
        ];
        assert_eq!(table.map(|(land, _, _)| land), Land::ALL);
        for (land, number, more) in table {
            let mut expected = [&EVERYWHERE, more].concat();
            expected.sort_unstable();
            let found = listed(2026, &of(land, &[]));
            assert_eq!(found, expected, "{land:?}");
            assert_eq!(found.len(), number, "{land:?}");
        }
    }

    #[test]
    fn the_day_of_repentance_is_the_wednesday_before_the_23rd() {
        // In 2033 the 23rd is a Wednesday itself.
        for (year, day) in [(2027, 17), (2028, 22), (2033, 16)] {
            let found = day_of(year, &of(Land::Sachsen, &[]), "Buß- und Bettag");
            assert_eq!(found, Some((11, day)), "{year}");
        }
    }

    #[test]
    fn berlin_has_the_17th_of_june_only_in_2028() {
        let uprising = |year, land| {
            listed(year, &of(land, &[]))
                .iter()
                .any(|(month, day, _)| (*month, *day) == (6, 17))
        };
        assert!(uprising(2028, Land::Berlin));
        assert!(!uprising(2027, Land::Berlin));
        assert!(!uprising(2029, Land::Berlin));
        assert!(!uprising(2028, Land::Brandenburg));
    }

    #[test]
    fn a_tick_counts_only_in_its_land() {
        use Regional::{Friedensfest, Fronleichnam, MariaeHimmelfahrt};
        let all = [MariaeHimmelfahrt, Friedensfest, Fronleichnam];
        for land in Land::ALL {
            let mut expected = listed(2026, &of(land, &[]));
            match land {
                Land::Bayern => {
                    expected.push((8, 8, "Friedensfest"));
                    expected.push((8, 15, "Mariä Himmelfahrt"));
                }
                Land::Sachsen | Land::Thueringen => expected.push((6, 4, "Fronleichnam")),
                _ => {}
            }
            expected.sort_unstable();
            assert_eq!(listed(2026, &of(land, &all)), expected, "{land:?}");
        }
        let one = of(Land::Bayern, &[MariaeHimmelfahrt]);
        assert_eq!(day_of(2026, &one, "Mariä Himmelfahrt"), Some((8, 15)));
        assert_eq!(day_of(2026, &one, "Friedensfest"), None);
    }

    #[test]
    fn the_ticks_of_a_land_are_as_most_of_it_has_them() {
        use Regional::{Friedensfest, Fronleichnam, MariaeHimmelfahrt};
        for land in Land::ALL {
            let expected: &[(Regional, bool)] = match land {
                Land::Bayern => &[(MariaeHimmelfahrt, true), (Friedensfest, false)],
                Land::Sachsen | Land::Thueringen => &[(Fronleichnam, false)],
                _ => &[],
            };
            assert_eq!(land.regional(), expected, "{land:?}");
        }
    }

    #[test]
    fn without_a_land_there_are_no_holidays() {
        let none = Holidays {
            land: None,
            regional: [Regional::Fronleichnam].into(),
        };
        assert_eq!(holidays(2026, &none), []);
    }

    #[test]
    fn a_year_beyond_the_calendar_does_no_harm() {
        for year in [i32::MIN, -9999, 0, 9999, i32::MAX] {
            easter(year);
            for land in Land::ALL {
                // Checks the year of each.
                listed(year, &of(land, &[]));
            }
        }
    }

    #[test]
    fn a_land_has_its_german_name() {
        assert_eq!(Land::BadenWuerttemberg.german(), "Baden-Württemberg");
        assert_eq!(Land::Thueringen.german(), "Thüringen");
        let names: BTreeSet<_> = Land::ALL.iter().map(|land| land.german()).collect();
        assert_eq!(names.len(), 16);
    }

    #[test]
    fn holidays_are_stored_by_their_names() {
        let of = of(Land::NordrheinWestfalen, &[Regional::MariaeHimmelfahrt]);
        let json = serde_json::to_string(&of).unwrap();
        assert_eq!(
            json,
            r#"{"land":"nordrhein_westfalen","regional":["mariae_himmelfahrt"]}"#
        );
        assert_eq!(serde_json::from_str::<Holidays>(&json).unwrap(), of);
    }
}
