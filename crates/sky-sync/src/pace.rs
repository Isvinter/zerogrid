//! When rounds run by themselves.

use std::time::{Duration, Instant};

/// After a round that went well, and after the first failure.
pub const REGULAR: Duration = Duration::from_secs(60);
/// The longest wait after failures in a row.
pub const MAX_WAIT: Duration = Duration::from_secs(10 * 60);

/// When the next unforced round may begin: 60 s after a good one; after a failed one 60 s,
/// doubling with each failure in a row up to 10 min.
pub fn next_round_at(last_end: Instant, failures_in_a_row: u32) -> Instant {
    let doublings = failures_in_a_row.saturating_sub(1).min(16);
    let wait = REGULAR.saturating_mul(1 << doublings).min(MAX_WAIT);
    last_end + wait
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_grow_with_failures() {
        let end = Instant::now();
        let table = [(0, 60), (1, 60), (2, 120), (3, 240), (5, 600), (20, 600)];
        for (failures, seconds) in table {
            assert_eq!(
                next_round_at(end, failures) - end,
                Duration::from_secs(seconds),
                "{failures}"
            );
        }
        assert_eq!(next_round_at(end, u32::MAX) - end, MAX_WAIT);
    }
}
