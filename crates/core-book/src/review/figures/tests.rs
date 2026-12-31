use super::*;

#[test]
fn a_way_is_as_exact_as_its_length_allows() {
    for (metres, told) in [
        (9.0, None),
        (f64::NAN, None),
        (30.0, Some("30 m")),
        (60.0, Some("0,1 km")),
        (8_000.0, Some("8 km")),
        (8_249.0, Some("8,2 km")),
        (99_960.0, Some("100 km")),
        (412_400.0, Some("412 km")),
        (1_204_000.0, Some("1.204 km")),
    ] {
        assert_eq!(way(metres).as_deref(), told);
    }
}

#[test]
fn numbers_have_their_thousands_apart() {
    for (number, told) in [
        (0, "0"),
        (999, "999"),
        (1_050, "1.050"),
        (1_002_003, "1.002.003"),
        (-1_050, "-1.050"),
    ] {
        assert_eq!(thousands(number), told);
    }
}

#[test]
fn a_time_is_in_hours_and_minutes() {
    for (seconds, told) in [
        (20, None),
        (2_700, Some("45 min")),
        (3_600, Some("1 h")),
        (8_100, Some("2 h 15 min")),
    ] {
        assert_eq!(time(seconds).as_deref(), told);
    }
}

#[test]
fn days_are_listed_by_month() {
    let date = crate::review::testing::date;
    let one = [date(5, 4)];
    assert_eq!(days(&one), "4. Mai");
    assert_eq!(days(&[date(5, 4), date(5, 5)]), "4. und 5. Mai");
    assert_eq!(
        days(&[date(4, 30), date(5, 2), date(5, 3)]),
        "30. April, 2. und 3. Mai"
    );
    assert_eq!(days(&[date(4, 30), date(5, 2)]), "30. April und 2. Mai");
    let many: Vec<_> = (1..=12).map(|day| date(5, 2 * day)).collect();
    assert_eq!(days(&many), "12 Tage zwischen 2. Mai und 24. Mai");
}
