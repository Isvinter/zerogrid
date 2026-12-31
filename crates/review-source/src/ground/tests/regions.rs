//! Tiles beside one another, more than one region, damaged ones and none at all.

use super::*;

fn peak(name: &str) -> [(&str, Is<'_>); 2] {
    [("class", Text("peak")), ("name", Text(name))]
}

#[test]
fn a_peak_at_the_edge_of_two_tiles_is_there_once() {
    let (edge, buffer) = (peak("Am Rand"), peak("Im Übergang"));
    let left = peaks_tile(&[([EXTENT, 2048], &edge), ([EXTENT + 60, 2100], &buffer)]);
    let right = peaks_tile(&[([0, 2048], &edge), ([60, 2100], &buffer)]);
    let data = data_with(vec![Region {
        basemap: vec![(14, TILE.0, TILE.1, left), (14, TILE.0 + 1, TILE.1, right)],
        ..Region::default()
    }]);
    let maps = Maps::open(data.path()).unwrap();
    let found = maps.places(spot([EXTENT, 2048]), 200.0);
    assert_eq!(names(&found), ["Am Rand", "Im Übergang"]);
}

/// Built at different times, so not quite at the same place or with all that is known.
#[test]
fn what_two_regions_have_is_there_once() {
    let here = spot([2048, 2048]);
    let bare = [("class", Text("peak")), ("name", Text("Spitze"))];
    let full = [
        ("class", Text("peak")),
        ("name", Text("Spitze")),
        ("ele", Whole(2104)),
    ];
    let mut a = Region::peaks(&[([2048, 2048], &bare)]);
    a.entries = vec![hut("Hütte", here), village("Dorf", here)];
    let mut b = Region::peaks(&[([2048, 2100], &full)]);
    b.entries = vec![
        hut("Hütte", north(here, 99.0)),
        hut("Hütte", north(here, 250.0)),
        // Renamed since.
        village("Neudorf", north(here, 9.0)),
        village("Nachbardorf", north(here, 60.0)),
    ];
    let data = data_with(vec![a, b]);
    let maps = Maps::open(data.path()).unwrap();
    let found = around(&maps, 300.0);
    let mut told: Vec<_> = found
        .iter()
        .map(|place| (place.name.as_str(), place.ele))
        .collect();
    told.sort();
    assert_eq!(
        told,
        [
            ("Dorf", None),
            ("Hütte", None),
            ("Hütte", None),
            ("Nachbardorf", None),
            ("Spitze", Some(2104)),
        ]
    );
}

/// At its border a region has the tile, but not what lies beyond.
#[test]
fn a_peak_only_the_second_region_has_is_found() {
    let props = peak("Jenseits");
    let data = data_with(vec![
        Region::peaks(&[]),
        Region::peaks(&[([2048, 2048], &props)]),
    ]);
    let maps = Maps::open(data.path()).unwrap();
    assert_eq!(names(&around(&maps, 100.0)), ["Jenseits"]);
}

#[test]
fn a_region_that_is_switched_off_does_not_count() {
    let props = peak("Spitze");
    let mut region = Region::peaks(&[([2048, 2048], &props)]);
    region.entries = vec![hut("Hütte", spot([2048, 2048]))];
    region.dem = vec![(3, 4, 2, heights_png(4, |_, _| 700.0))];
    let data = data_with(vec![region]);
    let store = RegionStore::open(&data.path().join("regions")).unwrap();
    let maps = Maps::open(data.path()).unwrap();
    assert_eq!(around(&maps, 100.0).len(), 2);
    assert_eq!(maps.unread_regions(), 0);
    fs::write(data.path().join("regions/a/search.sqlite"), "no index").unwrap();

    store.set_enabled("a", false).unwrap();
    let maps = Maps::open(data.path()).unwrap();
    assert!(around(&maps, 100.0).is_empty());
    assert!(maps.heights(3, 4, 2).is_none());
    assert_eq!(maps.unread_regions(), 0);
}

#[test]
fn damaged_regions_do_not_hide_the_whole_ones() {
    let props = peak("Spitze");
    let mut whole = Region::peaks(&[([2048, 2048], &props)]);
    whole.entries = vec![hut("Hütte", spot([2048, 2048]))];
    whole.dem = vec![(3, 4, 2, heights_png(2, |_, _| 700.0))];
    let tile = peaks_tile(&[([2048, 2048], &props)]);
    let damaged = Region {
        basemap: vec![(14, TILE.0, TILE.1, tile[..tile.len() / 2].to_vec())],
        outdoor: vec![(14, TILE.0, TILE.1, b"no tile".to_vec())],
        dem: vec![(3, 4, 2, b"no picture".to_vec())],
        entries: Vec::new(),
    };
    let data = data_with(vec![damaged, whole]);
    fs::write(data.path().join("regions/a/search.sqlite"), "no index").unwrap();
    let maps = Maps::open(data.path()).unwrap();
    assert_eq!(names(&around(&maps, 100.0)), ["Spitze", "Hütte"]);
    assert_eq!(maps.unread_regions(), 1);
    assert_eq!(maps.heights(3, 4, 2).unwrap().metres, [700.0; 4]);
}

#[test]
fn heights_are_those_of_exactly_this_tile() {
    let metres = |row: u32, column: u32| f64::from(row) * 100.0 + f64::from(column) + 0.5;
    let data = data_with(vec![Region {
        dem: vec![
            (3, 4, 2, heights_png(3, metres)),
            (4, 9, 5, b"no picture".to_vec()),
        ],
        ..Region::default()
    }]);
    let maps = Maps::open(data.path()).unwrap();
    let heights = maps.heights(3, 4, 2).unwrap();
    assert_eq!(heights.side, 3);
    assert_eq!(
        heights.metres,
        [0.5, 1.5, 2.5, 100.5, 101.5, 102.5, 200.5, 201.5, 202.5]
    );
    // A finer and a coarser one, its neighbour, a damaged one and two that cannot be.
    for (z, x, y) in [
        (4, 8, 4),
        (2, 2, 1),
        (3, 5, 2),
        (4, 9, 5),
        (3, 8, 0),
        (99, 0, 0),
    ] {
        assert!(maps.heights(z, x, y).is_none(), "{z}/{x}/{y}");
    }
}

/// Every file below `dir` with its size and when it was changed.
fn files(dir: &Path) -> BTreeMap<PathBuf, (u64, SystemTime)> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        let meta = fs::metadata(&path).unwrap();
        if meta.is_dir() {
            found.extend(files(&path));
        }
        found.insert(path, (meta.len(), meta.modified().unwrap()));
    }
    found
}

#[test]
fn nothing_in_the_data_folder_changes() {
    let props = peak("Spitze");
    let mut region = Region::peaks(&[([2048, 2048], &props)]);
    region.entries = vec![hut("Hütte", spot([2048, 2048]))];
    let data = data_with(vec![region]);
    let before = files(data.path());
    let maps = Maps::open(data.path()).unwrap();
    assert_eq!(around(&maps, 100.0).len(), 2);
    maps.heights(3, 4, 2);
    assert_eq!(files(data.path()), before);
    drop(maps);
    assert_eq!(files(data.path()), before);
}

#[test]
fn without_maps_there_are_no_names() {
    let data = tempfile::tempdir().unwrap();
    let maps = Maps::open(data.path()).unwrap();
    assert!(around(&maps, 5_000.0).is_empty());
    assert!(maps.heights(3, 4, 2).is_none());
}

#[test]
fn an_error_does_not_say_where_the_maps_are() {
    let data = tempfile::tempdir().unwrap();
    fs::write(data.path().join("regions"), "a file in the way").unwrap();
    let Err(error) = Maps::open(data.path()) else {
        panic!("a file is no folder of maps");
    };
    let folder = data.path().to_string_lossy().into_owned();
    for told in [format!("{error}"), format!("{error:?}")] {
        assert!(!told.contains(&folder), "{told}");
    }
}

#[test]
fn the_credit_names_each_once_without_markup() {
    let data = data_with(vec![
        Region::default(),
        Region::default(),
        Region::default(),
    ]);
    let lines = [
        r#"["© <a href=\"https://example.org\">Karte</a>", "Höhen: Amt &amp; Söhne"]"#,
        r#"["Höhen: Amt & Söhne", " ", "© Weg"]"#,
        r#"["© Aus"]"#,
    ];
    for (id, lines) in ["a", "b", "c"].into_iter().zip(lines) {
        let file = data.path().join("regions").join(id).join("manifest.json");
        let manifest = fs::read_to_string(&file).unwrap();
        let from = r#""attribution":[]"#;
        assert!(manifest.contains(from));
        let manifest = manifest.replace(from, &format!(r#""attribution":{lines}"#));
        fs::write(&file, manifest).unwrap();
    }
    let store = RegionStore::open(&data.path().join("regions")).unwrap();
    store.set_enabled("c", false).unwrap();
    let maps = Maps::open(data.path()).unwrap();
    let credit = maps.credit();
    assert_eq!(
        credit.as_deref(),
        Some("© Karte · Höhen: Amt & Söhne · © Weg")
    );
    let none = data_with(vec![Region::default()]);
    assert_eq!(Maps::open(none.path()).unwrap().credit(), None);
}

#[test]
fn signs_written_as_words_or_numbers_are_signs_in_the_credit() {
    let data = data_with(vec![Region::default()]);
    let file = data.path().join("regions/a/manifest.json");
    let manifest = fs::read_to_string(&file).unwrap();
    let lines = r#""attribution":["&#169; &quot;Amt&quot; f&uuml;r H&#xF6;hen&nbsp;&amp;&nbsp;Wege",
        "&copy; O&#39;Karte &ndash; A&amp;lt;B", "R&D; & Co &unknown; &#xFFFFFFFF; &#0; &"]"#;
    let manifest = manifest.replace(r#""attribution":[]"#, lines);
    fs::write(&file, manifest).unwrap();
    let credit = Maps::open(data.path()).unwrap().credit().unwrap();
    // What is no sign stays as it is.
    let told = [
        "© \"Amt\" für Höhen & Wege",
        "© O'Karte – A&lt;B",
        "R&D; & Co &unknown; &#xFFFFFFFF; &#0; &",
    ];
    assert_eq!(credit, told.join(" · "));
}
