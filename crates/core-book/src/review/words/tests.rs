use super::*;
use crate::describe::Shows;
use crate::review::testing::*;

fn of(words: &[&str]) -> Sense {
    let words: Vec<String> = words.iter().map(|word| word.to_string()).collect();
    sense(&words)
}

#[test]
fn words_tell_what_was_done() {
    use DayKind::*;
    for (kind, words) in [
        (
            Ski,
            "Ski Skier Skitour SKISTOCK Ski-Tour Skipiste Tourenski Langlauf Snowboard",
        ),
        (
            Climbing,
            "Klettern Klettersteig Klettergurt Steigeisen Eispickel Hochtour",
        ),
        (
            Bike,
            "Fahrrad Fahrräder Mountainbike Mountain-Bike E-Bike Rennrad Radtour Bikepacking",
        ),
        (
            Mountains,
            "Berg Berge Berghütte Gipfelkreuz gletscher Bergsteiger Hochgebirge Almhütte",
        ),
        (
            Outdoors,
            "Zelt Zeltplatz Schnee Fels Felsen Wanderweg Schlitten Kajak Kanu Skianzug",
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
        Riesenrad Motorrad Festzelt Zeltfest Alpenveilchen Wanderausstellung Felsenkeller Wasserski \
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
fn maps_pages_signs_and_screens_are_no_use() {
    let shown = |shows, words: &[&str]| {
        let mut photo = photo(1, at(date(5, 1), 600), None);
        photo.offer.shows = shows;
        photo.words = words.iter().map(|word| word.to_string()).collect();
        usable(&photo)
    };
    for word in "Landkarte Wanderkarte Buchseite Schild Straßenschild Wegweiser Bildschirm \
        Computerbildschirm Screenshot Infotafel Zeitung"
        .split_whitespace()
    {
        assert!(!shown(Some(Shows::Detail), &["Hand", word]), "{word}");
        assert!(!shown(Some(Shows::Landscape), &[word, "Berg"]), "{word}");
        // Somewhere in a view it does no harm.
        assert!(shown(Some(Shows::Landscape), &["Berg", word]), "{word}");
    }
    assert!(!shown(Some(Shows::Other), &["Berg"]));
    assert!(shown(None, &[]));
    for shows in Shows::ALL {
        let good = shows != Shows::Other;
        assert_eq!(shown(Some(shows), &["Schildkröte"]), good, "{shows:?}");
    }
}
