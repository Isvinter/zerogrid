//! Two copies of the points of one recording: the one with more per-point
//! values wins, whichever device was later. A tour sent directly from Trail
//! to Base lies there as a copy made from GPX (rounded, without accuracy and
//! speed); at its first synchronisation it must not replace the original.

use core_track::TrackPoint;

/// How far apart the first and the last point's times of a section may lie
/// in two copies of the same recording.
const SAME_TIME_MS: u64 = 1_000;

/// Whether `a` and `b` are copies of the same recording: as many sections,
/// as many points in each, and in each section the first and the last
/// point's times at most a second apart. A point without a time is never the
/// same as another.
pub(super) fn same_recording(a: &[Vec<TrackPoint>], b: &[Vec<TrackPoint>]) -> bool {
    let close = |p: &TrackPoint, q: &TrackPoint| match (p.time_ms, q.time_ms) {
        (Some(p), Some(q)) => p.abs_diff(q) <= SAME_TIME_MS,
        _ => false,
    };
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.len() == b.len()
                && match (a.first(), a.last(), b.first(), b.last()) {
                    (Some(a_first), Some(a_last), Some(b_first), Some(b_last)) => {
                        close(a_first, b_first) && close(a_last, b_last)
                    }
                    // Both empty.
                    _ => true,
                }
        })
}

/// How many optional per-point values are present over all points;
/// coordinates, elevation and time do not count.
pub(super) fn richness(sections: &[Vec<TrackPoint>]) -> usize {
    sections
        .iter()
        .flatten()
        .map(|p| usize::from(p.h_accuracy_m.is_some()) + usize::from(p.speed_mps.is_some()))
        .sum()
}

/// Whether the points here stay instead of the server's: there are some, they
/// are the same recording, and strictly richer.
pub(super) fn keeps_local(local: &[Vec<TrackPoint>], server: &[Vec<TrackPoint>]) -> bool {
    local.iter().any(|section| !section.is_empty())
        && same_recording(local, server)
        && richness(local) > richness(server)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(time_ms: i64) -> TrackPoint {
        TrackPoint {
            time_ms: Some(time_ms),
            ..TrackPoint::new(47.0, 11.0)
        }
    }

    fn rich(time_ms: i64) -> TrackPoint {
        TrackPoint {
            h_accuracy_m: Some(4.0),
            speed_mps: Some(1.2),
            ..point(time_ms)
        }
    }

    #[test]
    fn same_recording_needs_counts_and_close_times() {
        let a = vec![vec![point(0), point(5_000), point(10_000)], vec![]];
        assert!(same_recording(&a, &a));
        // 999 ms and 1 001 ms apart, at the start and at the end.
        let near = vec![vec![point(999), point(5_000), point(10_999)], vec![]];
        assert!(same_recording(&a, &near));
        let first = vec![vec![point(1_001), point(5_000), point(10_000)], vec![]];
        assert!(!same_recording(&a, &first));
        let last = vec![vec![point(0), point(5_000), point(8_999)], vec![]];
        assert!(!same_recording(&a, &last));
        // Points between the first and the last do not count.
        let middle = vec![vec![point(0), point(9_000), point(10_000)], vec![]];
        assert!(same_recording(&a, &middle));
        // Another number of points or of sections.
        let fewer = vec![vec![point(0), point(10_000)], vec![]];
        assert!(!same_recording(&a, &fewer));
        assert!(!same_recording(&a, &a[..1]));
        let moved = vec![vec![point(0), point(5_000)], vec![point(10_000)]];
        assert!(!same_recording(&a, &moved));
    }

    #[test]
    fn edge_cases_of_the_same_recording() {
        // Empty sections; nothing at all.
        assert!(same_recording(&[vec![], vec![]], &[vec![], vec![]]));
        assert!(same_recording(&[], &[]));
        // One point: first and last are the same.
        assert!(same_recording(&[vec![point(0)]], &[vec![point(1_000)]]));
        assert!(!same_recording(&[vec![point(0)]], &[vec![point(-1_001)]]));
        // Without times nothing tells.
        let untimed = vec![vec![TrackPoint::new(47.0, 11.0)]];
        assert!(!same_recording(&untimed, &untimed));
        assert!(!same_recording(&untimed, &[vec![point(0)]]));
    }

    #[test]
    fn richness_counts_accuracy_and_speed() {
        assert_eq!(richness(&[]), 0);
        let elevated = TrackPoint {
            ele: Some(500.0),
            ..point(0)
        };
        assert_eq!(richness(&[vec![elevated]]), 0);
        let speed = TrackPoint {
            speed_mps: Some(1.0),
            ..point(0)
        };
        assert_eq!(richness(&[vec![rich(0), speed], vec![rich(1)]]), 5);
    }

    #[test]
    fn only_strictly_richer_local_points_stay() {
        let original = vec![vec![rich(0), rich(10_000)], vec![rich(20_000)]];
        let copy = vec![vec![point(0), point(10_000)], vec![point(20_000)]];
        assert!(keeps_local(&original, &copy));
        assert!(!keeps_local(&copy, &original));
        // Equal: the server's win.
        assert!(!keeps_local(&original, &original));
        assert!(!keeps_local(&copy, &copy));
        // Another recording: the server's win, however poor.
        let other = vec![vec![point(0)], vec![point(20_000)]];
        assert!(!keeps_local(&original, &other));
        // No points here: nothing to keep.
        assert!(!keeps_local(&[vec![], vec![]], &[vec![], vec![]]));
    }
}
