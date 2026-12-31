//! The way of a journey as a line without a map.

use crate::render::way;
use crate::templates::Rect;

/// What the way is reckoned for, in mm: a little more than it takes on a page, so that
/// it is fine enough there. The room beside it is for marks a book has.
const ROOM: Rect = Rect {
    x: 0.0,
    y: 0.0,
    w: 100.0,
    h: 100.0,
};

/// The lines of the tours of a journey, `[latitude, longitude]`, from 0 to 1 of the
/// larger side of all of them, north up. It tells the shape, not the place.
pub fn way_of(lines: &[Vec<[f64; 2]>]) -> Vec<Vec<[f32; 2]>> {
    let lines: Vec<Vec<[f64; 2]>> = lines
        .iter()
        .map(|line| {
            let points = line.iter().filter(|at| at.iter().all(|v| v.is_finite()));
            points.map(|[lat, lon]| [*lon, *lat]).collect()
        })
        .collect();
    let drawn = way(&lines, &ROOM);
    let [low, high] = ends(&drawn);
    let side = (high[0] - low[0]).max(high[1] - low[1]);
    if !(side.is_finite() && side > 0.0) {
        return Vec::new();
    }
    let share = |[x, y]: [f32; 2]| [(x - low[0]) / side, (y - low[1]) / side];
    let drawn = drawn.into_iter().filter(|line| line.len() > 1);
    drawn
        .map(|line| line.into_iter().map(share).collect())
        .collect()
}

/// The way in mm, as large as it fits into a room of this width and height, and how high
/// it is; from the left upper corner of what it covers.
pub(super) fn placed_way(way: &[Vec<[f32; 2]>], (w, h): (f32, f32)) -> (Vec<Vec<[f32; 2]>>, f32) {
    // It may be from a file.
    let finite = |line: &Vec<[f32; 2]>| -> Vec<[f32; 2]> {
        let points = line.iter().filter(|at| at.iter().all(|v| v.is_finite()));
        points.copied().collect()
    };
    let way: Vec<Vec<[f32; 2]>> = way.iter().map(finite).collect();
    let [low, high] = ends(&way);
    let (wide, tall) = (high[0] - low[0], high[1] - low[1]);
    let scale = (w / wide).min(h / tall);
    if !(scale.is_finite() && scale > 0.0) {
        return (Vec::new(), 0.0);
    }
    let place = |[x, y]: &[f32; 2]| [(x - low[0]) * scale, (y - low[1]) * scale];
    let lines = way.iter().filter(|line| line.len() > 1);
    let lines = lines.map(|line| line.iter().map(place).collect());
    (lines.collect(), tall * scale)
}

/// The least and the most of all points.
fn ends(lines: &[Vec<[f32; 2]>]) -> [[f32; 2]; 2] {
    let ends = [[f32::INFINITY; 2], [f32::NEG_INFINITY; 2]];
    lines.iter().flatten().fold(ends, |[low, high], [x, y]| {
        [
            [low[0].min(*x), low[1].min(*y)],
            [high[0].max(*x), high[1].max(*y)],
        ]
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_way_is_as_large_as_its_room_with_north_up() {
        // Three times as wide as high on the ground, in two tours.
        let first = vec![[60.0, 10.0], [60.5, 11.0]];
        let second = vec![[60.5, 11.0], [f64::NAN, 11.5], [60.0, 13.0]];
        let way = way_of(&[first, second, Vec::new()]);
        assert_eq!(way.iter().map(Vec::len).collect::<Vec<_>>(), [2, 2]);
        let near = |a: [f32; 2], b: [f32; 2]| (a[0] - b[0]).hypot(a[1] - b[1]) < 0.02;
        assert!(near(way[0][0], [0.0, 1.0 / 3.0]), "{way:?}");
        assert!(near(way[0][1], [1.0 / 3.0, 0.0]), "{way:?}");
        assert!(near(way[1][1], [1.0, 1.0 / 3.0]), "{way:?}");
        let (placed, height) = placed_way(&way, (60.0, 42.0));
        assert!((height - 20.0).abs() < 1.0, "{height}");
        assert!((placed[1][1][0] - 60.0).abs() < 0.01);
        let (_, height) = placed_way(&way, (600.0, 12.0));
        assert!((height - 12.0).abs() < 0.01);
    }

    #[test]
    fn no_way_and_one_on_the_spot_are_none() {
        assert!(way_of(&[]).is_empty());
        assert!(way_of(&[vec![[48.0, 11.0]; 9]]).is_empty());
        assert!(way_of(&[vec![[48.0, 11.0]]]).is_empty());
        for way in [vec![], vec![vec![[0.5, 0.5]; 3]], vec![vec![[0.1, 0.2]]]] {
            assert!(placed_way(&way, (60.0, 42.0)).0.is_empty());
        }
        // Straight to the north: as high as the room.
        let north = way_of(&[vec![[48.0, 11.0], [49.0, 11.0]]]);
        assert_eq!(placed_way(&north, (60.0, 42.0)).1, 42.0);
    }

    #[test]
    fn points_that_are_nowhere_are_left_out() {
        let sound = vec![vec![[0.0, 0.0], [0.5, 0.2], [1.0, 0.4]]];
        let mut way = sound.clone();
        way[0].insert(1, [f32::NAN, 0.1]);
        way[0].insert(2, [0.3, f32::INFINITY]);
        way.push(vec![[f32::NEG_INFINITY, 0.0], [0.7, 0.3]]);
        let room = (60.0, 42.0);
        assert_eq!(placed_way(&way, room), placed_way(&sound, room));
    }

    #[test]
    fn a_way_over_the_180th_degree_stays_together() {
        let way = way_of(&[vec![[0.0, 179.9], [0.1, -179.9]]]);
        let (_, height) = placed_way(&way, (60.0, 60.0));
        assert!((height - 30.0).abs() < 0.5, "{height}");
    }
}
