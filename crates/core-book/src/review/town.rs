//! Whether the photos of a day show a town or the sea rather than the mountains behind.

use std::collections::HashMap;

use crate::describe::{fits, folded};

// Written as the lists of `words`. A village is in the mountains as well, so it is no word
// of town: one by the sea has a word of that.
const TOWN: &str = "stadt stadte stadtbild stadtansicht* stadtblick stadtpanorama* \
    stadtlandschaft* stadtzentrum stadtmauer* stadttor* stadtplatz* stadtrundgang* \
    stadtbummel altstadt* innenstadt* grossstadt* hauptstadt* skyline hochhaus* \
    wolkenkratzer* kuppel kuppeln dom dome domplatz kathedrale* basilika* platz platze \
    marktplatz* rathausplatz* dorfplatz* gasse gassen altstadtgasse* ort";
const SEA: &str = "meer meere meerblick meeresblick* meeresbucht* meeresufer mittelmeer* \
    nordsee* ostsee* kuste* steilkuste* felskuste* felsenkuste* hafen hafenstadt* \
    hafenpromenade* hafenbecken hafenmauer* hafenviertel fischerhafen yachthafen \
    fischerdorf* strand strande strandpromenade* sandstrand* kiesstrand* felsstrand* \
    bucht buchten felsbucht* felsenbucht* boot boote bootsfahrt* fischerboot* segelboot* \
    motorboot* ausflugsboot*";

/// Who walks there.
const WALK: &str = "wanderer wanderin wanderinnen wandern wanderung* wanderweg* \
    wanderpfad* wandergruppe* wanderschuh* wanderstock* wanderrucksack* rucksack rucksacke \
    kustenweg* kustenpfad* kustenwanderweg* bergweg* bergpfad*";
/// It is a walk only beside the coast or a hill.
const WAY: &str = "weg wege pfad pfade";
const BESIDE: &str = "kuste* steilkuste* felskuste* felsenkuste* berg berge";

/// What most of a day was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mostly {
    /// Town or sea, and nobody walked far.
    Town,
    /// The same with a walk.
    Walk,
    Neither,
}

/// What a word, or a photo with several, has of each list.
#[derive(Clone, Copy, Default)]
struct Sight {
    town: bool,
    walk: bool,
    way: bool,
    beside: bool,
}

impl Sight {
    fn of(word: &str) -> Sight {
        let word = folded(word);
        let has = |list| word.split(' ').any(|part| fits(part, list));
        Sight {
            town: has(TOWN) || has(SEA),
            walk: has(WALK),
            way: has(WAY),
            beside: has(BESIDE),
        }
    }

    fn and(self, other: Sight) -> Sight {
        Sight {
            town: self.town || other.town,
            walk: self.walk || other.walk,
            way: self.way || other.way,
            beside: self.beside || other.beside,
        }
    }
}

/// Many photos have the same words, so each is looked up once.
#[derive(Default)]
pub(super) struct Sights<'a>(HashMap<&'a str, Sight>);

impl<'a> Sights<'a> {
    /// By the words of each photo of the day.
    pub fn mostly(&mut self, photos: impl IntoIterator<Item = &'a [String]>) -> Mostly {
        let (mut all, mut town, mut walk) = (0, 0, 0);
        for words in photos {
            let seen = words.iter().map(|word| {
                let known = self.0.entry(word);
                *known.or_insert_with(|| Sight::of(word))
            });
            let seen = seen.fold(Sight::default(), Sight::and);
            all += 1;
            town += usize::from(seen.town);
            walk += usize::from(seen.walk || (seen.way && seen.beside));
        }
        match all > 0 && 2 * town >= all {
            true if 3 * walk >= all => Mostly::Walk,
            true => Mostly::Town,
            false => Mostly::Neither,
        }
    }
}
