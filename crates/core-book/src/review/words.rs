//! What the words tell that a model found for a photo.

use std::collections::{BTreeSet, HashMap};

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

/// What only looks like a word for outdoors. In these lists words are as [`folded`]
/// makes them, and a star stands for any end or any beginning.
const ALIKE: &str = "bergwerk* bergbau* bergmann* bergleute bergbahn* bergstrasse bergkase \
    bergkirche bergamott* gipfeltreffen klettergerust* kletterpflanze* kletterrose* \
    kletterhalle* kletterturm* kletterwand* kletternetz* kletterwald* kletterpark* \
    kletterspinne* schneebesen schneekugel* schneewittchen schneeglockchen* zeltfest* \
    wanderausstellung* wanderdune* wanderzirkus* \
    felsenkeller felsenkirche";

/// They are there in summer, too.
const LIFTS: &str = "piste pisten sessellift* skilift*";
/// What is worn there tells of snow as well, but alone of nothing: it is in shops, too.
const SNOW: &str = "schnee* tiefschnee* neuschnee* pulverschnee* \
    skianzug* skijacke* skihose* skimutze* skihandschuh* skihelm* skibrille* skiunterwasche";

/// The first that fits counts.
const SENSES: [(Sense, &str); 5] = [
    (
        Sense::Outdoors(DayKind::Ski),
        "ski skis skier* skifahr* skitour* skihochtour* skipiste* skigebiet* skistock* \
            skistiefel* skischuh* skispur* skischule* skikurs* skilehrer* skipass* skiabfahrt* \
            skihang* skiausrustung* skibindung* skifell* skilauf* skilanglauf* skiurlaub* \
            skiwander* skitag* skigelande* skigruppe* skireise* \
            skiausflug* skibergsteig* tourenski* alpinski* langlauf* loipe* snowboard* \
            splitboard*",
    ),
    (
        Sense::Outdoors(DayKind::Climbing),
        "kletter* eiskletter* felskletter* hochtour* steigeisen eispickel* seilschaft* \
            abseil* boulderer bouldern",
    ),
    (
        Sense::Outdoors(DayKind::Bike),
        "fahrrad* *fahrrad *fahrrader mountainbike* rennrad* ebike* gravelbike* \
            trekkingrad* bike bikes bikepacking radtour* radfahr* radreise* radweg* \
            radhelm* radtrikot*",
    ),
    (
        Sense::Outdoors(DayKind::Mountains),
        "berg* gipfel* gletscher* gebirg* hochgebirg* alpen alpenpanorama* \
            alpenlandschaft* alpenuberquerung* alm almen almhutte* schutzhutte* skihutte* \
            felswand* felsgrat* felsgipfel* grat passhohe* lawine* schneeschuh*",
    ),
    (
        Sense::Outdoors(DayKind::Outdoors),
        "schnee* tiefschnee* neuschnee* pulverschnee* schlitten* rodel* fels* *felsen zelt* \
            *zelt *zelte camping* biwak* lagerfeuer* schlafsack* isomatte* wander* trekking* \
            kajak* kanu kanus kanutour* kanufahr* paddel* schlucht* klamm wasserfall* \
            gleitschirm* paraglid*",
    ),
];

/// They are in a city and at school as well.
const PERHAPS: &str = "rucksack* wald* fernglas trinkflasche* wiese*";

/// What shows a screen or a page and nothing else, by what it is. Of one row two words
/// say the same, so they count once.
const MAPS: &str = "karte karten *karte *karten kartenausschnitt* stadtplan* lageplan*";
const SIGNS: &str = "schild schilder *schild *schilder wegweiser* infotafel* \
    informationstafel* hinweistafel* schautafel* anzeigetafel* gedenktafel*";
const PAGES: &str = "buch bucher buchseite* buchcover zeitung* zeitschrift* text texte";
const SCREENS: &str = "*bildschirm bildschirm* monitor display displays";
const PAPERS: &str = "fahrplan* dokument* notiz* zettel brief formular* *rechnung quittung* \
    kassenbon* kassenzettel* kassenbeleg* beleg belege urkunde* ausweis* personalausweis* \
    reisepass* fuhrerschein* vertrag* scan scans";
/// Here each word counts.
const FIGURES: &str = "statistik* diagramm* tabelle* webseite* website* internetseite* chat \
    chats chatverlauf* chatnachricht*";
const THINGS: [&str; 5] = [MAPS, SIGNS, PAGES, SCREENS, PAPERS];
/// People hold them on many a photo, so alone they tell nothing; beside others they are a
/// screen.
const PHONES: &str = "smartphone* handy handys mobiltelefon* tablet tablets";
/// One of them is enough.
const SURE: &str = "screenshot* bildschirmfoto* bildschirmaufnahme* hohenprofil*";
/// What is photographed of a hired car. Tyres and lamps are on bicycles as well.
const CAR: &str = "nummernschild* kennzeichen autokennzeichen* kfzkennzeichen* karosserie* \
    turgriff* autotur* felge felgen alufelge* radkappe* radkasten stossstange* kotflugel* \
    motorhaube* aussenspiegel* kratzer lackschaden* delle dellen";

/// What is not repeated from a photo; for a doubtful word it is no loss.
const PEOPLE: &str = "person* mensch* leute mann manner* frau frauen kind kinder kindern \
    kindergruppe* junge jungen madchen* baby* kleinkind* jugendliche* erwachsene* teenager* \
    familie* paar parchen eltern* grosseltern* vater mutter papa mama sohn tochter* bruder \
    schwester* geschwister* opa oma enkel* onkel tante freund* kollege* gruppe gruppen \
    gruppenbild* gruppenfoto* *gruppe portrat* selfie* gesicht* lacheln braut* hochzeitspaar \
    wanderer* wanderin* *fahrer *fahrerin *fahrerinnen kletterer* kletterin* bergsteiger* \
    pilot* taucher* schwimmer* spazierganger* reiter reiterin* zuschauer* besucher* passant*";
const HOMES: &str = "haus zuhause daheim wohnung* wohnhaus* einfamilienhaus* reihenhaus* \
    *zimmer kuche* bad flur hausflur garten* vorgarten hof innenhof balkon* terrasse* garage* \
    carport* einfahrt* hausture* haustur* sofa* couch* esstisch* kinderbett* bett badewanne* \
    nachbar*";

/// What the words of a photo tell together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Meaning {
    /// The strongest of them.
    pub sense: Sense,
    /// Whether there is a lift or a piste, which means skiing only on a day with snow or
    /// with something else of skiing.
    pub lift: bool,
    pub snow: bool,
}

pub(super) const NO_MEANING: Meaning = Meaning {
    sense: Sense::Nothing,
    lift: false,
    snow: false,
};

/// Many photos have the same words, so each is looked up once.
#[derive(Default)]
pub(super) struct Dictionary<'a>(HashMap<&'a str, Meaning>);

impl<'a> Dictionary<'a> {
    pub fn meaning(&mut self, words: &'a [String]) -> Meaning {
        let found = words.iter().map(|word| {
            let known = self.0.entry(word);
            *known.or_insert_with(|| {
                folded(word)
                    .split(' ')
                    .map(meaning_of)
                    .fold(NO_MEANING, both)
            })
        });
        found.fold(NO_MEANING, both)
    }
}

fn both(a: Meaning, b: Meaning) -> Meaning {
    Meaning {
        sense: match b.sense.rank() < a.sense.rank() {
            true => b.sense,
            false => a.sense,
        },
        lift: a.lift || b.lift,
        snow: a.snow || b.snow,
    }
}

fn meaning_of(word: &str) -> Meaning {
    if fits(word, ALIKE) || is_festive(word) {
        return NO_MEANING;
    }
    let (lift, snow) = (fits(word, LIFTS), fits(word, SNOW));
    let mut senses = SENSES.iter();
    let sense = match senses.find(|(_, words)| fits(word, words)) {
        Some((sense, _)) => *sense,
        None if lift || snow || fits(word, PERHAPS) => Sense::Perhaps,
        None => Sense::Nothing,
    };
    Meaning { sense, lift, snow }
}

/// "Oktoberfestzelt": nobody sleeps in it.
fn is_festive(word: &str) -> bool {
    let occasions = ["fest", "hochzeit", "bier", "party", "zirkus"];
    let tent = word.split_once("zelt");
    tent.is_some_and(|(what, _)| occasions.iter().any(|occasion| what.contains(occasion)))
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
    let is_paper = |word: &String| {
        let paper = |part| [SURE, FIGURES].iter().chain(&THINGS).any(|w| fits(part, w));
        folded(word).split(' ').any(paper)
    };
    let of_paper = match photo.offer.shows {
        Some(Shows::Other) => true,
        // The most important word is the first.
        Some(Shows::Detail) => photo.words.iter().any(is_paper),
        _ => photo.words.first().is_some_and(is_paper),
    };
    !of_paper && !is_record(photo)
}

/// Whether the words together tell that somebody only kept something in mind: a
/// screenshot, a page, or the scratches of a hired car. Whatever else is on it, a picture
/// of a tour is no photo of one.
pub(super) fn is_record(photo: &ReviewPhoto) -> bool {
    let words: BTreeSet<String> = photo.words.iter().map(|word| folded(word)).collect();
    let parts = || words.iter().flat_map(|word| word.split(' '));
    let has = |list: &str| parts().any(|part| fits(part, list));
    let count = |list: &str| parts().filter(|part| fits(part, list)).count();
    let things = THINGS.iter().filter(|list| has(list)).count();
    // A screen counts once, too.
    let phone = has(PHONES) && !has(SCREENS);
    has(SURE) || things + usize::from(phone) + count(FIGURES) >= 2 || count(CAR) >= 2
}

/// Whether a word may stand in the facts of a chapter: nobody is told of whom only a
/// model saw, nor what it is like at home, and no number that nobody counted.
pub(super) fn may_be_told(word: &str) -> bool {
    let plain = word.chars().all(|c| c.is_alphabetic() || " -".contains(c));
    let private = |part: &str| fits(part, PEOPLE) || fits(part, HOMES);
    plain && !word.trim().is_empty() && !folded(word).split(' ').any(private)
}

/// "E-Bike" as "ebike", "Gipfelhütte" as "gipfelhutte".
pub(super) fn folded(word: &str) -> String {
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
