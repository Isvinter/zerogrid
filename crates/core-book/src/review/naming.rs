//! What a chapter is called as long as no map gives it a name.

use std::collections::{BTreeMap, HashMap};

use core_track::Activity;
use time::{Date, Month};

use super::pieces::{Draft, Piece, main_piece, midnight};
use super::{ChapterKind, DayKind};
use crate::texts::{day_and_month, full_date, month_name};

/// Kinds of days that go together in a group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Sort {
    Ski,
    Climbing,
    Flight,
    Bike,
    Longboard,
    OnFoot,
    Outdoors,
}

impl Sort {
    /// `None`: a day that only the family's photos tell of.
    pub fn of(what: DayKind) -> Option<Sort> {
        Some(match what {
            DayKind::Ski | DayKind::Tour(Activity::SkiTour) => Sort::Ski,
            DayKind::Climbing => Sort::Climbing,
            DayKind::Flight | DayKind::Tour(Activity::Flight) => Sort::Flight,
            DayKind::Bike | DayKind::Tour(Activity::Bike | Activity::Mtb) => Sort::Bike,
            DayKind::Tour(Activity::Longboard) => Sort::Longboard,
            DayKind::Mountains | DayKind::Tour(Activity::Hike) => Sort::OnFoot,
            DayKind::Outdoors | DayKind::Tour(Activity::Other) => Sort::Outdoors,
            DayKind::Away | DayKind::Home => return None,
        })
    }

    pub fn on_wheels(self) -> bool {
        matches!(self, Sort::Bike | Sort::Longboard)
    }
}

/// One for each chapter, no two of them the same.
pub(super) fn titles(drafts: &[Draft]) -> Vec<String> {
    let mut titles: Vec<String> = drafts.iter().map(|draft| title(draft, false)).collect();
    let mut times: HashMap<String, usize> = HashMap::new();
    for title in &titles {
        *times.entry(title.clone()).or_default() += 1;
    }
    for (draft, title_of) in drafts.iter().zip(&mut titles) {
        if times.get(title_of).is_some_and(|times| *times > 1) {
            *title_of = title(draft, true);
        }
    }
    number(&mut titles);
    titles
}

/// Of a chapter of which no more is known than what its days are called.
pub(super) fn plain_title(kind: ChapterKind, days: &[(Date, DayKind)]) -> String {
    let pieces = days.iter().map(|&(date, what)| Piece {
        date,
        what,
        recording: None,
        start: midnight(date),
        end: midnight(date),
        ran: None,
        begin: None,
        finish: None,
        photos: Vec::new(),
        in_mountains: what == DayKind::Mountains,
    });
    title(&Draft::new(kind, pieces), false)
}

/// `exact`: with its days instead of its months, or with its year.
fn title(draft: &Draft, exact: bool) -> String {
    if let ChapterKind::Month { year, month } = draft.kind {
        let name = Month::try_from(month).map_or("", month_name);
        return match exact {
            true => format!("{name} {year}"),
            false => name.to_owned(),
        };
    }
    let what = what(draft);
    let ends = draft.days.keys().next().zip(draft.days.keys().next_back());
    match ends {
        Some((first, last)) if exact => format!("{what}, {}", span(*first, *last)),
        Some((first, last)) => format!("{what} {}", season(*first, *last)),
        None => what.to_owned(),
    }
}

/// What was done on more than half of the days, or that they were of several kinds in
/// the mountains. It says no more than is known.
fn what(draft: &Draft) -> &'static str {
    let days: Vec<_> = draft
        .days
        .values()
        .filter_map(|day| main_piece(day))
        .collect();
    let mostly = |n: usize| 2 * n > days.len();
    let in_mountains = draft
        .days
        .values()
        .filter(|day| day.iter().any(|p| p.in_mountains))
        .count();
    let mut sorts: BTreeMap<Sort, usize> = BTreeMap::new();
    for sort in days.iter().filter_map(|piece| Sort::of(piece.what)) {
        *sorts.entry(sort).or_default() += 1;
    }
    let of_mountains = days.iter().filter(|piece| match Sort::of(piece.what) {
        Some(Sort::Ski | Sort::Climbing) => true,
        Some(Sort::OnFoot) => piece.in_mountains,
        _ => false,
    });
    let of_mountains = of_mountains.count();
    let sort = sorts
        .into_iter()
        .find(|(_, n)| mostly(*n))
        .map(|(sort, _)| sort);
    match sort {
        Some(Sort::Ski) if days.iter().all(|p| p.what != DayKind::Ski) => "Skitouren",
        Some(Sort::Ski) => "Auf Ski",
        Some(Sort::Climbing) => "Klettern und Hochtouren",
        Some(Sort::Flight) => "Fliegen",
        Some(Sort::Bike) => "Mit dem Rad",
        Some(Sort::Longboard) => "Mit dem Longboard",
        Some(Sort::OnFoot) if mostly(in_mountains) => "In den Bergen",
        Some(Sort::OnFoot) => "Zu Fuß",
        Some(Sort::Outdoors) => "Draußen",
        None if mostly(of_mountains) => "In den Bergen",
        None => "Unterwegs",
    }
}

/// "im Mai", "im März und April", "im Sommer" or "von Mai bis Juli".
pub(super) fn season(first: Date, last: Date) -> String {
    let index = |date: Date| date.year() * 12 + i32::from(u8::from(date.month()));
    let [from, to] = [first, last].map(|date| month_name(date.month()));
    match index(last) - index(first) {
        0 => format!("im {from}"),
        1 => format!("im {from} und {to}"),
        2 => match first.month() {
            Month::March => "im Frühling".to_owned(),
            Month::June => "im Sommer".to_owned(),
            Month::September => "im Herbst".to_owned(),
            Month::December => "im Winter".to_owned(),
            _ => format!("von {from} bis {to}"),
        },
        3..=10 => format!("von {from} bis {to}"),
        _ => "durchs Jahr".to_owned(),
    }
}

/// "3. August", "3. – 8. August", "30. Juli – 2. August"; with the years if they are
/// two.
pub(super) fn span(first: Date, last: Date) -> String {
    if first == last {
        day_and_month(first)
    } else if first.year() != last.year() {
        format!("{} – {}", full_date(first), full_date(last))
    } else if first.month() != last.month() {
        format!("{} – {}", day_and_month(first), day_and_month(last))
    } else {
        format!("{}. – {}", first.day(), day_and_month(last))
    }
}

/// Numbers those that are still the same, from the second on.
pub(super) fn number(titles: &mut [String]) {
    let mut times: HashMap<String, usize> = HashMap::new();
    for title in titles {
        let times = times.entry(title.clone()).or_default();
        *times += 1;
        if *times > 1 {
            *title = format!("{title} ({times})");
        }
    }
}

#[cfg(test)]
mod tests;
