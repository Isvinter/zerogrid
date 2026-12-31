use std::cell::RefCell;

use super::*;
use crate::review::net::project;
use crate::review::{NoGround, Place};

/// Drawn heights, with tiles of a size, and what was asked for.
pub(in crate::review) struct Drawn<F> {
    side: u32,
    height: F,
    asked: RefCell<Vec<(u8, u32, u32)>>,
    pub(in crate::review) credit: String,
}

impl<F: Fn([f64; 2]) -> Option<f32>> Drawn<F> {
    /// `height` is asked for the place in the net; a tile without one is not there.
    pub(in crate::review) fn new(side: u32, height: F) -> Drawn<F> {
        Drawn {
            side,
            height,
            asked: RefCell::new(Vec::new()),
            credit: "© Beispielkarte · Höhen: Beispiel & Söhne".into(),
        }
    }

    pub(in crate::review) fn asked(self) -> Vec<(u8, u32, u32)> {
        self.asked.into_inner()
    }
}

impl<F: Fn([f64; 2]) -> Option<f32>> Ground for Drawn<F> {
    fn places(&self, _: [f64; 2], _: f64) -> Vec<Place> {
        Vec::new()
    }

    fn heights(&self, z: u8, x: u32, y: u32) -> Option<Heights> {
        self.asked.borrow_mut().push((z, x, y));
        let tile = WORLD / f64::from(1_u32 << z);
        let step = tile / f64::from(self.side);
        let net = |number: u32, pixel: u32| {
            f64::from(number) * tile + (f64::from(pixel) + 0.5) * step - WORLD / 2.0
        };
        let pixels = (0..self.side).flat_map(|row| (0..self.side).map(move |column| (column, row)));
        let metres = pixels.map(|(column, row)| (self.height)([net(x, column), net(y, row)]));
        let metres: Vec<Option<f32>> = metres.collect();
        metres.iter().any(Option::is_some).then(|| Heights {
            side: self.side,
            metres: metres.iter().map(|m| m.unwrap_or(-32_768.0)).collect(),
        })
    }

    fn credit(&self) -> Option<String> {
        Some(self.credit.clone())
    }
}

const MIDDLE: [f64; 2] = [47.0, 11.0];

fn view(scale: f64) -> View {
    View {
        middle: project(MIDDLE),
        at: [20.0, 20.0],
        scale,
    }
}

const PART: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 40.0,
    h: 40.0,
};

/// A round hill, 2000 m high and 5 km wide on either side.
fn hill([x, y]: [f64; 2]) -> Option<f32> {
    let [mx, my] = project(MIDDLE);
    let away = (x - mx).hypot(y - my) * crate::review::net::ground(my);
    Some((2_000.0 * (1.0 - away / 5_000.0)).max(0.0) as f32)
}

/// As if nothing had been asked for before.
fn drawn(from: &dyn Ground, view: &View, part: Rect) -> Option<RgbImage> {
    relief(&Asked::new(from), view, part)
}

/// How light the picture is at a place in mm.
fn light(picture: &RgbImage, x: f32, y: f32) -> i32 {
    let pixel = |mm: f32| (mm * DPI / MM_PER_INCH) as u32;
    let colour = picture.get_pixel(pixel(x), pixel(y)).0;
    colour.iter().map(|part| i32::from(*part)).sum()
}

#[test]
fn the_sun_stands_in_the_upper_left() {
    let level: i32 = LEVEL.iter().map(|part| i32::from(*part)).sum();
    for side in [256, 512] {
        let picture = drawn(&Drawn::new(side, hill), &view(500_000.0), PART).unwrap();
        assert_eq!(picture.dimensions(), (237, 237));
        // The hill is 20 mm wide.
        let (sun, shade) = (light(&picture, 16.5, 16.5), light(&picture, 23.5, 23.5));
        assert!(sun > level + 30, "{side} {sun} {level}");
        assert!(shade < level - 60, "{side} {shade} {level}");
        // Across the light it is about as level ground, and so is all around.
        for (x, y) in [(23.5, 16.5), (16.5, 23.5)] {
            let across = light(&picture, x, y);
            assert!(shade + 40 < across && across < sun, "{side} {across}");
        }
        assert_eq!(light(&picture, 4.0, 30.0), level);
    }
}

#[test]
fn without_heights_there_is_no_relief() {
    assert!(drawn(&NoGround, &view(500_000.0), PART).is_none());
    let broken = |z, x, y| {
        let heights = Drawn::new(256, hill).heights(z, x, y)?;
        Some(Heights {
            side: 512,
            ..heights
        })
    };
    struct Broken<F>(F);
    impl<F: Fn(u8, u32, u32) -> Option<Heights>> Ground for Broken<F> {
        fn places(&self, _: [f64; 2], _: f64) -> Vec<Place> {
            Vec::new()
        }
        fn heights(&self, z: u8, x: u32, y: u32) -> Option<Heights> {
            (self.0)(z, x, y)
        }
    }
    assert!(drawn(&Broken(broken), &view(500_000.0), PART).is_none());
}

#[test]
fn a_tile_that_is_missing_is_level_ground() {
    let (view, [mx, my]) = (view(500_000.0), project(MIDDLE));
    // A slope over all, but for a square in the middle, 12 mm wide.
    let half = 6.0 / view.per_metre();
    let height = |[x, y]: [f64; 2]| {
        let missing = (x - mx).abs() < half && (y - my).abs() < half;
        (!missing).then_some(((x - mx) * 0.4) as f32 + 5_000.0)
    };
    let picture = drawn(&Drawn::new(256, height), &view, PART).unwrap();
    let level: i32 = LEVEL.iter().map(|part| i32::from(*part)).sum();
    assert_eq!(light(&picture, 20.0, 20.0), level);
    // It fades towards the hole, without an edge.
    let far = light(&picture, 3.0, 20.0);
    assert!(far > level + 15, "{far} {level}");
    let row = (0..135).map(|step| light(&picture, 3.0 + 0.1 * step as f32, 20.0));
    let row: Vec<i32> = row.collect();
    let jump = row.windows(2).map(|two| (two[0] - two[1]).abs()).max();
    assert!(jump <= Some(9), "{jump:?}");
}

#[test]
fn each_tile_is_asked_for_once_and_as_fine_as_the_picture() {
    for (side, scale) in [(256, 500_000.0), (512, 500_000.0), (512, 1_500_000.0)] {
        let ground = Drawn::new(side, hill);
        let view = view(scale);
        drawn(&ground, &view, PART).unwrap();
        let mut asked = ground.asked();
        let zoom = asked.last().unwrap().0;
        let pixel = 1.0 / (view.per_metre() * f64::from(DPI / MM_PER_INCH));
        let sample = WORLD / f64::from(1_u32 << zoom) / f64::from(side);
        assert!(sample <= pixel && 2.0 * sample > pixel, "{side} {scale}");
        let all = asked.len();
        // 237 pixels, at most 474 heights.
        assert!(all <= 1 + 16, "{side} {scale} {all}");
        asked.sort_unstable();
        asked.dedup();
        assert_eq!(asked.len(), all);
    }
}

#[test]
fn the_relief_goes_on_over_180_degrees() {
    let view = View {
        middle: project([-17.0, 180.0]),
        ..view(1_000_000.0)
    };
    let ground = Drawn::new(256, |[_, y]: [f64; 2]| {
        Some((y / 5.0).rem_euclid(9_000.0) as f32)
    });
    drawn(&ground, &view, PART).unwrap();
    let asked = ground.asked();
    let all = 1_u32 << asked.last().unwrap().0;
    assert!(asked.iter().any(|tile| tile.1 == 0) && asked.iter().any(|tile| tile.1 == all - 1));
    assert!(asked.iter().all(|tile| tile.1 < 1 << tile.0));
}

#[test]
fn a_third_of_the_places_needs_heights() {
    let [mx, my] = project(MIDDLE);
    let view = view(500_000.0);
    // From the middle to the east there are heights.
    let east = |[x, _]: [f64; 2]| (x > mx).then_some(100.0);
    let place = |km: f64| [mx + 1_000.0 * km, my];
    for side in [256, 512] {
        let ground = Drawn::new(side, east);
        let asked = Asked::new(&ground);
        let are_there = |kms: &[f64]| {
            let places: Vec<[f64; 2]> = kms.iter().map(|km| place(*km)).collect();
            has_heights(&asked, &view, &places)
        };
        assert!(are_there(&[5.0]) && are_there(&[-5.0, -6.0, 5.0]));
        assert!(!are_there(&[-5.0]) && !are_there(&[-5.0, -6.0, -7.0, 5.0]));
        assert!(!are_there(&[]));
        assert!(relief(&asked, &view, PART).is_some());
        let mut tiles = ground.asked();
        let all = tiles.len();
        tiles.sort_unstable();
        tiles.dedup();
        assert_eq!(tiles.len(), all, "{side}");
    }
    assert!(!has_heights(&Asked::new(&NoGround), &view, &[place(5.0)]));
}
