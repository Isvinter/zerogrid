//! Waking a phone through Apple's push service.

use std::io;

use crate::config::Config;

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "sending comes with the queue of wake-ups")
)]
pub(crate) mod apns;

use apns::{Apns, Signer};

/// The way to Apple if `[apple]` is set. Loads the key, so a missing or
/// unreadable one stops the start instead of the first wake-up.
pub(crate) fn open(config: &Config) -> io::Result<Option<Apns>> {
    let Some(apple) = &config.apple else {
        return Ok(None);
    };
    Apns::new(apple, Signer::load(apple)?).map(Some)
}
