use image::Rgb;
use sha2::{Digest, Sha256};

use super::*;

fn found(x: f32, y: f32, side: f32, score: f32) -> Found {
    Found {
        x,
        y,
        w: side,
        h: side,
        score,
        points: [[0.0; 2]; 5],
    }
}

#[test]
fn the_network_is_the_one_of_the_trial() {
    let print: String = Sha256::digest(YUNET)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    assert_eq!(
        print,
        "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4"
    );
}

#[test]
fn a_cell_says_where_its_face_is() {
    // Two rows of three cells; the face is in the second row, third column.
    let (mut class, mut object) = ([0.0; 6], [0.0; 6]);
    let (mut boxes, mut points) = ([0.0; 24], [0.0; 60]);
    class[5] = 0.81;
    object[5] = 1.7;
    boxes[20..].copy_from_slice(&[0.5, -0.25, 2.0_f32.ln(), 3.0_f32.ln()]);
    points[50..].copy_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.5, 0.5, -1.0, 1.0, 1.0, 2.0]);
    let cells = Cells {
        step: 16,
        columns: 3,
        class: &class,
        object: &object,
        boxes: &boxes,
        points: &points,
    };
    let mut got = Vec::new();
    read_cells(&cells, &mut got);
    assert_eq!(got.len(), 1);
    let face = got[0];
    // The middle at (2.5, 0.75) cells, 2 × 3 cells large.
    for (is, should) in [
        (face.x, 24.0),
        (face.y, -12.0),
        (face.w, 32.0),
        (face.h, 48.0),
        // An object of more than 1 counts as 1.
        (face.score, 0.9),
    ] {
        assert!((is - should).abs() < 1e-4, "{is} is not {should}");
    }
    let should = [
        [32.0, 16.0],
        [48.0, 16.0],
        [40.0, 24.0],
        [16.0, 32.0],
        [48.0, 48.0],
    ];
    assert_eq!(face.points, should);
}

#[test]
fn a_cell_below_the_limit_or_without_a_number_is_no_face() {
    let read = |class: f32, object: f32, width: f32| {
        let cells = Cells {
            step: 8,
            columns: 1,
            class: &[class],
            object: &[object],
            boxes: &[0.0, 0.0, width, 0.0],
            points: &[0.0; 10],
        };
        let mut got = Vec::new();
        read_cells(&cells, &mut got);
        got.len()
    };
    assert_eq!(read(0.6, 0.62, 0.0), 1);
    assert_eq!(read(0.6, 0.58, 0.0), 0);
    assert_eq!(read(-1.0, -1.0, 0.0), 0);
    assert_eq!(read(f32::NAN, 1.0, 0.0), 0);
    assert_eq!(read(1.0, 1.0, f32::NAN), 0);
    assert_eq!(read(1.0, 1.0, 1000.0), 0);
}

#[test]
fn of_finds_that_overlap_the_surest_stays() {
    // Side by side by 10 of 20: a third is shared; by 11: 0.29.
    let one = found(0.0, 0.0, 20.0, 0.7);
    let same = found(10.0, 0.0, 20.0, 0.9);
    let next = found(21.0, 0.0, 20.0, 0.8);
    let kept = keep_best(vec![one, same, next]);
    assert_eq!(kept.iter().map(|f| f.score).collect::<Vec<_>>(), [0.9, 0.8]);
}

#[test]
fn a_find_left_out_does_not_push_out_others() {
    // The second overlaps the first and the third, these two do not.
    let row = vec![
        found(0.0, 0.0, 20.0, 0.9),
        found(9.0, 0.0, 20.0, 0.8),
        found(18.0, 0.0, 20.0, 0.7),
    ];
    let kept = keep_best(row);
    assert_eq!(kept.iter().map(|f| f.score).collect::<Vec<_>>(), [0.9, 0.7]);
}

#[test]
fn overlap_is_the_shared_part_of_both() {
    let a = found(0.0, 0.0, 20.0, 1.0);
    assert_eq!(overlap(&a, &a), 1.0);
    assert!((overlap(&a, &found(10.0, 0.0, 20.0, 1.0)) - 1.0 / 3.0).abs() < 1e-6);
    assert_eq!(overlap(&a, &found(30.0, 30.0, 20.0, 1.0)), 0.0);
    assert_eq!(
        overlap(&found(0.0, 0.0, 0.0, 1.0), &found(0.0, 0.0, 0.0, 1.0)),
        0.0
    );
}

#[test]
fn a_smaller_picture_has_the_means() {
    let photo = RgbImage::from_fn(6, 4, |x, y| Rgb([x as u8 * 10, y as u8 * 10, 9]));
    let half = shrink(&photo, 0.5);
    assert_eq!(half.dimensions(), (3, 2));
    assert_eq!(half.get_pixel(0, 0), &Rgb([5, 5, 9]));
    assert_eq!(half.get_pixel(2, 1), &Rgb([45, 25, 9]));
    // One and a half pixels become one: (0 + 10/2) / 1.5 and (10/2 + 20) / 1.5.
    let less = shrink(&photo, 2.0 / 3.0);
    // The last row would begin at 3 and end at 4.5: it has one pixel only.
    assert_eq!(less.dimensions(), (4, 3));
    assert_eq!(less.get_pixel(0, 0), &Rgb([3, 3, 9]));
    assert_eq!(less.get_pixel(1, 2), &Rgb([17, 30, 9]));
}

#[test]
fn a_photo_is_searched_with_1600_pixels_at_most() {
    let searched = |width, height| {
        let (input, scale) = searched(&RgbImage::new(width, height));
        (input.shape().to_vec(), scale)
    };
    // 1600 × 1200, filled up to 1216.
    assert_eq!(
        searched(2400, 1800),
        (vec![1, 3, 1216, 1600], 1600.0 / 2400.0)
    );
    assert_eq!(
        searched(1800, 2400),
        (vec![1, 3, 1600, 1216], 1600.0 / 2400.0)
    );
    assert_eq!(searched(1600, 900), (vec![1, 3, 928, 1600], 1.0));
    assert_eq!(searched(600, 400), (vec![1, 3, 416, 608], 1.0));
}

#[test]
fn yunet_gets_blue_first_and_full_sides() {
    let mut picture = RgbImage::from_pixel(33, 5, Rgb([1, 2, 3]));
    picture.put_pixel(32, 4, Rgb([250, 251, 252]));
    let input = input_of(&picture);
    let input = input.to_plain_array_view::<f32>().unwrap();
    assert_eq!(input.shape(), [1, 3, 32, 64]);
    assert_eq!([0, 1, 2].map(|c| input[[0, c, 0, 0]]), [3.0, 2.0, 1.0]);
    assert_eq!(
        [0, 1, 2].map(|c| input[[0, c, 4, 32]]),
        [252.0, 251.0, 250.0]
    );
    assert_eq!(input[[0, 0, 5, 0]], 0.0);
    assert_eq!(input[[0, 0, 0, 33]], 0.0);
}

#[test]
fn pictures_without_a_face_have_none() {
    let finder = Finder::new().unwrap();
    for (width, height) in [
        (0, 0),
        (0, 7),
        (1, 1),
        (1, 2400),
        (2400, 1),
        (2400, 100),
        (640, 480),
    ] {
        for colour in [[0; 3], [255; 3], [200, 160, 140]] {
            let photo = RgbImage::from_pixel(width, height, Rgb(colour));
            assert_eq!(finder.find(&photo).unwrap().len(), 0, "{width} × {height}");
        }
    }
}

/// A drawn face, 200 pixels wide, with its middle at `x` and `y`.
fn draw_face(photo: &mut RgbImage, x: f32, y: f32) {
    // The middle, the half sides, the colour.
    let parts = [
        ([0.0, -30.0], [112.0, 140.0], [70, 45, 30]),
        ([0.0, 170.0], [45.0, 80.0], [205, 155, 125]),
        ([0.0, 0.0], [95.0, 125.0], [225, 178, 148]),
        ([-40.0, -42.0], [24.0, 5.0], [80, 50, 35]),
        ([40.0, -42.0], [24.0, 5.0], [80, 50, 35]),
        ([-40.0, -18.0], [20.0, 10.0], [245, 245, 245]),
        ([40.0, -18.0], [20.0, 10.0], [245, 245, 245]),
        ([-40.0, -18.0], [9.0, 9.0], [50, 35, 25]),
        ([40.0, -18.0], [9.0, 9.0], [50, 35, 25]),
        ([0.0, 25.0], [16.0, 12.0], [205, 150, 122]),
        ([-7.0, 31.0], [4.0, 3.0], [120, 70, 55]),
        ([7.0, 31.0], [4.0, 3.0], [120, 70, 55]),
        ([0.0, 66.0], [34.0, 11.0], [180, 75, 75]),
    ];
    for (px, py, pixel) in photo.enumerate_pixels_mut() {
        for ([dx, dy], [w, h], colour) in parts {
            let (dx, dy) = ((px as f32 - x - dx) / w, (py as f32 - y - dy) / h);
            if dx * dx + dy * dy <= 1.0 {
                *pixel = Rgb(colour);
            }
        }
    }
}

#[test]
fn drawn_faces_are_found_where_they_are() {
    let finder = Finder::new().unwrap();
    // A small photo, one that is made smaller, and one that stands, with two.
    for (width, height, faces) in [
        (640, 480, &[[200.0, 220.0]][..]),
        (2400, 1800, &[[1700.0, 900.0]]),
        (900, 1200, &[[250.0, 300.0], [600.0, 850.0]]),
    ] {
        let mut photo = RgbImage::from_pixel(width, height, Rgb([120, 150, 180]));
        for [x, y] in faces {
            draw_face(&mut photo, *x, *y);
        }
        let mut found = finder.find(&photo).unwrap();
        assert_eq!(found.len(), faces.len());
        assert!(found.is_sorted_by(|a, b| a.score >= b.score));
        found.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (found, [x, y]) in found.iter().zip(faces) {
            let drawn = Found {
                x: x - 95.0,
                y: y - 125.0,
                w: 190.0,
                h: 250.0,
                ..*found
            };
            assert!(overlap(found, &drawn) > 0.7);
            let places = [
                [-40.0, -18.0],
                [40.0, -18.0],
                [0.0, 25.0],
                [-34.0, 66.0],
                [34.0, 66.0],
            ];
            for (point, [dx, dy]) in found.points.iter().zip(places) {
                let far = (point[0] - x - dx).hypot(point[1] - y - dy);
                assert!(far < 20.0, "{far} pixels away");
            }
        }
    }
}

#[test]
fn only_some_sizes_stay_prepared() {
    let finder = Finder::new().unwrap();
    let sizes = || {
        let plans = finder.plans.lock().unwrap();
        plans.iter().map(|(size, _)| *size).collect::<Vec<_>>()
    };
    for n in 1..=KEPT {
        finder.plan((32 * n, 32)).unwrap();
    }
    assert_eq!(sizes().len(), KEPT);
    // Used again, so it is not the next to go.
    finder.plan((32, 32)).unwrap();
    finder.plan((32, 64)).unwrap();
    let sizes = sizes();
    assert_eq!(sizes.len(), KEPT);
    assert!(sizes.contains(&(32, 32)) && sizes.contains(&(32, 64)));
    assert!(!sizes.contains(&(64, 32)));
}
