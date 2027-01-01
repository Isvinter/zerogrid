//! Whether somebody tells of something that was. Only then a wish makes true what it says, so
//! what is not known here tells nothing.

use super::lists::{is, starts};
use super::{first, folded, words};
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
/// Past forms in "-ste", as most others are like "die schönste".
const IN_STE: &str = "\
    bremste brauste fasste kreiste küsste musste passte raste reiste sauste speiste tanzte verpasste \
    wusste";
/// Other words in "-te" and "-ten", beside those of [`IN_T`].
const NOT_PAST: &str = "\
    achte achten arbeite arbeiten bedeuten behalten bieten bitte bitten bräuchte charmante \
    dezente dürfte elegante enthalten erhalten fehlte fehlten fette garten gestalte gestalten halte halten heute \
    hinten hätte hätten hütte hütten interessante kaputte karte karten kette konkrete kosten \
    könnte könnten leite leiten leute markante minuten mitte mitten möchte möchten müsste müssten \
    orte orten raten reiten seite seiten sollte sollten starte starten tote treten unten warte \
    warten worte worten zeiten";
/// Behind these stands no verb.
const BEFORE_OTHERS: &str = "\
    am auf aus bei beim durch für gegen im in ins mit nach ohne um unter vom von vor zu zum zur \
    etwas ganz mehr sehr so viele über";
/// Behind these only if no noun follows: "das schmeckte allen", but "das verrückte Zelt".
const ARTICLES: &str = "das dem den der des die ein eine einem einen einer eines";

/// What a participle stands with.
const HAS: &str = "habe haben habt hat";
const IS: &str = "bin ist sind";
/// Participles of those with "ist". With others it says how something is: "ist gelungen".
const BEEN: &str = "\
    angekommen aufgestanden aufgewacht eingeschlafen entstanden erschienen geblieben gefahren \
    gefallen geflogen gegangen geklettert gekommen gelandet gelaufen geradelt gereist gerissen \
    geritten gerollt gerutscht geschwommen gesegelt gesprungen gestartet gestiegen gestorben \
    gestürzt gewandert gewesen passiert umgekehrt vergangen verschwunden";
/// Participles in "-en" without "ge".
const IN_EN: &str = "\
    begonnen bekommen beschlossen bestanden bestiegen betreten empfangen erfahren überstanden \
    unterbrochen verbracht vergessen verlaufen verloren verstanden zerbrochen zerrissen";
const WITHOUT_GE: &str = "be emp ent er miss über unter ver wieder zer";
/// Words that are only built like one.
const NO_PARTICIPLES: &str = "\
    bekannt beliebt bereit bericht berühmt bestimmt gebiet gefehlt gegen gerecht gesamt gezielt überhaupt \
    verkehrt verrückt";

/// Whether there is a past form in a clause, or "hat" or "ist" with a participle.
pub fn has_past_form(clause: &str) -> bool {
    let all: Vec<&str> = words(clause).collect();
    let with = |list: &str| all.iter().any(|word| is(list, &folded(word)));
    let (has, is_there) = (with(HAS), with(IS));
    (0..all.len()).any(|at| {
        // A noun has a capital, but so has the first word.
        let small = all[at].starts_with(char::is_lowercase) || folded(all[at]) == first(clause);
        let word = folded(all[at]);
        small
            && (is_strong(&word)
                || is_weak(&all, at)
                || has && is_participle(&all, at)
                || is_there
                    && BEEN
                        .split_whitespace()
                        .any(|been| word.ends_with(&folded(been))))
    })
}

/// Whether the verb of a clause stands at its end, as in "die wir getroffen haben".
pub fn ends_with_its_verb(clause: &str) -> bool {
    let all: Vec<&str> = words(clause).collect();
    all.last().is_some_and(|last| {
        let last = folded(last);
        is(HAS, &last) || is(IS, &last) || is_strong(&last) || is_weak(&all, all.len() - 1)
    })
}

fn is_strong(word: &str) -> bool {
    let is_one = |word: &str| {
        WAS.split_whitespace().map(folded).any(|was| {
            let end = word.strip_prefix(&*was);
            end.is_some_and(|end| end.is_empty() || end == "en" || end == "n" && was.ends_with('e'))
        })
    };
    let mut prefixes = PREFIXES.split_whitespace().map(folded);
    is_one(word) || prefixes.any(|prefix| word.strip_prefix(&*prefix).is_some_and(is_one))
}

/// "regnete" and "lachten", but not "alte" and "am schönsten".
fn is_weak(all: &[&str], at: usize) -> bool {
    let word = folded(all[at]);
    let Some(stem) = word.strip_suffix("te").or(word.strip_suffix("ten")) else {
        return false;
    };
    let adjective = word.trim_end_matches('n').trim_end_matches('e');
    let Some(typed) = at.checked_sub(1).map(|before| all[before]) else {
        return false;
    };
    let before = folded(typed);
    let noun_follows = all.get(at + 1).is_some_and(|next| is_noun(next));
    stem.len() > 1
        && !is(NOT_PAST, &word)
        && !is(IN_T, adjective)
        && (!stem.ends_with('s') || starts(IN_STE, &word))
        && !is(BEFORE_OTHERS, &before)
        // "Oma kochte Suppe" and "dann kochte Oma", but not "ein paar verrückte Lieder"
        && !(noun_follows && (is(ARTICLES, &before) || !is_noun(typed) && !is_small(typed)))
}

fn is_participle(all: &[&str], at: usize) -> bool {
    let word = folded(all[at]);
    // "einen gemütlichen Ton"
    let bent = ["lichen", "igen", "samen", "baren", "ischen"];
    let noun_follows = all.get(at + 1).is_some_and(|next| is_noun(next));
    let in_en =
        word.ends_with("en") && !noun_follows && !bent.iter().any(|end| word.ends_with(end));
    let with_ge = |word: &str| word.len() > 5 && word.starts_with("ge");
    let mut prefixes = PREFIXES.split_whitespace().map(folded);
    let has_ge =
        with_ge(&word) || prefixes.any(|prefix| word.strip_prefix(&*prefix).is_some_and(with_ge));
    let without_ge = word.len() > 5 && starts(WITHOUT_GE, &word) || word.ends_with("iert");
    !is(NO_PARTICIPLES, &word)
        && (has_ge && (word.ends_with('t') || in_en)
            || without_ge && word.ends_with('t')
            || is(IN_EN, &word))
}

fn is_noun(word: &str) -> bool {
    word.starts_with(char::is_uppercase)
}
