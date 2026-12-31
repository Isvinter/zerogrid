//! Which photos are none for a book, by the words a model found for them.

use core_search::normalize;

/// One of them is enough. Umlauts are written both ways.
const PRIVATE: &str = "nacktheit nackt nackte nackter nackten nacktes halbnackt* nacktbild* \
    nacktfoto* nacktaufnahme* akt aktfoto* aktbild* aktaufnahme* erotik erotisch* porno* \
    intim* genital* geschlechtsteil* geschlechtsorgan* penis* vagina vulva hoden hodensack \
    scham schamhaar* schambereich* schamlippe* bruste brueste busen brustwarze* \
    gesass gesaess *unterwasche *unterwaesche unterhose* slip slips bh bhs tanga tangas \
    boxershort* bustenhalter* buestenhalter* \
    dessous lingerie *behaarung korperhaar* koerperhaar* achselhaar* brusthaar* \
    hautausschlag* ausschlag ausschlage hautrotung* hautroetung* hautkrankheit* ekzem* \
    neurodermitis wunde wunden schurfwunde* schuerfwunde* schnittwunde* platzwunde* \
    brandwunde* *narbe *narben";
/// They only end like one of these.
const HARMLESS: &str = "skiunterwasche skiunterwaesche grasnarbe grasnarben";
/// They mean a close look at somebody, unless there is a face. Hair is none.
const SKIN: &str = "haut korper koerper korperteil* koerperteil*";
/// It is a river as well, so another of these words must be there.
const BUTTOCKS: &str = "po";
const BODY: &str = "haut korper koerper korperteil* koerperteil* bauch rucken ruecken brust hufte \
    huefte huften hueften taille hintern bein beine schenkel oberschenkel hand hande haende \
    unterhemd* strumpfhose* windel windeln";
const FACE: &str = "gesicht* auge augen nase nasen mund lacheln laecheln portrat* portraet* \
    selfie* bart brille brillen";

/// Together they mean that a page was photographed, unless somebody reads it.
const BOOK: &str = "buch bucher buecher buchseite*";
const LETTERS: &str = "beschriftung* text texte seite seiten schrift";
const SOMEBODY: &str = "mensch menschen person personen leute familie* gruppe *gruppe mann \
    manner maenner frau frauen kind kinder kleinkind* baby babys junge jungen madchen maedchen \
    eltern grosseltern vater mutter oma opa";

/// Whether a photo is none for any book, by the words a model found for it, whatever else is
/// on it: it tells of somebody naked or of a wound, or is the page of a book. A child in the
/// bath tub is no such photo.
pub fn is_no_photo(words: &[String]) -> bool {
    let words: Vec<String> = words.iter().map(|word| folded(word)).collect();
    tell_of_no_photo(&words)
}

/// The same for words that are [`folded`].
pub(crate) fn tell_of_no_photo(words: &[String]) -> bool {
    let parts = || words.iter().flat_map(|word| word.split(' '));
    let has = |list: &str| parts().any(|part| fits(part, list));
    let is_private = |part| fits(part, PRIVATE) && !fits(part, HARMLESS);
    let is_page = || has(BOOK) && has(LETTERS) && !has(SOMEBODY) && !has(FACE);
    let is_naked = || has(BUTTOCKS) && has(BODY);
    parts().any(is_private) || is_naked() || (has(SKIN) && !has(FACE)) || is_page()
}

/// "E-Bike" as "ebike", "Gipfelhütte" as "gipfelhutte".
pub(crate) fn folded(word: &str) -> String {
    normalize(&word.replace('-', ""))
}

/// Whether a word is one of `patterns`; a star stands for any end or any beginning.
pub(crate) fn fits(word: &str, patterns: &str) -> bool {
    patterns.split(' ').any(|pattern| {
        if let Some(end) = pattern.strip_prefix('*') {
            word.ends_with(end)
        } else if let Some(start) = pattern.strip_suffix('*') {
            word.starts_with(start)
        } else {
            word == pattern
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(words: &str) -> bool {
        let words: Vec<String> = words.split(", ").map(str::to_owned).collect();
        is_no_photo(&words)
    }

    #[test]
    fn what_is_private_is_known_by_its_words() {
        for words in [
            "Körper, Haut, Piercing, Behaarung",
            "Frau, Nacktheit, Strand",
            "Mann, UNTERWÄSCHE",
            "Unterwaesche, Bett",
            "Dessous",
            "Gesicht, Körperhaar",
            "Körperbehaarung, Auge",
            "Arm, Hautausschlag",
            "Ausschlag, Gesicht",
            "Knie, Wunde",
            "Kind, Schürfwunde, Auge",
            "Bauch, Narbe",
            "Narben",
            "Penis",
            "weiblicher Intimbereich",
            "Genitalien, Gesicht",
            "nackte Frau",
            "Haut, Rötung",
            "Hand, Haut",
            "Körper",
            "Körperteil, Nahaufnahme",
            "Körperteile",
            "Körper, Haut, Haare",
            "Mann, Haut, blonde Haare",
            "Brüste",
            "Brueste, Gesicht",
            "Busen, Frau",
            "Brustwarze",
            "Po, Kind, Haut",
            "Po, Unterhemd",
            "Hände, Po, Lächeln",
            "Penisse",
            "Büstenhalter, Stuhl",
            "Buestenhalter",
            "Boxershorts",
            "Mann, Brusthaar",
            "Gesäß",
            "Gesaess",
            "Scham",
            "Intimrasur",
            "Akt, Schwarzweiß",
            "Aktfoto",
            "Erotik",
            "Pornografie",
            "Mann, halbnackt",
            "Unterhose, Boden",
            "Slip",
            "BH, Stuhl",
            "Tanga",
            "Lingerie, Laden",
            "Herrenunterwäsche",
            "Damenunterwaesche",
            "Brustbehaarung, Gesicht",
            "Achselhaare",
            "Ekzem, Arm",
            "Hautrötung",
            "Hautroetung",
            "Hautkrankheit",
            "Neurodermitis",
            "Operationsnarbe",
            "Operationsnarben, Knie",
        ] {
            assert!(told(words), "{words}");
        }
    }

    #[test]
    fn most_photos_of_people_are_not() {
        for words in [
            "",
            "Kind, Badewanne, Wasser",
            "Baby, Haut, Gesicht",
            "Frau, Körper, Augen",
            "Frau, Haut, Lächeln",
            "Frau, Haut, Laecheln",
            "Körper, Porträt",
            "Körper, Portraet",
            "Haut, Selfie",
            "Mann, Körper, Bart",
            "Mann, Haut, Brille",
            "Kind, Haut, Mund",
            "Mann, Bart, Haare",
            "Mädchen, Körper, Nase",
            "Kind, Strand, Badehose",
            "Himmelskörper, Mond",
            "Heizkörper, Zimmer",
            "Hautevolee, Fest",
            "Wunderkerze, Feier",
            "Wunder",
            "Nacktschnecke, Wiese",
            "Eichel, Wald",
            "Skiunterwäsche, Laden",
            "Skiunterwaesche",
            "Grasnarbe, Wiese",
            "Poster, Wand",
            "Aktivurlaub, Berg",
            "Slipanlage, Boot",
            "Post, Polen",
            "Po, Fluss, Brücke",
            "Po, Kind, Gesicht, Ufer",
        ] {
            assert!(!told(words), "{words}");
        }
    }

    #[test]
    fn the_page_of_a_book_is_no_photo_but_somebody_who_reads_is() {
        for words in [
            "Buch, Beschriftung",
            "Tisch, Buchseite, Text",
            "Buch, Seite, Papier",
            "Schrift, Buecher",
            "Hand, Buch, Text",
        ] {
            assert!(told(words), "{words}");
        }
        for words in [
            "",
            "Buch",
            "Buchseite",
            "Beschriftung, Berg",
            "Buche, Text",
            "Kind, Buch, Text",
            "Buchseite, Schrift, Oma",
            "Frau, Buch, Seite",
            "Familie, Bücher, Beschriftung",
            "Lächeln, Buch, Text",
        ] {
            assert!(!told(words), "{words}");
        }
    }
}
