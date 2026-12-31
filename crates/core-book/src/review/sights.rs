//! Which of the things a model saw on photos are worth telling. All others are not told:
//! nothing of people, of what they wear and carry, nor of a home.

use std::collections::{HashMap, HashSet};

use super::ReviewPhoto;

/// Forms of one word are joined by a stroke.
const TOLD: &str = "\
    Nordlicht/Nordlichter Polarlicht/Polarlichter Schneefall Schneesturm Schneetreiben Nebel \
    Nebelmeer Wolkenmeer Regen Regenbogen Gewitter Blitz Hagel Raureif Eiszapfen Sonnenuntergang \
    Sonnenaufgang Abendrot Morgenrot Alpenglühen Sternenhimmel Milchstraße Mond Vollmond \
    Sonnenfinsternis \
    Rentier/Rentiere Elch/Elche Murmeltier/Murmeltiere Kuh/Kühe Kalb/Kälber Ziege/Ziegen \
    Schaf/Schafe Schafherde Lamm/Lämmer Esel Pferd/Pferde Pony/Ponys Hund/Hunde Katze/Katzen \
    Adler Geier Falke Möwe/Möwen Ente/Enten Gans/Gänse Schwan/Schwäne Storch/Störche Reiher \
    Flamingo/Flamingos Pinguin/Pinguine Pfau Eule Dohle/Dohlen Papagei/Papageien Fisch/Fische \
    Delfin/Delfine Wal/Wale Robbe/Robben Qualle/Quallen Krebs Reh/Rehe Hirsch/Hirsche \
    Gämse/Gämsen/Gams Steinbock/Steinböcke Fuchs Hase Igel Wildschwein/Wildschweine \
    Eichhörnchen Schmetterling/Schmetterlinge Libelle Schlange Eidechse/Eidechsen Salamander \
    Frosch Schildkröte/Schildkröten Schnecke Lama/Lamas Alpaka/Alpakas Schwein/Schweine \
    Kamel/Kamele Elefant/Elefanten Giraffe/Giraffen Affe/Affen Löwe Bär \
    Fjord Gletscher Gletscherspalte Eishöhle Wasserfall/Wasserfälle Bach Fluss See Bergsee \
    Stausee Meer Strand Sandstrand Küste Steilküste Klippe/Klippen Bucht Insel Lagune Quelle \
    Hafen Moor Düne/Dünen Vulkan Krater Geysir Wüste Tropfsteinhöhle Höhle Schlucht Klamm \
    Felswand Felsnadel Felsbogen Grat Gipfelkreuz Gipfelbuch Schneefeld Klettersteig Leiter \
    Biwak Biwakschachtel Zelt/Zelte Lagerfeuer Campingplatz Berghütte Alm Almhütte Steinmännchen \
    Weinberg/Weinberge Olivenbaum/Olivenbäume Olivenhain Palme/Palmen Kaktus/Kakteen \
    Blumenwiese Krokus/Krokusse Edelweiß Enzian Alpenrose/Alpenrosen Orchidee/Orchideen \
    Schneeglöckchen Pilz/Pilze Fliegenpilz Beere/Beeren Heidelbeere/Heidelbeeren \
    Erdbeere/Erdbeeren Herbstlaub Apfelbaum/Apfelbäume Kirschblüte/Kirschblüten Kirschbaum \
    Sonnenblume/Sonnenblumen Sonnenblumenfeld Lavendel Lavendelfeld Mohnblume/Mohnblumen \
    Mohnfeld Rapsfeld Heide Tulpe/Tulpen Seerose/Seerosen Mammutbaum Orangenbaum \
    Serpentine/Serpentinen Passstraße Passschild Tunnel Brücke Hängebrücke Steinbrücke \
    Holzbrücke Aquädukt Viadukt Staumauer Schleuse Kanal Windrad/Windräder Windmühle/Windmühlen \
    Wassermühle Burg Schloss Burgruine Ruine/Ruinen Festung Stadtmauer Stadttor Kirche Kloster \
    Kapelle Dom Kathedrale Basilika Moschee Synagoge Tempel Leuchtturm Aussichtsturm Glockenturm \
    Kirchturm Turm Marktplatz Altstadt Hafenstadt Brunnen Springbrunnen Amphitheater Palast \
    Pyramide Obelisk Statue Denkmal Fachwerkhaus/Fachwerkhäuser Wolkenkratzer Bergwerk Bergdorf \
    Eis Eisbecher Kuchen Torte Geburtstagskuchen Geburtstagstorte Pizza Kaiserschmarrn Waffel \
    Crêpe Germknödel Raclette Fondue Paella Zuckerwatte Lebkuchen Plätzchen Picknick Grill \
    Weihnachtsmarkt Weihnachtsbaum Christbaum Adventskranz Krippe Osterei/Ostereier Osterfeuer \
    Kürbis/Kürbisse Laterne/Laternen Feuerwerk Wunderkerze/Wunderkerzen Kerze/Kerzen Maibaum \
    Volksfest Zirkus Karussell Riesenrad Achterbahn Freizeitpark Schwimmbad Freibad Wasserrutsche \
    Spielplatz Zoo Museum Aquarium Planetarium Schneemann Iglu Sandburg Schlitten Pferdekutsche \
    Hundeschlitten Boot/Boote Segelboot/Segelboote Ruderboot Tretboot Gondel Floß Schiff/Schiffe \
    Segelschiff Kreuzfahrtschiff Fähre Kajak/Kajaks Kanu/Kanus Seilbahn Sessellift Standseilbahn \
    Zahnradbahn Zug Dampflok Dampflokomotive Straßenbahn Oldtimer Wohnmobil Traktor \
    Heißluftballon/Heißluftballons Segelflugzeug Hubschrauber";

/// A ladder with these names is one to climb. A bare "Leiter" may also be the head of
/// something, so it needs one of [`ROCK`] beside it.
const LADDERS: [&str; 3] = ["Holzleiter", "Eisenleiter", "Trittleiter"];
const LADDER: &str = "Leiter";
const ROCK: [&str; 4] = ["Fels", "Felswand", "Klettersteig", "Klettern"];

/// The words that may be told, and on how many photos of the whole year each is.
pub(super) struct Sights {
    /// By the word as [`key`] makes it, and how it is told.
    known: HashMap<String, (usize, &'static str)>,
    photos: HashMap<usize, usize>,
}

impl Sights {
    pub fn of(photos: &[ReviewPhoto]) -> Self {
        let words = TOLD.split_whitespace().enumerate();
        let known = words.flat_map(|(at, forms)| forms.split('/').map(move |w| (key(w), (at, w))));
        let mut known: HashMap<String, (usize, &str)> = known.collect();
        if let Some(ladder) = known.get(&key(LADDER)).copied() {
            known.extend(LADDERS.map(|word| (key(word), ladder)));
        }
        let mut sights = Sights {
            known,
            photos: HashMap::new(),
        };
        for photo in photos {
            for (sight, _) in sights.on(photo) {
                *sights.photos.entry(sight).or_default() += 1;
            }
        }
        sights
    }

    /// What of a photo may be told, each once: which it is, and the word for it.
    pub fn on(&self, photo: &ReviewPhoto) -> Vec<(usize, &'static str)> {
        let mut seen = HashSet::new();
        let words: Vec<String> = photo.words.iter().map(|word| key(word)).collect();
        let rock = ROCK.iter().any(|rock| words.contains(&key(rock)));
        let words = words.iter().filter(|word| rock || **word != key(LADDER));
        let words = words.filter_map(|word| self.known.get(word).copied());
        words.filter(|(sight, _)| seen.insert(*sight)).collect()
    }

    /// On how many photos of the year it is.
    pub fn times(&self, sight: usize) -> usize {
        self.photos.get(&sight).copied().unwrap_or(0)
    }
}

/// "Kühe," as "kühe". Umlauts stay: "Bar" is no "Bär".
fn key(word: &str) -> String {
    let word = word.to_lowercase().replace('ß', "ss");
    let bare = word.chars().filter(|c| c.is_alphanumeric() || *c == ' ');
    bare.collect::<String>().trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::review::testing::{at, date, photo};

    fn with(words: &[&str]) -> ReviewPhoto {
        ReviewPhoto {
            words: words.iter().map(|word| (*word).to_owned()).collect(),
            ..photo(1, at(date(5, 4), 600), None)
        }
    }

    #[test]
    fn only_what_is_worth_it_is_told() {
        let sights = Sights::of(&[]);
        let told = |word: &str| !sights.on(&with(&[word])).is_empty();
        for word in [
            "Murmeltier",
            "Kühe",
            "kühe",
            "Zelt",
            "Eisenleiter",
            "Eis",
            "Fähre",
        ] {
            assert!(told(word), "{word}");
        }
        for word in [
            "Mann",
            "Kinder",
            "Familie",
            "Wanderer",
            "Rucksack",
            "Hut",
            "Helm",
            "Fahrrad",
            "Skitour",
            "Himmel",
            "Berg",
            "Garten",
            "Sofa",
            "Treppenhaus",
            "Küche",
            "Haus",
            "",
        ] {
            assert!(!told(word), "{word}");
        }
    }

    #[test]
    fn the_word_is_told_as_it_is_in_the_list() {
        let sights = Sights::of(&[]);
        let told = |words: &[&str]| -> Vec<String> {
            let photo = with(words);
            let told = sights.on(&photo);
            told.into_iter().map(|(_, word)| word.to_owned()).collect()
        };
        assert_eq!(told(&["kühe,", " MILCHSTRASSE."]), ["Kühe", "Milchstraße"]);
        assert_eq!(told(&["Bär"]), ["Bär"]);
        for other in ["Bar", "Kuhe", "Hohle", "Mowe"] {
            assert!(told(&[other]).is_empty(), "{other}");
        }
    }

    #[test]
    fn a_ladder_is_one_to_climb() {
        let sights = Sights::of(&[]);
        let told = |words: &[&str]| -> Vec<String> {
            let photo = with(words);
            let told = sights.on(&photo);
            told.into_iter().map(|(_, word)| word.to_owned()).collect()
        };
        for word in ["Holzleiter", "Eisenleiter", "Trittleiter"] {
            assert_eq!(told(&[word]), ["Leiter"], "{word}");
        }
        // It may also be the head of something.
        assert!(told(&["Leiter", "Mann"]).is_empty());
        for rock in ["Fels", "Felswand", "Klettersteig", "Klettern"] {
            for words in [["Leiter", rock], [rock, "Leiter"]] {
                assert!(told(&words).iter().any(|w| w == "Leiter"), "{words:?}");
            }
        }
        assert_eq!(told(&["Holzleiter", "Leiter", "Fels"]), ["Leiter"]);
    }

    #[test]
    fn every_word_is_there_once() {
        let words: Vec<&str> = TOLD.split([' ', '/']).filter(|w| !w.is_empty()).collect();
        let folded: HashSet<String> = words.iter().map(|word| key(word)).collect();
        assert_eq!(folded.len(), words.len());
        assert!(TOLD.split_whitespace().count() >= 230);
    }

    #[test]
    fn forms_of_a_word_are_one() {
        let year = [with(&["Kuh", "Kühe"]), with(&["Kühe"]), with(&["See"])];
        let sights = Sights::of(&year);
        let [(cow, word)] = sights.on(&year[0])[..] else {
            panic!("not one");
        };
        assert_eq!((word, sights.times(cow)), ("Kuh", 2));
    }
}
