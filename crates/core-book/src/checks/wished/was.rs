//! Whether somebody tells of something that was. What is not known here is only not missed in a
//! text.

use super::lists::{is, starts};
use super::{folded, words};
use crate::checks::chapter::IN_T;
use crate::checks::small::is_small;

/// Past forms that do not end in "-te", without the ending of "gingen" and "wurden".
const WAS: &str = "\
    aß bat befahl begann bekam blies blieb brach briet empfing entstand fand fiel fing flog floss \
    fraß fror fuhr gab galt ging goss half hielt hieß hing hob kam kroch lag lief lieh ließ litt \
    lud nahm pfiff rann rief riss ritt roch sah sang sank saß schien schlief schlug schmolz schob \
    schoss schrie schrieb schwamm schwieg sprach sprang stach stahl stand starb stieg stieß stritt \
    tat traf trank trat trieb trug vergaß verlor verschwand war warf wich wog wuchs wurde wusch \
    zog";
/// As in "losging" and "verging".
const PREFIXES: &str = "\
    ab an auf aus be bei da dabei dazu durch ein ent entlang er fest fort heim her heraus herein \
    herum hin hinauf hinein hinunter los mit nach nieder statt um unter über ver vor vorbei weg \
    weiter wieder zer zu zurück zusammen";
/// Other words in "-te" and "-ten", beside those of [`IN_T`].
const NOT_PAST: &str = "\
    arbeiten beachten bedeuten berichten betrachten bieten bitte bitten dürfte enthalten garten \
    gestalten größte größten halten heute hinten hütte hütten karte karten kette kosten könnte \
    könnten leute minuten mitte möchten müsste orte reiten seite seiten sollte sollten starten \
    umgestalten unten warten worte zeiten";
/// Behind these stands no verb.
const BEFORE_OTHERS: &str = "\
    am auf aus bei beim dem den der des die durch ein eine einem einen einer etwas für ganz gegen \
    im in ins mehr mit nach ohne paar sehr so um und unter viele vom von vor zu zum zur über";

/// What a participle stands with, also as it is spoken.
const WITH: &str = "bin hab habe haben habs habt ham hat hats is ist sind";
/// What begins one without "ge".
const WITHOUT_GE: &str = "be emp ent er miss über unter ver wieder zer";
/// Words that are only built like one, beside those of [`NOT_PAST`].
const NO_PARTICIPLES: &str = "\
    beiden bekannt beliebt bereit bericht berühmt besten bestimmt ersten gebiet genießen gerecht \
    gesamt gezielt überhaupt verkehrt verrückt verschieden";

/// Whether there is a past form in a sentence, "hat" or "ist" with a participle, or one right
/// behind a thing: "Kette gerissen".
pub fn has_past_form(sentence: &str) -> bool {
    let all: Vec<&str> = words(sentence).collect();
    let is_with = all.iter().any(|word| is(WITH, &folded(word)));
    (0..all.len()).any(|at| {
        // A noun has a capital, but so has the first word.
        let is_verb = at == 0 || !is_noun(all[at]);
        // "Lustiger geschrieben"
        let is_thing = |word: &str| is_noun(word) && !is_small(word) && !word.ends_with("er");
        let of_it = at > 0 && is_thing(all[at - 1]);
        let word = folded(all[at]);
        // "Die Freude verstärken" tells nothing.
        let is_done = || word.ends_with('t') || has_ge(&word);
        is_verb
            && (is_strong(&word)
                || is_weak(&all, at)
                || (is_with || of_it && is_done()) && is_participle(&word))
    })
}

/// "war", "waren", and as it is spoken "warn" and "wars".
fn is_strong(word: &str) -> bool {
    let is_one = |word: &str| {
        let mut was = WAS.split_whitespace().map(folded);
        was.any(|was| {
            let end = word.strip_prefix(&*was);
            end.is_some_and(|end| matches!(end, "" | "en" | "n" | "s"))
        })
    };
    is_one(word) || without_prefix(word).any(is_one)
}

/// "regnete" and "lachten", but not "alte" and "am schönsten".
fn is_weak(all: &[&str], at: usize) -> bool {
    let word = folded(all[at]);
    let stem = word.strip_suffix("te").or(word.strip_suffix("ten"));
    let (Some(stem), Some(before)) = (stem, at.checked_sub(1)) else {
        return false;
    };
    let before = folded(all[before]);
    let adjective = word.trim_end_matches('n').trim_end_matches('e');
    (!stem.ends_with('s') || stem.ends_with("ss"))
        && !is(NOT_PAST, &word)
        && !is(IN_T, adjective)
        && !is(BEFORE_OTHERS, &before)
}

fn is_participle(word: &str) -> bool {
    let begins = has_ge(word) || starts(WITHOUT_GE, word) || word.ends_with("iert");
    let ends = word.ends_with('t') || word.ends_with("en");
    // Not "erst" and "gegen".
    let is_none = is(NO_PARTICIPLES, word) || is(NOT_PAST, word);
    word.len() > 5 && begins && ends && !is_none
}

/// "gerissen" and "mitgebracht"
fn has_ge(word: &str) -> bool {
    word.starts_with("ge") || without_prefix(word).any(|it| it.starts_with("ge"))
}

/// What is left of a word behind each start that it may have, as in "losging".
fn without_prefix(word: &str) -> impl Iterator<Item = &str> {
    let prefixes = PREFIXES.split_whitespace();
    prefixes.filter_map(|prefix| word.strip_prefix(&*folded(prefix)))
}

fn is_noun(word: &str) -> bool {
    word.starts_with(char::is_uppercase)
}
