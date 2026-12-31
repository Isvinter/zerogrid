//! One name of a place whose name on the map is that of all languages spoken there:
//! "Esempio - Beispiel". A page has no room for all of them.

use core_search::normalize;

/// How words end that only a hut with a German name has, as [`normalize`] writes them.
const GERMAN_HUTS: [&str; 5] = ["hutte", "huette", "haus", "alm", "alpe"];
/// And how the German names of peaks and passes end.
const GERMAN_PEAKS: [&str; 16] = [
    "spitze", "spitz", "kopf", "kofel", "kogel", "joch", "horn", "scharte", "turm", "kanzel",
    "wand", "stein", "berg", "eck", "sattel", "pass",
];

/// What a part of a mountain is called in Italian, if a direction or a number is with it.
const SUMMITS: [&str; 5] = ["cima", "punta", "vetta", "anticima", "pilastro"];
const DIRECTIONS: [&str; 38] = [
    "nord",
    "sud",
    "sued",
    "est",
    "ost",
    "ovest",
    "west",
    "nordest",
    "nordost",
    "nordovest",
    "nordwest",
    "sudest",
    "sudost",
    "suedost",
    "sudovest",
    "sudwest",
    "suedwest",
    "n",
    "s",
    "e",
    "o",
    "w",
    "ne",
    "no",
    "nw",
    "se",
    "so",
    "sw",
    "settentrionale",
    "meridionale",
    "orientale",
    "occidentale",
    "centrale",
    "principale",
    "mezzo",
    "media",
    "mitte",
    "di",
];
const ROMAN: [&str; 10] = ["i", "ii", "iii", "iv", "v", "vi", "vii", "viii", "ix", "x"];

/// The names in one; those of one language stay whole, as "Garmisch-Partenkirchen".
fn parts(name: &str) -> impl Iterator<Item = &str> {
    let parts = name.split(" - ").flat_map(|part| part.split(" / "));
    parts.map(str::trim).filter(|part| !part.is_empty())
}

fn has_several(name: &str) -> bool {
    parts(name).nth(1).is_some()
}

fn first(name: &str) -> String {
    parts(name).next().unwrap_or(name).to_owned()
}

/// Whether the name of a town may be of several languages; then the map is asked.
pub(super) fn may_have_several(name: &str) -> bool {
    has_several(name) || name.contains('/')
}

/// The German one, else the first if one of `others`, its names in single languages,
/// tells that the parts are of several. Else it is one name, as "Musterstadt - Süd".
pub(super) fn name_of_town<'a>(
    name: &str,
    german: Option<&str>,
    mut others: impl Iterator<Item = &'a str>,
) -> String {
    // Where the map has none it gives the whole name.
    let german = german.map(str::trim).filter(|german| !german.is_empty());
    let german = german.filter(|german| *german != name && !has_several(german));
    if has_several(name) {
        let is_part = |other: &str| parts(name).any(|part| part == other.trim());
        return match german {
            Some(german) => german.to_owned(),
            None if others.any(is_part) => first(name),
            None => name.to_owned(),
        };
    }
    // Without spaces the parts may be anything.
    let german = german.filter(|german| name.split('/').any(|part| part.trim() == *german));
    german.unwrap_or(name).to_owned()
}

/// Of a hut the map does not say which one is German, but it can be heard.
pub(super) fn name_of_hut(name: &str) -> String {
    let german = parts(name).find(|part| is_german_hut(part));
    german.map_or_else(|| first(name), str::to_owned)
}

pub(super) fn is_german_hut(name: &str) -> bool {
    let name = normalize(name);
    let mut words = name.split(' ');
    words.any(|word| GERMAN_HUTS.iter().any(|end| word.ends_with(end)))
}

/// Of a peak or a pass, `name` being the German one if the map has one.
pub(super) fn name_of_peak(name: &str) -> String {
    // The west summit is not the summit.
    if parts(name).skip(1).any(is_side_summit) {
        return name.to_owned();
    }
    let is_german = |part: &&str| {
        let part = normalize(part);
        GERMAN_PEAKS.iter().any(|end| part.ends_with(end))
    };
    let mut german = parts(name).filter(is_german);
    match (german.next(), german.next()) {
        (Some(german), None) => german.to_owned(),
        _ => first(name),
    }
}

/// Whether it only says which part of a mountain is meant: "Westgipfel", "Cima Nord",
/// "Anticima" or "2".
fn is_side_summit(part: &str) -> bool {
    let part = normalize(part);
    let words: Vec<&str> = part.split(' ').collect();
    if words.iter().any(|word| word.ends_with("gipfel")) || part == "anticima" {
        return true;
    }
    // Also "I° Pilastro".
    let mut which = words
        .iter()
        .filter(|word| !SUMMITS.contains(word))
        .peekable();
    let is_number = |word: &str| {
        let digits = !word.is_empty() && word.chars().all(|c| c.is_ascii_digit());
        digits || ROMAN.contains(&word)
    };
    let tells = |word: &str| DIRECTIONS.contains(&word) || is_number(word);
    which.peek().is_some() && which.all(|word| tells(word))
}
