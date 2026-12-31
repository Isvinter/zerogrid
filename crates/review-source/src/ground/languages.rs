//! One name of a place whose name on the map is that of all languages spoken there:
//! "Esempio - Beispiel". A page has no room for all of them.

use core_search::normalize;

/// How words end that only a hut with a German name has, as [`normalize`] writes them.
const GERMAN_HUTS: [&str; 5] = ["hutte", "huette", "haus", "alm", "alpe"];

/// The names in one; those of one language stay whole, as "Garmisch-Partenkirchen".
fn parts(name: &str) -> impl Iterator<Item = &str> {
    let parts = name.split(" - ").flat_map(|part| part.split(" / "));
    parts.map(str::trim).filter(|part| !part.is_empty())
}

pub(super) fn has_several(name: &str) -> bool {
    parts(name).nth(1).is_some()
}

/// The German one if the map says which it is, else the first.
pub(super) fn one_name(name: &str, german: Option<&str>) -> String {
    if !has_several(name) {
        return name.to_owned();
    }
    let german = german.map(str::trim);
    let german = german.filter(|german| !german.is_empty() && !has_several(german));
    let one = german.or_else(|| parts(name).next());
    one.unwrap_or(name).to_owned()
}

/// Of a hut the map does not say which one is German, but it can be heard.
pub(super) fn name_of_hut(name: &str) -> String {
    let german = parts(name).find(|part| is_german_hut(part));
    one_name(name, german)
}

pub(super) fn is_german_hut(name: &str) -> bool {
    let name = normalize(name);
    let mut words = name.split(' ');
    words.any(|word| GERMAN_HUTS.iter().any(|end| word.ends_with(end)))
}
