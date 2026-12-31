//! The way of a journey as a line without a map.

use super::opener::WAY;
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

/// Gaps longer than this part of the way that was recorded leave nothing of its shape.
const MOST_GAPS: f32 = 0.5;
/// A smaller piece on a page is a dot, in mm, and the part of the drawing larger ones
/// have to cover.
const LEAST_PIECE: f32 = 3.0;
const LEAST_COVERED: f32 = 0.6;

/// The lines of the tours of a journey in the order of time, `[latitude, longitude]`,
/// from 0 to 1 of the larger side of all of them, north up. It tells the shape, not the
/// place. None if too little of the journey was recorded to see its shape.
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
    let shares = drawn.map(|line| line.into_iter().map(share).collect());
    let shares: Vec<Vec<[f32; 2]>> = shares.collect();
    match shows_shape(&placed_way(&shares, WAY).0) {
        true => shares,
        false => Vec::new(),
    }
}

/// Whether the pieces of a way, in mm on the page, are more than strokes far apart.
fn shows_shape(pieces: &[Vec<[f32; 2]>]) -> bool {
    let far = |a: [f32; 2], b: [f32; 2]| (b[0] - a[0]).hypot(b[1] - a[1]);
    let steps = pieces.iter().flat_map(|piece| piece.windows(2));
    let recorded: f32 = steps.map(|step| far(step[0], step[1])).sum();
    let gaps = pieces.iter().zip(pieces.iter().skip(1));
    let gaps = gaps.filter_map(|(one, next)| Some(far(*one.last()?, *next.first()?)));
    let size = |pieces: &[Vec<[f32; 2]>]| {
        let [low, high] = ends(pieces);
        far(low, high)
    };
    // As far as a piece reaches: to and fro on the spot covers little.
    let reach = |piece: &Vec<[f32; 2]>| size(std::slice::from_ref(piece));
    let covered = pieces.iter().map(reach).filter(|mm| *mm > LEAST_PIECE);
    gaps.sum::<f32>() <= MOST_GAPS * recorded
        && covered.sum::<f32>() >= LEAST_COVERED * size(pieces)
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

    /// Days on the way to the north, each from one degree to the other.
    fn days(ends: &[(f64, f64)]) -> Vec<Vec<[f64; 2]>> {
        let day = |(from, to): &(f64, f64)| vec![[*from, 11.0], [*to, 11.0]];
        ends.iter().map(day).collect()
    }

    #[test]
    fn a_way_is_only_drawn_where_it_was_recorded() {
        // Every day, then with a small gap, which stays one.
        assert_eq!(way_of(&days(&[(48.0, 49.0), (49.0, 50.0)])).len(), 2);
        let small = way_of(&days(&[(48.0, 49.0), (49.9, 51.0), (51.0, 52.0)]));
        assert_eq!(small.len(), 3);
        assert!(small[1][0][1] < small[0][1][1] - 0.2);
        // Three days of a long journey.
        assert!(way_of(&days(&[(48.0, 48.2), (50.0, 50.2), (53.0, 53.2)])).is_empty());
        // The gaps are more than half of the way, and just not.
        assert!(way_of(&days(&[(48.0, 49.0), (50.1, 51.1)])).is_empty());
        assert_eq!(way_of(&days(&[(48.0, 49.0), (49.9, 50.9)])).len(), 2);
        // Back at the beginning the next day, there is no gap in the order of time.
        assert_eq!(way_of(&days(&[(48.0, 49.0), (49.0, 48.0)])).len(), 2);
    }

    #[test]
    fn a_long_way_in_small_places_is_not_drawn() {
        // To and fro ten times at both ends: the gap is short beside that.
        let to_and_fro = |south: f64| -> Vec<[f64; 2]> {
            let points = (0..=20).map(|at| [south + 0.1 * f64::from(at % 2), 11.0]);
            points.collect()
        };
        assert!(way_of(&[to_and_fro(48.0), to_and_fro(48.8)]).is_empty());
        assert_eq!(way_of(&[to_and_fro(48.0), to_and_fro(48.15)]).len(), 2);
        // Many pieces nobody could see as a line; connected they are one way.
        let pieces = |n: i32, step: f64| -> Vec<(f64, f64)> {
            let from = |at: i32| 48.0 + step * f64::from(at);
            (0..n).map(|at| (from(at), from(at) + 0.01)).collect()
        };
        assert!(way_of(&days(&pieces(20, 0.0149))).is_empty());
        assert_eq!(way_of(&days(&pieces(8, 0.0149))).len(), 8);
    }

    #[test]
    fn a_way_over_the_180th_degree_stays_together() {
        let way = way_of(&[vec![[0.0, 179.9], [0.1, -179.9]]]);
        let (_, height) = placed_way(&way, (60.0, 60.0));
        assert!((height - 30.0).abs() < 0.5, "{height}");
    }
}
