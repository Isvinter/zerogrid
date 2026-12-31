//! Where people speak several languages, a map has all names of a place in one.

use super::*;

/// The names within 500 m of the middle of [`TILE`].
fn told(region: Region) -> Vec<String> {
    let data = data_with(vec![region]);
    let found = around(&Maps::open(data.path()).unwrap(), 500.0);
    found.into_iter().map(|place| place.name).collect()
}

/// A village in the index, and what the map says of places there.
fn town_with(name: &str, on_map: &[&[(&str, &str)]]) -> String {
    let props = on_map.iter().map(|props| {
        let props = props.iter().map(|(key, value)| (*key, Text(value)));
        props.collect::<Vec<_>>()
    });
    let props: Vec<_> = props.collect();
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

/// Name and German name are all the map says.
fn town(name: &str, on_map: &[(&str, &str)]) -> String {
    let on_map = on_map.iter();
    let on_map = on_map.map(|(name, german)| [("name", *name), ("name_de", *german)]);
    let on_map: Vec<_> = on_map.collect();
    let on_map: Vec<&[(&str, &str)]> = on_map.iter().map(|props| &props[..]).collect();
    town_with(name, &on_map)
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

/// The first, if the map says that the parts are of several languages. What it has not in
/// German it calls by its whole name in `name_de`.
#[test]
fn a_town_without_a_german_name_has_its_first() {
    for long in ["Beispiel - Esempio", "Beispiel / Esempio"] {
        let with =
            |key, value| town_with(long, &[&[("name", long), ("name_de", long), (key, value)]]);
        for key in ["name:it", "name:sl", "name:fr", "name_it"] {
            assert_eq!(with(key, "Esempio"), "Beispiel", "{key}");
        }
        assert_eq!(with("name:it", long), long);
        assert_eq!(with("name:ru", "Пример"), long);
        assert_eq!(with("class", "Esempio"), long);
        // It says nothing of languages, or does not know the town.
        assert_eq!(town(long, &[(long, long)]), long);
        assert_eq!(town(long, &[(long, " ")]), long);
        assert_eq!(town(long, &[]), long);
    }
}

/// Without spaces it may be something else, as "Musterdorf/Kreis Beispiel".
#[test]
fn a_town_with_a_slash_has_the_german_part() {
    let name = "Beispiel/Esempio";
    assert_eq!(town(name, &[(name, "Beispiel")]), "Beispiel");
    assert_eq!(
        town("Esempio/Beispiel", &[("Esempio/Beispiel", "Beispiel")]),
        "Beispiel"
    );
    assert_eq!(town(name, &[(name, "Anders")]), name);
    assert_eq!(town(name, &[(name, name)]), name);
    assert_eq!(town(name, &[]), name);
}

#[test]
fn a_name_of_one_language_stays_whole() {
    for name in [
        "Muster-Beispielkirchen",
        "Muster–Beispiel",
        "Dorf (Muster)",
        "-",
    ] {
        assert_eq!(town(name, &[(name, "Anders")]), name);
    }
}

/// A peak or a pass of the map.
fn peak_of(class: &str, name: &str, german: &str) -> String {
    let props = [
        ("class", Text(class)),
        ("name", Text(name)),
        ("name_de", Text(german)),
    ];
    let mut told = told(Region::peaks(&[([2048, 2048], &props)]));
    assert_eq!(told.len(), 1);
    told.remove(0)
}

#[test]
fn a_peak_has_one_name() {
    let of = |name, german| peak_of("peak", name, german);
    let long = "Monte Esempio - Muster";
    assert_eq!(of(long, "Muster"), "Muster");
    assert_eq!(of(long, long), "Monte Esempio");
    assert_eq!(of(long, ""), "Monte Esempio");
    assert_eq!(of("Muster / Monte Esempio", ""), "Muster");
    assert_eq!(of("Muster/Esempio", "Muster/Esempio"), "Muster/Esempio");
}

#[test]
fn a_german_peak_is_known_by_its_ending() {
    for name in [
        "Beispielspitze",
        "Beispielspitz",
        "Musterkopf",
        "Musterkofel",
        "Kleiner Kogel",
        "Musterjoch",
        "Beispielhorn",
        "Musterscharte",
        "Musterturm",
        "Musterkanzel",
        "Weiße Wand",
        "Musterstein",
        "Musterberg",
        "Mustereck",
        "Mustersattel",
        "Musterpass",
    ] {
        for class in ["peak", "saddle"] {
            let long = format!("Monte Esempio - {name}");
            assert_eq!(peak_of(class, &long, &long), name);
        }
    }
    // Of two nobody knows which one is meant; the one the map calls German goes before.
    let two = "Musterberg - Beispielspitze";
    assert_eq!(peak_of("peak", two, two), "Musterberg");
    assert_eq!(peak_of("peak", "Musterberg - Esempio", "Muster"), "Muster");
}

/// Half a summit is not the summit.
#[test]
fn a_side_summit_keeps_its_whole_name() {
    for name in [
        "Zuckerhütl - Westgipfel",
        "Monte Vallecetta - Cima Nord",
        "Beispielspitze - Hauptgipfel",
        "Beispielspitze - Mittlerer Gipfel",
        "Monte Esempio - Beispielspitze - Ostgipfel",
        "Monte Esempio - Punta Sud-Ovest",
        "Monte Esempio - Vetta Orientale",
        "Monte Esempio - Anticima",
        "Monte Esempio - Anticima Est",
        "Monte Esempio - Pilastro 2",
        "Monte Esempio - Cima III",
        "Parei dl'Cir - I° Pilastro",
        "Monte Esempio / Cima di Mezzo",
        "Beispielspitze - Nord",
        "Beispielspitze - NW",
        "Beispielspitze - 2",
    ] {
        assert_eq!(peak_of("peak", name, name), name);
    }
    // These are names of their own.
    for name in ["Cima Esempio", "Punta Nordica", "Nordkette", "Cima"] {
        let long = format!("Muster - {name}");
        assert_eq!(peak_of("peak", &long, &long), "Muster");
    }
    // One German name still goes before.
    assert_eq!(
        peak_of("peak", "Esempio - Westgipfel", "Kleiner Muster"),
        "Kleiner Muster"
    );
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
