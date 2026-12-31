//! All that may be told of a chapter, for the models that write and check its text.

use std::collections::BTreeSet;

use super::figures::{climb, days, period, thousands, time, way};
use super::nouns::listed;
use super::telling::{Share, Telling, TellingDay, in_the_air};
use super::words::{folded, may_be_told};
use super::{ChapterKind, Place, PlaceKind};
use crate::texts::day_and_month;
use crate::write::{MARKS, cut, one_line, says_something, without_marks};

/// More are too many for a model to keep in mind.
const LINES: usize = 40;
const NOTES: usize = 8;
const NOTE_CHARS: usize = 500;
const NAMES_OF_DAY: usize = 6;
const WORDS_OF_DAY: usize = 5;
/// So many photos of a day have to show it: a model may be wrong about one.
const PHOTOS_OF_WORD: usize = 2;

/// One line for each fact, days in the order of time, notes between marks. Empty if there
/// is nothing to tell.
pub(super) fn chapter_facts(telling: &Telling) -> String {
    let mut facts = whole(telling);
    let mut said = notes(telling);
    let keywords = cut(&clean(telling.keywords), NOTE_CHARS);
    if !facts.is_empty() && says_something(&keywords) {
        said.insert(0, format!("Stichworte: {keywords}"));
    }
    let room = LINES.saturating_sub(facts.len() + said.len());
    facts.extend(day_lines(&telling.days, room));
    facts.extend(said);
    facts.join("\n")
}

/// What is true of the chapter as a whole.
fn whole(telling: &Telling) -> Vec<String> {
    let Some((first, last)) = telling.period() else {
        return Vec::new();
    };
    let mut facts = vec![format!("Zeit: {}", period(first, last))];
    let count = telling.dates().len();
    if count > 1 {
        let kind = match telling.kind {
            ChapterKind::Journey => ", eine Reise",
            ChapterKind::Group => ", einzelne Tage und keine Reise",
            ChapterKind::Month { .. } => "",
        };
        facts.push(format!("Tage: {count}{kind}"));
        let done = telling.done().into_iter().map(|(noun, n)| noun.counted(n));
        let done: Vec<String> = done.collect();
        if !done.is_empty() {
            facts.push(format!("Unternehmungen: {}", done.join(", ")));
        }
        if let Some((sums, share)) = telling.sums() {
            let of = match share {
                Share::All => "Zusammen",
                Share::Tours => "Touren zusammen",
                Share::Part => "Davon aufgezeichnet",
            };
            let values = values(sums.distance_m, sums.ascent_m);
            if !values.is_empty() {
                facts.push(format!("{of}: {}", values.join(", ")));
            }
        }
    }
    facts.extend(telling.highest().map(|highest| highest.told()));
    facts
}

/// "8,2 km", "1.050 m bergauf"
fn values(distance_m: f64, ascent_m: f64) -> Vec<String> {
    let up = climb(ascent_m).map(|up| format!("{up} m bergauf"));
    way(distance_m).into_iter().chain(up).collect()
}

/// A day, by its parts.
struct Line<'a> {
    day: &'a TellingDay<'a>,
    done: String,
    names: Vec<String>,
    values: Vec<String>,
    /// What its photos show.
    words: Option<String>,
}

/// What is told of the days, less the more of them there are.
#[derive(Clone, Copy)]
enum Detail {
    All,
    /// Words only beside a name or a value.
    FewWords,
    /// Nothing more than what was done, but for so many days with a name.
    Named(usize),
}

/// No more than there is room for. Days without a name or a value that have the same to
/// tell are one line, at the place of the first.
fn day_lines(days: &[TellingDay], room: usize) -> Vec<String> {
    let lines: Vec<Line> = days.iter().map(Line::of).collect();
    let named = lines.iter().filter(|line| !line.names.is_empty()).count();
    let less = (0..=named).rev().map(Detail::Named);
    let details = [Detail::All, Detail::FewWords].into_iter().chain(less);
    let mut told = Vec::new();
    for detail in details {
        told = joined(&lines, detail);
        if told.len() <= room {
            break;
        }
    }
    told.truncate(room);
    told
}

fn joined(lines: &[Line], detail: Detail) -> Vec<String> {
    let mut told: Vec<(Vec<time::Date>, String, bool)> = Vec::new();
    let mut named = 0;
    for line in lines {
        named += usize::from(!line.names.is_empty());
        let (text, bare) = line.told(detail, named);
        if text.is_empty() {
            continue;
        }
        let same = |other: &&mut (Vec<time::Date>, String, bool)| other.2 && other.1 == text;
        match told.iter_mut().find(same).filter(|_| bare) {
            Some((dates, ..)) => dates.push(line.day.date),
            None => told.push((vec![line.day.date], text, bare)),
        }
    }
    let told = told.into_iter();
    told.map(|(dates, text, _)| format!("{}: {text}", days(&dates)))
        .collect()
}

impl<'a> Line<'a> {
    fn of(day: &'a TellingDay) -> Self {
        let mut names: Vec<String> = day.places.iter().map(name).collect();
        names.truncate(NAMES_OF_DAY);
        let words = words(day);
        Line {
            day,
            done: done(day),
            names,
            values: values_of(day),
            words: (!words.is_empty()).then(|| format!("auf den Fotos: {}", words.join(", "))),
        }
    }

    /// Without its date, and whether that is neither a name nor a value. `named`: how many
    /// days up to this one have a name.
    fn told(&self, detail: Detail, named: usize) -> (String, bool) {
        let plain = self.names.is_empty() && self.values.is_empty();
        let (more, words) = match detail {
            Detail::All => (true, true),
            Detail::FewWords => (true, !plain),
            Detail::Named(most) => {
                let told = !self.names.is_empty() && named <= most;
                (told, told)
            }
        };
        let done = Some(&self.done).filter(|done| !done.is_empty());
        let parts = done
            .into_iter()
            .chain(self.names.iter().chain(&self.values).filter(|_| more))
            .chain(self.words.iter().filter(|_| words));
        let parts: Vec<&str> = parts.map(String::as_str).collect();
        (parts.join(", "), plain || !more)
    }
}

/// "Skitour und 2 Radtouren"
fn done(day: &TellingDay) -> String {
    let done = day.done().into_iter().map(|(noun, n)| noun.some(n));
    let goes_on = day.goes_on.then(|| "Fortsetzung der Tour".to_owned());
    let done: Vec<String> = goes_on.into_iter().chain(done).collect();
    let told = listed(&done);
    match (&done[..], &day.tours[..]) {
        ([_], [tour]) if tour.end.date() > day.date => {
            format!("{told} bis {}", day_and_month(tour.end.date()))
        }
        _ => told,
    }
}

fn values_of(day: &TellingDay) -> Vec<String> {
    let sums = day.sums();
    let mut told = sums.map_or_else(Vec::new, |sums| values(sums.distance_m, sums.ascent_m));
    if day.tours.len() > 1
        && let Some(first) = told.first_mut()
    {
        first.insert_str(0, "zusammen ");
    }
    let (seconds, altitude) = in_the_air(&day.flights);
    let air = match (&day.tours[..], &day.flights[..]) {
        ([], [_]) => "",
        ([], _) => "zusammen ",
        _ => "in der Luft ",
    };
    told.extend(seconds.and_then(time).map(|time| format!("{air}{time}")));
    let of = match day.tours.is_empty() {
        true => "",
        false => " in der Luft",
    };
    let altitude = altitude.map(|m| thousands(m.round() as i64));
    told.extend(altitude.map(|m| format!("höchster Punkt{of} {m} m")));
    told
}

/// "Gipfel Beispielspitze (2.104 m)"
fn name(place: &Place) -> String {
    let what = match place.kind {
        PlaceKind::Peak => "Gipfel",
        PlaceKind::Pass => "Pass",
        PlaceKind::Hut => "Hütte",
        PlaceKind::Town => "bei",
    };
    let ele = place.ele.filter(|_| what == "Gipfel" || what == "Pass");
    let ele = ele.map(|ele| format!(" ({} m)", thousands(ele.into())));
    format!("{what} {}{}", clean(&place.name), ele.unwrap_or_default())
}

/// What enough photos of a day show, the most seen first. Nothing of people or homes.
fn words(day: &TellingDay) -> Vec<String> {
    let mut seen: Vec<(String, &str, usize)> = Vec::new();
    for photo in &day.photos {
        let mut of_photo = BTreeSet::new();
        for word in photo.words.iter().filter(|word| may_be_told(word)) {
            let key = folded(word);
            if !of_photo.insert(key.clone()) {
                continue;
            }
            match seen.iter_mut().find(|(known, ..)| *known == key) {
                Some((.., photos)) => *photos += 1,
                None => seen.push((key, word, 1)),
            }
        }
    }
    seen.retain(|(.., photos)| *photos >= PHOTOS_OF_WORD);
    seen.sort_by_key(|(.., photos)| std::cmp::Reverse(*photos));
    let words = seen.iter().take(WORDS_OF_DAY);
    words.map(|(_, word, _)| clean(word)).collect()
}

/// The longest notes that say something, in the order of time.
fn notes(telling: &Telling) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let tours = telling.tours().into_iter();
    let notes = tours.flat_map(|tour| tour.notes.iter().map(|note| (tour.start.date(), note)));
    let mut notes: Vec<_> = notes
        .map(|(date, note)| (date, clean(note)))
        .filter(|(_, note)| says_something(note) && seen.insert(note.clone()))
        .enumerate()
        .collect();
    notes.sort_by_key(|(_, (_, note))| std::cmp::Reverse(note.chars().count()));
    notes.truncate(NOTES);
    notes.sort_by_key(|(i, _)| *i);
    let [open, close] = MARKS;
    let told = notes.into_iter().map(|(_, (date, note))| {
        let note = cut(&note, NOTE_CHARS);
        format!("Notiz vom {}: {open}{note}{close}", day_and_month(date))
    });
    told.collect()
}

fn clean(text: &str) -> String {
    one_line(&without_marks(text))
}

#[cfg(test)]
mod tests;
