//! Slows down guessing of passwords and codes, in memory only.
//!
//! A key (`login:<name>`, `ip:<address>`, `user:<id>`) is blocked for 60 s
//! after five failures in a row; every further failure doubles that, up to
//! 900 s. A key is forgotten 15 minutes after its last failure.

use std::collections::HashMap;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

const FREE_FAILURES: u32 = 5;
const FIRST_BLOCK: Duration = Duration::from_secs(60);
const MAX_BLOCK: Duration = Duration::from_secs(900);
const FORGET_AFTER: Duration = Duration::from_secs(15 * 60);
/// Above this many keys the forgotten ones are dropped from memory.
const PRUNE_ABOVE: usize = 1024;

struct Entry {
    failures: u32,
    last_failure: Instant,
    blocked_until: Option<Instant>,
}

impl Entry {
    fn forgotten(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.last_failure) >= FORGET_AFTER
    }
}

pub(crate) struct Limiter {
    entries: Mutex<HashMap<String, Entry>>,
    turn: Mutex<()>,
}

impl Limiter {
    pub(crate) fn new() -> Limiter {
        Limiter {
            entries: Mutex::new(HashMap::new()),
            turn: Mutex::new(()),
        }
    }

    fn entries(&self) -> MutexGuard<'_, HashMap<String, Entry>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Held while one attempt is checked, tried and counted, so attempts
    /// sent at the same time cannot all pass a check before any is counted.
    pub(crate) fn one_at_a_time(&self) -> MutexGuard<'_, ()> {
        self.turn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The seconds left, rounded up, if `key` is blocked at `now`.
    pub(crate) fn blocked(&self, key: &str, now: Instant) -> Option<u64> {
        let entries = self.entries();
        let entry = entries.get(key)?;
        if entry.forgotten(now) {
            return None;
        }
        let left = entry.blocked_until?.checked_duration_since(now)?;
        if left.is_zero() {
            return None;
        }
        Some(left.as_secs() + u64::from(left.subsec_nanos() > 0))
    }

    pub(crate) fn failed(&self, key: &str, now: Instant) {
        let mut entries = self.entries();
        if entries.len() > PRUNE_ABOVE {
            entries.retain(|_, entry| !entry.forgotten(now));
        }
        let entry = entries.entry(key.to_owned()).or_insert(Entry {
            failures: 0,
            last_failure: now,
            blocked_until: None,
        });
        if entry.forgotten(now) {
            entry.failures = 0;
            entry.blocked_until = None;
        }
        entry.failures = entry.failures.saturating_add(1);
        entry.last_failure = now;
        if let Some(doublings) = entry.failures.checked_sub(FREE_FAILURES) {
            let block = 1u32
                .checked_shl(doublings)
                .and_then(|factor| FIRST_BLOCK.checked_mul(factor))
                .map_or(MAX_BLOCK, |block| block.min(MAX_BLOCK));
            entry.blocked_until = Some(now + block);
        }
    }

    pub(crate) fn succeeded(&self, key: &str) {
        self.entries().remove(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fail(limiter: &Limiter, key: &str, now: Instant, times: usize) {
        for _ in 0..times {
            limiter.failed(key, now);
        }
    }

    #[test]
    fn blocks_after_five() {
        let limiter = Limiter::new();
        let t = Instant::now();
        fail(&limiter, "login:kim", t, 4);
        assert_eq!(limiter.blocked("login:kim", t), None);
        limiter.failed("login:kim", t);
        assert_eq!(limiter.blocked("login:kim", t), Some(60));
        assert_eq!(
            limiter.blocked("login:kim", t + Duration::from_millis(59_500)),
            Some(1)
        );
        assert_eq!(
            limiter.blocked("login:kim", t + Duration::from_secs(60)),
            None
        );
        // Other keys are free.
        assert_eq!(limiter.blocked("login:alex", t), None);
        assert_eq!(limiter.blocked("ip:127.0.0.1", t), None);
    }

    #[test]
    fn doubles_up_to_fifteen_minutes() {
        let limiter = Limiter::new();
        let mut t = Instant::now();
        fail(&limiter, "ip:10.0.0.2", t, 5);
        let mut waits = Vec::new();
        for _ in 0..5 {
            let wait = limiter.blocked("ip:10.0.0.2", t).unwrap();
            waits.push(wait);
            t += Duration::from_secs(wait);
            assert_eq!(limiter.blocked("ip:10.0.0.2", t), None);
            limiter.failed("ip:10.0.0.2", t);
        }
        // 60 * 2^4 = 960 is cut to 900.
        assert_eq!(waits, [60, 120, 240, 480, 900]);
    }

    #[test]
    fn success_clears() {
        let limiter = Limiter::new();
        let t = Instant::now();
        fail(&limiter, "login:kim", t, 4);
        limiter.succeeded("login:kim");
        fail(&limiter, "login:kim", t, 4);
        assert_eq!(limiter.blocked("login:kim", t), None);
        limiter.failed("login:kim", t);
        assert_eq!(limiter.blocked("login:kim", t), Some(60));
        limiter.succeeded("login:kim");
        assert_eq!(limiter.blocked("login:kim", t), None);
    }

    #[test]
    fn forgets_after_fifteen_minutes() {
        let limiter = Limiter::new();
        let t = Instant::now();
        fail(&limiter, "user:1", t, 4);
        let later = t + Duration::from_secs(15 * 60);
        limiter.failed("user:1", later);
        assert_eq!(limiter.blocked("user:1", later), None);
        // A blocked key is forgotten as well.
        fail(&limiter, "user:1", later, 4);
        assert_eq!(limiter.blocked("user:1", later), Some(60));
        let much_later = later + Duration::from_secs(15 * 60);
        limiter.failed("user:1", much_later);
        assert_eq!(limiter.blocked("user:1", much_later), None);
    }
}
