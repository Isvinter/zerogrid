//! Where people speak several languages, a map has all names of a place in one.

use super::*;

/// The names within 500 m of the middle of [`TILE`].
fn told(region: Region) -> Vec<String> {
    let data = data_with(vec![region]);
    let found = around(&Maps::open(data.path()).unwrap(), 500.0);
    found.into_iter().map(|place| place.name).collect()
}

/// A village in the index, and what the map says of places there.
fn town(name: &str, on_map: &[(&str, &str)]) -> String {
    let props: Vec<_> = on_map
        .iter()
        .map(|(name, german)| [("name", Text(name)), ("name_de", Text(german))])
        .collect();
    let spots: Vec<Spot> = props
        .iter()
        .map(|props| ([2000, 2000], &props[..]))
        .collect();
    let mut told = told(Region {
        basemap: vec![(14, TILE.0, TILE.1, tile_of("place", &spots))],
        entries: vec![village(name, spot([2048, 2048]))],
        ..Region::default()
    });
    assert_eq!(told.len(), 1);
    told.remove(0)
}

#[test]
fn a_town_has_its_german_name() {
    let long = "Esempio - Beispiel - Ejemplo";
    assert_eq!(town(long, &[(long, "Beispiel")]), "Beispiel");
    assert_eq!(
        town(long, &[("Anderswo", "Woanders"), (long, "Beispiel")]),
        "Beispiel"
    );
    // It may be written in another way.
    assert_eq!(
        town(
            "Sankt Muster - San Modello",
            &[("Sankt Muster - San Modello", "St. Muster")]
        ),
        "St. Muster"
    );
}

#[test]
fn a_town_without_a_german_name_has_its_first() {
    let long = "Esempio - Beispiel";
    assert_eq!(town(long, &[]), "Esempio");
    assert_eq!(town(long, &[(long, long)]), "Esempio");
    assert_eq!(town(long, &[(long, " ")]), "Esempio");
    assert_eq!(town("Esempio / Beispiel", &[]), "Esempio");
}

#[test]
fn a_name_of_one_language_stays_whole() {
    for name in [
        "Muster-Beispielkirchen",
        "Muster–Beispiel",
        "Muster/Beispiel",
        "Dorf (Muster)",
        "-",
    ] {
        assert_eq!(town(name, &[(name, "Anders")]), name);
    }
}

#[test]
fn a_peak_has_one_name() {
    let of = |name, german| {
        let props = [
            ("class", Text("peak")),
            ("name", Text(name)),
            ("name_de", Text(german)),
        ];
        told(Region::peaks(&[([2048, 2048], &props)]))
    };
    assert_eq!(
        of("Monte Esempio - Beispielspitze", "Beispielspitze"),
        ["Beispielspitze"]
    );
    assert_eq!(
        of("Kogel - Monte Esempio", "Kogel - Monte Esempio"),
        ["Kogel"]
    );
    assert_eq!(of("Kogel / Monte Esempio", ""), ["Kogel"]);
}

#[test]
fn a_hut_has_its_german_name() {
    let index = |name| {
        told(Region {
            entries: vec![hut(name, spot([2048, 2048]))],
            ..Region::default()
        })
    };
    for (name, one) in [
        ("Rifugio Esempio - Musterhütte", "Musterhütte"),
        (
            "Rifugio Esempio - Muster Hütte am See - Utia",
            "Muster Hütte am See",
        ),
        ("Rifugio Esempio - Musterhaus", "Musterhaus"),
        ("Malga Esempio - Musteralm", "Musteralm"),
        ("Rifugio Esempio - Schutzhaus Muster", "Schutzhaus Muster"),
        ("Musterhütte - Rifugio Esempio", "Musterhütte"),
        ("Rifugio Esempio - Refuge", "Rifugio Esempio"),
    ] {
        assert_eq!(index(name), [one]);
    }
}

/// Also if only the other one has a height.
#[test]
fn a_hut_keeps_its_german_name_when_two_become_one() {
    let props = [
        ("kind", Text("alpine_hut")),
        ("name", Text("Rifugio Esempio")),
        ("ele", Whole(2306)),
    ];
    let data = data_with(vec![Region {
        outdoor: vec![(
            14,
            TILE.0,
            TILE.1,
            tile_of("poi", &[([2048, 2048], &props)]),
        )],
        entries: vec![hut("Musterhütte - Rifugio Esempio", spot([2048, 2060]))],
        ..Region::default()
    }]);
    let found = around(&Maps::open(data.path()).unwrap(), 500.0);
    assert_eq!(names(&found), ["Musterhütte"]);
    assert_eq!(found[0].ele, Some(2306));
}
