//! How long it takes to offer many photos.

use std::time::{Duration, Instant};

use super::super::super::find::tests::speed::fill;
use super::*;
use crate::faces::tests::lay_over;

/// `cargo test --release -p zerogrid-base forty_thousand -- --ignored --nocapture`.
#[test]
#[ignore = "takes a while; for the release build"]
fn forty_thousand_photos_are_offered_in_a_moment() {
    let s = Setup::new();
    let many = fill(&s, 40_000);
    let library = s.place.photos.library().unwrap();
    let folders = library.folders(None).unwrap();
    // One is enough to see that the folder is connected.
    fs::write(folders[0].path.join("0.jpg"), b"").unwrap();
    lay_over(&s.place, &s.accounts);
    let mut best = Duration::MAX;
    for _ in 0..5 {
        s.place.photos.forget_found();
        let began = Instant::now();
        s.place.photos.all(&s.place.app, &west()).unwrap();
        let of_library = began.elapsed();
        let began = Instant::now();
        let offers = all(&s);
        let took = began.elapsed();
        println!("the photos {of_library:.0?}, the offers {took:.0?}");
        assert_eq!(offers.photos.len(), 40_000 - 800);
        best = best.min(took);
    }
    assert!(best <= Duration::from_secs(1), "{best:?} {}", many.folder);
}
