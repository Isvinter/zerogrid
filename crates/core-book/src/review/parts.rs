//! Which part of the world gets the page and which a window. An empty ground with a few
//! dots tells nothing, so heights or a line have to be there.

use std::collections::{BTreeMap, BTreeSet};

use core_track::Activity;
use time::Date;

use super::areas::{Area, ROOM, areas};
use super::corners::FINEST;
use super::labels::{Name, Sheet};
use super::map::{IN_WINDOW, ON_WINDOW, WINDOW_ROOM, sport_of};
use super::marks::Mark;
use super::naming::{season, span};
use super::net::View;
use super::numbers::sport_name;
use super::relief::{Asked, has_heights};
use super::{Chapter, Outline};
use crate::calendar::lettering::clean;

/// More windows would hide the page.
const WINDOWS: usize = 2;
/// So many dots tell something also without heights.
const DOTS: usize = 3;

pub(super) struct Parts {
    /// For the page, with the marks that belong to it.
    pub(super) main: (Area, Vec<usize>),
    /// Each has a name already.
    pub(super) windows: Vec<Sheet>,
}

/// The page is for the most days among the parts with heights, else for the most days at
/// all. `None` if there would be only dots on an empty ground. The names that windows take
/// are no longer in `names`.
pub(super) fn parts(
    marks: &[Mark],
    outline: &Outline,
    names: &mut Vec<Name>,
    ground: &Asked,
) -> Option<Parts> {
    let mut groups = areas(marks);
    let is_high = |(area, some): &(Area, Vec<usize>)| {
        let view = View {
            middle: area.middle(),
            at: [0.0; 2],
            scale: area.scale_for(ROOM).max(FINEST),
        };
        let middles = some.iter().map(|at| {
            let points = &marks[*at].points;
            points[points.len() / 2]
        });
        has_heights(ground, &view, &middles.collect::<Vec<_>>())
    };
    let highest = groups.iter().position(is_high);
    if groups.is_empty() || (highest.is_none() && !marks.iter().any(Mark::is_way)) {
        return None;
    }
    let main = groups.remove(highest.unwrap_or(0));
    let mut windows: Vec<Sheet> = Vec::new();
    for group in &groups {
        if windows.len() == WINDOWS {
            break;
        }
        if tells(marks, &group.1) || is_high(group) {
            let title = title(marks, &group.1, outline, |title| {
                windows.iter().any(|window| window.is_called(title))
            });
            windows.extend(window(marks, &group.0, title, names));
        }
    }
    Some(Parts { main, windows })
}

/// Whether there is a line or enough dots.
fn tells(marks: &[Mark], some: &[usize]) -> bool {
    let mut spots: Vec<[f64; 2]> = Vec::new();
    for mark in some.iter().map(|at| &marks[*at]) {
        if mark.is_way() {
            return true;
        }
        if !spots.contains(&mark.points[0]) {
            spots.push(mark.points[0]);
        }
    }
    spots.len() >= DOTS
}

/// `None` if nothing says what is there.
fn window(
    marks: &[Mark],
    area: &Area,
    title: Option<String>,
    names: &mut Vec<Name>,
) -> Option<Sheet> {
    let mut sheet = Sheet::new(marks, in_window(area), WINDOW_ROOM, ON_WINDOW, Vec::new());
    if let Some(title) = title {
        let same = names.iter().position(|name| name.text == title);
        // Said once: best by a label, as that stands where it was.
        let same = same.map(|at| names.remove(at));
        if same.is_some_and(|name| sheet.write(&name)) {
            return Some(sheet);
        }
        sheet.call(&title);
    }
    if let Some(at) = names.iter().position(|name| sheet.write(name)) {
        names.remove(at);
    }
    sheet.is_named().then_some(sheet)
}

fn in_window(area: &Area) -> View {
    let [x, y, w, h] = IN_WINDOW;
    View {
        middle: area.middle(),
        at: [x + w / 2.0, y + h / 2.0],
        scale: area.scale_for((w, h)).max(FINEST),
    }
}

/// The title of the chapter in the book with the most of these days.
fn main_title(outline: &Outline, days: &BTreeSet<Date>) -> Option<String> {
    let count = |chapter: &Chapter| {
        let of_chapter = chapter.days.iter();
        of_chapter.filter(|day| days.contains(&day.date)).count()
    };
    let chapters = outline.chapters.iter().filter(|chapter| chapter.ticked);
    let chapters = chapters.map(|chapter| (count(chapter), chapter));
    let chapters = chapters.filter(|(count, _)| *count > 0);
    // Of equal ones the first.
    let most = chapters.rev().max_by_key(|(count, _)| *count)?;
    Some(clean(&most.1.title))
}

/// That of a chapter, or a plain one if days were only recorded and are in none. No other
/// window has it.
fn title(
    marks: &[Mark],
    some: &[usize],
    outline: &Outline,
    is_there: impl Fn(&str) -> bool,
) -> Option<String> {
    let some = some.iter().map(|at| &marks[*at]);
    let days = some.clone().flat_map(|mark| &mark.days).copied().collect();
    let title = main_title(outline, &days).filter(|title| !title.is_empty());
    if title.is_some() {
        return title;
    }
    let chapters = outline.chapters.iter();
    let told: BTreeSet<Date> = chapters.flat_map(|c| &c.days).map(|day| day.date).collect();
    let mut sports: BTreeMap<Date, BTreeSet<&str>> = BTreeMap::new();
    for mark in some.filter(|mark| !mark.is_dot) {
        // "Sonstiges" would be no title.
        let sport = sport_of(mark.ink).filter(|sport| *sport != Activity::Other);
        for day in mark.days.iter().filter(|day| !told.contains(day)) {
            sports
                .entry(*day)
                .or_default()
                .insert(sport.map_or("", sport_name));
        }
    }
    let (first, last) = (*sports.keys().next()?, *sports.keys().next_back()?);
    let is_main = |sport: &&&str| {
        let days = sports.values().filter(|sports| sports.contains(**sport));
        2 * days.count() > sports.len()
    };
    let mut main = sports
        .values()
        .flatten()
        .filter(is_main)
        .collect::<BTreeSet<_>>()
        .into_iter();
    // Of two on most of the days neither is the one.
    let sport = match (main.next(), main.next()) {
        (Some(sport), None) if !sport.is_empty() => *sport,
        _ => "Unterwegs",
    };
    let title = format!("{sport} {}", season(first, last));
    let is_twice = is_there(&title) || outline.chapters.iter().any(|c| c.title == title);
    Some(match is_twice {
        true => format!("{sport}, {}", span(first, last)),
        false => title,
    })
}
