use uuid::Uuid;

use super::*;
use crate::calendar::{Cut, cover_field, fields, frame};
use crate::picture::window;

const BLEED: f32 = 3.0;

fn shot((width, height): (u32, u32), faces: &[[f32; 4]]) -> Shot {
    Shot {
        id: Uuid::nil(),
        width,
        height,
        middle: 0.5,
        faces: faces.to_vec(),
        weight: 1.0,
    }
}

/// The part of the photo inside the sheet, in pixels.
fn inside(shown: &Shown, field: Rect) -> [f32; 4] {
    let [x, y, w, h] = shown.part.map(|v| v as f32);
    let (across, down) = (w / shown.place.w, h / shown.place.h);
    [
        x + (field.x - shown.place.x) * across,
        y + (field.y - shown.place.y) * down,
        field.w * across,
        field.h * down,
    ]
}

/// How far each face is from the four edges of the field, in mm.
fn distances(shot: &Shot, field: Rect, [x, y, w, h]: [f32; 4]) -> Vec<[f32; 4]> {
    let (width, height) = (shot.width as f32, shot.height as f32);
    let (across, down) = (w / field.w, h / field.h);
    let on = |at: f32, side: f32| at.clamp(0.0, 1.0) * side;
    let faces = shot.faces.iter();
    faces
        .map(|&[left, top, wide, high]| {
            [
                (on(left, width) - x) / across,
                (on(top, height) - y) / down,
                (x + w - on(left + wide, width)) / across,
                (y + h - on(top + high, height)) / down,
            ]
        })
        .collect()
}

/// Whether the whole faces are as far from the edges as before, or 3 mm. A
/// pixel and a half may be lost by rounding.
fn keep_away(shot: &Shot, field: Rect, before: [f32; 4], after: [f32; 4]) -> bool {
    let slack = 1.5 * field.w / after[2];
    let whole = whole(shot, before, 0.51);
    let both = distances(shot, field, before)
        .into_iter()
        .zip(distances(shot, field, after));
    let mut both = both.zip(whole).filter(|(_, whole)| *whole);
    both.all(|((before, after), _)| {
        let mut sides = before.iter().zip(after);
        sides.all(|(before, after)| after >= before.min(3.0) - slack)
    })
}

/// The faces, by their bare boxes on the photo, that are whole in a part.
fn whole(shot: &Shot, [x, y, w, h]: [f32; 4], slack: f32) -> Vec<bool> {
    let (width, height) = (shot.width as f32, shot.height as f32);
    let faces = shot.faces.iter();
    faces
        .map(|&[left, top, wide, high]| {
            let within = |from: f32, to: f32, side: f32, start: f32, part: f32| {
                let on = |at: f32| at.clamp(0.0, 1.0) * side;
                on(from) < on(to) && on(from) >= start - slack && on(to) <= start + part + slack
            };
            within(left, left + wide, width, x, w) && within(top, top + high, height, y, h)
        })
        .collect()
}

fn framed(shot: &Shot, field: Rect) -> [f32; 4] {
    let crop = frame(shot, field).crop;
    window(shot.width, shot.height, field.w, field.h, crop).map(|v| v as f32)
}

/// Every field of every cut, and those of the cover.
fn all_fields() -> Vec<Rect> {
    let cuts = (1..=4).flat_map(Cut::of).flat_map(|cut| fields(*cut));
    cuts.chain([cover_field(true), cover_field(false)])
        .collect()
}

#[test]
fn without_bleed_it_is_what_the_field_shows() {
    let shot = shot((3600, 2700), &[[0.2, 0.3, 0.1, 0.2]]);
    for field in all_fields() {
        let shown = shown(&shot, None, field, 0.0);
        assert_eq!(shown.place, field);
        assert_eq!(shown.part.map(|v| v as f32), framed(&shot, field));
    }
}

#[test]
fn only_what_is_at_the_edge_goes_on() {
    let shot = shot((3600, 2700), &[]);
    let place = |field| {
        let Rect { x, y, w, h } = shown(&shot, None, field, BLEED).place;
        [x, y, x + w, y + h]
    };
    let near = |found: [f32; 4], expected: [f32; 4]| {
        let mut both = found.iter().zip(expected);
        assert!(
            both.all(|(a, b)| (a - b).abs() < 1e-3),
            "{found:?} {expected:?}"
        );
    };
    near(place(fields(Cut::One)[0]), [-3.0, -3.0, 300.0, 168.0]);
    let tall = fields(Cut::ThreeTall);
    near(place(tall[1]), [99.4, -3.0, 197.6, 168.0]);
    let four = fields(Cut::Four);
    near(place(four[3]), [149.1, 84.6, 300.0, 168.0]);
    near(place(cover_field(false)), [-3.0, -3.0, 205.0, 213.0]);
}

#[test]
fn the_picture_is_enlarged_no_more_than_the_bleed_needs() {
    let random = |state: &mut u64| {
        *state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(11);
        (*state >> 40) as f32 / (1 << 24) as f32
    };
    let (mut state, mut beyond, mut all) = (3, 0, 0);
    for size in [
        (3600, 2700),
        (2700, 3600),
        (3600, 2025),
        (3000, 3000),
        (400, 300),
    ] {
        for field in all_fields() {
            for round in 0..60 {
                let faces: Vec<[f32; 4]> = (0..round % 5)
                    .map(|_| {
                        let side = 0.04 + 0.3 * random(&mut state);
                        let (x, y) = (random(&mut state), random(&mut state));
                        // Also some that end at the edge of the photo.
                        [1.1 * x - 0.1, 1.1 * y - 0.1, side, 1.2 * side]
                    })
                    .collect();
                let shot = shot(size, &faces);
                let field_shows = framed(&shot, field);
                let shown = shown(&shot, None, field, BLEED);
                let inside = inside(&shown, field);
                // Not distorted, and enlarged by at most 3 of 55 mm.
                let larger = field_shows[2] / inside[2];
                assert!((0.99..1.065).contains(&larger), "{larger} {field:?}");
                let scales = [0, 1].map(|i| shown.part[2 + i] as f32);
                let scales = [scales[0] / shown.place.w, scales[1] / shown.place.h];
                assert!((scales[0] / scales[1] - 1.0).abs() < 0.02);
                let before = whole(&shot, field_shows, 0.51);
                assert!(
                    keep_away(&shot, field, field_shows, inside),
                    "{shot:?} {field:?}"
                );
                // What is beyond the photo is in the bleed only.
                let [left, top, wide, high] = inside;
                assert!(left > -1.0 && left + wide < size.0 as f32 + 1.0);
                assert!(top > -1.0 && top + high < size.1 as f32 + 1.0);
                let [x, y, w, h] = shown.part;
                let within =
                    x >= 0 && y >= 0 && x + w <= i64::from(size.0) && y + h <= i64::from(size.1);
                all += 1;
                if !within {
                    beyond += 1;
                    // Only for a face, and no further than the bleed.
                    assert!(before.contains(&true));
                    let most = |side: f32| (side * 3.5).ceil() as i64 + 1;
                    let (across, down) = (most(scales[0]), most(scales[1]));
                    assert!(x >= -across && y >= -down);
                    assert!(x + w <= i64::from(size.0) + across);
                    assert!(y + h <= i64::from(size.1) + down);
                }
            }
        }
    }
    // Many of these faces are at an edge.
    assert!(beyond > 0 && beyond < all / 2, "{beyond} of {all}");
}

#[test]
fn a_face_does_not_move_towards_the_cut() {
    // The whole height or width of these photos is in the field.
    let (all, cover) = (fields(Cut::One)[0], cover_field(false));
    let (wide, narrow) = ((3600, 2036), (3600, 3688));
    let (mut mirrored, mut enlarged) = (0, 0);
    for (size, field, sides) in [(wide, all, [0, 1, 2]), (narrow, cover, [0, 1, 3])] {
        for side in sides {
            for tenths in 0..=100 {
                let away = tenths as f32 / 10.0;
                // A tenth of the field high and wide, in the middle but for one
                // side.
                let (w, h) = (0.1, 0.1);
                let (x, y) = (away / field.w, away / field.h);
                let [x, y] = match side {
                    0 => [x, 0.45],
                    1 => [0.45, y],
                    2 => [0.9 - x, 0.45],
                    _ => [0.45, 0.9 - y],
                };
                let shot = shot(size, &[[x, y, w, h]]);
                let before = framed(&shot, field);
                let shown = shown(&shot, None, field, BLEED);
                let after = inside(&shown, field);
                let of = |part| distances(&shot, field, part)[0][side];
                assert!((of(before) - away).abs() < 0.2, "{side} {away}");
                assert!(
                    of(after) >= away.min(3.0) - 0.13,
                    "{side} {away} {}",
                    of(after)
                );
                let beyond = shown.part[0] < 0 || shown.part[1] < 0;
                match beyond {
                    true => mirrored += 1,
                    false => enlarged += 1,
                }
                // Only as long as it is needed.
                assert!(!beyond || away < 6.3, "{side} {away}");
            }
        }
    }
    assert!(mirrored > 0 && enlarged > 0);
}

#[test]
fn the_bleed_shows_the_photo_itself_if_no_face_is_at_the_edge() {
    for size in [(3600, 2700), (2700, 3600), (3600, 1200)] {
        let shot = shot(size, &[[0.4, 0.4, 0.1, 0.1]]);
        for field in all_fields() {
            let [x, y, w, h] = shown(&shot, None, field, BLEED).part;
            assert!(x >= 0 && x + w <= i64::from(size.0), "{size:?} {field:?}");
            assert!(y >= 0 && y + h <= i64::from(size.1), "{size:?} {field:?}");
        }
    }
}

#[test]
fn a_photo_with_more_to_show_keeps_its_place() {
    // Cut on the left and on the right; only above there is nothing more.
    let shot = shot((3600, 2700), &[[0.4, 0.4, 0.1, 0.1]]);
    let field = fields(Cut::ThreeTall)[1];
    let before = framed(&shot, field);
    let after = inside(&shown(&shot, None, field, BLEED), field);
    let middle = |part: [f32; 4]| part[0] + part[2] / 2.0;
    assert!((middle(before) - middle(after)).abs() <= 1.0);
}

#[test]
fn the_user_may_choose_another_part() {
    let shot = shot((3600, 2700), &[[0.4, 0.4, 0.1, 0.1]]);
    let field = fields(Cut::ThreeTall)[1];
    let crop = Crop { x: 0.9, y: 0.5 };
    let own = shown(&shot, Some(crop), field, 0.0);
    let expected = window(3600, 2700, field.w, field.h, crop);
    assert_eq!(own.part, expected.map(i64::from));
    let bled = inside(&shown(&shot, Some(crop), field, BLEED), field);
    assert!((bled[0] - own.part[0] as f32).abs() < 30.0);
}
