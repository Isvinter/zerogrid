//! What the words tell that a model found for a photo.

use std::collections::{BTreeSet, HashMap};

use super::{DayKind, ReviewPhoto};
use crate::calendar::has_clock;
use crate::describe::Shows;
pub(super) use crate::describe::folded;
use crate::describe::{fits, tell_of_no_photo};
use crate::when::LocalTime;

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

/// Photos this close in time are of one series whatever their words are: a model has other
/// ones for the same child a moment later.
const SAME_MINUTE_MS: u64 = 60 * 1000;
/// Up to this they are if so many of ten of their words are the same. Fewer than three
/// words say too little.
const SAME_WORDS_MS: u64 = 15 * 60 * 1000;
const OF_TEN_WORDS: usize = 6;
const LEAST_WORDS: usize = 3;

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
pub(super) struct Dictionary<'a>(HashMap<&'a str, (Meaning, Kept)>);

impl<'a> Dictionary<'a> {
    /// What the words of a photo mean; `None` if it is a record, which means nothing.
    pub fn meaning(&mut self, words: &'a [String]) -> Option<Meaning> {
        let found = words.iter().map(|word| {
            let known = self.0.entry(word);
            *known.or_insert_with(|| {
                let word = folded(word);
                let meaning = word.split(' ').map(meaning_of).fold(NO_MEANING, both);
                (meaning, Kept::of(&word))
            })
        });
        let none = (NO_MEANING, Kept::default());
        let (meaning, kept) = found.fold(none, |all, one| (both(all.0, one.0), all.1.and(one.1)));
        (!kept.is_record()).then_some(meaning)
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
    are_unsuitable(photo.offer.shows, &photo.words)
}

/// The same for what a photo shows and its words.
pub(super) fn are_unsuitable(shows: Option<Shows>, words: &[String]) -> bool {
    // Each once, for there are many photos.
    let words: Vec<String> = words.iter().map(|word| folded(word)).collect();
    let of_paper = match shows {
        // The most important word is the first.
        Some(Shows::Detail) => words.iter().any(|word| is_paper(word)),
        _ => words.first().is_some_and(|word| is_paper(word)),
    };
    of_paper || tell_of_record(&words) || tell_of_no_photo(&words)
}

/// The words of a photo, each once.
pub(super) fn words_of(photo: &ReviewPhoto) -> BTreeSet<String> {
    each_once(&photo.words)
}

pub(super) fn each_once(words: &[String]) -> BTreeSet<String> {
    words.iter().map(|word| folded(word)).collect()
}

/// Whether two photos were taken so close in time that their words can tell whether they
/// show the same.
pub(super) fn may_be_same(a: LocalTime, b: LocalTime) -> bool {
    has_clock(a) && has_clock(b) && a.0.abs_diff(b.0) <= SAME_WORDS_MS
}

/// Whether two photos were taken in one minute; nobody knows it of one without a time.
pub(super) fn same_minute(a: LocalTime, b: LocalTime) -> bool {
    has_clock(a) && has_clock(b) && a.0.abs_diff(b.0) <= SAME_MINUTE_MS
}

/// Whether two photos seem to show the same, by what a model saw on them.
pub(super) fn seem_same(a: &ReviewPhoto, b: &ReviewPhoto) -> bool {
    may_be_same(a.offer.taken, b.offer.taken) && same_words(&words_of(a), &words_of(b))
}

/// The same for the words of two of one time.
pub(super) fn same_words(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    let common = a.intersection(b).count();
    let all = a.len() + b.len() - common;
    common >= LEAST_WORDS && 10 * common >= OF_TEN_WORDS * all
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

/// Of which of the lists for records a word is, or the words of a photo together.
#[derive(Clone, Copy, Default)]
struct Kept {
    sure: bool,
    phone: bool,
    /// A bit for each row.
    figures: u8,
    things: u8,
    car: u8,
}

/// The rows of [`THINGS`] a phone needs or is one with.
const OF_PAGES: u8 = 1 << 2;
const OF_SCREENS: u8 = 1 << 3;

impl Kept {
    /// Of a word that is [`folded`].
    fn of(word: &str) -> Kept {
        let has = |list: &str| word.split(' ').any(|part| fits(part, list));
        let rows = |lists: &[&str]| {
            let rows = lists.iter().zip(0..);
            rows.fold(0, |all, (list, row)| all | u8::from(has(list)) << row)
        };
        Kept {
            sure: has(SURE),
            phone: has(PHONES),
            figures: rows(&FIGURES),
            things: rows(&THINGS),
            car: rows(&CAR),
        }
    }

    fn and(self, other: Kept) -> Kept {
        Kept {
            sure: self.sure || other.sure,
            phone: self.phone || other.phone,
            figures: self.figures | other.figures,
            things: self.things | other.things,
            car: self.car | other.car,
        }
    }

    /// Whether the words together tell that somebody only kept something in mind: a
    /// screenshot, a page, or the scratches of a hired car. Whatever else is on it, a picture
    /// of a tour is no photo of one.
    fn is_record(self) -> bool {
        let figures = self.figures.count_ones();
        // With its screen it is one thing.
        let phone = self.phone
            && self.things & OF_SCREENS == 0
            && (figures > 0 || self.things & OF_PAGES != 0);
        let things = self.things.count_ones() + figures + u32::from(phone);
        self.sure || things >= 2 || self.car.count_ones() >= 2
    }
}

fn tell_of_record(words: &[String]) -> bool {
    let kept = words.iter().map(|word| Kept::of(word));
    kept.fold(Kept::default(), Kept::and).is_record()
}

#[cfg(test)]
mod tests;
