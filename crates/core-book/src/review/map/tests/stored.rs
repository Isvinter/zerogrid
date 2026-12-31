//! What is kept of a map.

use tempfile::TempDir;

use super::*;
use crate::review::relief::tests::Drawn;

#[test]
fn the_relief_is_in_the_folder_and_a_little_larger_than_the_page() {
    let input = far_away();
    let dir = tempfile::tempdir().unwrap();
    let outline = outlined(&input, ReviewKind::Mixed);
    let draw = |dir: &TempDir| {
        // Only around home and in the far south.
        let ground = Drawn::new(256, |[x, y]: [f64; 2]| {
            let north = -y / EARTH_RADIUS_M;
            (north < 1.1).then(|| (1_000.0 + 900.0 * (x / 9_000.0).sin()) as f32)
        });
        let named = Named::default();
        let page = map_page(
            ReviewKind::Mixed,
            &input,
            &outline,
            &named,
            &ground,
            dir.path(),
        );
        page.unwrap().unwrap()
    };
    let page = draw(&dir);
    assert_eq!(page.main.relief.as_deref(), Some("map-1.jpg"));
    let windows: Vec<_> = page
        .insets
        .iter()
        .map(|(_, view)| view.relief.as_deref())
        .collect();
    assert_eq!(windows, [Some("map-2.jpg"), None]);
    let size = |name: &str| image::image_dimensions(dir.path().join(name)).unwrap();
    // 303 x 216 mm and 74 x 70 mm with 150 dpi.
    assert_eq!(
        (size("map-1.jpg"), size("map-2.jpg")),
        ((1790, 1276), (438, 414))
    );
    // The same again, to the byte.
    let other = tempfile::tempdir().unwrap();
    assert!(draw(&other) == page);
    let read = |dir: &TempDir| std::fs::read(dir.path().join("map-1.jpg")).unwrap();
    assert!(read(&dir) == read(&other));
    // Where it cannot be stored, the error names no path.
    let ground = Drawn::new(256, |_: [f64; 2]| Some(100.0));
    let missing = dir.path().join("geheim");
    let failed = map_page(
        ReviewKind::Mixed,
        &input,
        &outline,
        &Named::default(),
        &ground,
        &missing,
    );
    let error = failed.unwrap_err().to_string();
    assert!(!error.contains("geheim"), "{error}");
}

#[test]
fn a_map_is_stored_and_tells_nothing_private() {
    let mut page = drawn(&far_away(), ReviewKind::Mixed).unwrap();
    page.main.labels.push(([50.0, 50.0], "Geheimberg".into()));
    let stored = serde_json::to_string(&page).unwrap();
    assert!(serde_json::from_str::<MapPage>(&stored).unwrap() == page);
    let told = format!("{page:?}");
    for word in ["Geheim", "Fuß", "August", "50.0", "Wandern"] {
        assert!(!told.contains(word), "{word}: {told}");
    }
}
