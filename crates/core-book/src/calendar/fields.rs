//! How the photos share a sheet.

use serde::{Deserialize, Serialize};

use crate::templates::Rect;

/// Of a sheet, in mm.
pub(super) const WIDTH: f32 = 297.0;
pub(super) const HEIGHT: f32 = 210.0;
/// Of the part with the photos; the strip is below it.
pub(super) const PHOTOS: f32 = 168.0;
/// Between two photos.
const GAP: f32 = 1.2;

/// How a sheet is cut into fields. Left and right say where the narrower ones
/// are, but for `WideLeft` and `WideRight`: there it is the wide one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cut {
    One,
    /// Two of the same width.
    Halves,
    /// Two, 60 : 40.
    WideLeft,
    WideRight,
    /// A large one and two on its right, 62 : 38.
    TwoRight,
    TwoLeft,
    /// Three side by side.
    ThreeTall,
    /// A large one and three on its right, 67 : 33.
    ThreeRight,
    ThreeLeft,
    /// Two above two.
    Four,
}

impl Cut {
    /// How many photos it has room for.
    pub fn count(self) -> usize {
        match self {
            Cut::One => 1,
            Cut::Halves | Cut::WideLeft | Cut::WideRight => 2,
            Cut::TwoRight | Cut::TwoLeft | Cut::ThreeTall => 3,
            Cut::ThreeRight | Cut::ThreeLeft | Cut::Four => 4,
        }
    }

    /// All for so many photos; none but for 1 to 4.
    pub fn of(count: usize) -> &'static [Cut] {
        match count {
            1 => &[Cut::One],
            2 => &[Cut::Halves, Cut::WideLeft, Cut::WideRight],
            3 => &[Cut::TwoRight, Cut::TwoLeft, Cut::ThreeTall],
            4 => &[Cut::ThreeRight, Cut::ThreeLeft, Cut::Four],
            _ => &[],
        }
    }

    /// Whether the two are the same, or would be in a mirror.
    pub fn alike(self, other: Cut) -> bool {
        let unmirrored = |cut| match cut {
            Cut::WideRight => Cut::WideLeft,
            Cut::TwoLeft => Cut::TwoRight,
            Cut::ThreeLeft => Cut::ThreeRight,
            cut => cut,
        };
        unmirrored(self) == unmirrored(other)
    }
}

/// In mm on the page, the largest first, the others from top to bottom and
/// from left to right.
pub fn fields(cut: Cut) -> Vec<Rect> {
    match cut {
        Cut::One => grid(1, 1),
        Cut::Halves => grid(2, 1),
        Cut::WideLeft => large_and(1, 0.60, true),
        Cut::WideRight => large_and(1, 0.60, false),
        Cut::TwoRight => large_and(2, 0.62, true),
        Cut::TwoLeft => large_and(2, 0.62, false),
        Cut::ThreeTall => grid(3, 1),
        Cut::ThreeRight => large_and(3, 0.67, true),
        Cut::ThreeLeft => large_and(3, 0.67, false),
        Cut::Four => grid(2, 2),
    }
}

/// All of the same size.
fn grid(columns: usize, rows: usize) -> Vec<Rect> {
    let (w, h) = (nth_part(WIDTH, columns), nth_part(PHOTOS, rows));
    (0..rows)
        .flat_map(|row| (0..columns).map(move |column| (row as f32, column as f32)))
        .map(|(row, column)| Rect {
            x: column * (w + GAP),
            y: row * (h + GAP),
            w,
            h,
        })
        .collect()
}

/// A large one with `share` of the width, and beside it `rows` smaller ones.
fn large_and(rows: usize, share: f32, large_left: bool) -> Vec<Rect> {
    let large = (WIDTH - GAP) * share;
    let small = WIDTH - GAP - large;
    let h = nth_part(PHOTOS, rows);
    let (large_x, small_x) = match large_left {
        true => (0.0, large + GAP),
        false => (small + GAP, 0.0),
    };
    let mut fields = vec![Rect {
        x: large_x,
        y: 0.0,
        w: large,
        h: PHOTOS,
    }];
    fields.extend((0..rows).map(|row| Rect {
        x: small_x,
        y: row as f32 * (h + GAP),
        w: small,
        h,
    }));
    fields
}

/// The side of one of `count` photos beside each other.
fn nth_part(whole: f32, count: usize) -> f32 {
    (whole - GAP * (count as f32 - 1.0)) / count as f32
}

/// Of the photo on the cover: on the left, over the whole height.
pub fn cover_field(portrait: bool) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        w: if portrait { 157.5 } else { 205.0 },
        h: HEIGHT,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Cut; 10] = [
        Cut::One,
        Cut::Halves,
        Cut::WideLeft,
        Cut::WideRight,
        Cut::TwoRight,
        Cut::TwoLeft,
        Cut::ThreeTall,
        Cut::ThreeRight,
        Cut::ThreeLeft,
        Cut::Four,
    ];
    const MIRRORED: [(Cut, Cut); 3] = [
        (Cut::WideLeft, Cut::WideRight),
        (Cut::TwoRight, Cut::TwoLeft),
        (Cut::ThreeRight, Cut::ThreeLeft),
    ];

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 0.001
    }

    /// Left, top, right and bottom, with half of the gap on each side that is
    /// not at the edge of the photos.
    fn with_gap(field: &Rect) -> [f32; 4] {
        let edge = |at: f32, end: f32, by: f32| if near(at, end) { at } else { at + by };
        [
            edge(field.x, 0.0, -0.6),
            edge(field.y, 0.0, -0.6),
            edge(field.x + field.w, 297.0, 0.6),
            edge(field.y + field.h, 168.0, 0.6),
        ]
    }

    #[test]
    fn the_fields_fill_the_sheet_but_for_the_gaps() {
        for cut in ALL {
            let grown: Vec<[f32; 4]> = fields(cut).iter().map(with_gap).collect();
            let area: f32 = grown.iter().map(|[l, t, r, b]| (r - l) * (b - t)).sum();
            assert!((area - 297.0 * 168.0).abs() < 0.5, "{cut:?}: {area}");
            for (i, a) in grown.iter().enumerate() {
                assert!(a[0] >= 0.0 && a[1] >= 0.0, "{cut:?}");
                assert!(a[2] < 297.001 && a[3] < 168.001, "{cut:?}");
                for b in &grown[i + 1..] {
                    let over = |axis: usize| a[axis + 2].min(b[axis + 2]) - a[axis].max(b[axis]);
                    assert!(over(0) < 0.001 || over(1) < 0.001, "{cut:?}");
                }
            }
        }
    }

    #[test]
    fn the_largest_field_is_the_first_and_the_others_are_in_reading_order() {
        for cut in ALL {
            let fields = fields(cut);
            assert_eq!(fields.len(), cut.count(), "{cut:?}");
            let area = |field: &Rect| field.w * field.h;
            assert!(
                fields.iter().all(|f| area(f) <= area(&fields[0])),
                "{cut:?}"
            );
            let others: Vec<(f32, f32)> = fields[1..].iter().map(|f| (f.y, f.x)).collect();
            assert!(others.is_sorted(), "{cut:?}");
        }
    }

    #[test]
    fn a_mirrored_cut_is_the_same_from_the_other_side() {
        for (cut, other) in MIRRORED {
            for (a, b) in fields(cut).iter().zip(fields(other)) {
                assert!(near(a.x, 297.0 - b.x - b.w), "{cut:?}");
                assert_eq!((a.y, a.w, a.h), (b.y, b.w, b.h), "{cut:?}");
            }
        }
        assert_eq!(fields(Cut::WideLeft)[0].x, 0.0);
        assert_eq!(fields(Cut::TwoRight)[0].x, 0.0);
        assert_eq!(fields(Cut::ThreeRight)[0].x, 0.0);
    }

    #[test]
    fn the_shares_are_those_of_the_design() {
        for (cut, share) in [
            (Cut::Halves, 0.5),
            (Cut::WideLeft, 0.60),
            (Cut::TwoRight, 0.62),
            (Cut::ThreeRight, 0.67),
            (Cut::Four, 0.5),
        ] {
            let fields = fields(cut);
            assert!(near(fields[0].w, (297.0 - 1.2) * share), "{cut:?}");
            assert!(near(fields[1].w, (297.0 - 1.2) * (1.0 - share)), "{cut:?}");
        }
        assert!(fields(Cut::ThreeTall).iter().all(|f| near(f.w, 98.2)));
        assert_eq!(cover_field(true).w, 157.5);
        assert_eq!(cover_field(false).w, 205.0);
        assert_eq!(cover_field(true).h, 210.0);
        assert_eq!((cover_field(false).x, cover_field(false).y), (0.0, 0.0));
    }

    #[test]
    fn every_cut_is_offered_for_its_number_of_photos() {
        let offered: Vec<Cut> = (0..=6).flat_map(Cut::of).copied().collect();
        assert_eq!(offered, ALL);
        for count in 0..=6 {
            assert!(Cut::of(count).iter().all(|cut| cut.count() == count));
        }
    }

    #[test]
    fn only_a_mirrored_cut_is_alike() {
        for a in ALL {
            for b in ALL {
                let mirrored = MIRRORED.contains(&(a, b)) || MIRRORED.contains(&(b, a));
                assert_eq!(a.alike(b), a == b || mirrored, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn a_cut_is_stored_by_its_name() {
        let stored = serde_json::to_string(&Cut::ThreeTall).unwrap();
        assert_eq!(stored, r#""three_tall""#);
        assert_eq!(
            serde_json::from_str::<Cut>(&stored).unwrap(),
            Cut::ThreeTall
        );
    }
}
