//! Which photo gets which field.

use super::*;

fn weighing(weight: f32, shot: Shot) -> Shot {
    Shot { weight, ..shot }
}

/// Of the cuts for so many photos those that cost the least.
fn best(shots: &[Shot]) -> Vec<Cut> {
    let costs: Vec<(Cut, f32)> = Cut::of(shots.len())
        .iter()
        .map(|&cut| (cut, arrange(shots, cut).1))
        .collect();
    let least = costs.iter().map(|c| c.1).fold(f32::INFINITY, f32::min);
    let best = costs.iter().filter(|c| c.1 < least + 0.001);
    best.map(|c| c.0).collect()
}

#[test]
fn two_portraits_share_the_sheet_equally() {
    for size in [(2700, 3600), (2400, 3600), (2025, 3600)] {
        for weight in [1.0, 0.0] {
            let shots = [weighing(weight, shot(size, &[])), shot(size, &[])];
            assert_eq!(best(&shots), [Cut::Halves], "{size:?}");
        }
    }
    let three = [shot(TALL, &[]), shot(TALL, &[]), shot(TALL, &[])];
    assert_eq!(best(&three), [Cut::ThreeTall]);
}

#[test]
fn a_landscape_photo_gets_the_wide_field_beside_a_portrait() {
    for (wide, tall) in [(WIDE, TALL), ((3600, 2025), (2025, 3600))] {
        let shots = [shot(tall, &[]), shot(wide, &[])];
        assert_eq!(best(&shots), [Cut::WideLeft, Cut::WideRight]);
        assert_eq!(arrange(&shots, Cut::WideLeft).0, [1, 0]);
        assert_eq!(arrange(&shots, Cut::WideRight).0, [1, 0]);
    }
}

#[test]
fn a_clearly_heavier_photo_gets_the_largest_field() {
    for count in 2..=4 {
        for &cut in Cut::of(count) {
            for heaviest in 0..count {
                let shots: Vec<Shot> = (0..count)
                    .map(|i| {
                        let weight = if i == heaviest { 0.8 } else { 0.5 };
                        weighing(weight, shot(if i == 1 { TALL } else { WIDE }, &[]))
                    })
                    .collect();
                let order = arrange(&shots, cut).0;
                let equal = matches!(cut, Cut::Halves | Cut::ThreeTall | Cut::Four);
                assert!(equal || order[0] == heaviest, "{cut:?} {order:?}");
                let mut all = order;
                all.sort_unstable();
                assert!(all.into_iter().eq(0..count), "{cut:?}");
            }
        }
    }
}

#[test]
fn nearly_equal_photos_are_placed_by_what_fits() {
    let photos = |tall: f32, wide: f32| {
        [
            weighing(tall, shot(TALL, &[])),
            weighing(wide, shot(WIDE, &[])),
        ]
    };
    for (tall, wide) in [(0.70, 0.71), (0.71, 0.70)] {
        let shots = photos(tall, wide);
        assert_eq!(best(&shots), [Cut::WideLeft, Cut::WideRight]);
        assert_eq!(arrange(&shots, Cut::WideLeft).0, [1, 0]);
    }
    assert_eq!(arrange(&photos(0.8, 0.5), Cut::WideLeft).0, [0, 1]);
}

#[test]
fn the_cost_grows_evenly_with_the_difference_of_the_weights() {
    let cost = |tall: f32| {
        let shots = [
            weighing(tall, shot(TALL, &[])),
            weighing(0.5, shot(WIDE, &[])),
        ];
        arrange(&shots, Cut::WideLeft).1
    };
    let equal = cost(0.5);
    // The landscape photo is in the main field, so only a heavier portrait costs.
    assert_eq!(cost(0.4), equal);
    let (one, two) = (cost(0.51) - equal, cost(0.52) - equal);
    assert!(one > 0.0 && one < 0.1, "{one}");
    assert!((two - 2.0 * one).abs() < 0.001, "{one} {two}");
}

#[test]
fn the_heaviest_photo_steps_back_where_a_face_would_be_cut() {
    // Higher than what the wide field shows; so the narrow one it is, even for
    // a selfie.
    let standing = shot(TALL, &[[0.15, 0.12, 0.7, 0.75]]);
    assert_eq!(frame(&standing, field(Cut::WideLeft, 0)).harmed, 1);
    assert_eq!(frame(&standing, field(Cut::WideLeft, 1)).harmed, 0);
    let shots = [standing, weighing(0.0, shot(WIDE, &[]))];
    assert_eq!(arrange(&shots, Cut::WideLeft).0, [1, 0]);
}

#[test]
fn a_selfie_does_not_get_a_narrow_field_if_a_wide_one_is_free() {
    // Whole in both fields.
    let selfies = [
        shot(WIDE, &[[0.35, 0.25, 0.3, 0.5]]),
        shot(TALL, &[[0.3, 0.3, 0.4, 0.38]]),
    ];
    for selfie in selfies {
        for at in [0, 1] {
            assert_eq!(faults(&selfie, field(Cut::WideLeft, at)), (0, 0));
        }
        let from_afar = [[0.5, 0.5, 0.04, 0.06]];
        for other in [shot(WIDE, &[]), shot(WIDE, &from_afar)] {
            let shots = [other.clone(), selfie.clone()];
            assert_eq!(arrange(&shots, Cut::WideLeft).0, [1, 0]);
            assert_eq!(arrange(&[selfie.clone(), other], Cut::WideRight).0, [0, 1]);
        }
    }
    // However light it is, and however badly the other one fits.
    let light = weighing(0.0, shot(TALL, &[[0.3, 0.3, 0.4, 0.38]]));
    for size in [WIDE, TALL, (3600, 1200), (1000, 400)] {
        let shots = [shot(size, &[]), light.clone()];
        assert_eq!(arrange(&shots, Cut::WideLeft).0, [1, 0], "{size:?}");
    }
    // Two of them, too wide for half a sheet, get the cut that keeps them.
    let pair = [[0.12, 0.3, 0.25, 0.4], [0.62, 0.3, 0.25, 0.4]];
    let shots = [shot(WIDE, &pair), shot(TALL, &[])];
    assert_eq!(arrange(&shots, Cut::WideLeft).0, [0, 1]);
}

#[test]
fn whole_faces_count_more_than_what_is_lost() {
    // Beside each other they need nearly the whole width.
    let group = [
        [0.08, 0.4, 0.1, 0.14],
        [0.45, 0.4, 0.1, 0.14],
        [0.82, 0.4, 0.1, 0.14],
    ];
    let shots = [shot(WIDE, &group), shot(TALL, &[]), shot(TALL, &[])];
    // As portraits side by side the other two would lose far less.
    assert!(!best(&shots).contains(&Cut::ThreeTall));
}

#[test]
fn a_face_goes_below_the_binding() {
    let high = shot(WIDE, &[[0.45, 0.01, 0.05, 0.08]]);
    let shots = [high, shot(WIDE, &[]), shot(WIDE, &[]), shot(WIDE, &[])];
    let order = arrange(&shots, Cut::Four).0;
    assert!(order[2] == 0 || order[3] == 0, "{order:?}");
}

#[test]
fn the_costs_are_in_their_order() {
    let cost = |shot: Shot| arrange(&[shot], Cut::One).1;
    let plain = cost(shot(WIDE, &[]));
    let at_the_top = cost(shot(WIDE, &[[0.45, 0.01, 0.05, 0.08]])) - plain;
    // 140 dpi where 150 are wanted.
    let coarse = cost(shot((1637, 1228), &[])) - plain;
    let lost = cost(shot(TALL, &[])) - plain;
    // The first lacks the hair, the second a little of it.
    let tight = |y: f32, h: f32| {
        let photo = shot(WIDE, &[[0.3, y, 0.4, h]]);
        assert_eq!(faults(&photo, field(Cut::One, 0)), (0, 1));
        cost(photo) - plain
    };
    let (tight, less_tight) = (tight(0.15, 0.74), tight(0.25, 0.5));
    let harmed = cost(shot(WIDE, &[[0.3, 0.15, 0.4, 0.8]])) - plain;
    assert!(tight > 2.0 * less_tight && less_tight > 0.0, "{less_tight}");
    assert!(harmed > 5.0 * tight, "{tight}");
    assert!(at_the_top > 0.0);
    assert!(coarse > at_the_top && lost > at_the_top, "{coarse} {lost}");
    assert!(harmed > 5.0 * coarse && harmed > 5.0 * lost, "{harmed}");
}

#[test]
fn one_face_cut_costs_more_than_all_else_together() {
    // Selfies in narrow fields, coarse, far from the shape of the field, their
    // hair missing at the binding.
    let bad = shot((90, 30), &[[0.4, 0.0, 0.18, 1.0]]);
    let shots = vec![bad; 3];
    assert_eq!(faults(&shots[0], field(Cut::ThreeTall, 0)).0, 0);
    let worst = arrange(&shots, Cut::ThreeTall).1;
    let cut = shot(WIDE, &[[0.3, 0.15, 0.4, 0.8]]);
    let one = arrange(&[cut], Cut::One).1;
    let plain = arrange(&[shot(WIDE, &[])], Cut::One).1;
    assert!(worst > 3.0 && one - plain > worst, "{one} {worst}");
}

#[test]
fn a_coarse_photo_goes_into_a_small_field() {
    let shots = [
        shot((1000, 750), &[]),
        shot(WIDE, &[]),
        shot(WIDE, &[]),
        shot(WIDE, &[]),
    ];
    assert_ne!(arrange(&shots, Cut::ThreeRight).0[0], 0);
}

#[test]
fn photos_that_are_all_the_same_stay_in_their_order() {
    for count in 1..=4 {
        let shots = vec![shot(WIDE, &[]); count];
        for &cut in Cut::of(count) {
            assert!(arrange(&shots, cut).0.into_iter().eq(0..count), "{cut:?}");
        }
    }
}

#[test]
fn a_wrong_number_of_photos_or_weight_is_no_trouble() {
    assert_eq!(arrange(&[], Cut::Four), (vec![], 0.0));
    let shots = vec![shot(WIDE, &[]); 6];
    assert_eq!(arrange(&shots[..2], Cut::TwoLeft).0.len(), 2);
    assert_eq!(arrange(&shots, Cut::Four).0.len(), 4);
    let shots = [weighing(f32::NAN, shot(WIDE, &[])), shot(WIDE, &[])];
    let (order, cost) = arrange(&shots, Cut::WideLeft);
    assert_eq!(order, [1, 0]);
    assert!(cost.is_finite());
    // What lies outside counts as the end it is beyond, NaN as 0.
    let cost = |a: f32, b: f32| {
        let shots = [weighing(a, shot(TALL, &[])), weighing(b, shot(WIDE, &[]))];
        arrange(&shots, Cut::WideLeft)
    };
    assert_eq!(cost(7.0, f32::INFINITY), cost(1.0, 1.0));
    assert_eq!(cost(0.0, -3.0), cost(0.0, 0.0));
    assert_eq!(cost(f32::NAN, 0.6), cost(0.0, 0.6));
}

#[test]
fn photos_are_arranged_on_a_page_of_any_height() {
    use crate::calendar::fields::fields_in;

    let shots = [
        weighing(0.4, shot(TALL, &[])),
        weighing(0.9, shot(WIDE, &[[0.4, 0.3, 0.1, 0.2]])),
        weighing(0.5, shot(WIDE, &[])),
        weighing(0.6, shot(TALL, &[[0.2, 0.1, 0.3, 0.3]])),
    ];
    for count in 1..=4 {
        for cut in Cut::of(count) {
            let of_sheet = arrange_in(&shots[..count], &fields_in(*cut, 168.0, 1.2));
            assert_eq!(of_sheet, arrange(&shots[..count], *cut), "{cut:?}");
            let (mut order, cost) = arrange_in(&shots[..count], &fields_in(*cut, 186.0, 1.6));
            order.sort_unstable();
            assert!(order.into_iter().eq(0..count), "{cut:?}");
            assert!(cost.is_finite(), "{cut:?}");
        }
    }
    // A portrait loses less, the higher the page is.
    let tall = [shot(TALL, &[]), shot(TALL, &[])];
    let halves = |height| arrange_in(&tall, &fields_in(Cut::Halves, height, 1.6)).1;
    assert!(halves(186.0) < halves(168.0));
    // No more fields than a sheet has.
    let fields = [fields_in(Cut::Four, 186.0, 1.6), fields(Cut::Four)].concat();
    let many: Vec<Shot> = shots.iter().chain(&shots).cloned().collect();
    assert_eq!(arrange_in(&many, &fields).0.len(), 4);
    assert_eq!(arrange_in(&shots, &[]), (vec![], 0.0));
}
