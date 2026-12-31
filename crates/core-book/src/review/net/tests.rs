use core_track::geo::haversine_m;

use super::*;

fn metres(a: [f64; 2], b: [f64; 2]) -> f64 {
    haversine_m(a[0], a[1], b[0], b[1])
}

#[test]
fn places_are_rounded_to_a_net_of_500_m() {
    for lat in [0.5, -33.0, 47.0, 78.5] {
        let at = rounded([lat, 11.0]).unwrap();
        // The same again, and no further than half across a field.
        assert_eq!(rounded(at), Some(at));
        assert!(metres(at, [lat, 11.0]) <= 400.0);
        // A little to the side it is the next one.
        let step = 500.0 / 111_195.0;
        let north = rounded([at[0] + step, at[1]]).unwrap();
        // Straight to the north, so that a line there is not crooked.
        assert!((metres(at, north) - 500.0).abs() < 2.0 && at[1] == north[1]);
        let east = rounded([at[0], at[1] + 1.1 * step / lat.to_radians().cos()]).unwrap();
        let wide = metres(at, east);
        assert!((499.0..620.0).contains(&wide), "{lat} {wide}");
        // All that is near is one place.
        let near = rounded([at[0] + 0.4 * step, at[1] - 0.4 * step]);
        assert_eq!(near, Some(at));
    }
    assert_eq!(rounded([f64::NAN, 11.0]), None);
    assert_eq!(rounded([47.0, f64::INFINITY]), None);
}

#[test]
fn the_net_closes_at_180_degrees_and_ends_before_the_poles() {
    let [east, west] = [179.9999, -179.9999].map(|lon| rounded([51.0, lon]));
    assert_eq!(east, west);
    assert!(rounded([90.0, 0.0]).unwrap()[0] < 85.01);
    let [_, y] = project([-90.0, 0.0]);
    assert!(y.is_finite());
}

#[test]
fn a_view_has_its_scale_in_the_middle() {
    for lat in [-40.0, 0.0, 47.0, 78.0] {
        let view = View {
            middle: project([lat, 11.0]),
            at: [150.0, 100.0],
            scale: 500_000.0,
        };
        assert_eq!(view.place(view.middle), [150.0, 100.0]);
        // 5 km are 10 mm; north is up.
        let north = view.place(project([lat + 5_000.0 / 111_195.0, 11.0]));
        assert!((north[1] - 90.0).abs() < 0.2, "{lat} {north:?}");
        let again = view.place(view.seen_at([20.0, 30.0]));
        assert!((again[0] - 20.0).abs() < 0.01 && (again[1] - 30.0).abs() < 0.01);
    }
}

#[test]
fn a_line_may_cross_a_box_without_a_point_in_it() {
    let place = Rect {
        x: 10.0,
        y: 10.0,
        w: 20.0,
        h: 10.0,
    };
    let seen = |ends| crosses(ends, &place, 0.0);
    assert!(seen([[0.0, 15.0], [50.0, 15.0]]));
    assert!(seen([[20.0, 0.0], [20.0, 50.0]]));
    assert!(seen([[12.0, 12.0], [13.0, 13.0]]));
    assert!(seen([[5.0, 18.0], [18.0, 5.0]]));
    assert!(!seen([[0.0, 12.0], [12.0, 0.0]]));
    assert!(!seen([[0.0, 5.0], [50.0, 5.0]]));
    assert!(!seen([[31.0, 0.0], [31.0, 50.0]]));
    assert!(crosses([[31.0, 0.0], [31.0, 50.0]], &place, 2.0));
    assert!(within([31.0, 15.0], &place, 2.0) && !within([31.0, 15.0], &place, 0.0));
}
