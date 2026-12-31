use super::*;
use crate::review::testing::km;

/// Points so many metres apart to the north with these heights.
fn line(apart: f64, heights: &[f32]) -> Vec<LinePoint> {
    let point = |(i, ele): (usize, &f32)| LinePoint {
        at: km(60.0 + i as f64 * apart / 1000.0),
        ele: Some(*ele).filter(|ele| *ele >= 0.0),
        time: None,
    };
    heights.iter().enumerate().map(point).collect()
}

/// So many metres to the east.
fn beside([lat, lon]: [f64; 2], metres: f64) -> [f64; 2] {
    [lat, lon + metres / 111_195.0 / lat.to_radians().cos()]
}

#[test]
fn the_highest_point_is_the_first_of_the_highest() {
    let line = line(100.0, &[900.0, -1.0, 1200.0, 1200.0, 800.0]);
    assert!(highest(&line) == Some(&line[2]));
    let mut odd = line.clone();
    odd[0].ele = Some(f32::NAN);
    odd[4].ele = Some(f32::INFINITY);
    assert!(highest(&odd) == Some(&line[2]));
    odd.iter_mut().for_each(|point| point.ele = None);
    assert!(highest(&odd).is_none() && highest(&[]).is_none());
}

#[test]
fn how_far_a_line_is_from_a_place() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 0.5, "{a} is not {b}");
    let line = line(800.0, &[0.0, 0.0]);
    // Beside the middle, before the begin.
    near(distance(&line, beside(km(60.4), 90.0)), 90.0);
    near(distance(&line, km(59.7)), 300.0);
    near(distance(&line[..1], km(60.1)), 100.0);
    assert_eq!(distance(&[], km(60.0)), f64::INFINITY);
    // Over a longer way nobody knows where it went.
    let gap = [
        line[0],
        LinePoint {
            at: km(62.0),
            ..line[0]
        },
    ];
    near(distance(&gap, km(61.0)), 1000.0);
    // Beyond the 180th meridian.
    let far = |lon| LinePoint {
        at: [0.0, lon],
        ..line[0]
    };
    near(distance(&[far(179.999), far(-179.999)], [0.0, 180.0]), 0.0);
}

#[test]
fn a_crest_is_what_the_line_falls_from_on_both_sides() {
    let is_crest = |heights: &[f32], at: usize| {
        let line = line(300.0, heights);
        let height = crest(&line, line[at].at);
        assert!(height.is_none() || height == line[at].ele);
        height.is_some()
    };
    assert!(is_crest(&[1000.0, 1100.0, 1050.0, 1000.0], 1));
    // By 20 m, after some ups and downs that are none.
    assert!(is_crest(&[980.0, 1000.0, 990.0, 1004.0, 980.0], 1));
    assert!(!is_crest(&[981.0, 1000.0, 990.0, 1006.0, 980.0], 1));
    assert!(!is_crest(&[981.0, 1000.0, 981.0], 1));
    // On it goes uphill, then the flat, then a hollow.
    assert!(!is_crest(&[900.0, 1000.0, 1100.0], 1));
    assert!(!is_crest(&[1000.0, 1000.0, 1000.0], 1));
    assert!(!is_crest(&[1100.0, 1000.0, 1100.0], 1));
    // It ends there, or begins.
    assert!(is_crest(&[900.0, 1000.0], 1));
    assert!(is_crest(&[1000.0, 900.0], 0));
    assert!(!is_crest(&[1000.0], 0));
    // Nobody knows how high it is.
    assert!(!is_crest(&[-1.0, -1.0, -1.0], 1));
    assert!(crest(&[], km(60.0)).is_none());
}

/// The highest of a road is seldom quite where the map has the pass.
#[test]
fn a_crest_may_be_a_little_beside() {
    let line = line(100.0, &[900.0, 960.0, 990.0, 1000.0, 985.0, 940.0]);
    assert_eq!(crest(&line, line[2].at), Some(1000.0));
    assert_eq!(crest(&line, line[4].at), Some(1000.0));
}

/// The heights of a tour may be missing for a while.
#[test]
fn heights_from_far_away_tell_no_crest() {
    let mut line = line(400.0, &[-1.0, -1.0, 1000.0, 900.0]);
    assert!(crest(&line, line[0].at).is_some());
    line[0].at = km(59.75);
    assert!(crest(&line, line[0].at).is_none());
}

#[test]
fn the_nearest_point_is_the_first_of_equal_ones() {
    let line = line(100.0, &[0.0, 0.0, 0.0]);
    assert_eq!(nearest(&line, beside(line[1].at, 30.0)), Some(1));
    assert_eq!(nearest(&[line[2], line[1], line[1]], line[1].at), Some(1));
    assert_eq!(nearest(&[], km(60.0)), None);
}
