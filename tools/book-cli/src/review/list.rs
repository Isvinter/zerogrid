//! The outline of a review for the terminal: chapters, days and how many photos they
//! have. Of persons and photo folders only numbers, never names and paths.

use std::collections::BTreeMap;

use core_book::review::{
    Chapter, ChapterKind, DayKind, Named, Outline, OutlineDay, ReviewInput, ReviewKind,
    ReviewOrder, chapter_values, closing, day_name, day_values, days_line, until,
};
use uuid::Uuid;

use crate::german::count;

/// How many photos of the year each person is on, the most first. Their numbers are the
/// places here from 1 on.
pub fn persons(input: &ReviewInput) -> Vec<(Uuid, usize)> {
    let mut photos: BTreeMap<Uuid, usize> = BTreeMap::new();
    for person in input.photos.iter().flat_map(|photo| &photo.offer.persons) {
        *photos.entry(*person).or_default() += 1;
    }
    let mut persons: Vec<(Uuid, usize)> = photos.into_iter().collect();
    // Of as many photos the lower id first.
    persons.sort_by_key(|(_, photos)| std::cmp::Reverse(*photos));
    persons
}

pub struct List<'a> {
    pub order: &'a ReviewOrder,
    pub outline: &'a Outline,
    /// One for each chapter.
    pub titles: &'a [String],
    pub input: &'a ReviewInput,
    /// How many it is likely to have; `None` if there is nothing for a review.
    pub pages: Option<usize>,
    /// How many photos each has, see [`persons`].
    pub persons: &'a [(Uuid, usize)],
    /// How many photos each folder has, in the order of their numbers.
    pub folders: &'a [usize],
    pub remarks: &'a [String],
}

impl List<'_> {
    pub fn lines(&self) -> Vec<String> {
        let (order, outline) = (self.order, self.outline);
        let kind = match order.kind {
            ReviewKind::Outdoor => "Outdoor",
            ReviewKind::Family => "Familie",
            ReviewKind::Mixed => "Gemischt",
        };
        let mut lines = vec![format!(
            "Rückblick {} · {kind} · {}{}",
            order.from.year(),
            count(outline.chapters.len(), "Kapitel", "Kapitel"),
            self.pages
                .map(|pages| format!(" · etwa {}", count(pages, "Seite", "Seiten")))
                .unwrap_or_default(),
        )];
        let mut rows = Vec::new();
        for ((chapter, title), number) in outline.chapters.iter().zip(self.titles).zip(1..) {
            rows.push(Vec::new());
            rows.push(self.chapter(number, chapter, title));
            // A month is many days with a photo or two.
            if !matches!(chapter.kind, ChapterKind::Month { .. }) {
                rows.extend(chapter.days.iter().map(|day| self.day(day)));
            }
        }
        lines.extend(aligned(&rows));
        lines.extend(self.between());
        let mut told = |head: &str, below: Vec<String>| {
            if !below.is_empty() {
                lines.extend([String::new(), head.to_owned()]);
                lines.extend(below.iter().map(|line| format!("  {line}")));
            }
        };
        told("Zu beachten:", self.remarks.to_vec());
        let numbered = |photos: &mut dyn Iterator<Item = usize>| {
            let photos = (1..).zip(photos);
            let lines = photos.map(|(n, photos)| format!("{n}: {}", photos_of(photos)));
            lines.collect::<Vec<_>>()
        };
        told(
            "Personen auf den Fotos dieses Jahres, zu wählen mit --person <Nummer>:",
            numbered(&mut self.persons.iter().map(|(_, photos)| *photos)),
        );
        told(
            "Fotoordner, ganz als draußen zu zählen mit --ordner-outdoor <Nummer>:",
            numbered(&mut self.folders.iter().copied()),
        );
        lines
    }

    fn chapter(&self, number: usize, chapter: &Chapter, title: &str) -> Vec<String> {
        let days = chapter.days.iter();
        let tours: Vec<Uuid> = days.clone().flat_map(|day| &day.tours).copied().collect();
        let flights: Vec<Uuid> = days.clone().flat_map(|day| &day.flights).copied().collect();
        vec![
            format!("{number}  {title}"),
            days_line(days.clone().map(|day| day.date)),
            self.values(chapter_values(self.input, &tours, &flights)),
            photos_of(days.map(|day| day.photos.len()).sum()),
        ]
    }

    fn day(&self, day: &OutlineDay) -> Vec<String> {
        let recorded = matches!(day.what, DayKind::Tour(_) | DayKind::Flight);
        let outdoors = !matches!(day.what, DayKind::Away | DayKind::Home);
        let nothing_here = day.tours.is_empty() && day.flights.is_empty();
        let values = match !recorded && outdoors && nothing_here {
            true => "ohne Aufzeichnung".to_owned(),
            false => self.values(day_values(self.input, &day.tours, &day.flights)),
        };
        // Else it would seem to be what was done on this day.
        let until = until(self.input, &day.tours).filter(|_| !values.is_empty());
        let values = match until {
            Some(last) => format!("{values} (bis {})", days_line([last])),
            None => values,
        };
        vec![
            format!("     {}", days_line([day.date])),
            day_name(day.what).to_owned(),
            values,
            photos_of(day.photos.len()),
        ]
    }

    /// A book for the family counts nothing.
    fn values(&self, values: String) -> String {
        match self.order.kind {
            ReviewKind::Family => String::new(),
            _ => values,
        }
    }

    /// What has no pages of its own.
    fn between(&self) -> Vec<String> {
        if self.order.kind == ReviewKind::Family {
            return Vec::new();
        }
        let between = closing(self.input, self.outline, &Named::default()).between;
        let between = between.map(|between| format!("Dazwischen: {}", between.total));
        let loose = match self.outline.loose.len() {
            0 => None,
            1 => Some("In keinem Kapitel: 1 Tag draußen ohne Aufzeichnung".to_owned()),
            n => Some(format!(
                "In keinem Kapitel: {n} Tage draußen ohne Aufzeichnung"
            )),
        };
        let lines: Vec<String> = between.into_iter().chain(loose).collect();
        let gap = (!lines.is_empty()).then(String::new);
        gap.into_iter().chain(lines).collect()
    }
}

fn photos_of(photos: usize) -> String {
    count(photos, "Foto", "Fotos")
}

/// The columns below each other, the last to the right.
fn aligned(rows: &[Vec<String>]) -> Vec<String> {
    let columns = rows.iter().map(Vec::len).max().unwrap_or(0);
    let width = |column: usize| {
        let cells = rows.iter().filter_map(|row| row.get(column));
        cells.map(|cell| cell.chars().count()).max().unwrap_or(0)
    };
    let widths: Vec<usize> = (0..columns).map(width).collect();
    let line = |row: &Vec<String>| {
        let cells = row.iter().zip(&widths).enumerate();
        let cells = cells.map(|(column, (cell, &width))| match column + 1 == columns {
            true => format!("{cell:>width$}"),
            false => format!("{cell:width$}"),
        });
        cells.collect::<Vec<_>>().join("   ").trim_end().to_owned()
    };
    rows.iter().map(line).collect()
}

#[cfg(test)]
mod tests;
