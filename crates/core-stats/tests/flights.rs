use core_stats::{
    Before, FlightInput, FlightRecordKind, Ladder, Metric, Query, Span, flight_statistics,
};
use uuid::Uuid;

const DAY: i64 = 86_400_000;
const T0: i64 = 1_767_225_600_000;

fn flight(n: u128) -> FlightInput {
    FlightInput {
        id: Uuid::from_u128(n),
        label: format!("Flight {n}"),
        at_ms: None,
        day: None,
        duration_s: None,
        max_altitude_m: None,
        path_m: None,
        max_climb_mps: None,
        min_climb_mps: None,
        site: None,
    }
}

fn recorded(n: u128, at_ms: i64, duration_s: u32) -> FlightInput {
    FlightInput {
        at_ms: Some(at_ms),
        duration_s: Some(duration_s),
        ..flight(n)
    }
}

fn by_hand(n: u128, day: &str, duration_s: Option<u32>) -> FlightInput {
    FlightInput {
        day: Some(day.to_string()),
        duration_s,
        ..flight(n)
    }
}

fn nothing() -> Before {
    Before {
        flights: 0,
        minutes: Some(0),
    }
}

fn span(from_ms: i64, to_ms: i64, from_day: &str, to_day: &str) -> Span {
    Span {
        from_ms,
        to_ms,
        from_day: from_day.to_string(),
        to_day: to_day.to_string(),
    }
}

fn overall() -> Query {
    Query {
        period: None,
        previous: None,
        bars: vec![],
        metric: Metric::Time,
    }
}

fn in_period(period: Span) -> Query {
    Query {
        period: Some(period),
        ..overall()
    }
}

#[test]
fn the_start_value_counts_only_overall() {
    let flights = [recorded(1, T0, 600)];
    let before = Before {
        flights: 12,
        minutes: Some(90),
    };
    let all = flight_statistics(&flights, before.clone(), &overall());
    assert_eq!(all.sums.flights, 13);
    assert_eq!(all.sums.seconds, 600 + 90 * 60);
    assert_eq!(all.before, Some(before.clone()));
    assert_eq!(all.sums.longest_s, Some(600));

    let q = in_period(span(T0, T0 + DAY, "2026-01-01", "2026-01-02"));
    let p = flight_statistics(&flights, before, &q);
    assert_eq!(p.sums.flights, 1);
    assert_eq!(p.sums.seconds, 600);
    assert_eq!(p.before, None);
}

#[test]
fn a_start_value_without_flights_is_not_shown() {
    let before = Before {
        flights: 0,
        minutes: Some(30),
    };
    let s = flight_statistics(&[], before, &overall());
    assert_eq!(s.before, None);
}

#[test]
fn a_flight_by_hand_lands_on_its_day() {
    let flights = [
        by_hand(1, "2026-03-01", Some(100)),
        by_hand(2, "2026-03-02", Some(200)),
    ];
    let q = Query {
        bars: vec![span(0, 1, "2026-03-01", "2026-03-02")],
        ..in_period(span(0, 1, "2026-03-01", "2026-03-02"))
    };
    let s = flight_statistics(&flights, nothing(), &q);
    assert_eq!(s.sums.flights, 1);
    assert_eq!(s.sums.seconds, 100);
    assert_eq!(s.bars[0].flights, 1);
    assert_eq!(s.bars[0].seconds, 100);
}

#[test]
fn a_flight_with_neither_time_nor_day_counts_only_overall() {
    let flights = [flight(1)];
    let q = Query {
        bars: vec![span(0, i64::MAX, "0000-01-01", "9999-12-31")],
        ..in_period(span(0, i64::MAX, "0000-01-01", "9999-12-31"))
    };
    let s = flight_statistics(&flights, nothing(), &q);
    assert_eq!(s.sums.flights, 0);
    assert_eq!(s.bars[0].flights, 0);
    assert_eq!(
        flight_statistics(&flights, nothing(), &overall())
            .sums
            .flights,
        1
    );
}

#[test]
fn a_flight_without_duration_makes_the_time_a_minimum() {
    let flights = [recorded(1, T0, 600), by_hand(2, "2026-01-01", None)];
    let s = flight_statistics(&flights, nothing(), &overall());
    assert!(s.sums.at_least);
    assert_eq!(s.sums.seconds, 600);

    let full = [recorded(1, T0, 600)];
    assert!(
        !flight_statistics(&full, nothing(), &overall())
            .sums
            .at_least
    );

    let unknown = Before {
        flights: 3,
        minutes: None,
    };
    assert!(
        flight_statistics(&full, unknown.clone(), &overall())
            .sums
            .at_least
    );
    let q = in_period(span(T0, T0 + DAY, "", ""));
    assert!(!flight_statistics(&full, unknown, &q).sums.at_least);
}

#[test]
fn sites_are_counted_once() {
    let site = |n, s: &str| FlightInput {
        site: Some(s.to_string()),
        ..recorded(n, T0, 60)
    };
    let flights = [
        site(1, "Brauneck"),
        site(2, "  brauneck "),
        site(3, "Wallberg"),
        site(4, "   "),
        recorded(5, T0, 60),
    ];
    let s = flight_statistics(&flights, nothing(), &overall());
    assert_eq!(s.sums.sites, 2);
}

#[test]
fn records_need_a_recording() {
    let flights = [
        by_hand(1, "2026-01-01", Some(7200)),
        FlightInput {
            path_m: Some(5000.0),
            max_altitude_m: Some(1800),
            max_climb_mps: Some(3.5),
            ..recorded(2, T0, 600)
        },
    ];
    let s = flight_statistics(&flights, nothing(), &overall());
    let get = |k| s.records.iter().find(|r| r.kind == k);
    assert_eq!(
        get(FlightRecordKind::Longest).map(|r| r.flight),
        Some(Uuid::from_u128(1))
    );
    assert_eq!(
        get(FlightRecordKind::Longest).map(|r| r.value),
        Some(7200.0)
    );
    assert_eq!(
        get(FlightRecordKind::Path).map(|r| r.flight),
        Some(Uuid::from_u128(2))
    );
    assert_eq!(
        get(FlightRecordKind::Altitude).map(|r| r.value),
        Some(1800.0)
    );
    assert_eq!(get(FlightRecordKind::Climb).map(|r| r.value), Some(3.5));
    assert!(get(FlightRecordKind::Sink).is_none());
    assert_eq!(
        get(FlightRecordKind::Path).map(|r| r.label.as_str()),
        Some("Flight 2")
    );
}

#[test]
fn records_cover_all_flights_whatever_the_period() {
    let flights = [recorded(1, T0, 9000), recorded(2, T0 + 10 * DAY, 100)];
    let q = in_period(span(T0 + 10 * DAY, T0 + 11 * DAY, "", ""));
    let s = flight_statistics(&flights, nothing(), &q);
    assert_eq!(s.records[0].flight, Uuid::from_u128(1));
}

#[test]
fn ties_go_to_the_earlier_flight_then_the_smaller_id() {
    let flights = [
        recorded(3, T0 + DAY, 600),
        recorded(2, T0, 600),
        recorded(1, T0, 600),
        by_hand(9, "2026-01-01", Some(600)),
    ];
    let s = flight_statistics(&flights, nothing(), &overall());
    // A flight without `at_ms` comes first.
    assert_eq!(s.records[0].flight, Uuid::from_u128(9));
    let flights = &flights[..3];
    let s = flight_statistics(flights, nothing(), &overall());
    assert_eq!(s.records[0].flight, Uuid::from_u128(1));
}

#[test]
fn a_flight_that_only_sinks_has_no_best_climb() {
    let flights = [
        FlightInput {
            max_climb_mps: Some(-0.5),
            min_climb_mps: Some(-4.0),
            ..recorded(1, T0, 600)
        },
        FlightInput {
            max_climb_mps: Some(0.0),
            min_climb_mps: Some(-6.5),
            ..recorded(2, T0, 600)
        },
    ];
    let s = flight_statistics(&flights, nothing(), &overall());
    assert!(s.records.iter().all(|r| r.kind != FlightRecordKind::Climb));
    let sink = s.records.iter().find(|r| r.kind == FlightRecordKind::Sink);
    assert_eq!(sink.map(|r| r.value), Some(-6.5));
    assert_eq!(sink.map(|r| r.flight), Some(Uuid::from_u128(2)));
}

#[test]
fn non_finite_numbers_are_ignored() {
    let flights = [FlightInput {
        path_m: Some(f64::NAN),
        max_climb_mps: Some(f64::INFINITY),
        min_climb_mps: Some(f64::NEG_INFINITY),
        ..recorded(1, T0, 600)
    }];
    let s = flight_statistics(&flights, nothing(), &overall());
    assert_eq!(s.records.len(), 1);
    assert_eq!(s.records[0].kind, FlightRecordKind::Longest);
}

#[test]
fn milestones_include_the_start_value() {
    let before = Before {
        flights: 12,
        minutes: Some(0),
    };
    let flights = [flight(1)];
    let s = flight_statistics(&[], before.clone(), &overall());
    let m = s.milestones.iter().find(|m| m.ladder == Ladder::Flights);
    let m = m.expect("flights ladder");
    assert_eq!(m.current, 12.0);
    assert_eq!(m.reached, Some(10.0));
    assert_eq!(m.reached_at_ms, None);
    assert_eq!(m.next, Some(25.0));
    assert_eq!(m.remaining, Some(13.0));

    // 12 + 1 + dated flights: the 25th flight is dated.
    let mut many: Vec<FlightInput> = (0..12)
        .map(|i| recorded(100 + i, T0 + i as i64, 60))
        .collect();
    many.extend(flights);
    many.push(by_hand(500, "2026-01-01", Some(60)));
    let s = flight_statistics(&many, before, &overall());
    let m = s.milestones.iter().find(|m| m.ladder == Ladder::Flights);
    let m = m.expect("flights ladder");
    assert_eq!(m.current, 26.0);
    assert_eq!(m.reached, Some(25.0));
    // The start value and the flight without a day come first, the one by
    // hand at the start of its day, with the first recorded flight: the 25th
    // is the 11th recorded flight.
    assert_eq!(m.reached_at_ms, Some(T0 + 10));
}

#[test]
fn flights_by_hand_climb_the_ladder_on_their_day() {
    let before = Before {
        flights: 8,
        minutes: Some(0),
    };
    let flights_ladder = |flights: &[FlightInput]| {
        let s = flight_statistics(flights, before.clone(), &overall());
        let m = s.milestones.iter().find(|m| m.ladder == Ladder::Flights);
        m.expect("flights ladder").clone()
    };
    // 2026-01-01 08:00 UTC, then a flight entered by hand a day later: the
    // tenth flight is the one by hand, which has no time.
    let flights = [
        by_hand(2, "2026-01-02", None),
        recorded(1, T0 + DAY / 3, 60),
    ];
    let m = flights_ladder(&flights);
    assert_eq!((m.current, m.reached), (10.0, Some(10.0)));
    assert_eq!(m.reached_at_ms, None);

    // Entered by hand the day before: the recorded flight is the tenth.
    let flights = [
        recorded(1, T0 + DAY / 3, 60),
        by_hand(2, "2025-12-31", None),
    ];
    let m = flights_ladder(&flights);
    assert_eq!(m.reached_at_ms, Some(T0 + DAY / 3));

    // Flights by hand among themselves by day, whatever their order here.
    let flights = [
        by_hand(3, "2026-03-01", None),
        recorded(1, T0 + 40 * DAY, 60),
        by_hand(2, "2026-01-05", None),
    ];
    let m = flights_ladder(&flights);
    assert_eq!((m.current, m.reached), (11.0, Some(10.0)));
    assert_eq!(m.reached_at_ms, Some(T0 + 40 * DAY));
}

#[test]
fn flight_hours_are_in_hours() {
    let before = Before {
        flights: 1,
        minutes: Some(240),
    };
    let flights = [recorded(1, T0, 3600), by_hand(2, "2026-01-01", None)];
    let s = flight_statistics(&flights, before, &overall());
    let m = s
        .milestones
        .iter()
        .find(|m| m.ladder == Ladder::FlightHours);
    let m = m.expect("hours ladder");
    assert_eq!(m.current, 5.0);
    assert_eq!(m.reached, Some(5.0));
    assert_eq!(m.reached_at_ms, Some(T0));
    assert_eq!(m.next, Some(10.0));
}

#[test]
fn no_flights_give_zeros() {
    let s = flight_statistics(&[], nothing(), &overall());
    assert_eq!(s.sums.flights, 0);
    assert_eq!(s.sums.seconds, 0);
    assert!(!s.sums.at_least);
    assert_eq!(s.sums.longest_s, None);
    assert_eq!(s.sums.sites, 0);
    assert_eq!(s.previous, None);
    assert_eq!(s.before, None);
    assert!(s.records.is_empty());
    assert_eq!(s.milestones.len(), 2);
    for m in &s.milestones {
        assert_eq!(m.current, 0.0);
        assert_eq!(m.reached, None);
    }
}

#[test]
fn the_previous_period_is_summed_without_the_start_value() {
    let flights = [recorded(1, T0, 600), recorded(2, T0 + 40 * DAY, 300)];
    let q = Query {
        previous: Some(span(T0, T0 + DAY, "", "")),
        ..in_period(span(T0 + 40 * DAY, T0 + 41 * DAY, "", ""))
    };
    let before = Before {
        flights: 5,
        minutes: Some(10),
    };
    let s = flight_statistics(&flights, before, &q);
    let p = s.previous.expect("previous");
    assert_eq!(p.flights, 1);
    assert_eq!(p.seconds, 600);
}

#[test]
fn an_empty_span_contains_nothing() {
    // A month not begun yet, capped at the end of today: from == to.
    let flights = [recorded(1, T0, 600), by_hand(2, "2026-01-01", Some(300))];
    let empty = span(T0, T0, "2026-01-01", "2026-01-01");
    let query = Query {
        period: Some(empty.clone()),
        previous: None,
        bars: vec![empty, span(T0, T0 + DAY, "2026-01-01", "2026-01-02")],
        metric: Metric::Time,
    };
    let s = flight_statistics(&flights, nothing(), &query);
    assert_eq!(s.sums.flights, 0);
    assert_eq!(s.bars[0].flights, 0);
    assert_eq!(s.bars[1].flights, 2);
}

#[test]
fn above_the_last_step_nothing_remains() {
    let before = Before {
        flights: 600,
        minutes: Some(30),
    };
    let s = flight_statistics(&[], before, &overall());
    let m = s.milestones.iter().find(|m| m.ladder == Ladder::Flights);
    let m = m.expect("flights ladder");
    assert_eq!((m.reached, m.next, m.remaining), (Some(500.0), None, None));
    let m = s
        .milestones
        .iter()
        .find(|m| m.ladder == Ladder::FlightHours);
    let m = m.expect("hours ladder");
    assert_eq!((m.next, m.remaining), (Some(5.0), Some(4.5)));
}
