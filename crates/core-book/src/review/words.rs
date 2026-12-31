//! What the words tell that a model found for a photo.

use std::collections::HashMap;

use super::{DayKind, ReviewPhoto};
use crate::describe::Shows;
pub(super) use crate::describe::folded;
use crate::describe::{fits, is_private};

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
/// Here each row counts.
const FIGURES: [&str; 3] = [
    "statistik* diagramm* tabelle*",
    "webseite* website* internetseite*",
    "chat chats chatverlauf* chatnachricht*",
];
const THINGS: [&str; 5] = [MAPS, SIGNS, PAGES, SCREENS, PAPERS];
/// People hold them on many a photo, also beside a map or a sign, so they are a screen only
/// beside what is on one.
const PHONES: &str = "smartphone* handy handys mobiltelefon* tablet tablets";
/// On a page as on a sign, so it is no thing of its own.
const LETTERED: &str = "beschriftung*";
/// One of them is enough.
const SURE: &str = "screenshot* bildschirmfoto* bildschirmaufnahme* hohenprofil*";
/// What is photographed of a hired car, by its parts. Tyres and lamps are on bicycles as
/// well.
const CAR: [&str; 5] = [
    "nummernschild* kennzeichen autokennzeichen* kfzkennzeichen*",
    "felge felgen alufelge* radkappe* radkasten",
    "turgriff* autotur*",
    "karosserie* stossstange* kotflugel* motorhaube* aussenspiegel*",
    "kratzer lackschaden* delle dellen",
];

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
/// it.
pub(super) fn usable(photo: &ReviewPhoto) -> bool {
    photo.offer.shows != Some(Shows::Other) && !is_unsuitable(photo)
}

/// Whether its words tell that a photo is none for a book. A sign somewhere in a view does
/// no harm.
pub(super) fn is_unsuitable(photo: &ReviewPhoto) -> bool {
    // Each once, for there are many photos.
    let words: Vec<String> = photo.words.iter().map(|word| folded(word)).collect();
    let of_paper = match photo.offer.shows {
        // The most important word is the first.
        Some(Shows::Detail) => words.iter().any(|word| is_paper(word)),
        _ => words.first().is_some_and(|word| is_paper(word)),
    };
    of_paper || tell_of_record(&words) || is_private(&words)
}

/// Whether there is a page, a sign, a map or a screen on it, wherever.
pub(super) fn shows_paper(photo: &ReviewPhoto) -> bool {
    photo.words.iter().any(|word| is_paper(&folded(word)))
}

fn is_paper(folded: &str) -> bool {
    let lists = || [SURE, LETTERED].into_iter().chain(FIGURES).chain(THINGS);
    let paper = |part| lists().any(|words| fits(part, words));
    folded.split(' ').any(paper)
}

/// Whether the words together tell that somebody only kept something in mind: a
/// screenshot, a page, or the scratches of a hired car. Whatever else is on it, a picture
/// of a tour is no photo of one.
pub(super) fn is_record(photo: &ReviewPhoto) -> bool {
    let words: Vec<String> = photo.words.iter().map(|word| folded(word)).collect();
    tell_of_record(&words)
}

fn tell_of_record(words: &[String]) -> bool {
    let parts = || words.iter().flat_map(|word| word.split(' '));
    let has = |list: &str| parts().any(|part| fits(part, list));
    let count = |lists: &[&str]| lists.iter().filter(|list| has(list)).count();
    let figures = count(&FIGURES);
    // With its screen it is one thing.
    let phone = has(PHONES) && !has(SCREENS) && (figures > 0 || has(PAGES));
    has(SURE) || count(&THINGS) + figures + usize::from(phone) >= 2 || count(&CAR) >= 2
}

#[cfg(test)]
mod tests;
