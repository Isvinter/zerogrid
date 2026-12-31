//! Which photos are nobody's business but the user's, by the words a model found for them.

use core_search::normalize;

/// One of them is enough. Umlauts are written both ways.
const PRIVATE: &str = "nacktheit nackt nackte nackter nackten nacktes nacktbild* nacktfoto* \
    nacktaufnahme* penis vagina vulva hoden hodensack genital* geschlechtsteil* \
    geschlechtsorgan* intimbereich* intimzone* schamhaar* schambereich* schamlippe* \
    unterwasche unterwaesche dessous behaarung korperbehaarung* koerperbehaarung* \
    korperhaar* koerperhaar* hautausschlag* ausschlag ausschlage wunde wunden schurfwunde* \
    schuerfwunde* schnittwunde* platzwunde* brandwunde* narbe narben";
/// They mean a close look at somebody, unless there is a face.
const SKIN: &str = "haut korper koerper korperteil* koerperteil*";
const FACE: &str = "gesicht* auge augen haar haare nase nasen";

/// Whether the words of a photo tell of somebody naked or of a wound. It then stands in no
/// calendar and no review, whatever else is on it. A child in the bath tub is no such photo.
pub fn tell_of_private(words: &[String]) -> bool {
    let words: Vec<String> = words.iter().map(|word| folded(word)).collect();
    is_private(&words)
}

/// The same for words that are [`folded`].
pub(crate) fn is_private(words: &[String]) -> bool {
    let has = |list: &str| {
        let mut parts = words.iter().flat_map(|word| word.split(' '));
        parts.any(|part| fits(part, list))
    };
    has(PRIVATE) || (has(SKIN) && !has(FACE))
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
        tell_of_private(&words)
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
            "Mann, Haut, blonde Haare",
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
        ] {
            assert!(!told(words), "{words}");
        }
    }
}
