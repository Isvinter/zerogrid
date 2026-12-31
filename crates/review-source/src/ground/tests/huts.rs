//! Huts are in the search index and on the map for outdoors, where also those are that
//! the index takes for a restaurant.

use super::*;

/// How many metres one step of a tile is at [`TILE`].
fn step() -> f64 {
    metres(spot([2048, 0]), spot([2048, 4096])) / 4096.0
}

/// A hut on the map, so many metres south of the middle.
fn drawn<'a>(south: f64, props: &'a [(&'a str, Is<'a>)]) -> Spot<'a> {
    ([2048, 2048 + (south / step()).round() as i32], props)
}

fn region(spots: &[Spot], entries: Vec<Entry>) -> Region {
    Region {
        outdoor: vec![(14, TILE.0, TILE.1, tile_of("poi", spots))],
        entries,
        ..Region::default()
    }
}

/// Name and height of what is there within 500 m.
fn told(region: Region) -> Vec<(String, Option<i32>)> {
    let data = data_with(vec![region]);
    let found = around(&Maps::open(data.path()).unwrap(), 500.0);
    assert!(found.iter().all(|place| place.kind == PlaceKind::Hut));
    let told = found.into_iter().map(|place| (place.name, place.ele));
    told.collect()
}

fn owned(told: &[(&str, Option<i32>)]) -> Vec<(String, Option<i32>)> {
    let told = told.iter().map(|(name, ele)| (name.to_string(), *ele));
    told.collect()
}

#[test]
fn huts_of_the_map_are_found_with_their_height() {
    let kind = |kind| ("kind", Text(kind));
    let found = told(region(
        &[
            drawn(
                0.0,
                &[
                    kind("alpine_hut"),
                    ("name", Text("Gasthütte")),
                    ("ele", Whole(1860)),
                ],
            ),
            drawn(
                300.0,
                &[kind("wilderness_hut"), ("name", Text("Biwak Muster"))],
            ),
            drawn(0.0, &[kind("alpine_hut"), ("ele", Whole(1700))]),
            drawn(0.0, &[kind("shelter"), ("name", Text("Unterstand"))]),
            drawn(0.0, &[kind("peak"), ("name", Text("Gipfel"))]),
        ],
        Vec::new(),
    ));
    let both = owned(&[("Gasthütte", Some(1860)), ("Biwak Muster", None)]);
    assert_eq!(found, both);
}

/// Whichever is nearer; the one with a height gives the name.
#[test]
fn a_hut_of_map_and_index_is_there_once() {
    let long = [
        ("kind", Text("alpine_hut")),
        ("name", Text("Müller-Hütte - Rifugio Esempio")),
        ("ele", Whole(2306)),
    ];
    let once = owned(&[("Müller-Hütte - Rifugio Esempio", Some(2306))]);
    let here = spot([2048, 2048]);
    for name in [
        "Müller-Hütte - Rifugio Esempio",
        "Müller Hütte",
        "MUELLER HUETTE",
        "Muellerhuette Rifugio esempio",
        "Rifugio Esempio",
    ] {
        let near = region(&[drawn(190.0, &long)], vec![hut(name, here)]);
        assert_eq!(told(near), once, "{name}");
        let far = region(&[drawn(0.0, &long)], vec![hut(name, north(here, 190.0))]);
        assert_eq!(told(far), once, "{name}");
    }
    // It stays where the nearer one is, so that it is as near as was asked for.
    let data = data_with(vec![region(
        &[drawn(190.0, &long)],
        vec![hut("Müller Hütte", here)],
    )]);
    let found = around(&Maps::open(data.path()).unwrap(), 500.0);
    assert!(metres(found[0].at, here) < 1.0);
}

#[test]
fn two_huts_stay_two() {
    let props = [
        ("kind", Text("alpine_hut")),
        ("name", Text("Obere Hütte")),
        ("ele", Whole(1900)),
    ];
    let here = spot([2048, 2048]);
    let beside = region(&[drawn(60.0, &props)], vec![hut("Untere Hütte", here)]);
    let both = owned(&[("Untere Hütte", None), ("Obere Hütte", Some(1900))]);
    assert_eq!(told(beside), both);
    // Of one name, but too far apart.
    let apart = region(&[drawn(210.0, &props)], vec![hut("Obere Hütte", here)]);
    let both = owned(&[("Obere Hütte", None), ("Obere Hütte", Some(1900))]);
    assert_eq!(told(apart), both);
    // The word of one is only a part of a word of the other.
    let part = region(&[drawn(60.0, &props)], vec![hut("Obere Hüttenalm", here)]);
    assert_eq!(told(part).len(), 2);
    // Names without a letter are like no other.
    let odd = region(&[drawn(60.0, &props)], vec![hut("+++", here)]);
    let both = owned(&[("+++", None), ("Obere Hütte", Some(1900))]);
    assert_eq!(told(odd), both);
}

/// What is found of a restaurant with this name, the ground there being so high.
fn restaurant(name: &str, subtype: &str, ground: Option<f64>) -> Vec<(String, Option<i32>)> {
    let mut entry = entry(Kind::Poi, subtype, name, spot([2048, 2048]));
    entry.category = Some(Category::Food);
    let dem = ground.map(|metres| (3, 4, 2, heights_png(2, |_, _| metres)));
    told(Region {
        dem: dem.into_iter().collect(),
        entries: vec![entry],
        ..Region::default()
    })
}

#[test]
fn a_restaurant_with_the_name_of_a_hut_is_one_high_up() {
    let found = |name, ground| !restaurant(name, "amenity=restaurant", ground).is_empty();
    for name in [
        "Musterhütte",
        "MUSTERHUETTE",
        "Muster-Hütte am See",
        "Schutzhaus Muster",
        "Rifugio Esempio",
        "Refuge de l'Exemple",
        "Refugio Ejemplo",
    ] {
        assert!(found(name, Some(1000.0)), "{name}");
        assert!(!found(name, Some(999.0)), "{name}");
        assert!(!found(name, None), "{name}");
    }
    for name in ["Zum Hüttenwirt", "Gasthaus Muster", "Refugium", ""] {
        assert!(!found(name, Some(2000.0)), "{name}");
    }
    let cafe = restaurant("Musterhütte", "amenity=cafe", Some(2000.0));
    assert!(cafe.is_empty());
    // How high the ground is there is not what the hut says of itself.
    let hut = restaurant("Musterhütte", "amenity=restaurant", Some(2000.0));
    assert_eq!(hut, owned(&[("Musterhütte", None)]));
}

/// Whether a hut is asked for from near or from far, it is called the same.
#[test]
fn the_radius_does_not_change_a_name() {
    let props = [
        ("kind", Text("alpine_hut")),
        ("name", Text("Musterhütte am See")),
        ("ele", Whole(1900)),
    ];
    let here = spot([2048, 2048]);
    let entries = vec![hut("Musterhütte", north(here, 90.0))];
    let data = data_with(vec![region(&[drawn(110.0, &props)], entries)]);
    let maps = Maps::open(data.path()).unwrap();
    // One of the two is within 100 m, the other is not.
    for within_m in [100.0, 120.0, 500.0] {
        let found = around(&maps, within_m);
        assert_eq!(names(&found), ["Musterhütte am See"], "{within_m}");
        assert_eq!(found[0].ele, Some(1900));
    }
    assert!(around(&maps, 89.0).is_empty());
}
