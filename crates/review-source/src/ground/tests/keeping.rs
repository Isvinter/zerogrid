//! What was read once.

use std::cell::Cell;

use super::*;
use crate::ground::kept::TILE_BYTES;

#[test]
fn a_tile_is_read_once_up_to_a_bound() {
    let reads = Cell::new(0);
    // Room for two and ten bytes of what they hold.
    let kept = Kept::new(2 * TILE_BYTES + 10);
    let get = |x: u32, weight: usize| {
        let read = || {
            reads.set(reads.get() + 1);
            x
        };
        assert_eq!(*kept.get((1, x, 0), |_| weight, read), x);
        reads.get()
    };
    assert_eq!(get(1, 4), 1);
    assert_eq!(get(1, 4), 1);
    assert_eq!(get(2, 6), 2);
    assert_eq!((get(1, 4), get(2, 6)), (2, 2));
    // It does not fit any more: the others are given up.
    assert_eq!(get(3, 1), 3);
    assert_eq!((get(3, 1), get(1, 4)), (3, 4));
    // Heavier than all that may be kept.
    let all = TILE_BYTES + 11;
    assert_eq!((get(4, all), get(4, all)), (5, 6));
    assert_eq!(get(3, 1), 6);
}

/// There are many where no map is.
#[test]
fn tiles_without_anything_take_room_too() {
    let kept: Kept<()> = Kept::new(3 * TILE_BYTES);
    for x in 0..100 {
        kept.get((14, x, 0), |()| 0, || ());
        assert!(kept.held.lock().unwrap().0.len() <= 3);
    }
}

/// The archives are empty meanwhile.
#[test]
fn what_is_known_is_not_read_again() {
    let props = [("class", Text("peak")), ("name", Text("Spitze"))];
    let mut region = Region::peaks(&[([2048, 2048], &props)]);
    region.entries = vec![hut("Hütte", spot([2048, 2048]))];
    region.dem = vec![(3, 4, 2, heights_png(2, |_, _| 700.0))];
    let data = data_with(vec![region]);
    let maps = Maps::open(data.path()).unwrap();
    let (places, heights) = (around(&maps, 100.0), maps.heights(3, 4, 2));
    assert_eq!((places.len(), heights.is_some()), (2, true));
    for name in ["basemap.pmtiles", "dem.pmtiles"] {
        let path = data.path().join("regions/a").join(name);
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        file.set_len(0).unwrap();
    }
    assert_eq!(around(&maps, 100.0), places);
    assert_eq!(maps.heights(3, 4, 2), heights);
}

/// Whoever holds it may look things up side by side.
#[test]
fn many_threads_may_ask() {
    fn shared<T: Send + Sync>() {}
    shared::<Maps>();
}
