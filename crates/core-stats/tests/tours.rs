use core_stats::{
    Ladder, Metric, Query, Record, RecordKind, Span, TourInput, TourStatistics, tour_statistics,
};
use core_track::{Activity, SectionValues};
use uuid::Uuid;

const Y2025: i64 = 1_735_689_600_000;
const Y2026: i64 = 1_767_225_600_000;
const Y2027: i64 = 1_798_761_600_000;
const DAY: i64 = 86_400_000;
const HOUR: i64 = 3_600_000;

fn section(
    activity: Activity,
    start_ms: Option<i64>,
    km: f64,
    ascent: f64,
    moving_s: f64,
) -> SectionValues {
    SectionValues {
        activity,
        rest: false,
        start_ms,
        distance_m: km * 1000.0,
        ascent_m: ascent,
        descent_m: ascent,
        dem_ascent_m: None,
        dem_descent_m: None,
        total_time_s: moving_s,
        moving_time_s: moving_s,
        max_speed_mps: 5.0,
        max_ele_m: Some(500.0),
        energy: None,
        dem_energy: None,
    }
}

fn rest(start_ms: Option<i64>, total_s: f64) -> SectionValues {
    SectionValues {
        rest: true,
        total_time_s: total_s,
        moving_time_s: 0.0,
        max_speed_mps: 0.0,
        ..section(Activity::Hike, start_ms, 0.0, 0.0, 0.0)
    }
}

fn tour(n: u128, sections: Vec<SectionValues>) -> TourInput {
    TourInput {
        id: Uuid::from_u128(n),
        name: Some(format!("Tour {n}")),
        sections,
        energy_kcal: vec![],
    }
}

fn span(from_ms: i64, to_ms: i64) -> Span {
    Span {
        from_ms,
        to_ms,
        from_day: String::new(),
        to_day: String::new(),
    }
}

fn year(from_ms: i64, to_ms: i64) -> Query {
    Query {
        period: Some(span(from_ms, to_ms)),
        previous: None,
        bars: Vec::new(),
        metric: Metric::Distance,
    }
}

fn overall() -> Query {
    Query {
        period: None,
        previous: None,
        bars: Vec::new(),
        metric: Metric::Distance,
    }
}

fn record(stats: &TourStatistics, kind: RecordKind, activity: Option<Activity>) -> Option<&Record> {
    stats
        .records
        .iter()
        .find(|r| r.kind == kind && r.activity == activity)
}

#[test]
fn sums_only_count_sections_that_begin_in_the_period() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Bike,
                Some(Y2026 + DAY),
                10.0,
                100.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(
                Activity::Bike,
                Some(Y2025 + DAY),
                20.0,
                200.0,
                7200.0,
            )],
        ),
    ];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(s.sums.distance_m, 10_000.0);
    assert_eq!(s.sums.ascent_m, 100.0);
    assert_eq!(s.sums.descent_m, 100.0);
    assert_eq!(s.sums.moving_s, 3600.0);
    assert_eq!(s.sums.tours, 1);
}

#[test]
fn a_tour_over_midnight_of_new_year_splits_by_section() {
    let tours = [tour(
        1,
        vec![
            section(Activity::Hike, Some(Y2026 - HOUR), 3.0, 50.0, 1800.0),
            section(Activity::Hike, Some(Y2026 + HOUR), 4.0, 60.0, 2400.0),
        ],
    )];
    let old = tour_statistics(&tours, &year(Y2025, Y2026));
    let new = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(old.sums.distance_m, 3000.0);
    assert_eq!(new.sums.distance_m, 4000.0);
    assert_eq!(old.sums.tours, 1);
    assert_eq!(new.sums.tours, 0);
}

#[test]
fn a_mixed_tour_feeds_two_sports() {
    let tours = [tour(
        1,
        vec![
            section(Activity::Bike, Some(Y2026 + DAY), 10.0, 100.0, 1800.0),
            section(Activity::Hike, Some(Y2026 + DAY + HOUR), 5.0, 300.0, 3600.0),
        ],
    )];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(s.sports.len(), 2);
    assert_eq!(s.sports[0].activity, Activity::Bike);
    assert_eq!(s.sports[0].distance_m, 10_000.0);
    assert_eq!(s.sports[1].activity, Activity::Hike);
    assert_eq!(s.sports[1].distance_m, 5000.0);
    assert_eq!(s.sports[1].ascent_m, 300.0);
    assert_eq!(s.sums.distance_m, 15_000.0);
    assert_eq!(s.sums.tours, 1);
}

#[test]
fn a_rest_is_pause_and_no_sport() {
    let mut moving = section(Activity::Hike, Some(Y2026 + DAY), 5.0, 100.0, 3000.0);
    moving.total_time_s = 3600.0;
    let tours = [tour(
        1,
        vec![moving, rest(Some(Y2026 + DAY + HOUR), 1200.0)],
    )];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(s.sums.moving_s, 3000.0);
    assert_eq!(s.sums.pause_s, 600.0 + 1200.0);
    assert_eq!(s.sports.len(), 1);
    assert_eq!(s.sports[0].moving_s, 3000.0);

    // A tour of nothing but a rest has no sport either.
    let only_rest = [tour(2, vec![rest(Some(Y2026 + DAY), 900.0)])];
    let s = tour_statistics(&only_rest, &overall());
    assert!(s.sports.is_empty());
    assert_eq!(s.sums.pause_s, 900.0);
    assert_eq!(s.sums.tours, 1);
}

#[test]
fn terrain_ascent_wins_over_receiver_ascent() {
    let mut s1 = section(Activity::Hike, Some(Y2026 + DAY), 5.0, 100.0, 3600.0);
    s1.dem_ascent_m = Some(140.0);
    s1.dem_descent_m = Some(130.0);
    let tours = [tour(1, vec![s1])];
    let s = tour_statistics(&tours, &overall());
    assert_eq!(s.sums.ascent_m, 140.0);
    assert_eq!(s.sums.descent_m, 130.0);
    assert_eq!(s.sports[0].ascent_m, 140.0);
    assert_eq!(
        record(&s, RecordKind::MostAscent, None).map(|r| r.value),
        Some(140.0)
    );
}

#[test]
fn sports_follow_the_metric() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Bike,
                Some(Y2026 + DAY),
                40.0,
                100.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(
                Activity::Hike,
                Some(Y2026 + 2 * DAY),
                10.0,
                800.0,
                10_800.0,
            )],
        ),
    ];
    let mut q = year(Y2026, Y2027);
    let by_distance = tour_statistics(&tours, &q);
    let order: Vec<_> = by_distance.sports.iter().map(|r| r.activity).collect();
    assert_eq!(order, [Activity::Bike, Activity::Hike]);

    q.metric = Metric::Time;
    let by_time = tour_statistics(&tours, &q);
    let order: Vec<_> = by_time.sports.iter().map(|r| r.activity).collect();
    assert_eq!(order, [Activity::Hike, Activity::Bike]);

    q.metric = Metric::Ascent;
    let by_ascent = tour_statistics(&tours, &q);
    let order: Vec<_> = by_ascent.sports.iter().map(|r| r.activity).collect();
    assert_eq!(order, [Activity::Hike, Activity::Bike]);
}

#[test]
fn equal_sports_keep_the_order_of_activities() {
    let tours = [tour(
        1,
        vec![
            section(Activity::Other, Some(Y2026 + DAY), 5.0, 0.0, 600.0),
            section(Activity::Hike, Some(Y2026 + DAY), 5.0, 0.0, 600.0),
            section(Activity::Bike, Some(Y2026 + DAY), 5.0, 0.0, 600.0),
        ],
    )];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    let order: Vec<_> = s.sports.iter().map(|r| r.activity).collect();
    assert_eq!(order, [Activity::Bike, Activity::Hike, Activity::Other]);
}

#[test]
fn previous_period_is_summed_separately() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Bike,
                Some(Y2026 + DAY),
                10.0,
                100.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(
                Activity::Bike,
                Some(Y2025 + DAY),
                20.0,
                200.0,
                7200.0,
            )],
        ),
        tour(
            3,
            vec![section(
                Activity::Bike,
                Some(Y2025 + 2 * DAY),
                5.0,
                0.0,
                600.0,
            )],
        ),
    ];
    let mut q = year(Y2026, Y2027);
    assert_eq!(tour_statistics(&tours, &q).previous, None);

    q.previous = Some(span(Y2025, Y2026));
    let s = tour_statistics(&tours, &q);
    assert_eq!(s.sums.distance_m, 10_000.0);
    let previous = s.previous.as_ref().map(|p| (p.distance_m, p.tours));
    assert_eq!(previous, Some((25_000.0, 2)));
}

#[test]
fn bars_have_one_entry_per_span_even_when_empty() {
    let tours = [tour(
        1,
        vec![
            section(Activity::Bike, Some(Y2026 + DAY), 10.0, 100.0, 3600.0),
            section(Activity::Bike, Some(Y2026 + 3 * DAY), 2.0, 10.0, 600.0),
        ],
    )];
    let mut q = year(Y2026, Y2027);
    q.bars = (0..4)
        .map(|d| span(Y2026 + d * DAY, Y2026 + (d + 1) * DAY))
        .collect();
    let s = tour_statistics(&tours, &q);
    assert_eq!(s.bars.len(), 4);
    assert_eq!(s.bars[0].distance_m, 0.0);
    assert_eq!(s.bars[1].distance_m, 10_000.0);
    assert_eq!(s.bars[1].ascent_m, 100.0);
    assert_eq!(s.bars[1].moving_s, 3600.0);
    assert_eq!(s.bars[2].distance_m, 0.0);
    assert_eq!(s.bars[3].distance_m, 2000.0);
}

#[test]
fn sections_without_time_count_only_overall() {
    let tours = [
        tour(1, vec![section(Activity::Hike, None, 1.0, 10.0, 60.0)]),
        tour(2, vec![section(Activity::Hike, Some(0), 2.0, 20.0, 120.0)]),
        // In the future, outside every span.
        tour(
            3,
            vec![section(Activity::Hike, Some(Y2027 + DAY), 4.0, 40.0, 240.0)],
        ),
        // A tour with an undated and a dated section counts where the dated begins.
        tour(
            4,
            vec![
                section(Activity::Hike, None, 8.0, 0.0, 0.0),
                section(Activity::Hike, Some(Y2026 + DAY), 16.0, 0.0, 0.0),
            ],
        ),
    ];
    let mut q = year(Y2026, Y2027);
    q.previous = Some(span(Y2025, Y2026));
    q.bars = vec![span(Y2025, Y2026), span(Y2026, Y2027)];
    let s = tour_statistics(&tours, &q);
    assert_eq!(s.sums.distance_m, 16_000.0);
    assert_eq!(s.sums.tours, 1);
    assert_eq!(s.previous.as_ref().map(|p| p.distance_m), Some(0.0));
    assert_eq!(s.bars[0].distance_m, 0.0);
    assert_eq!(s.bars[1].distance_m, 16_000.0);

    let all = tour_statistics(&tours, &overall());
    assert_eq!(all.sums.distance_m, 31_000.0);
    assert_eq!(all.sums.tours, 4);
    // Records count them as well.
    assert_eq!(
        record(&all, RecordKind::LongestTour, None).map(|r| r.tour),
        Some(Uuid::from_u128(4))
    );
    assert_eq!(
        record(&all, RecordKind::LongestTour, None).map(|r| r.value),
        Some(24_000.0)
    );
}

#[test]
fn unsound_sections_are_left_out() {
    let mut bad = section(Activity::Bike, Some(Y2026 + DAY), 1.0, 10.0, 60.0);
    bad.distance_m = f64::NAN;
    let tours = [
        tour(
            1,
            vec![
                bad.clone(),
                section(Activity::Bike, Some(Y2026 + DAY), 3.0, 30.0, 300.0),
            ],
        ),
        tour(2, vec![bad]),
    ];
    let s = tour_statistics(&tours, &overall());
    assert!(s.sums.distance_m.is_finite());
    assert_eq!(s.sums.distance_m, 3000.0);
    assert_eq!(s.sums.ascent_m, 30.0);
    assert_eq!(s.sums.tours, 1);
    assert!(s.records.iter().all(|r| r.value.is_finite()));
    assert!(s.milestones.iter().all(|m| m.current.is_finite()));
}

#[test]
fn sections_of_a_gentle_descent_count() {
    // A bike section on a gentle descent: gravity gives per kg, the air costs.
    let mut descent = section(Activity::Bike, Some(Y2026 + DAY), 5.0, 0.0, 900.0);
    let blocks = core_track::EnergyBlocks {
        per_kg_j: -500.0,
        fixed_j: 80_000.0,
    };
    descent.energy = Some(blocks);
    descent.dem_energy = Some(blocks);
    let tours = [tour(1, vec![descent])];
    let s = tour_statistics(&tours, &overall());
    assert_eq!(s.sums.distance_m, 5000.0);
    assert_eq!(s.sums.tours, 1);
}

#[test]
fn records_per_sport_use_only_their_sections() {
    let tours = [
        tour(
            1,
            vec![
                section(Activity::Bike, Some(Y2026 + DAY), 30.0, 200.0, 3600.0),
                section(Activity::Hike, Some(Y2026 + DAY + HOUR), 5.0, 900.0, 7200.0),
            ],
        ),
        tour(
            2,
            vec![section(
                Activity::Hike,
                Some(Y2026 + 2 * DAY),
                12.0,
                600.0,
                14_400.0,
            )],
        ),
    ];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));

    let longest = record(&s, RecordKind::LongestTour, None);
    assert_eq!(
        longest.map(|r| (r.tour, r.value)),
        Some((Uuid::from_u128(1), 35_000.0))
    );
    assert_eq!(
        longest.and_then(|r| r.name.clone()),
        Some("Tour 1".to_string())
    );
    let moving = record(&s, RecordKind::LongestMoving, None);
    assert_eq!(
        moving.map(|r| (r.tour, r.value)),
        Some((Uuid::from_u128(2), 14_400.0))
    );
    assert!(record(&s, RecordKind::HighestPoint, None).is_some());

    let hike_longest = record(&s, RecordKind::LongestTour, Some(Activity::Hike));
    assert_eq!(
        hike_longest.map(|r| (r.tour, r.value)),
        Some((Uuid::from_u128(2), 12_000.0))
    );
    let hike_ascent = record(&s, RecordKind::MostAscent, Some(Activity::Hike));
    assert_eq!(
        hike_ascent.map(|r| (r.tour, r.value)),
        Some((Uuid::from_u128(1), 900.0))
    );
    let bike_longest = record(&s, RecordKind::LongestTour, Some(Activity::Bike));
    assert_eq!(
        bike_longest.map(|r| (r.tour, r.value)),
        Some((Uuid::from_u128(1), 30_000.0))
    );
    // No records for sports that were not done.
    assert!(record(&s, RecordKind::LongestTour, Some(Activity::Mtb)).is_none());
}

#[test]
fn records_cover_everything_whatever_the_period() {
    let tours = [tour(
        1,
        vec![section(
            Activity::Bike,
            Some(Y2025 + DAY),
            30.0,
            200.0,
            3600.0,
        )],
    )];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(s.sums.distance_m, 0.0);
    assert!(record(&s, RecordKind::LongestTour, None).is_some());
    assert_eq!(s.milestones[1].current, 30_000.0);
}

#[test]
fn highest_point_is_the_highest_section() {
    let mut a = section(Activity::Hike, Some(Y2026 + DAY), 5.0, 100.0, 3600.0);
    a.max_ele_m = Some(1200.0);
    let mut b = section(Activity::Hike, Some(Y2026 + DAY + HOUR), 5.0, 100.0, 3600.0);
    b.max_ele_m = Some(2400.0);
    let mut c = section(Activity::Hike, Some(Y2026 + 2 * DAY), 5.0, 100.0, 3600.0);
    c.max_ele_m = None;
    let tours = [tour(1, vec![a, b]), tour(2, vec![c])];
    let s = tour_statistics(&tours, &overall());
    let high = record(&s, RecordKind::HighestPoint, None);
    assert_eq!(
        high.map(|r| (r.tour, r.value)),
        Some((Uuid::from_u128(1), 2400.0))
    );
}

#[test]
fn longboard_has_top_speed_instead_of_ascent() {
    let mut fast = section(Activity::Longboard, Some(Y2026 + DAY), 8.0, 20.0, 1800.0);
    fast.max_speed_mps = 11.5;
    let tours = [tour(1, vec![fast])];
    let s = tour_statistics(&tours, &overall());
    let top = record(&s, RecordKind::TopSpeed, Some(Activity::Longboard));
    assert_eq!(top.map(|r| r.value), Some(11.5));
    assert!(record(&s, RecordKind::MostAscent, Some(Activity::Longboard)).is_none());
    assert!(record(&s, RecordKind::LongestTour, Some(Activity::Longboard)).is_some());
    // Other sports have no top speed.
    assert!(
        s.records
            .iter()
            .all(|r| r.kind != RecordKind::TopSpeed || r.activity == Some(Activity::Longboard))
    );
}

#[test]
fn other_has_no_records() {
    let tours = [tour(
        1,
        vec![section(
            Activity::Other,
            Some(Y2026 + DAY),
            8.0,
            200.0,
            1800.0,
        )],
    )];
    let s = tour_statistics(&tours, &overall());
    assert!(
        s.records
            .iter()
            .all(|r| r.activity != Some(Activity::Other))
    );
    assert!(record(&s, RecordKind::LongestTour, None).is_some());
}

#[test]
fn ties_go_to_the_earlier_tour() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Bike,
                Some(Y2026 + 2 * DAY),
                10.0,
                100.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(
                Activity::Bike,
                Some(Y2026 + DAY),
                10.0,
                100.0,
                3600.0,
            )],
        ),
        tour(
            4,
            vec![section(Activity::Hike, Some(Y2026 + DAY), 7.0, 50.0, 600.0)],
        ),
        tour(
            3,
            vec![section(Activity::Hike, Some(Y2026 + DAY), 7.0, 50.0, 600.0)],
        ),
    ];
    let s = tour_statistics(&tours, &overall());
    let bike = record(&s, RecordKind::LongestTour, Some(Activity::Bike));
    assert_eq!(bike.map(|r| r.tour), Some(Uuid::from_u128(2)));
    // Same beginning: the smaller id.
    let hike = record(&s, RecordKind::LongestTour, Some(Activity::Hike));
    assert_eq!(hike.map(|r| r.tour), Some(Uuid::from_u128(3)));
}

#[test]
fn no_record_of_zero() {
    let mut flat = section(Activity::Bike, Some(Y2026 + DAY), 10.0, 0.0, 3600.0);
    flat.max_ele_m = None;
    let tours = [tour(1, vec![flat])];
    let s = tour_statistics(&tours, &overall());
    assert!(record(&s, RecordKind::MostAscent, None).is_none());
    assert!(record(&s, RecordKind::MostAscent, Some(Activity::Bike)).is_none());
    assert!(record(&s, RecordKind::HighestPoint, None).is_none());
    assert!(record(&s, RecordKind::LongestTour, Some(Activity::Bike)).is_some());
    assert!(s.records.iter().all(|r| r.value > 0.0));
}

#[test]
fn milestones_know_when_they_were_reached() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Hike,
                Some(Y2026 + DAY),
                10.0,
                4000.0,
                3600.0,
            )],
        ),
        // Given out of order: the order of time counts.
        tour(
            3,
            vec![section(
                Activity::Hike,
                Some(Y2026 + 3 * DAY),
                10.0,
                4000.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(
                Activity::Hike,
                Some(Y2026 + 2 * DAY),
                10.0,
                4000.0,
                3600.0,
            )],
        ),
    ];
    let s = tour_statistics(&tours, &year(Y2025, Y2026));
    let ascent = s.milestones.iter().find(|m| m.ladder == Ladder::Ascent);
    let ascent = ascent.map(|m| (m.current, m.reached, m.reached_at_ms, m.next));
    assert_eq!(
        ascent,
        Some((
            12_000.0,
            Some(10_000.0),
            Some(Y2026 + 3 * DAY),
            Some(25_000.0)
        ))
    );
    let distance = s.milestones.iter().find(|m| m.ladder == Ladder::Distance);
    let distance = distance.map(|m| (m.current, m.reached, m.next));
    assert_eq!(distance, Some((30_000.0, None, Some(500_000.0))));
    // A sport ladder appears only once it has a step.
    assert!(
        !s.milestones
            .iter()
            .any(|m| matches!(m.ladder, Ladder::DistanceOf(_)))
    );
}

#[test]
fn sport_ladders_appear_once_reached_and_end_with_no_next() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Bike,
                Some(Y2026 + DAY),
                120.0,
                100.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(
                Activity::Bike,
                Some(Y2026 + 2 * DAY),
                10_000.0,
                600_000.0,
                3600.0,
            )],
        ),
    ];
    let s = tour_statistics(&tours, &overall());
    let ladders: Vec<_> = s.milestones.iter().map(|m| m.ladder).collect();
    assert_eq!(
        ladders,
        [
            Ladder::Ascent,
            Ladder::Distance,
            Ladder::DistanceOf(Activity::Bike)
        ]
    );
    let bike = &s.milestones[2];
    assert_eq!(bike.reached, Some(10_000_000.0));
    assert_eq!(bike.next, None);
    assert_eq!(s.milestones[0].reached, Some(500_000.0));
    assert_eq!(s.milestones[0].next, None);
    assert_eq!(s.milestones[1].reached, Some(10_000_000.0));
    assert_eq!(s.milestones[1].next, Some(25_000_000.0));
}

#[test]
fn a_milestone_reached_by_undated_sections_has_no_date() {
    let tours = [
        tour(
            1,
            vec![section(
                Activity::Hike,
                Some(Y2026 + DAY),
                1.0,
                5000.0,
                3600.0,
            )],
        ),
        tour(
            2,
            vec![section(Activity::Hike, None, 1.0, 11_000.0, 3600.0)],
        ),
    ];
    let s = tour_statistics(&tours, &overall());
    let ascent = s.milestones.iter().find(|m| m.ladder == Ladder::Ascent);
    let ascent = ascent.map(|m| (m.current, m.reached, m.reached_at_ms));
    assert_eq!(ascent, Some((16_000.0, Some(10_000.0), None)));
}

#[test]
fn no_tours_give_zeros() {
    let mut q = year(Y2026, Y2027);
    q.previous = Some(span(Y2025, Y2026));
    let s = tour_statistics(&[], &q);
    assert_eq!(s.sums, Default::default());
    assert_eq!(s.previous, Some(Default::default()));
    assert!(s.sports.is_empty());
    assert!(s.records.is_empty());
    assert_eq!(s.milestones.len(), 2);
    assert!(
        s.milestones
            .iter()
            .all(|m| m.reached.is_none() && m.current == 0.0)
    );
    assert_eq!(s.milestones[0].next, Some(10_000.0));
    assert_eq!(s.milestones[1].next, Some(500_000.0));
}

#[test]
fn an_empty_span_contains_nothing() {
    // A month not begun yet, capped at the end of today: from == to.
    let tours = [tour(
        1,
        vec![section(Activity::Hike, Some(Y2026), 5.0, 100.0, 3600.0)],
    )];
    let empty = span(Y2026, Y2026);
    let query = Query {
        period: Some(empty.clone()),
        previous: Some(empty.clone()),
        bars: vec![empty, span(Y2026, Y2026 + DAY)],
        metric: Metric::Distance,
    };
    let stats = tour_statistics(&tours, &query);
    assert_eq!(stats.sums.tours, 0);
    assert_eq!(stats.sums.distance_m, 0.0);
    assert_eq!(stats.bars[0].distance_m, 0.0);
    assert_eq!(stats.bars[1].distance_m, 5000.0);
}

fn tour_with_energy(n: u128, sections: Vec<(SectionValues, Option<f64>)>) -> TourInput {
    let (sections, energy_kcal) = sections.into_iter().unzip();
    TourInput {
        energy_kcal,
        ..tour(n, sections)
    }
}

fn hike(start_ms: i64) -> SectionValues {
    section(Activity::Hike, Some(start_ms), 10.0, 100.0, 3600.0)
}

#[test]
fn energy_sums_sections_in_the_period() {
    let tours = [
        tour_with_energy(1, vec![(hike(Y2026 + DAY), Some(123.4))]),
        tour_with_energy(2, vec![(hike(Y2026 + 2 * DAY), Some(456.7))]),
        tour_with_energy(3, vec![(hike(Y2025 + DAY), Some(1000.0))]),
    ];
    let query = Query {
        previous: Some(span(Y2025, Y2026)),
        ..year(Y2026, Y2027)
    };
    let s = tour_statistics(&tours, &query);
    assert_eq!(s.sums.energy_kcal, Some(580.0));
    assert_eq!(s.previous.unwrap().energy_kcal, Some(1000.0));
    assert_eq!(s.sums.energy_missing, 0);
}

#[test]
fn energy_stays_with_its_section_when_another_is_unsound() {
    let mut bad = hike(Y2026 + DAY);
    bad.distance_m = f64::NAN;
    let tours = [tour_with_energy(
        1,
        vec![(bad, Some(900.0)), (hike(Y2026 + 2 * DAY), Some(100.0))],
    )];
    let s = tour_statistics(&tours, &overall());
    assert_eq!(s.sums.energy_kcal, Some(100.0));
}

#[test]
fn energy_none_when_no_section_has_a_value() {
    let tours = [tour(1, vec![hike(Y2026 + DAY)])];
    let query = Query {
        bars: vec![span(Y2026, Y2027)],
        ..year(Y2026, Y2027)
    };
    let s = tour_statistics(&tours, &query);
    assert_eq!(s.sums.energy_kcal, None);
    assert_eq!(s.sums.energy_missing, 1);
    assert_eq!(s.sports[0].energy_kcal, None);
    assert_eq!(s.bars[0].energy_kcal, 0.0);
}

#[test]
fn energy_missing_counts_tours_not_sections() {
    let longboard = section(Activity::Longboard, Some(Y2026 + DAY), 5.0, 0.0, 1800.0);
    let tours = [
        tour_with_energy(
            1,
            vec![(hike(Y2026 + DAY), Some(300.0)), (longboard.clone(), None)],
        ),
        tour_with_energy(2, vec![(longboard.clone(), None), (longboard, None)]),
        tour_with_energy(3, vec![(hike(Y2026 + 3 * DAY), Some(200.0))]),
    ];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(s.sums.energy_kcal, Some(500.0));
    assert_eq!(s.sums.energy_missing, 2);
}

#[test]
fn rest_without_energy_is_not_missing() {
    let tours = [tour_with_energy(
        1,
        vec![
            (hike(Y2026 + DAY), Some(100.0)),
            (rest(Some(Y2026 + DAY), 600.0), None),
        ],
    )];
    let s = tour_statistics(&tours, &year(Y2026, Y2027));
    assert_eq!(s.sums.energy_kcal, Some(100.0));
    assert_eq!(s.sums.energy_missing, 0);
}

#[test]
fn energy_metric_orders_sports() {
    let bike = section(Activity::Bike, Some(Y2026 + DAY), 50.0, 0.0, 7200.0);
    let tours = [tour_with_energy(
        1,
        vec![(bike, Some(400.0)), (hike(Y2026 + DAY), Some(900.0))],
    )];
    let by = |metric| {
        let query = Query {
            metric,
            ..year(Y2026, Y2027)
        };
        tour_statistics(&tours, &query).sports[0].activity
    };
    assert_eq!(by(Metric::Energy), Activity::Hike);
    assert_eq!(by(Metric::Distance), Activity::Bike);
}

#[test]
fn energy_rounds_after_summing() {
    let three = [tour_with_energy(
        1,
        vec![
            (hike(Y2026 + DAY), Some(3.4)),
            (hike(Y2026 + DAY), Some(3.4)),
            (hike(Y2026 + DAY), Some(3.4)),
        ],
    )];
    let s = tour_statistics(&three, &year(Y2026, Y2027));
    assert_eq!(s.sums.energy_kcal, Some(10.0));
    assert_eq!(s.sports[0].energy_kcal, Some(10.0));
    let big = [tour_with_energy(1, vec![(hike(Y2026 + DAY), Some(1234.0))])];
    let query = Query {
        bars: vec![span(Y2026, Y2027)],
        ..year(Y2026, Y2027)
    };
    let s = tour_statistics(&big, &query);
    assert_eq!(s.sums.energy_kcal, Some(1250.0));
    assert_eq!(s.bars[0].energy_kcal, 1250.0);
}

#[test]
fn energy_is_not_in_records_or_milestones() {
    let with = [tour_with_energy(1, vec![(hike(Y2026 + DAY), Some(900.0))])];
    let without = [tour(1, vec![hike(Y2026 + DAY)])];
    let a = tour_statistics(&with, &overall());
    let b = tour_statistics(&without, &overall());
    assert_eq!(a.records, b.records);
    assert_eq!(a.milestones, b.milestones);
}

#[test]
fn debug_shows_no_energy() {
    let tours = [tour_with_energy(1, vec![(hike(Y2026 + DAY), Some(587.0))])];
    let query = Query {
        bars: vec![span(Y2026, Y2027)],
        ..year(Y2026, Y2027)
    };
    let s = tour_statistics(&tours, &query);
    for text in [
        format!("{:?}", s.sums),
        format!("{:?}", s.sports[0]),
        format!("{:?}", s.bars[0]),
    ] {
        assert!(!text.contains("energy"), "{text}");
        assert!(!text.contains("590"), "{text}");
        assert!(!text.contains("587"), "{text}");
    }
}
