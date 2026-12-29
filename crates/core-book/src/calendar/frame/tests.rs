use super::*;
use crate::calendar::cover_field;
use crate::picture::{cut, encode};

mod arrange;
mod strangers;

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

/// Whether all there is of a face on the photo is shown, but for `slack`.
fn is_whole([x, y, w, h]: [f32; 4], part: [f32; 4], slack: f32) -> bool {
    let within = |at: f32| at.clamp(0.0, 1.0);
    within(x) >= part[0] - slack
        && within(y) >= part[1] - slack
        && within(x + w) <= part[2] + slack
        && within(y + h) <= part[3] + slack
}

/// The same for a face with its air.
fn has_air([x, y, w, h]: [f32; 4], part: [f32; 4], slack: f32) -> bool {
    let airy = [x - 0.25 * w, y - 0.45 * h, 1.5 * w, 1.65 * h];
    is_whole(airy, part, slack)
}

/// How many faces but those of strangers are not whole, and how many are short
/// of air.
fn faults(shot: &Shot, field: Rect) -> (usize, usize) {
    let framed = frame(shot, field);
    (framed.harmed, framed.tight)
}

fn strangers_cut(shot: &Shot, field: Rect) -> usize {
    frame(shot, field).strangers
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
    assert_eq!((framed.harmed, framed.tight), (0, 0));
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
    assert_eq!((framed.harmed, framed.tight), (0, 0));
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
    assert_eq!((framed.harmed, framed.tight), (0, 0));
    assert_eq!(part(&photo, field(Cut::One, 0))[1], 0.0);
    // One that begins above the photo has all there is of it.
    let photo = shot(TALL, &[[0.45, -0.05, 0.10, 0.15]]);
    assert_eq!(faults(&photo, field(Cut::One, 0)), (0, 0));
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
        assert_eq!(faults(&photo, narrow), (1, 0));
        assert!(has_air(large, part(&photo, narrow), 0.001));
        assert_eq!(faults(&photo, field(Cut::One, 0)), (0, 0));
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
    assert_eq!(faults(&photo, below), (0, 1));
    let [_, top, _, bottom] = part(&photo, below);
    assert!(bottom >= 0.899, "{bottom}");
    assert!((0.146..0.17).contains(&top), "{top}");
}

#[test]
fn two_faces_that_fit_only_with_less_air_are_both_whole() {
    for (size, cut, faces) in [
        (
            TALL,
            Cut::One,
            [[0.35, 0.30, 0.18, 0.15], [0.5, 0.56, 0.16, 0.13]],
        ),
        (
            WIDE,
            Cut::ThreeTall,
            [[0.30, 0.3, 0.13, 0.21], [0.605, 0.3, 0.12, 0.19]],
        ),
        (
            WIDE,
            Cut::Halves,
            [[0.15, 0.3, 0.14, 0.22], [0.67, 0.3, 0.12, 0.19]],
        ),
    ] {
        let photo = shot(size, &faces);
        let place = field(cut, 0);
        assert_eq!(faults(&photo, place), (0, 2), "{cut:?}");
        let part = part(&photo, place);
        assert!(faces.iter().all(|&face| is_whole(face, part, 0.001)));
        // They share what there is.
        let missing = |axis: usize, less: f32, more: f32| {
            let [first, second] = faces;
            let end = second[axis] + second[axis + 2] * (1.0 + more);
            (
                part[axis] - (first[axis] - less * first[axis + 2]),
                end - part[axis + 2],
            )
        };
        let (before, behind) = match cut {
            Cut::One => missing(1, 0.45, 0.20),
            _ => missing(0, 0.25, 0.25),
        };
        let all = part[2] - part[0] + part[3] - part[1] - 1.0;
        assert!((before - behind).abs() < 0.02 * all, "{before} {behind}");
    }
}

#[test]
fn the_larger_face_has_its_air_first() {
    // Room for both, and for the air of one of them.
    let (large, other) = ([0.2, 0.3, 0.14, 0.22], [0.56, 0.3, 0.12, 0.19]);
    for faces in [[large, other], [other, large]] {
        let photo = shot(WIDE, &faces);
        let narrow = field(Cut::WideLeft, 1);
        assert_eq!(faults(&photo, narrow), (0, 1));
        assert!(has_air(large, part(&photo, narrow), 0.001));
    }
}

#[test]
fn a_tiny_stranger_takes_no_air_from_the_main_face() {
    // Both fit, but then hair or cheek would touch the edge.
    let main = [0.40, 0.3, 0.24, 0.4];
    let narrow = field(Cut::ThreeTall, 0);
    for stranger in [[0.23, 0.6, 0.03, 0.05], [0.78, 0.6, 0.03, 0.05]] {
        let photo = shot(WIDE, &[stranger, main]);
        assert_eq!(faults(&photo, narrow), (0, 0));
        assert_eq!(strangers_cut(&photo, narrow), 1);
        assert!(has_air(main, part(&photo, narrow), 0.001));
    }
    // Where there is room for both, nobody is cut.
    let photo = shot(WIDE, &[[0.70, 0.6, 0.02, 0.03], main]);
    assert_eq!(faults(&photo, narrow).0, 0);
    assert_eq!(strangers_cut(&photo, narrow), 0);
    // Another person, not much smaller, is no stranger.
    let photo = shot(WIDE, &[[0.70, 0.3, 0.10, 0.17], main]);
    assert_eq!(faults(&photo, narrow), (0, 2));
}

#[test]
fn who_is_short_of_air_loses_none_to_a_smaller_face() {
    let narrow = field(Cut::ThreeTall, 0);
    let unmoved = |faces: &[[f32; 4]], smaller: [f32; 4]| {
        let before = part(&shot(WIDE, faces), narrow);
        let after = shot(WIDE, &[faces, &[smaller]].concat());
        assert_eq!(part(&after, narrow), before);
        assert_eq!(faults(&after, narrow), (0, 1));
        assert_eq!(strangers_cut(&after, narrow), 1);
    };
    // The main face, with a stranger on either side who would just fit.
    let close = [0.38, 0.3, 0.34, 0.5];
    unmoved(&[close], [0.30, 0.6, 0.03, 0.05]);
    unmoved(&[close], [0.78, 0.6, 0.03, 0.05]);
    // A stranger on the left, with one yet smaller on the right.
    let main = [0.40, 0.3, 0.12, 0.3];
    let stranger = [0.12, 0.3, 0.08, 0.11];
    unmoved(&[main, stranger], [0.54, 0.3, 0.015, 0.02]);
}

#[test]
fn half_a_pixel_of_air_is_not_missed() {
    // With its air as high as the field, from the middle of a pixel on.
    let high = 100.0 / 1.65;
    let face = [0.4, (30.5 + 0.45 * high) / 200.0, 0.1, high / 200.0];
    let square = Rect {
        x: 0.0,
        y: 0.0,
        w: 50.0,
        h: 50.0,
    };
    assert_eq!(faults(&shot((100, 200), &[face]), square), (0, 0));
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
    assert_eq!(faults(&photo, first), (0, 0));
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
    let (mut together, mut tight, mut broken) = (0, 0, 0);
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
        let part = part(&photo, field);
        // A pixel more or less is no harm.
        let slack = 1.0 / width.min(height);
        let seen = |[at, side]: [f32; 2]| (at + side).min(1.0) - at.max(0.0);
        let area = |&[x, y, w, h]: &[f32; 4]| seen([x, w]).max(0.0) * seen([y, h]).max(0.0);
        // Those beside the photo do not count.
        let on_photo = || faces.iter().copied().filter(|face| area(face) > 0.0);
        let mut persons: Vec<[f32; 4]> = on_photo().collect();
        persons.sort_by(|a, b| area(b).total_cmp(&area(a)));
        let high = |face: &[f32; 4]| seen([face[1], face[3]]);
        let highest = persons.first().map_or(0.0, high);
        // Left out near the limit, where rounding decides.
        let unsure = |face: &[f32; 4]| (high(face) / highest - 0.4).abs() < 0.001;
        if persons.iter().any(unsure) {
            continue;
        }
        persons.retain(|face| high(face) > 0.4 * highest);

        let all_whole = |part: [f32; 4]| persons.iter().all(|&face| is_whole(face, part, 0.0));
        let all_airy = |part: [f32; 4]| persons.iter().all(|&face| has_air(face, part, 0.0));
        let possible = |wanted: &dyn Fn([f32; 4]) -> bool| windows.iter().any(|&w| wanted(w));
        if possible(&all_whole) {
            together += 1;
            assert!(
                persons.iter().all(|&face| is_whole(face, part, slack)),
                "{photo:?} {field:?}"
            );
        }
        if possible(&all_airy) {
            assert!(
                persons.iter().all(|&face| has_air(face, part, slack)),
                "{photo:?} {field:?}"
            );
        }
        if let Some(&largest) = persons.first() {
            if possible(&|part| is_whole(largest, part, 0.0)) {
                assert!(is_whole(largest, part, slack), "{photo:?} {field:?}");
            }
            if possible(&|part| all_whole(part) && has_air(largest, part, 0.0)) {
                assert!(has_air(largest, part, slack), "{photo:?} {field:?}");
            }
        }
        let harmed = |slack| {
            let cut = on_photo().filter(|&face| !is_whole(face, part, slack));
            cut.count()
        };
        let persons_harmed = |slack| {
            let cut = persons.iter().filter(|&&face| !is_whole(face, part, slack));
            cut.count()
        };
        let of_persons = persons_harmed(slack)..=persons_harmed(0.0);
        assert!(of_persons.contains(&framed.harmed), "{photo:?}");
        let short = |slack| {
            let short = on_photo().filter(|&face| !has_air(face, part, slack));
            short.count()
        };
        let cut = framed.harmed + framed.strangers;
        let faulty = cut + framed.tight;
        assert!((harmed(slack)..=harmed(0.0)).contains(&cut), "{photo:?}");
        assert!((short(slack)..=short(0.0)).contains(&faulty), "{photo:?}");
        tight += usize::from(cut == 0 && faulty > 0);
        broken += usize::from(cut > 0);
    }
    assert!(
        together > 2000 && tight > 300 && broken > 300,
        "{together} {tight} {broken}"
    );
}
