//! What is kept of a map.

use tempfile::TempDir;

use super::*;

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

#[test]
fn what_an_earlier_run_left_is_removed() {
    let dir = tempfile::tempdir().unwrap();
    let ground = Drawn::new(256, |_: [f64; 2]| Some(100.0));
    let run = |input: &ReviewInput| {
        let kind = ReviewKind::Mixed;
        let outline = outlined(input, kind);
        let page = map_page(
            kind,
            input,
            &outline,
            &Named::default(),
            &ground,
            dir.path(),
        );
        let files = std::fs::read_dir(dir.path()).unwrap();
        let mut files: Vec<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        files.sort();
        (page.unwrap(), files)
    };
    std::fs::write(dir.path().join("andere.jpg"), b"stays").unwrap();
    let all = ["andere.jpg", "map-1.jpg", "map-2.jpg", "map-3.jpg"];
    assert_eq!(run(&far_away()).1, all);
    let mut fewer = far_away();
    fewer.tours.truncate(9);
    let (page, files) = run(&fewer);
    assert_eq!(
        (page.unwrap().insets.len(), &files[..]),
        (0, &all.map(String::from)[..2])
    );
    let (page, files) = run(&at_home());
    assert!(page.is_none());
    assert_eq!(files, ["andere.jpg"]);
}

#[test]
fn a_map_from_before_there_was_a_credit_is_read() {
    let page = drawn(&far_away(), ReviewKind::Mixed).unwrap();
    let mut stored = serde_json::to_value(&page).unwrap();
    stored.as_object_mut().unwrap().remove("credit").unwrap();
    assert!(serde_json::from_value::<MapPage>(stored).unwrap() == page);
}
