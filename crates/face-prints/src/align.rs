//! Cuts a face out of the photo the way AuraFace learned faces: upright, with
//! eyes, nose and mouth always at the same places.

use image::{Rgb, RgbImage};

/// The sides of the cut picture.
pub(crate) const SIDE: u32 = 112;

/// Where the points of a face belong in it: the eye on the left of the picture,
/// the other one, the tip of the nose, the corners of the mouth in the same order.
const PLACES: [[f32; 2]; 5] = [
    [38.2946, 51.6963],
    [73.5318, 51.5014],
    [56.0252, 71.7366],
    [41.5493, 92.3655],
    [70.7299, 92.2041],
];

/// Turns, scales and moves, without mirroring:
/// `x' = a * x - b * y + dx`, `y' = b * x + a * y + dy`.
#[derive(Clone, Copy)]
struct Similarity {
    a: f64,
    b: f64,
    dx: f64,
    dy: f64,
}

impl Similarity {
    /// The one that brings `from` nearest to `to` by the sum of squares, which
    /// is what the method of Umeyama gives. `None` if `from` is one point only
    /// or not finite.
    fn between(from: &[[f32; 2]; 5], to: &[[f32; 2]; 5]) -> Option<Similarity> {
        let (from_middle, to_middle) = (middle(from), middle(to));
        // Turning and scaling is multiplying by a complex number, `a + bi`.
        let (mut a, mut b, mut spread) = (0.0, 0.0, 0.0);
        for (p, q) in from.iter().zip(to) {
            let (px, py) = (
                f64::from(p[0]) - from_middle[0],
                f64::from(p[1]) - from_middle[1],
            );
            let (qx, qy) = (
                f64::from(q[0]) - to_middle[0],
                f64::from(q[1]) - to_middle[1],
            );
            a += px * qx + py * qy;
            b += px * qy - py * qx;
            spread += px * px + py * py;
        }
        let (a, b) = (a / spread, b / spread);
        let turned = Similarity {
            a,
            b,
            dx: 0.0,
            dy: 0.0,
        }
        .apply(from_middle);
        let (dx, dy) = (to_middle[0] - turned[0], to_middle[1] - turned[1]);
        [a, b, dx, dy]
            .iter()
            .all(|v| v.is_finite())
            .then_some(Similarity { a, b, dx, dy })
    }

    fn apply(&self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            self.a * x - self.b * y + self.dx,
            self.b * x + self.a * y + self.dy,
        ]
    }
}

fn middle(points: &[[f32; 2]; 5]) -> [f64; 2] {
    let sum = |at: usize| points.iter().map(|p| f64::from(p[at])).sum::<f64>();
    [sum(0) / 5.0, sum(1) / 5.0]
}

/// The face with these points, 112 × 112, black where the photo ends. `None`
/// if the points are no face.
pub(crate) fn cut(photo: &RgbImage, points: &[[f32; 2]; 5]) -> Option<RgbImage> {
    // For every pixel of the cut picture its place on the photo. Turned round
    // from the way there, so that the distances count that the network sees.
    let there = Similarity::between(points, &PLACES)?;
    let size = there.a * there.a + there.b * there.b;
    let (a, b) = (there.a / size, -there.b / size);
    let moved = Similarity {
        a,
        b,
        dx: 0.0,
        dy: 0.0,
    }
    .apply([there.dx, there.dy]);
    let back = Similarity {
        a,
        b,
        dx: -moved[0],
        dy: -moved[1],
    };
    if ![a, b, back.dx, back.dy].iter().all(|v| v.is_finite()) {
        return None;
    }
    let pixel = |x, y| between_pixels(photo, back.apply([f64::from(x), f64::from(y)]));
    Some(RgbImage::from_fn(SIDE, SIDE, pixel))
}

/// The colour between the four pixels around a place.
fn between_pixels(photo: &RgbImage, [x, y]: [f64; 2]) -> Rgb<u8> {
    let near = |v: f64, side: u32| v > -1.0 && v < f64::from(side);
    if !near(x, photo.width()) || !near(y, photo.height()) {
        return Rgb([0; 3]);
    }
    let (left, top) = (x.floor(), y.floor());
    let (right_part, lower_part) = (x - left, y - top);
    let mut sum = [0.0; 3];
    for (column, row, part) in [
        (left, top, (1.0 - right_part) * (1.0 - lower_part)),
        (left + 1.0, top, right_part * (1.0 - lower_part)),
        (left, top + 1.0, (1.0 - right_part) * lower_part),
        (left + 1.0, top + 1.0, right_part * lower_part),
    ] {
        if column < 0.0 || row < 0.0 {
            continue;
        }
        if let Some(pixel) = photo.get_pixel_checked(column as u32, row as u32) {
            for (sum, value) in sum.iter_mut().zip(pixel.0) {
                *sum += part * f64::from(value);
            }
        }
    }
    Rgb(sum.map(|v| v.round() as u8))
}

#[cfg(test)]
mod tests {
    use super::*;

    const POINTS: [[f32; 2]; 5] = [
        [310.0, 200.0],
        [390.0, 204.0],
        [352.0, 250.0],
        [318.0, 295.0],
        [380.0, 299.0],
    ];

    fn moved(by: Similarity, points: &[[f32; 2]; 5]) -> [[f32; 2]; 5] {
        points.map(|p| by.apply(p.map(f64::from)).map(|v| v as f32))
    }

    #[test]
    fn a_known_turn_scale_and_move_is_found() {
        for (degrees, scale, dx, dy) in [
            (0.0, 1.0, 0.0, 0.0),
            (25.0_f64, 0.4, -30.0, 12.5),
            (-170.0, 2.5, 700.0, -90.0),
        ] {
            let (sin, cos) = degrees.to_radians().sin_cos();
            let known = Similarity {
                a: scale * cos,
                b: scale * sin,
                dx,
                dy,
            };
            let got = Similarity::between(&PLACES, &moved(known, &PLACES)).unwrap();
            assert!((got.a - known.a).abs() < 1e-4 && (got.b - known.b).abs() < 1e-4);
            for place in PLACES {
                let (want, got) = (
                    known.apply(place.map(f64::from)),
                    got.apply(place.map(f64::from)),
                );
                assert!((want[0] - got[0]).abs() < 1e-4 && (want[1] - got[1]).abs() < 1e-4);
            }
        }
    }

    /// The usual ones of ArcFace, as in `alignCrop` of OpenCV: with others the
    /// prints would still look right and tell people apart badly.
    #[test]
    fn the_places_are_those_auraface_learned() {
        let known = [
            [38.2946, 51.6963],
            [73.5318, 51.5014],
            [56.0252, 71.7366],
            [41.5493, 92.3655],
            [70.7299, 92.2041],
        ];
        assert_eq!((SIDE, PLACES), (112, known));
    }

    #[test]
    fn points_that_do_not_fit_are_brought_as_near_as_possible() {
        let mut to = PLACES;
        to[2][0] += 9.0;
        let best = Similarity::between(&POINTS, &to).unwrap();
        let off = |s: Similarity| -> f64 {
            let got = moved(s, &POINTS);
            let far =
                |(p, q): (&[f32; 2], &[f32; 2])| (p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2);
            got.iter().zip(&to).map(far).map(f64::from).sum()
        };
        let least = off(best);
        for (a, b, dx, dy) in [
            (0.003, 0.0, 0.0, 0.0),
            (-0.003, 0.0, 0.0, 0.0),
            (0.0, 0.003, 0.0, 0.0),
            (0.0, -0.003, 0.0, 0.0),
            (0.0, 0.0, 0.5, 0.0),
            (0.0, 0.0, 0.0, -0.5),
        ] {
            let other = Similarity {
                a: best.a + a,
                b: best.b + b,
                dx: best.dx + dx,
                dy: best.dy + dy,
            };
            assert!(off(other) > least);
        }
    }

    #[test]
    fn points_that_are_no_face_give_nothing() {
        let photo = RgbImage::new(50, 50);
        assert!(cut(&photo, &[[7.0, 7.0]; 5]).is_none());
        assert!(cut(&photo, &[[f32::NAN; 2]; 5]).is_none());
        assert!(cut(&photo, &[[f32::INFINITY; 2]; 5]).is_none());
    }

    /// Every pixel tells where it is.
    fn map(width: u32, height: u32) -> RgbImage {
        RgbImage::from_fn(width, height, |x, y| Rgb([x as u8, y as u8, 77]))
    }

    #[test]
    fn a_face_already_in_place_is_cut_unchanged() {
        let photo = map(200, 200);
        let points = PLACES.map(|[x, y]| [x + 30.0, y + 50.0]);
        let cut = cut(&photo, &points).unwrap();
        assert_eq!(cut.dimensions(), (SIDE, SIDE));
        for (x, y, pixel) in cut.enumerate_pixels() {
            assert_eq!(*pixel, Rgb([x as u8 + 30, y as u8 + 50, 77]));
        }
    }

    #[test]
    fn outside_of_the_photo_is_black() {
        let photo = map(100, 100);
        let points = PLACES.map(|[x, y]| [x - 20.0, y + 40.0]);
        let cut = cut(&photo, &points).unwrap();
        assert_eq!(*cut.get_pixel(10, 0), Rgb([0; 3]));
        assert_eq!(*cut.get_pixel(30, 70), Rgb([0; 3]));
        assert_eq!(*cut.get_pixel(30, 10), Rgb([10, 50, 77]));
    }

    #[test]
    fn between_two_pixels_is_their_mean() {
        let photo = RgbImage::from_fn(2, 2, |x, y| Rgb([x as u8 * 100, y as u8 * 50, 80]));
        assert_eq!(between_pixels(&photo, [0.5, 0.0]), Rgb([50, 0, 80]));
        assert_eq!(between_pixels(&photo, [1.0, 0.5]), Rgb([100, 25, 80]));
        // Half of it lies outside, which is black.
        assert_eq!(between_pixels(&photo, [-0.5, 0.0]), Rgb([0, 0, 40]));
        for far in [f64::MAX, f64::MIN, f64::NAN] {
            assert_eq!(between_pixels(&photo, [far, 0.0]), Rgb([0; 3]));
        }
    }
}
