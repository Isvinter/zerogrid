#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::*;

#[test]
fn without_maps_nothing_is_known() {
    let ground: &dyn Ground = &NoGround;
    assert!(ground.places([47.0, 11.0], 5_000.0).is_empty());
    assert!(ground.heights(12, 2173, 1440).is_none());
}

#[test]
fn debug_tells_neither_name_nor_place() {
    let place = Place {
        name: "Beispielspitze".to_string(),
        kind: PlaceKind::Peak,
        at: [47.25, 11.75],
        ele: Some(2104),
    };
    assert_eq!(
        format!("{place:?}"),
        "Place { kind: Peak, has_ele: true, .. }"
    );
    let heights = Heights {
        side: 2,
        metres: vec![700.5; 4],
    };
    assert_eq!(format!("{heights:?}"), "Heights { side: 2, .. }");
}
