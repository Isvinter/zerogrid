//! What the user says of where home is.

use super::{Name, TO, Unsaid, words};
use crate::checks;
use crate::checks::wished::{folded, told_apart, typed_as};

/// Beside [`TO`], in a wish: "die Fahrt durch Heimdorf", "bitte mit Heimdorf".
const ALSO_TO: [&str; 6] = ["durch", "hinter", "mit", "richtung", "um", "zwischen"];
/// How somebody asks for a place without such a word: "Erwähne Heimdorf".
const ASKED: [&str; 6] = [
    "beschreib",
    "beton",
    "ergänz",
    "erwähn",
    "erzähl",
    "vorkomm",
];
/// Who wants one of these out means each place that tells where home is.
const HOME: &str = "\
    adresse daheim dorf heim heimat heimatort ort orte orten ortes ortsname ortsnamen stadt \
    startort wohne wohnen wohnort wohnt zuhause";
/// Who says one of these beside a place does not want to read it: "Ich habe Angst, dass
/// jemand von Heimdorf liest".
const PRIVATE: &str = "angst datenschutz fremde fremden geschuetzt jemand schuetzen sorge";

impl Unsaid {
    /// Those that the user names as a place in the `own` text or asks for in a `wish` may be
    /// said as well. Those that the wish wants out may not, whoever else names them.
    pub fn by_user(mut self, near_home: &[String], own: &str, wish: &str) -> Unsaid {
        self.release(own, Name::stands);
        let is_private = |sentence: &str| {
            let mut all = checks::words(sentence).map(folded);
            all.any(|word| PRIVATE.split_whitespace().any(|other| other == word))
        };
        let all = told_apart(wish).into_iter();
        let (silent, told): (Vec<_>, Vec<_>) =
            all.partition(|(sentence, out)| *out || is_private(sentence));
        for (sentence, _) in &told {
            let asks = checks::words(sentence).map(folded).any(|word| {
                let mut asked = ASKED.iter();
                asked.any(|start| word.starts_with(&folded(start)))
            });
            // What is neither a place by its look nor asked for may be anything.
            self.release(sentence, if asks { Name::stands } else { Name::is_behind });
        }
        let out = |name: &Name| silent.iter().any(|(sentence, _)| name.is_meant(sentence));
        let out: Vec<Name> = Unsaid::of(near_home, "")
            .0
            .into_iter()
            .filter(out)
            .collect();
        self.0
            .retain(|name| out.iter().all(|out| out.told != name.told));
        self.0.extend(out);
        self
    }

    /// Without the names whose forms stand in a text as `is_there` says.
    fn release(&mut self, text: &str, is_there: Stands) {
        let words: Vec<(&str, String)> = words(text).collect();
        self.0.retain_mut(|name| {
            let forms = std::mem::take(&mut name.forms);
            let stays = |form: &Vec<String>| !is_there(name, form, &words);
            let forms = forms.into_iter().filter(stays).collect();
            name.forms = forms;
            !name.forms.is_empty()
        });
    }
}

/// Whether a form of a name stands as a place among the words of a text.
type Stands = fn(&Name, &[String], &[(&str, String)]) -> bool;

impl Name {
    /// As in "Los ging es in Heimdorf".
    fn is_behind(&self, form: &[String], words: &[(&str, String)]) -> bool {
        self.places_of(form, words).any(|at| {
            let before = at
                .checked_sub(1)
                .map(|before| words[before].0.to_lowercase());
            before.is_some_and(|before| {
                TO.contains(&&*before) || !self.ordinary && ALSO_TO.contains(&&*before)
            })
        })
    }

    /// Whether a sentence that leaves something out may mean it, also in small letters, typed
    /// in a hurry or as "wo wir wohnen".
    fn is_meant(&self, sentence: &str) -> bool {
        let all: Vec<String> = words(sentence).map(|(_, word)| word).collect();
        let named = |form: &Vec<String>| match &form[..] {
            [one] if one.len() > 4 => all.iter().any(|word| typed_as(word, one)),
            form => all.windows(form.len()).any(|part| part == form),
        };
        let mut said = checks::words(sentence).map(folded);
        self.forms.iter().any(named)
            || said.any(|word| HOME.split_whitespace().any(|home| home == word))
            || all.windows(2).any(|two| two == ["zu", "hause"])
    }
}

#[cfg(test)]
mod tests;
