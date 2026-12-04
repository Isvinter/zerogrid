#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::{Duration, Instant};

use common::{Answer, ScriptedFetcher};
use core_maps::read_offers;

const NO_DELAY: Duration = Duration::ZERO;

fn pairs(offers: &core_maps::Offers) -> Vec<(&str, &str, &str)> {
    offers
        .regions
        .iter()
        .map(|o| {
            (
                o.entry.id.as_str(),
                o.entry.version.as_str(),
                o.source.as_str(),
            )
        })
        .collect()
}

#[test]
fn higher_version_wins_whatever_the_order() {
    let fetcher = ScriptedFetcher::new()
        .with("a", Answer::Catalog(vec![("x", "2"), ("y", "1")]), NO_DELAY)
        .with("b", Answer::Catalog(vec![("x", "1"), ("y", "2")]), NO_DELAY);
    let offers = read_offers(&["a", "b"], &fetcher);
    assert_eq!(pairs(&offers), [("x", "2", "a"), ("y", "2", "b")]);
    let offers = read_offers(&["b", "a"], &fetcher);
    assert_eq!(pairs(&offers), [("x", "2", "a"), ("y", "2", "b")]);
    assert!(offers.errors.is_empty());
}

#[test]
fn equal_version_takes_the_first_source() {
    let fetcher = ScriptedFetcher::new()
        .with("a", Answer::Catalog(vec![("x", "1")]), NO_DELAY)
        .with("b", Answer::Catalog(vec![("x", "1")]), NO_DELAY);
    assert_eq!(
        pairs(&read_offers(&["a", "b"], &fetcher)),
        [("x", "1", "a")]
    );
    assert_eq!(
        pairs(&read_offers(&["b", "a"], &fetcher)),
        [("x", "1", "b")]
    );
}

#[test]
fn one_source_failing_still_lists_the_other() {
    let fetcher = ScriptedFetcher::new()
        .with("a", Answer::Failure, NO_DELAY)
        .with("b", Answer::Catalog(vec![("x", "1")]), NO_DELAY);
    let offers = read_offers(&["a", "b"], &fetcher);
    assert_eq!(pairs(&offers), [("x", "1", "b")]);
    assert_eq!(offers.errors.len(), 1);
    assert_eq!(offers.errors[0].source, "a");
    assert!(offers.errors[0].reason.contains("scripted failure"));
}

#[test]
fn empty_sources_are_skipped() {
    let fetcher = ScriptedFetcher::new().with("b", Answer::Catalog(vec![("x", "1")]), NO_DELAY);
    let offers = read_offers(&["", "  ", "b"], &fetcher);
    assert_eq!(pairs(&offers), [("x", "1", "b")]);
    assert!(offers.errors.is_empty());

    let offers = read_offers(&[], &fetcher);
    assert!(offers.regions.is_empty());
    assert!(offers.errors.is_empty());
}

#[test]
fn sources_are_read_at_the_same_time() {
    let delay = Duration::from_millis(300);
    let fetcher = ScriptedFetcher::new()
        .with("a", Answer::Catalog(vec![("x", "1")]), delay)
        .with("b", Answer::Catalog(vec![("y", "1")]), delay);
    let start = Instant::now();
    let offers = read_offers(&["a", "b"], &fetcher);
    assert!(start.elapsed() < Duration::from_millis(500));
    assert_eq!(offers.regions.len(), 2);
}

#[test]
fn same_address_twice_is_read_once() {
    let fetcher = ScriptedFetcher::new().with("a", Answer::Catalog(vec![("x", "1")]), NO_DELAY);
    let offers = read_offers(&["a", " a "], &fetcher);
    assert_eq!(fetcher.calls_to("a"), 1);
    assert_eq!(pairs(&offers), [("x", "1", "a")]);
}
