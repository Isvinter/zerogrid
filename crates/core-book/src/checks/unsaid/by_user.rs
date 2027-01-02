//! What the user says of where home is.

use super::{Name, Unsaid, words};
use crate::checks::wished::{
    clauses, first, folded, has, is, is_question, leaves_out, sentences, typed_as,
};

/// Who wants one of these out means each place that tells where home is.
const HOME: &str = "\
    adresse daheim dorf hause heim heimat heimatort ort orte orten ortes ortsname ortsnamen stadt \
    startort wohne wohnen wohnort wohnt zuhause";
/// What an order for a place begins or ends with.
const ORDERS: &str = "\
    beginne beschreib beschreibe ergänz ergänze erwähn erwähne erzähl erzähle mehr nenn nenne \
    schreib schreibe";
const AT_ITS_END: &str = "beginnen beschreiben ergänzen erwähnen erzählen nennen vorkommen";
/// The only small words that may stand in it beside the place.
const BESIDE: &str = "\
    am auch bei bis bitte darf das dem den der die doch du gern gerne im in kannst könntest mal \
    mehr nach noch ruhig soll sollte über und vom von zu zum zur";
/// Beside an order with one of these the place may be meant to be called something else.
const AGAINST: &str = "\
    aber allgemein allgemeiner als anders besser eher einfach es für heißen heißt ihn jedoch \
    lieber nenn nenne nennen nur obwohl sag sage sagen schreib schreibe schreiben sondern \
    stattdessen";
const QUOTES: [char; 6] = ['\'', '"', '„', '“', '»', '«'];

impl Unsaid {
    /// The user may say where home is: in the `own` text, or with a plain order in a `wish`
    /// that has nothing against it. Else a place that the wish names stays unsaid, whoever
    /// else names it: who tells of it may be saying why it is to be hidden.
    pub fn by_user(mut self, near_home: &[String], own: &str, wish: &str) -> Unsaid {
        let of_own: Vec<(&str, String)> = words(own).collect();
        self.0.retain_mut(|name| {
            let mut forms = std::mem::take(&mut name.forms);
            forms.retain(|form| !name.stands(form, &of_own));
            name.forms = forms;
            !name.forms.is_empty()
        });
        let sentences = sentences(wish);
        let (out, rest): (Vec<_>, Vec<_>) = sentences.iter().partition(|one| leaves_out(one));
        let home_is_out = out.iter().any(|one| has(one, HOME));
        let in_doubt =
            !out.is_empty() || wish.contains(QUOTES) || rest.iter().any(|one| is_question(one));
        let orders = |name: &&Name| {
            let is_plain = |sentence: &String| {
                let all = clauses(sentence);
                let at = all.iter().position(|clause| name.is_ordered(clause));
                // What is no order may say how: "Erwähne Heimdorf, allerdings verfremdet".
                at.is_some_and(|at| all[at + 1..].iter().all(|next| is(ORDERS, &first(next))))
            };
            let mut others = sentences.iter().flat_map(|one| clauses(one));
            let is_against = |clause: String| {
                !name.is_ordered(&clause) && (has(&clause, AGAINST) || has(&clause, HOME))
            };
            !in_doubt && sentences.iter().any(is_plain) && !others.any(is_against)
        };
        let all = Unsaid::of(near_home, "").0;
        let ordered = all.iter().filter(orders).map(|name| name.told.clone());
        let ordered: Vec<String> = ordered.collect();
        for name in all {
            let is = |word: &str| word == name.told;
            // With "Heimdorf am See" also "Heimdorf".
            let is_ordered = ordered.iter().any(|one| is(one) || one.split(' ').any(is));
            let is_named = name.is_named(wish) && !(name.ordinary && out.is_empty());
            if is_ordered || is_named || home_is_out {
                self.0.retain(|other| other.told != name.told);
                if !is_ordered {
                    self.0.push(name);
                }
            }
        }
        self
    }
}

impl Name {
    /// "Beginne in Heimdorf", but neither "Beginne nach Heimdorf" nor "Nenne Heimdorf Musterau".
    fn is_ordered(&self, clause: &str) -> bool {
        let all: Vec<(&str, String)> = words(clause).collect();
        let form = &self.forms[0];
        // Somebody in a hurry types no capitals.
        let is_it = |part: &[(&str, String)]| part.iter().map(|(_, word)| word).eq(form);
        let Some(begin) = all.windows(form.len()).position(is_it) else {
            return false;
        };
        let end = begin + form.len();
        let may_stand = |at: usize| {
            let word = folded(all[at].0);
            let is_name = at > 0 && all[at].0.starts_with(char::is_uppercase);
            let counted_up = || all[end..at].iter().any(|(_, word)| word == "und");
            let mut lists = [ORDERS, AT_ITS_END, BESIDE].into_iter();
            lists.any(|list| is(list, &word)) || is_name && (at < begin || counted_up())
        };
        let last = all.last().map(|(word, _)| folded(word)).unwrap_or_default();
        (is(ORDERS, &first(clause)) || is(AT_ITS_END, &last))
            && (0..begin).chain(end..all.len()).all(may_stand)
            && !(has(clause, "beginne beginnen") && has(clause, "nach"))
            && (!self.ordinary || self.stands(form, &all))
    }

    /// Whether a wish names it, also typed in a hurry.
    fn is_named(&self, wish: &str) -> bool {
        let all: Vec<String> = words(wish).map(|(_, word)| word).collect();
        self.forms.iter().any(|form| match &form[..] {
            [one] if one.len() > 4 => all.iter().any(|word| typed_as(word, one)),
            form => all.windows(form.len()).any(|part| part == form),
        })
    }
}

#[cfg(test)]
mod tests;
