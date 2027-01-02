//! Names of settlements that no text of a model may say, even if a note has them.

use std::fmt;

use core_search::normalize;

use super::names;

/// What stands before the short name of a settlement, and after it.
const BEFORE: [&str; 2] = ["bad", "markt"];
const AFTER: [&str; 9] = ["am", "an", "im", "in", "bei", "ob", "vor", "a", "b"];
const HYPHENS: [char; 3] = ['-', '\u{2010}', '\u{2011}'];
/// What a part of a double name says beside the words that are ordinary ones anyway.
const NO_PART: [&str; 9] = [
    "baden", "bahnhof", "hinter", "hohen", "mittel", "nieder", "schloss", "siedlung", "vorder",
];
/// A shorter part of a double name is too often something else.
const PART: usize = 4;
/// Behind these an ordinary word is a name, as it has no article: "nach Berg".
const TO: [&str; 9] = [
    "nach", "in", "bei", "von", "bis", "ab", "aus", "vor", "über",
];
/// Shorter ones are not bent: "Kind" is no "Kinder".
const LONG: usize = 5;

/// The names for one text.
pub(crate) struct Unsaid(Vec<Name>);

struct Name {
    /// As the map or the user would write it.
    told: String,
    /// All that counts as it, each in folded words.
    forms: Vec<Vec<String>>,
    /// Whether it is also an ordinary word.
    ordinary: bool,
}

impl Unsaid {
    #[cfg(test)]
    pub const fn nothing() -> Unsaid {
        Unsaid(Vec::new())
    }

    /// Those of the `names` that are not in the `allowed` text.
    pub fn of(names: &[String], allowed: &str) -> Unsaid {
        let allowed: Vec<String> = words(allowed).map(|(_, folded)| folded).collect();
        let mut all: Vec<Name> = Vec::new();
        for told in names.iter().flat_map(|name| short_names(name)) {
            if all.iter().any(|name| name.told == told) {
                continue;
            }
            let mut forms = forms(&told);
            forms.retain(|form| !allowed.windows(form.len()).any(|part| part == form));
            let ordinary = matches!(&forms[..], [form, ..] if form.len() == 1)
                && names::is_ordinary(&told.to_lowercase());
            if !forms.is_empty() {
                all.push(Name {
                    told,
                    forms,
                    ordinary,
                });
            }
        }
        Unsaid(all)
    }

    /// Without those that an `own` text of the user names as a place.
    pub fn but_in(mut self, own: &str) -> Unsaid {
        let own: Vec<(&str, String)> = words(own).collect();
        self.0.retain_mut(|name| {
            let mut forms = std::mem::take(&mut name.forms);
            forms.retain(|form| !name.stands(form, &own));
            name.forms = forms;
            !name.forms.is_empty()
        });
        self
    }

    /// Those that somebody typed, maybe without capitals.
    pub fn typed_in(&self, text: &str) -> Vec<String> {
        let all = self.all_in(&text.to_uppercase());
        all.into_iter().map(str::to_owned).collect()
    }

    /// The first of them that a text says.
    pub fn in_it(&self, text: &str) -> Option<String> {
        self.all_in(text).into_iter().next().map(str::to_owned)
    }

    pub fn all_in(&self, text: &str) -> Vec<&str> {
        let words: Vec<(&str, String)> = words(text).collect();
        let said = self.0.iter().filter(|name| name.is_in(&words));
        said.map(|name| name.told.as_str()).collect()
    }
}

impl Name {
    fn is_in(&self, words: &[(&str, String)]) -> bool {
        self.forms.iter().any(|form| self.stands(form, words))
    }

    /// Whether one of its forms stands there as the name of a place.
    fn stands(&self, form: &[String], words: &[(&str, String)]) -> bool {
        let behind_to = |at: usize| at > 0 && TO.contains(&&*words[at - 1].0.to_lowercase());
        let mut places = self.places_of(form, words);
        places.any(|at| !self.ordinary || behind_to(at))
    }

    fn places_of(&self, form: &[String], words: &[(&str, String)]) -> impl Iterator<Item = usize> {
        (0..words.len()).filter(move |at| {
            let part = words.get(*at..at + form.len());
            // "eben" is not Eben.
            part.is_some_and(|part| {
                part.iter().map(|(_, folded)| folded).eq(form)
                    && part[0].0.starts_with(|c: char| !c.is_lowercase())
            })
        })
    }
}

/// Each word as it stands there and folded.
fn words(text: &str) -> impl Iterator<Item = (&str, String)> {
    let within = |c: char| c.is_alphanumeric() || ('\u{300}'..='\u{36f}').contains(&c);
    let words = text
        .split(move |c| !within(c))
        .filter(|word| !word.is_empty());
    words.map(|word| match normalize(word) {
        folded if folded == "sankt" => (word, "st".to_owned()),
        folded => (word, folded),
    })
}

/// A name and what people make of it: "Heimdorf am See" and "Heimdorf".
fn short_names(name: &str) -> Vec<String> {
    let name = name.split('(').next().unwrap_or_default();
    // In two languages each is a whole one.
    let names = name.split(['/', '–']).flat_map(|name| name.split(" - "));
    let names: Vec<&str> = names.collect();
    let sides: Vec<&str> = names.iter().flat_map(|name| name.split('—')).collect();
    let parts = sides.iter().flat_map(|side| parts_of(side));
    let whole = [&[name], &names[..], &sides].concat();
    let parts = whole.into_iter().map(str::to_owned).chain(parts);
    let mut all = Vec::new();
    for part in parts {
        let mut words: Vec<&str> = part.split_whitespace().collect();
        all.push(words.join(" "));
        let is = |list: &[&str], word: &str| {
            list.contains(&word.trim_end_matches('.').to_lowercase().as_str())
        };
        if words.len() > 1 && is(&BEFORE, words[0]) {
            words.remove(0);
            all.push(words.join(" "));
        }
        let end = words.iter().skip(1).position(|word| is(&AFTER, word));
        if let Some(end) = end {
            all.push(words[..=end].join(" "));
        }
    }
    all.retain(|name| name.chars().filter(|c| c.is_alphanumeric()).count() > 1);
    all
}

/// The parts of a double name that are names by themselves: of "Alt-Heimdorf" only the last.
fn parts_of(name: &str) -> Vec<String> {
    // Without the saint it is a first name.
    let name = ["St.", "Sankt", "Saint"]
        .iter()
        .fold(name.to_owned(), |name, saint| {
            name.replace(&format!("{saint}-"), &format!("{saint} "))
        });
    let parts: Vec<&str> = name.split(HYPHENS).map(str::trim).collect();
    if parts.len() == 1 {
        return Vec::new();
    }
    let is_name = |part: &&str| {
        let lower = part.to_lowercase();
        part.chars().filter(|c| c.is_alphabetic()).count() >= PART
            && part.starts_with(char::is_uppercase)
            && !names::is_ordinary(&lower)
            && !NO_PART.contains(&&*lower)
    };
    parts
        .into_iter()
        .filter(is_name)
        .map(str::to_owned)
        .collect()
}

/// The name itself first, then as "Heimdorfs" and "Heimdorfer".
fn forms(name: &str) -> Vec<Vec<String>> {
    let own: Vec<String> = words(name).map(|(_, folded)| folded).collect();
    let mut all = vec![own.clone()];
    if let Some((last, first)) = own.split_last()
        && last.chars().count() >= LONG
    {
        all.extend(["s", "er"].map(|end| [first, &[format!("{last}{end}")]].concat()));
    }
    all
}

impl fmt::Debug for Unsaid {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_tuple("Unsaid").field(&self.0.len()).finish()
    }
}

#[cfg(test)]
mod tests;
