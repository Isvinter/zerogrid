use super::*;
use crate::review::marks::DOT;
use crate::review::net::project;
use crate::review::testing::date;

/// A day at a place, or from one to another.
fn mark(day: u8, places: &[[f64; 2]]) -> Mark {
    let mut points: Vec<[f64; 2]> = Vec::new();
    for place in places {
        let [x, y] = project(*place);
        points.push([points.last().map_or(x, |last| beside(x, last[0])), y]);
    }
    Mark {
        ink: DOT,
        days: vec![date(1 + day / 28, 1 + day % 28)],
        points,
        is_dot: places.len() == 1,
    }
}

fn found(marks: &[Mark]) -> Vec<Vec<usize>> {
    areas(marks).into_iter().map(|(_, some)| some).collect()
}

#[test]
fn the_most_days_are_first_and_the_others_follow() {
    assert!(found(&[]).is_empty());
    let marks = [
        mark(0, &[[62.0, 7.0]]),
        mark(1, &[[47.0, 11.0]]),
        mark(2, &[[47.5, 11.5]]),
        mark(3, &[[46.8, 12.0]]),
        mark(4, &[[28.3, -16.6]]),
        mark(5, &[[28.4, -16.5]]),
        mark(6, &[[40.0, 3.0]]),
    ];
    // Of equal ones the furthest north.
    assert_eq!(found(&marks), [vec![1, 2, 3], vec![4, 5], vec![0], vec![6]]);
}

#[test]
fn days_count_not_tours() {
    let marks = [
        mark(1, &[[60.0, 10.0]]),
        mark(1, &[[60.1, 10.0]]),
        mark(1, &[[60.2, 10.0]]),
        mark(2, &[[47.0, 11.0]]),
        mark(3, &[[47.1, 11.0]]),
    ];
    assert_eq!(found(&marks), [vec![3, 4], vec![0, 1, 2]]);
}

#[test]
fn what_is_together_fits_on_a_sheet() {
    // A chain across Europe, a day every 60 km.
    for lat in [-41.0, 0.0, 47.0, 70.0_f64] {
        let step = 60.0 / 111.195 / lat.to_radians().cos();
        let chain = (0..30).map(|day| mark(day, &[[lat, f64::from(day) * step]]));
        let chain: Vec<Mark> = chain.collect();
        let areas = areas(&chain);
        // 409 km hold seven of them.
        let counts: Vec<usize> = areas.iter().map(|(_, some)| some.len()).collect();
        assert_eq!(counts, [7, 7, 7, 7, 2], "{lat}");
        for (area, _) in &areas {
            assert!(area.scale_for(ROOM) <= COARSEST, "{lat}");
        }
        let chain = (0..12).map(|day| mark(day, &[[lat + f64::from(day) * 0.5, 9.0]]));
        // 279 km hold six, 55.6 km apart.
        assert_eq!(found(&chain.collect::<Vec<_>>())[0].len(), 6, "{lat}");
    }
}

#[test]
fn an_area_over_180_degrees_is_one() {
    let marks = [
        mark(1, &[[-17.0, 179.5]]),
        mark(2, &[[-17.2, -179.6]]),
        mark(3, &[[-16.9, 179.9], [-16.8, -179.9]]),
    ];
    let areas = areas(&marks);
    assert_eq!(areas.len(), 1);
    let (wide, _) = areas[0].0.size();
    assert!((wide / WORLD * 360.0 - 0.9).abs() < 0.01, "{wide}");
}

#[test]
fn a_line_larger_than_a_sheet_does_not_make_the_map_coarse() {
    let long = mark(9, &[[54.0, 10.0], [47.2, 11.2]]);
    let marks = [
        mark(1, &[[47.0, 11.0]]),
        long,
        mark(2, &[[47.5, 11.5]]),
        mark(3, &[[51.0, 10.5]]),
    ];
    let areas = areas(&marks);
    let together: Vec<_> = areas.iter().map(|(_, some)| some.clone()).collect();
    // What lies in the area of the long one is seen there.
    assert_eq!(together, [vec![0, 2], vec![1, 3]]);
    assert!(areas[1].0.scale_for(ROOM) > COARSEST);
}

#[test]
fn no_sheet_is_coarser_in_the_south() {
    // A row to the east at the northern edge of a sheet: further south there is more room.
    for lat in [-20.0, -40.0, -60.0_f64] {
        let step = 59.0 / 111.195 / lat.to_radians().cos();
        let row = (0..20).map(|day| mark(day, &[[lat, f64::from(day) * step]]));
        let areas = areas(&row.collect::<Vec<_>>());
        for (area, _) in &areas {
            let scale = area.scale_for(ROOM);
            assert!(scale <= COARSEST, "{lat} {scale}");
        }
        assert_eq!(areas[0].1.len(), 7, "{lat}");
    }
}
