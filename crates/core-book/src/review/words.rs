//! What the words tell that a model found for a photo.

use core_search::normalize;

use super::{DayKind, ReviewPhoto};
use crate::describe::Shows;

/// How much a photo speaks for a day outdoors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Sense {
    Outdoors(DayKind),
    /// Only beside others that do.
    Perhaps,
    Nothing,
}

/// Words as [`folded`] makes them. A star stands for any end or any beginning. The
/// first that fits counts, so what only looks alike comes first.
const SENSES: [(Sense, &str); 8] = [
    (
        Sense::Nothing,
        "skizz* skispr* bergwerk* bergbau* bergmann* bergleute bergbahn* bergstrasse \
            bergkase bergkirche gipfeltreffen klettergerust* kletterpflanze* \
            kletterrose* kletterhalle* kletterturm* kletterwand* kletternetz* \
            kletterwald* kletterpark* kletterspinne* schneebesen schneekugel* \
            schneewittchen zeltfest* wanderausstellung* wanderdune* felsenkeller \
            felsenkirche",
    ),
    // What is worn in the snow makes nobody a skier.
    (
        Sense::Outdoors(DayKind::Outdoors),
        "skianzug* skijacke* skihose* skimutze* skihandschuh* skiunterwasche",
    ),
    // A lift and a hut are there in summer, too.
    (Sense::Outdoors(DayKind::Mountains), "skilift* skihutte*"),
    (
        Sense::Outdoors(DayKind::Ski),
        "ski* tourenski* alpinski* langlauf* snowboard* splitboard*",
    ),
    (
        Sense::Outdoors(DayKind::Climbing),
        "kletter* eiskletter* felskletter* hochtour* steigeisen eispickel* \
            seilschaft* abseil* boulderer bouldern",
    ),
    (
        Sense::Outdoors(DayKind::Bike),
        "fahrrad* mountainbike* rennrad* ebike* gravelbike* trekkingrad* bike bikes \
            bikepacking radtour* radfahr* radreise* radweg* radhelm* radtrikot*",
    ),
    (
        Sense::Outdoors(DayKind::Mountains),
        "berg* gipfel* gletscher* gebirg* hochgebirg* alpen alpenpanorama* \
            alpenlandschaft* alpenuberquerung* alm almen almhutte* schutzhutte* \
            felswand* felsgrat* felsgipfel* grat passhohe* lawine* schneeschuh*",
    ),
    (
        Sense::Outdoors(DayKind::Outdoors),
        "schnee* schlitten* rodel* fels* zelt* camping* biwak* lagerfeuer* \
            schlafsack* isomatte* wander* trekking* kajak* kanu kanus kanutour* \
            kanufahr* paddel* schlucht* klamm wasserfall* gleitschirm* paraglid*",
    ),
];

/// They are in a city and at school as well.
const PERHAPS: &str = "rucksack* wald* fernglas trinkflasche* wiese*";

/// Maps, pages, signs and screens.
const PAPER: &str = "karte karten *karte *karten stadtplan* fahrplan* lageplan* \
    buch bucher buchseite* buchcover zeitung* zeitschrift* dokument* text texte \
    notiz* zettel brief formular* tabelle* diagramm* *rechnung quittung* schild \
    schilder *schild *schilder wegweiser* infotafel* *bildschirm screenshot* monitor \
    informationstafel* hinweistafel* schautafel* anzeigetafel* bildschirm* display";

/// The strongest of its words.
pub(super) fn sense(words: &[String]) -> Sense {
    let mut best = Sense::Nothing;
    for word in words {
        for word in folded(word).split(' ') {
            let found = sense_of(word);
            if found.rank() < best.rank() {
                best = found;
            }
        }
    }
    best
}

fn sense_of(word: &str) -> Sense {
    let senses = SENSES.iter();
    let sense = senses
        .filter(|(_, words)| fits(word, words))
        .map(|(sense, _)| *sense);
    let perhaps = fits(word, PERHAPS).then_some(Sense::Perhaps);
    sense.chain(perhaps).next().unwrap_or(Sense::Nothing)
}

impl Sense {
    /// The lowest wins.
    fn rank(self) -> u8 {
        match self {
            Sense::Outdoors(kind) => kind.rank(),
            Sense::Perhaps => u8::MAX - 1,
            Sense::Nothing => u8::MAX,
        }
    }
}

/// Whether a photo may be of use on a page, as far as is known before anybody looks at
/// it. A sign somewhere in a view does no harm.
pub(super) fn usable(photo: &ReviewPhoto) -> bool {
    let is_paper = |word: &String| fits(&folded(word), PAPER);
    match photo.offer.shows {
        Some(Shows::Other) => false,
        // The most important word is the first.
        Some(Shows::Detail) => !photo.words.iter().any(is_paper),
        _ => !photo.words.first().is_some_and(is_paper),
    }
}

/// "E-Bike" as "ebike", "Gipfelhütte" as "gipfelhutte".
fn folded(word: &str) -> String {
    normalize(&word.replace('-', ""))
}

fn fits(word: &str, patterns: &str) -> bool {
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
mod tests;
