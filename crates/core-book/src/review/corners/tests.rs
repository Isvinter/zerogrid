use super::*;
use crate::review::marks::DOT;

const WINDOW: (f32, f32) = (74.0, 70.0);

/// Lines through places in mm on a map at the finest scale around 47 degrees north.
fn lines(places: &[&[[f64; 2]]]) -> Vec<Mark> {
    let view = View {
        middle: crate::review::net::project([47.0, 11.0]),
        at: [148.5, 105.0],
        scale: FINEST,
    };
    let line = |places: &&[[f64; 2]]| Mark {
        ink: DOT,
        days: Vec::new(),
        points: places.iter().map(|at| view.seen_at(*at)).collect(),
        is_dot: false,
    };
    places.iter().map(line).collect()
}

fn set(marks: &[Mark], boxes: &[(f32, f32)]) -> (View, Vec<Rect>) {
    let marks: Vec<&Mark> = marks.iter().collect();
    let [mut w, mut n, mut e, mut s] = Area::of(marks[0]).0;
    for mark in &marks {
        let of = Area::of(mark).0;
        (w, n, e, s) = (w.min(of[0]), n.min(of[1]), e.max(of[2]), s.max(of[3]));
    }
    arranged(&Area([w, n, e, s]), &marks, boxes, 0.0)
}

#[test]
fn a_short_line_is_in_the_middle_at_the_finest_scale() {
    let (view, places) = set(&lines(&[&[[140.0, 100.0], [146.0, 104.0]]]), &[WINDOW]);
    assert_eq!((view.scale, view.at), (FINEST, [148.5, 105.0]));
    // Of equal corners the lower right one.
    assert_eq!((places[0].x, places[0].y), (215.0, 132.0));
}

#[test]
fn boxes_take_the_corners_where_nothing_is() {
    // All but the upper left and the lower right corner.
    let marks = lines(&[&[[12.0, 198.0], [148.0, 105.0], [285.0, 12.0]]]);
    let (view, places) = set(&marks, &[WINDOW, (50.0, 40.0)]);
    assert!((view.scale / FINEST - 1.0).abs() < 0.01);
    assert_eq!((places[0].x, places[0].y), (215.0, 132.0));
    assert_eq!((places[1].x, places[1].y), (8.0, 8.0));
}

#[test]
fn a_map_makes_room_if_a_box_would_hide_something() {
    // As high as the page, but only on its left half: it moves aside.
    let marks = lines(&[&[
        [80.0, 12.0],
        [230.0, 12.0],
        [230.0, 198.0],
        [80.0, 198.0],
        [80.0, 12.0],
    ]]);
    let (view, places) = set(&marks, &[(40.0, 40.0)]);
    let hidden = |view: &View, places: &[Rect]| {
        let points = marks[0].points.windows(2).flat_map(|ends| {
            (0..=100).map(|n| {
                let share = f64::from(n) / 100.0;
                [0, 1].map(|axis| ends[0][axis] + share * (ends[1][axis] - ends[0][axis]))
            })
        });
        let mut points = points.map(|at| view.place(at));
        points.any(|at| places.iter().any(|place| within(at, place, 0.0)))
    };
    assert!(!hidden(&view, &places));
    // All around the page: it becomes a little coarser, never too much.
    let marks = lines(&[&[
        [12.0, 12.0],
        [285.0, 12.0],
        [285.0, 198.0],
        [12.0, 198.0],
        [12.0, 12.0],
    ]]);
    let (view, _) = set(&marks, &[(40.0, 20.0)]);
    assert!(
        (1.0..1.26).contains(&(view.scale / FINEST)),
        "{}",
        view.scale
    );
}

#[test]
fn boxes_never_overlap() {
    let marks = lines(&[
        &[[12.0, 12.0], [285.0, 198.0]],
        &[[12.0, 198.0], [285.0, 12.0]],
    ]);
    let (_, places) = set(&marks, &[WINDOW, WINDOW, (60.0, 50.0)]);
    assert_eq!(places.len(), 3);
    for (number, place) in places.iter().enumerate() {
        assert!(place.x >= 8.0 && place.y >= 8.0);
        assert!(place.x + place.w <= 289.0 && place.y + place.h <= 202.0);
        for other in &places[number + 1..] {
            assert!(!crate::review::labels::overlap(place, other));
        }
    }
}
