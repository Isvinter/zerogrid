//! What made a chapter special, for the models that write and check its text. Dates and
//! sums are printed beside the text, so no sums are in here.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use time::Date;

use super::german::{height, period};
use super::nouns::{doing, number};
use super::telling::{Telling, TellingDay, Towns, is_long, last_day};
use super::{ChapterKind, DayKind, PlaceKind, ReviewTour};
use crate::texts::day_and_month;
use crate::write::{MARKS, cut, one_line, says_something, without_marks};

/// Of more a text would be a list.
const DAYS: usize = 6;
/// So many places and words are enough for a text, and so is one note.
const LEAST_THINGS: usize = 2;
/// Of a day.
const PLACES: usize = 4;
const WORDS: usize = 3;
const NOTES: usize = 3;
const NOTE_CHARS: usize = 500;
/// So many photos of a day have to show it: a model may be wrong about one.
const PHOTOS_OF_WORD: usize = 2;
/// A pass below it is no more than a hill.
const HIGH_PASS_M: i32 = 1_200;
/// Before what the user wrote of the whole chapter.
const KEYWORDS: &str = "Stichworte: ";

/// One line for each fact, days in the order of time, what the user wrote between marks.
/// Empty if there is too little to make a text of.
pub(super) fn chapter_facts(telling: &Telling) -> String {
    let Some((first, last)) = telling.period() else {
        return String::new();
    };
    let days = day_lines(telling);
    let keywords = cut(&clean(telling.keywords), NOTE_CHARS);
    let has_keywords = says_something(&keywords);
    let things = days.iter().map(|day| day.places.len() + day.seen.len());
    let has_notes = days.iter().any(|day| !day.notes.is_empty());
    if !has_keywords && !has_notes && things.sum::<usize>() < LEAST_THINGS {
        return String::new();
    }
    let how = match telling.kind {
        ChapterKind::Journey => ", eine Reise".to_owned(),
        _ if first == last => ", ein Tag".to_owned(),
        _ if telling.is_one_tour() => ", eine Tour".to_owned(),
        // Nobody would count its days as single ones.
        _ if telling.tours().into_iter().any(is_long) => String::new(),
        _ => format!(", {} einzelne Tage", telling.days.len()),
    };
    let mut facts = vec![format!("Zeit: {}{how}", period(first, last))];
    if telling.kind == ChapterKind::Journey {
        let days = (last - first).whole_days() + 1;
        facts.push(format!("Dauer: {}", span(days.unsigned_abs() as usize)));
    }
    facts.extend(mostly(telling));
    if has_keywords {
        facts.push(format!("{KEYWORDS}{}", marked(&keywords)));
    }
    facts.extend(chosen(days));
    facts.join("\n")
}

/// The keywords in what [`chapter_facts`] gave, empty if there are none.
pub(super) fn keywords_in(facts: &str) -> &str {
    let mut lines = facts.lines();
    let line = lines.find_map(|line| line.strip_prefix(KEYWORDS));
    line.unwrap_or_default()
}

/// "zwei Tage", "knapp eine Woche", "gut zwei Wochen"
fn span(days: usize) -> String {
    let weeks = |n: usize| match n {
        1 => "eine Woche".to_owned(),
        n => format!("{} Wochen", number(n)),
    };
    match (days / 7, days % 7) {
        (0, 1) => "ein Tag".to_owned(),
        (0, 2..=5) => format!("{} Tage", number(days)),
        (n, 0) if n > 0 => weeks(n),
        (n, 6) => format!("knapp {}", weeks(n + 1)),
        (n, 1..=3) if n > 0 => format!("gut {}", weeks(n)),
        _ => format!("{days} Tage"),
    }
}

/// How long after the day told before; `None` if it is the next one, or long ago.
fn later(days: i64) -> Option<String> {
    Some(match days {
        2..=6 => format!("{} Tage später", number(days as usize)),
        7 => "eine Woche später".to_owned(),
        8..=11 => "gut eine Woche später".to_owned(),
        12..=13 => "knapp zwei Wochen später".to_owned(),
        14 => "zwei Wochen später".to_owned(),
        15..=20 => "gut zwei Wochen später".to_owned(),
        _ => return None,
    })
}

/// "Vor allem: mit dem Rad; auch: Wanderung", by the number of days.
fn mostly(telling: &Telling) -> Option<String> {
    let mut all: Vec<(&str, usize)> = Vec::new();
    for day in &telling.days {
        let mut today = BTreeSet::new();
        let what = kinds(day).into_iter().filter_map(doing);
        for what in what.filter(|what| today.insert(*what)) {
            match all.iter_mut().find(|(known, _)| *known == what) {
                Some((_, days)) => *days += 1,
                None => all.push((what, 1)),
            }
        }
    }
    all.sort_by_key(|(_, days)| std::cmp::Reverse(*days));
    let mut all = all.into_iter().map(|(what, _)| what);
    let first = all.next()?;
    let others: Vec<&str> = all.take(2).collect();
    Some(match others.is_empty() {
        true => format!("Vor allem: {first}"),
        false => format!("Vor allem: {first}; auch: {}", others.join(", ")),
    })
}

/// What was done on a day, first what it is called by.
fn kinds(day: &TellingDay) -> Vec<DayKind> {
    let tours = day.tours.iter().map(|tour| DayKind::Tour(tour.activity));
    let flown = (!day.flights.is_empty()).then_some(DayKind::Flight);
    [day.what].into_iter().chain(tours).chain(flown).collect()
}

/// A day, by its parts.
struct Line {
    date: Date,
    /// The last day of all tours until then.
    ends: Date,
    doing: Vec<String>,
    places: Vec<String>,
    most: Vec<&'static str>,
    seen: Vec<String>,
    notes: Vec<String>,
    /// How much it has to tell.
    weight: usize,
}

impl Line {
    /// Whether it tells more than any day of its kind.
    fn is_special(&self) -> bool {
        !(self.places.is_empty() && self.seen.is_empty() && self.notes.is_empty())
    }

    /// `before` is the day until which the line before told.
    fn told(&self, before: Option<Date>) -> String {
        let later = before.and_then(|before| later((self.date - before).whole_days()));
        let later = later.map(|later| format!(" ({later})")).unwrap_or_default();
        let mut parts = Vec::new();
        parts.extend((!self.doing.is_empty()).then(|| self.doing.join(", ")));
        parts.extend(self.places.iter().cloned());
        parts.extend(self.most.iter().map(|most| (*most).to_owned()));
        parts
            .extend((!self.seen.is_empty()).then(|| format!("zu sehen: {}", self.seen.join(", "))));
        parts.extend(self.notes.iter().cloned());
        format!("{}{later}: {}", day_and_month(self.date), parts.join("; "))
    }
}

fn day_lines(telling: &Telling) -> Vec<Line> {
    let mut seen = seen(telling);
    let (farthest, steepest) = telling.most();
    let mut told = BTreeSet::new();
    let mut ends = Date::MIN;
    let days = telling.days.iter().enumerate();
    let lines = days.map(|(at, day)| {
        let has = |kind, least| {
            let mut places = day.places.iter();
            usize::from(places.any(|p| p.kind == kind && p.ele.unwrap_or(i32::MIN) >= least))
        };
        let seen = seen.remove(&at).unwrap_or_default();
        let notes = notes(day, &mut told);
        let tours = day.tours.iter().map(|tour| last_day(tour));
        ends = tours.fold(ends.max(day.date), Date::max);
        let steepest = steepest == Some(at);
        let mut most = Vec::new();
        most.extend((farthest == Some(at)).then_some("die weiteste Strecke des Kapitels"));
        most.extend(steepest.then_some("die meisten Höhenmeter des Kapitels"));
        Line {
            date: day.date,
            ends,
            doing: ways(day),
            places: places(day),
            weight: 9 * usize::from(!notes.is_empty())
                + 3 * has(PlaceKind::Peak, i32::MIN)
                + 3 * has(PlaceKind::Pass, HIGH_PASS_M + 1)
                + 2 * seen.len()
                + has(PlaceKind::Hut, i32::MIN)
                + usize::from(steepest),
            most,
            seen,
            notes,
        }
    });
    lines.collect()
}

/// The days that tell most, in the order of time.
fn chosen(mut lines: Vec<Line>) -> Vec<String> {
    lines.retain(|line| line.is_special() || !line.most.is_empty());
    lines.sort_by_key(|line| std::cmp::Reverse(line.weight));
    lines.truncate(DAYS);
    lines.sort_by_key(|line| line.date);
    let before = lines.iter().map(|line| Some(line.ends));
    let before = [None].into_iter().chain(before);
    lines
        .iter()
        .zip(before)
        .map(|(line, before)| line.told(before))
        .collect()
}

/// "mit dem Rad bis 7. August"
fn ways(day: &TellingDay) -> Vec<String> {
    let until = |tour: &&ReviewTour| {
        let what = doing(DayKind::Tour(tour.activity))?;
        Some(match is_long(tour) {
            true => format!("{what} bis {}", day_and_month(last_day(tour))),
            false => what.to_owned(),
        })
    };
    let tours: Vec<String> = day.tours.iter().filter_map(until).collect();
    let mut ways: Vec<String> = Vec::new();
    for way in kinds(day).into_iter().filter_map(doing) {
        // The tour itself says it, and until when.
        let same = |tour: &&String| {
            let rest = tour.strip_prefix(way);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(" bis "))
        };
        let way = tours.iter().find(same).cloned().unwrap_or(way.to_owned());
        if !ways.contains(&way) {
            ways.push(way);
        }
    }
    ways
}

fn places(day: &TellingDay) -> Vec<String> {
    let mut told = Vec::new();
    for place in &day.places {
        let name = short(&place.name);
        // Of a hut and a town the height is nothing special.
        let high = || {
            let ele = place.ele.and_then(|ele| height(ele.into()));
            ele.map(|ele| format!(", {ele}")).unwrap_or_default()
        };
        told.extend(match place.kind {
            PlaceKind::Peak => Some(format!("Gipfel {name}{}", high())),
            PlaceKind::Pass => Some(format!("Pass {name}{}", high())),
            PlaceKind::Hut => Some(format!("Hütte: {name}")),
            PlaceKind::Town => None,
        });
    }
    told.extend(match day.towns {
        Towns::Way(from, to) => Some(format!(
            "Orte: {} bis {}",
            short(&from.name),
            short(&to.name)
        )),
        Towns::At(town) => Some(format!("bei {}", short(&town.name))),
        Towns::None => None,
    });
    told.truncate(PLACES);
    told
}

/// Of a name in two languages the one that says what it is, else the first.
fn short(name: &str) -> String {
    let parts: Vec<&str> = name
        .split(" - ")
        .flat_map(|part| part.split(" / "))
        .flat_map(|part| part.split(" – "))
        .collect();
    let speaks = |part: &&&str| {
        let part = part.to_lowercase();
        ["hütte", "haus", "alm"]
            .iter()
            .any(|word| part.contains(word))
    };
    clean(parts.iter().find(speaks).unwrap_or(&parts[0]))
}

/// By day what its photos show, the rarest in the year first. Each thing only on the day
/// that has the most of it.
fn seen(telling: &Telling) -> HashMap<usize, Vec<String>> {
    // By the thing its day, on how many photos, and the word.
    let mut best: BTreeMap<usize, (usize, usize, &str)> = BTreeMap::new();
    for (at, day) in telling.days.iter().enumerate() {
        let mut today: BTreeMap<usize, (usize, &str)> = BTreeMap::new();
        for photo in &day.photos {
            for (sight, word) in telling.sights.on(photo) {
                today.entry(sight).or_insert((0, word)).0 += 1;
            }
        }
        for (sight, (photos, word)) in today {
            let most = best.get(&sight).map_or(PHOTOS_OF_WORD - 1, |best| best.1);
            if photos > most {
                best.insert(sight, (at, photos, word));
            }
        }
    }
    let mut found: Vec<_> = best.into_iter().collect();
    found.sort_by_key(|(sight, (_, photos, _))| {
        (telling.sights.times(*sight), std::cmp::Reverse(*photos))
    });
    let mut seen: HashMap<usize, Vec<String>> = HashMap::new();
    for (_, (at, _, word)) in found {
        let words = seen.entry(at).or_default();
        if words.len() < WORDS {
            words.push(word.to_owned());
        }
    }
    seen
}

/// The longest notes of a day that say something, in their order, each `told` once.
fn notes(day: &TellingDay, told: &mut BTreeSet<String>) -> Vec<String> {
    let notes = day
        .tours
        .iter()
        .flat_map(|tour| tour.notes.iter().map(move |n| (tour, n)));
    let notes = notes.map(|(tour, note)| (tour, clean(note)));
    let notes = notes.filter(|(_, note)| says_something(note) && told.insert(note.clone()));
    let mut notes: Vec<_> = notes.enumerate().collect();
    notes.sort_by_key(|(_, (_, note))| std::cmp::Reverse(note.chars().count()));
    notes.truncate(NOTES);
    notes.sort_by_key(|(at, _)| *at);
    let notes = notes.into_iter().map(|(_, (tour, note))| {
        let note = marked(&cut(&note, NOTE_CHARS));
        // Nobody knows on which of its days it was.
        match is_long(tour) {
            true => {
                let days = period(tour.start.date(), last_day(tour));
                format!("Notiz von der Tour vom {days}: {note}")
            }
            false => note,
        }
    });
    notes.collect()
}

fn marked(text: &str) -> String {
    let [open, close] = MARKS;
    format!("{open}{text}{close}")
}

fn clean(text: &str) -> String {
    one_line(&without_marks(text))
}

#[cfg(test)]
mod tests;
