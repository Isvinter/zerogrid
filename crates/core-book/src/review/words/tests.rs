use super::*;
use crate::describe::Shows;
use crate::review::testing::*;

fn of(words: &[&str]) -> Sense {
    meaning(words).sense
}

fn meaning(words: &[&str]) -> Meaning {
    let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    Dictionary::default().meaning(&words).unwrap()
}

#[test]
fn words_tell_what_was_done() {
    use DayKind::*;
    for (kind, words) in [
        (
            Ski,
            "Ski Skier Skitour SKISTOCK Ski-Tour Skipiste Skifahrerin Skigebiet Skistiefel Tourenski Loipe Snowboard",
        ),
        (
            Climbing,
            "Klettern Klettersteig Klettergurt Steigeisen Eispickel Hochtour",
        ),
        (
            Bike,
            "Fahrrad Fahrräder Kinderfahrrad Mountainbike Mountain-Bike E-Bike Rennrad Radtour Bikepacking",
        ),
        (
            Mountains,
            "Berg Berge Berghütte Gipfelkreuz gletscher Bergsteiger Hochgebirge Almhütte",
        ),
        (
            Outdoors,
            "Zelt Zeltplatz Schnee Fels Felsen Wanderweg Schlitten Kajak Kanu Tiefschnee Neuschnee Pulverschnee Igluzelt Sandsteinfelsen",
        ),
    ] {
        for word in words.split(' ') {
            assert_eq!(of(&[word]), Sense::Outdoors(kind), "{word}");
        }
    }
}

#[test]
fn words_that_only_look_alike_tell_nothing() {
    let words = "Skizze Skizzenbuch Skisprungschanze Bergwerk Bergbau Seilbahn Weinberg \
        Klettergerüst Kletterpflanze Kletterhalle Schneebesen Schneekugel Kanüle Radio Radieschen \
        Riesenrad Motorrad Festzelt Oktoberfestzelt Hochzeitszelt Bierzeltgarnitur Bierzelt Partyzelt Zeltfest Skipper Skiff Skinny Skin Skink \
        Skihalle Schneeglöckchen Bergamotte Wanderzirkus Alpenveilchen Wanderausstellung Felsenkeller Wasserski \
        Husky Whisky Haus Himmel Mann";
    for word in words.split_whitespace() {
        assert_eq!(of(&[word]), Sense::Nothing, "{word}");
    }
    assert_eq!(of(&[]), Sense::Nothing);
}

#[test]
fn the_kind_that_goes_first_wins() {
    use DayKind::*;
    let mut words = vec!["Zelt", "Berg", "Fahrrad", "Klettern", "Ski"];
    for kind in [Ski, Climbing, Bike, Mountains, Outdoors] {
        assert_eq!(of(&words), Sense::Outdoors(kind));
        words.pop();
    }
    assert_eq!(of(&["Rucksack"]), Sense::Perhaps);
    assert_eq!(of(&["Rucksack", "Zelt"]), Sense::Outdoors(Outdoors));
}

#[test]
fn a_lift_is_a_sign_of_skiing_only_beside_others() {
    let says = |word: &str| {
        let means = meaning(&[word]);
        (means.lift, means.snow)
    };
    for word in ["Piste", "Sessellift", "Skilift"] {
        assert_eq!((of(&[word]), says(word)), (Sense::Perhaps, (true, false)));
    }
    for word in ["Schnee", "Neuschnee", "Schneeschuhe"] {
        assert_eq!(says(word), (false, true), "{word}");
    }
    // What is worn in the snow is one of snow, but makes nobody a skier.
    for word in ["Skihelm", "Skianzug", "Skibrille"] {
        assert_eq!((of(&[word]), says(word)), (Sense::Perhaps, (false, true)));
    }
    assert_eq!(says("Schneeglöckchen"), (false, false));
}

#[test]
fn maps_pages_signs_and_screens_are_no_use() {
    let shown = |shows, words: &[&str]| {
        let mut photo = photo(1, at(date(5, 1), 600), None);
        photo.offer.shows = shows;
        photo.words = words.iter().map(|word| word.to_string()).collect();
        usable(&photo)
    };
    for word in "Landkarte Wanderkarte Buchseite Schild Straßenschild Wegweiser Bildschirm \
        Computerbildschirm Screenshot Infotafel Zeitung Offenes-Buch \
        Dokument Rechnung Kassenbon Kassenzettel Quittung Reisepass Urkunde Bildschirmfoto"
        .split_whitespace()
        .map(|word| word.replace("Offenes-", "Offenes "))
    {
        let word = word.as_str();
        assert!(!shown(Some(Shows::Detail), &["Hand", word]), "{word}");
        assert!(!shown(Some(Shows::Landscape), &[word, "Berg"]), "{word}");
        // Somewhere in a view it does no harm, but for those that are surely none.
        let sure = ["Screenshot", "Bildschirmfoto"].contains(&word);
        let seen = shown(Some(Shows::Landscape), &["Berg", word]);
        assert_eq!(seen, !sure, "{word}");
    }
    assert!(!shown(Some(Shows::Other), &["Berg"]));
    assert!(shown(None, &[]));
    for shows in Shows::ALL {
        let good = shows != Shows::Other;
        assert_eq!(shown(Some(shows), &["Schildkröte"]), good, "{shows:?}");
    }
}

#[test]
fn pictures_of_a_screen_and_of_a_hired_car_are_no_use() {
    let shown = |shows, words: &str| {
        let mut photo = photo(1, at(date(5, 1), 600), None);
        photo.offer.shows = Some(shows);
        photo.words = words.split(' ').map(str::to_owned).collect();
        let is_record = Dictionary::default().meaning(&photo.words).is_none();
        (usable(&photo), is_record)
    };
    for shows in Shows::ALL {
        for words in [
            "Fahrradtour Berg Screenshot",
            "Fahrradtour Bildschirmfoto",
            "Berg Route Höhenprofil",
            "Radtour Smartphone Statistik",
            "Radtour Handy Webseite",
            "Auto Kratzer Stoßstange",
            "Mann Smartphone Bildschirm Karte",
            "Berg Display Karte",
            "Mann Webseite Chat",
            "Berg Dokument Karte",
            "Auto Karosserie Nummernschild",
            "Auto Türgriff Felge",
        ] {
            assert_eq!(shown(shows, words), (false, true), "{shows:?} {words}");
        }
    }
    // One thing alone, also by two names, may well be somewhere in a view.
    for shows in [Shows::Landscape, Shows::People] {
        for words in [
            "Mann Smartphone Berg",
            "Frau Berg Smartphone Bildschirm",
            "Berg Wegweiser Schild",
            "Kind Buch Bilderbuch Bücher",
            "Berg Auto Nummernschild",
            "Berg Fahrrad Felge",
            "Schloss Chateau Statue",
            "Berg Diagramm Tabelle",
            "Mann Chat Chatverlauf",
            "Frau Webseite Internetseite",
            "Auto Nummernschild Kennzeichen",
            "Fahrrad Felge Radkappe",
            "Auto Türgriff Autotür",
            "Auto Motorhaube Kotflügel",
            "Mann Smartphone Karte Berg",
            "Frau Handy Wegweiser",
        ] {
            assert_eq!(shown(shows, words), (true, false), "{shows:?} {words}");
        }
    }
}

#[test]
fn what_is_private_or_a_page_is_no_use() {
    let mut photo = photo(1, at(date(5, 1), 600), None);
    for shows in [None, Some(Shows::People), Some(Shows::Landscape)] {
        photo.offer.shows = shows;
        photo.words = ["Körper", "Haut", "Piercing"].map(str::to_owned).into();
        assert!(!usable(&photo));
        photo.words = ["Tisch", "Buch", "Schrift"].map(str::to_owned).into();
        assert!(!usable(&photo));
        photo.words = ["Kind", "Badewanne"].map(str::to_owned).into();
        assert!(usable(&photo));
    }
}
