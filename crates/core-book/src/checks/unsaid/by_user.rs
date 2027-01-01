//! What the user says of where home is.

use super::{Name, Unsaid, words};
use crate::checks;
use crate::checks::wished::{folded, taken_apart, typed_as};

/// Who wants one of these out means each place that tells where home is.
const HOME: &str = "\
    adresse daheim dorf heim heimat heimatort ort orte orten ortes ortsname ortsnamen stadt \
    startort wohne wohnen wohnort wohnt zuhause";
/// Who says one of these beside a place does not want to read it: "Ich habe Angst, dass
/// jemand von Heimdorf liest", "Das mit Heimdorf war ein Fehler".
const PRIVATE: &str = "\
    angst blöd datenschutz doof fehler fremde fremden genervt geschützt gestört jemand schützen \
    sorge störte";
/// What is said of a part of the text is not said of the place in it.
const PART_OF_IT: &str = "absatz abschnitt passage satz stelle sätze teil";

impl Unsaid {
    /// The user may say where home is, in the `own` text or in a `wish`, but surely: in a
    /// sentence that leaves something out a place stays unsaid, whoever else names it, and so
    /// does one that a wish names without telling of it or ordering it.
    pub fn by_user(mut self, near_home: &[String], own: &str, wish: &str) -> Unsaid {
        let of_own: Vec<(&str, String)> = words(own).collect();
        self.release(|name, form| name.stands(form, &of_own));
        let has = |sentence: &str, list: &str| {
            let mut all = checks::words(sentence).map(folded);
            all.any(|word| list.split_whitespace().any(|other| folded(other) == word))
        };
        let (closed, open): (Vec<_>, Vec<_>) = taken_apart(wish)
            .into_iter()
            .partition(|sentence| sentence.leaves_out || has(&sentence.text, PRIVATE));
        let wanted = open
            .iter()
            .filter(|sentence| !has(&sentence.text, PART_OF_IT));
        let wanted: Vec<Vec<(&str, String)>> = wanted
            .flat_map(|sentence| sentence.wanted())
            .map(|clause| words(clause).collect())
            .collect();
        let is_wanted =
            |name: &Name, form: &[String]| wanted.iter().any(|clause| name.is_typed(form, clause));
        self.release(is_wanted);
        let is_held = |name: &Name| {
            closed.iter().any(|sentence| {
                name.is_named(&sentence.text)
                    || has(&sentence.text, HOME)
                    || at_home(&sentence.text)
            }) || !name.ordinary
                && open.iter().any(|sentence| name.is_named(&sentence.text))
                && !name.forms.iter().any(|form| is_wanted(name, form))
        };
        let mut held = Unsaid::of(near_home, "").0;
        held.retain(is_held);
        self.0
            .retain(|name| held.iter().all(|held| held.told != name.told));
        self.0.extend(held);
        self
    }

    /// Without the forms of names that may be said.
    fn release(&mut self, may_be_said: impl Fn(&Name, &[String]) -> bool) {
        self.0.retain_mut(|name| {
            let forms = std::mem::take(&mut name.forms);
            let stays = |form: &Vec<String>| !may_be_said(name, form);
            let forms = forms.into_iter().filter(stays).collect();
            name.forms = forms;
            !name.forms.is_empty()
        });
    }
}

/// "zu Hause"
fn at_home(sentence: &str) -> bool {
    let all: Vec<String> = words(sentence).map(|(_, word)| word).collect();
    all.windows(2).any(|two| two == ["zu", "hause"])
}

impl Name {
    /// As [`Name::stands`], but somebody in a hurry types no capitals.
    fn is_typed(&self, form: &[String], words: &[(&str, String)]) -> bool {
        let is_there = |part: &[(&str, String)]| part.iter().map(|(_, word)| word).eq(form);
        self.stands(form, words) || !self.ordinary && words.windows(form.len()).any(is_there)
    }

    /// Whether a sentence names it, also typed in a hurry.
    fn is_named(&self, sentence: &str) -> bool {
        let all: Vec<String> = words(sentence).map(|(_, word)| word).collect();
        self.forms.iter().any(|form| match &form[..] {
            [one] if one.len() > 4 => all.iter().any(|word| typed_as(word, one)),
            form => all.windows(form.len()).any(|part| part == form),
        })
    }
}

#[cfg(test)]
mod tests;
