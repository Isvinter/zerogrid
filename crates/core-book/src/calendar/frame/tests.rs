use super::*;
use crate::calendar::cover_field;
use crate::picture::{cut, encode};

/// The size of a phone's photos.
const WIDE: (u32, u32) = (3600, 2700);
const TALL: (u32, u32) = (2700, 3600);

fn shot(size: (u32, u32), faces: &[[f32; 4]]) -> Shot {
    Shot {
        id: Uuid::nil(),
        width: size.0,
        height: size.1,
        middle: 0.5,
        faces: faces.to_vec(),
        weight: 1.0,
    }
}

fn weighing(weight: f32, shot: Shot) -> Shot {
    Shot { weight, ..shot }
}

fn field(cut: Cut, at: usize) -> Rect {
    fields(cut)[at]
}

/// Left, top, right and bottom of what is shown, from 0 to 1 of the photo.
fn part(shot: &Shot, field: Rect) -> [f32; 4] {
    let crop = frame(shot, field).crop;
    let [x, y, w, h] = window(shot.width, shot.height, field.w, field.h, crop);
    let (width, height) = (shot.width as f32, shot.height as f32);
    [
        x as f32 / width,
        y as f32 / height,
        (x + w) as f32 / width,
        (y + h) as f32 / height,
    ]
}

/// Whether a face is shown with its air, but for `slack`.
fn is_whole([x, y, w, h]: [f32; 4], part: [f32; 4], slack: f32) -> bool {
    let within = |at: f32| at.clamp(0.0, 1.0);
    within(x - 0.25 * w) >= part[0] - slack
        && within(y - 0.45 * h) >= part[1] - slack
        && within(x + 1.25 * w) <= part[2] + slack
        && within(y + 1.20 * h) <= part[3] + slack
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
fn a_photo_without_faces_is_shown_around_its_middle() {
    let wide = Shot {
        middle: 0.4,
        ..shot(WIDE, &[])
    };
    let framed = frame(&wide, field(Cut::One, 0));
    assert!((framed.crop.x - 0.5).abs() < 0.001);
    assert!((framed.crop.y - 0.4).abs() < 0.001);
    // 4 : 3 into 297 x 168.
    assert!((framed.lost - 0.246).abs() < 0.001, "{}", framed.lost);
    assert_eq!(framed.harmed, 0);
    assert!((framed.dpi - 307.9).abs() < 0.1, "{}", framed.dpi);
    // No further than to the edge.
    let high = Shot {
        middle: 0.0,
        ..wide
    };
    assert_eq!(part(&high, field(Cut::One, 0))[1], 0.0);
}

#[test]
fn the_cut_shows_what_was_judged() {
    // White where the face and its air are.
    let face = [0.70, 0.10, 0.10, 0.20];
    let photo = shot((300, 200), &[face]);
    let image = image::RgbImage::from_fn(300, 200, |x, y| {
        let inside = (203..247).contains(&x) && (2..68).contains(&y);
        image::Rgb([if inside { 255 } else { 0 }; 3])
    });
    let dir = tempfile::tempdir().unwrap();
    let copy = dir.path().join("copy.jpg");
    std::fs::write(&copy, encode(&image, 95).unwrap()).unwrap();
    let field = field(Cut::ThreeTall, 1);
    let framed = frame(&photo, field);
    assert_eq!(framed.harmed, 0);
    let jpeg = cut(&copy, field.w, field.h, framed.crop, 300.0).unwrap();
    let shown = image::load_from_memory(&jpeg).unwrap().into_luma8();
    let white = shown.pixels().filter(|p| p.0[0] > 127).count();
    assert!(white.abs_diff(44 * 66) < 70, "{white}");
    let kept = f64::from(shown.width() * shown.height()) / 60_000.0;
    assert!((f64::from(framed.lost) - (1.0 - kept)).abs() < 0.0001);
}

#[test]
fn a_face_at_the_upper_edge_stays_whole() {
    let face = [0.45, 0.0, 0.10, 0.15];
    let photo = shot(TALL, &[face]);
    let framed = frame(&photo, field(Cut::One, 0));
    assert_eq!(framed.harmed, 0);
    assert_eq!(part(&photo, field(Cut::One, 0))[1], 0.0);
    // One that begins above the photo has all there is of it.
    let photo = shot(TALL, &[[0.45, -0.05, 0.10, 0.15]]);
    assert_eq!(frame(&photo, field(Cut::One, 0)).harmed, 0);
}

#[test]
fn a_face_is_in_the_middle_and_a_little_above() {
    let photo = shot(TALL, &[[0.4, 0.5, 0.2, 0.15]]);
    let [_, top, _, bottom] = part(&photo, field(Cut::One, 0));
    let middle = (0.5 - 0.45 * 0.15 + 0.5 + 1.2 * 0.15) / 2.0;
    let share = (middle - top) / (bottom - top);
    assert!((share - 0.45).abs() < 0.01, "{share}");
}

#[test]
fn of_two_faces_far_apart_the_larger_one_counts() {
    let (small, large) = ([0.02, 0.3, 0.10, 0.15], [0.80, 0.3, 0.15, 0.22]);
    for faces in [[small, large], [large, small]] {
        let photo = shot(WIDE, &faces);
        let narrow = field(Cut::ThreeTall, 0);
        assert_eq!(frame(&photo, narrow).harmed, 1);
        assert!(is_whole(large, part(&photo, narrow), 0.001));
        assert_eq!(frame(&photo, field(Cut::One, 0)).harmed, 0);
    }
}

#[test]
fn a_face_too_large_for_the_field_is_shown_as_far_as_it_goes() {
    // 80 % of the height, where the field shows 75 %; and a stranger.
    let photo = shot(WIDE, &[[0.05, 0.9, 0.04, 0.06], [0.3, 0.15, 0.4, 0.8]]);
    let framed = frame(&photo, field(Cut::One, 0));
    assert!(framed.harmed >= 1);
    let [_, top, _, bottom] = part(&photo, field(Cut::One, 0));
    assert!(top >= 0.149 && bottom <= 0.951, "{top} {bottom}");
    // Without its air it would fit: then nothing of the face itself is cut, and
    // the little that is left goes to the hair. Far from the binding.
    let photo = shot(WIDE, &[[0.3, 0.2, 0.4, 0.7]]);
    let below = field(Cut::Four, 2);
    assert_eq!(frame(&photo, below).harmed, 1);
    let [_, top, _, bottom] = part(&photo, below);
    assert!(bottom >= 0.899, "{bottom}");
    assert!((0.146..0.17).contains(&top), "{top}");
}

#[test]
fn half_a_pixel_of_air_is_no_harm() {
    // With its air as high as the field, from the middle of a pixel on.
    let high = 100.0 / 1.65;
    let face = [0.4, (30.5 + 0.45 * high) / 200.0, 0.1, high / 200.0];
    let square = Rect {
        x: 0.0,
        y: 0.0,
        w: 50.0,
        h: 50.0,
    };
    assert_eq!(frame(&shot((100, 200), &[face]), square).harmed, 0);
}

#[test]
fn the_edge_with_the_binding_is_kept_free_where_there_is_room() {
    // Together the two are nearly as high as what is shown.
    let photo = shot(WIDE, &[[0.4, 0.17, 0.04, 0.05], [0.4, 0.70, 0.06, 0.08]]);
    let top_mm = |field: Rect| {
        let [_, top, _, bottom] = part(&photo, field);
        field.y + (0.17 - top) / (bottom - top) * field.h
    };
    let first = field(Cut::One, 0);
    assert_eq!(frame(&photo, first).harmed, 0);
    assert!(top_mm(first) >= 9.9, "{}", top_mm(first));
}

#[test]
fn what_is_no_box_is_passed_over() {
    let none = shot(WIDE, &[]);
    for face in [
        [f32::NAN, 0.1, 0.2, 0.2],
        [0.1, 0.1, 0.2, f32::NAN],
        [0.1, f32::INFINITY, 0.2, 0.2],
        [0.1, 0.1, f32::INFINITY, 0.2],
        [0.1, 0.1, 0.0, 0.2],
        [0.1, 0.1, 0.2, -0.2],
        [1.2, 0.1, 0.2, 0.2],
        [0.1, -0.5, 0.2, 0.2],
    ] {
        let photo = shot(WIDE, &[face]);
        for cut in [Cut::One, Cut::ThreeTall] {
            assert_eq!(frame(&photo, field(cut, 0)), frame(&none, field(cut, 0)));
        }
    }
    let photo = Shot {
        middle: f32::NAN,
        ..none
    };
    assert_eq!(frame(&photo, field(Cut::One, 0)).crop, Crop::default());
}

#[test]
fn the_smallest_photo_can_be_framed() {
    for size in [(1, 1), (1, 4000), (4000, 1), (0, 0), (0, 5)] {
        for faces in [&[][..], &[[0.2, 0.2, 0.5, 0.5]]] {
            let photo = shot(size, faces);
            for field in [field(Cut::One, 0), cover_field(true)] {
                let framed = frame(&photo, field);
                assert!((0.0..=1.0).contains(&framed.crop.x), "{size:?}");
                assert!((0.0..=1.0).contains(&framed.crop.y), "{size:?}");
                assert!((0.0..=1.0).contains(&framed.lost), "{size:?}");
                assert!(framed.dpi.is_finite(), "{size:?}");
            }
            assert!(arrange(&[photo], Cut::One).1.is_finite());
        }
    }
}

/// Numbers from 0 to 1, always the same.
fn numbers() -> impl FnMut() -> f32 {
    let mut state = 1_u32;
    move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / 16_777_216.0
    }
}

/// Against all windows there are, on small photos.
#[test]
fn no_face_is_cut_that_could_be_whole() {
    let mut number = numbers();
    let places: Vec<Rect> = [Cut::One, Cut::WideLeft, Cut::ThreeTall, Cut::ThreeRight]
        .into_iter()
        .flat_map(fields)
        .chain([cover_field(true), cover_field(false)])
        .collect();
    let (mut whole, mut cut) = (0, 0);
    for round in 0..4000 {
        let size = (
            20 + (number() * 100.0) as u32,
            20 + (number() * 100.0) as u32,
        );
        let faces: Vec<[f32; 4]> = (0..=round % 4)
            .map(|_| {
                let side = 0.02 + number() * 0.4;
                [number() - 0.05, number() - 0.05, side, side * 1.2]
            })
            .collect();
        let photo = shot(size, &faces);
        let field = places[round % places.len()];
        let framed = frame(&photo, field);
        let [_, _, w, h] = window(size.0, size.1, field.w, field.h, Crop::default());
        let (width, height) = (size.0 as f32, size.1 as f32);
        // One of the two does not move.
        let windows: Vec<[f32; 4]> = (0..=size.0 - w)
            .flat_map(|x| (0..=size.1 - h).map(move |y| (x, y)))
            .map(|(x, y)| {
                let (right, bottom) = ((x + w) as f32, (y + h) as f32);
                [
                    x as f32 / width,
                    y as f32 / height,
                    right / width,
                    bottom / height,
                ]
            })
            .collect();
        let all = |part: &[f32; 4]| faces.iter().all(|&face| is_whole(face, *part, 0.0));
        if windows.iter().any(all) {
            assert_eq!(framed.harmed, 0, "{photo:?} {field:?}");
        }
        let part = part(&photo, field);
        // A pixel more or less is no harm.
        let slack = 1.0 / width.min(height);
        let seen = |[at, side]: [f32; 2]| (at + side).min(1.0) - at.max(0.0);
        let area = |&[x, y, w, h]: &[f32; 4]| seen([x, w]).max(0.0) * seen([y, h]).max(0.0);
        // Those beside the photo do not count.
        let on_photo = || faces.iter().copied().filter(|face| area(face) > 0.0);
        let largest = on_photo().max_by(|a, b| area(a).total_cmp(&area(b)));
        if let Some(largest) = largest
            && windows.iter().any(|&window| is_whole(largest, window, 0.0))
        {
            assert!(is_whole(largest, part, slack), "{photo:?} {field:?}");
        }
        let harmed = |slack| {
            let cut = on_photo().filter(|&face| !is_whole(face, part, slack));
            cut.count()
        };
        assert!(harmed(slack) <= framed.harmed, "{photo:?} {field:?}");
        assert!(framed.harmed <= harmed(0.0), "{photo:?} {field:?}");
        whole += usize::from(framed.harmed == 0);
        cut += usize::from(framed.harmed > 0);
    }
    assert!(whole > 500 && cut > 500, "{whole} {cut}");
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
    // From the hair to the chest it needs the height of the narrow field.
    let standing = shot(TALL, &[[0.25, 0.25, 0.5, 0.5]]);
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
            assert_eq!(frame(&selfie, field(Cut::WideLeft, at)).harmed, 0);
        }
        let from_afar = [[0.5, 0.5, 0.04, 0.06]];
        for other in [shot(WIDE, &[]), shot(WIDE, &from_afar)] {
            let shots = [other.clone(), selfie.clone()];
            assert_eq!(arrange(&shots, Cut::WideLeft).0, [1, 0]);
            assert_eq!(arrange(&[selfie.clone(), other], Cut::WideRight).0, [0, 1]);
        }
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
    let harmed = cost(shot(WIDE, &[[0.3, 0.15, 0.4, 0.8]])) - plain;
    assert!(at_the_top > 0.0);
    assert!(coarse > at_the_top && lost > at_the_top, "{coarse} {lost}");
    assert!(harmed > 5.0 * coarse && harmed > 5.0 * lost, "{harmed}");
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
