//! What the user changes in an outline. Nothing is in it twice, and nothing gets lost: what
//! is left out waits to be taken back.

use std::fmt;

use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use super::renewed::Now;
use super::{Chapter, DayKind, LeftOut, Outline, OutlineDay, ReviewInput};
use chapters::{is_month, join, own_chapter, split};
use days::{days_in_between, put};

mod chapters;
mod days;
mod proposed;
mod settled;

pub(super) use chapters::free_id;
pub(super) use days::{InTime, merge, photos_between, put_back, put_between};
pub(super) use proposed::propose_titles;
pub(super) use settled::settle;

/// So many characters have room.
const MOST_OF_TITLE: usize = 80;
const MOST_OF_KEYWORDS: usize = 300;

/// Where a day is: in a chapter, a recording in between, a loose day, or what is at this
/// place of [`Outline::left_out`]. That can only be taken back, and its photos out.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum At {
    Day { chapter: Uuid, date: Date },
    Between(Uuid),
    Loose(Date),
    LeftOut(usize),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutlineEdit {
    TickChapter {
        chapter: Uuid,
        on: bool,
    },
    TickDay {
        chapter: Uuid,
        date: Date,
        on: bool,
    },
    TickBetween(bool),
    /// Empty: as proposed again.
    Title {
        chapter: Uuid,
        title: String,
    },
    Keywords {
        chapter: Uuid,
        keywords: String,
    },
    /// Only of a day nobody recorded.
    Kind {
        chapter: Uuid,
        date: Date,
        what: DayKind,
    },
    Move {
        from: At,
        /// `None`: a chapter of its own.
        to: Option<Uuid>,
    },
    /// `chapter` takes all days of the next one in the list.
    Join {
        chapter: Uuid,
    },
    /// `from` is the first day of the new one.
    Split {
        chapter: Uuid,
        from: Date,
    },
    LeaveOutChapter {
        chapter: Uuid,
    },
    LeaveOut(At),
    /// The one at this place of [`Outline::left_out`].
    TakeBack {
        at: usize,
    },
    /// Whether a photo of this day may be in the book.
    Photo {
        at: At,
        photo: Uuid,
        on: bool,
    },
}

/// Why a list stayed as it was.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OutlineEditError {
    #[error("this is not in the list any more")]
    NotHere,
    #[error("what was recorded cannot be called something else")]
    Recorded,
    #[error("the text is longer than {most} characters")]
    TooLong { most: usize },
    #[error("a chapter needs at least one day")]
    OnlyDay,
    #[error("a month can be neither joined nor split")]
    Month,
}

/// Changes the list, or leaves it as it is and says why not. A title of the user's own
/// stays; the others follow the days. `input` is all of the period, with what is left out.
/// What is away for a while can be changed like all else.
pub fn apply_outline(
    outline: &mut Outline,
    input: &ReviewInput,
    edit: OutlineEdit,
) -> Result<(), OutlineEditError> {
    let input = &*input.with_recordings_away();
    let mut next = outline.clone();
    change(&mut next, input, edit)?;
    settle(&mut next);
    if is_to_propose(outline, &next) {
        propose_titles(&mut next, input);
    }
    if next != *outline {
        next.changed = true;
        *outline = next;
    }
    Ok(())
}

/// Whether a chapter is without a title, or one has other days. It takes a while to say what
/// they are called, and ticks and keywords do not matter for it.
fn is_to_propose(before: &Outline, next: &Outline) -> bool {
    let days = |outline: &Outline| -> Vec<(Uuid, Vec<OutlineDay>)> {
        let mut chapters = outline.chapters.clone();
        let days = chapters.iter_mut().flat_map(|chapter| &mut chapter.days);
        days.for_each(|day| day.ticked = true);
        let chapters = chapters.into_iter();
        chapters.map(|chapter| (chapter.id, chapter.days)).collect()
    };
    next.chapters.iter().any(|chapter| chapter.title.is_empty()) || days(before) != days(next)
}

fn change(
    outline: &mut Outline,
    input: &ReviewInput,
    edit: OutlineEdit,
) -> Result<(), OutlineEditError> {
    match edit {
        OutlineEdit::TickChapter { chapter, on } => chapter_of(outline, chapter)?.ticked = on,
        OutlineEdit::TickDay { chapter, date, on } => {
            day_of(chapter_of(outline, chapter)?, date)?.ticked = on;
        }
        OutlineEdit::TickBetween(on) => outline.between_ticked = on,
        OutlineEdit::Title { chapter, title } => call(outline, chapter, title.trim())?,
        OutlineEdit::Keywords { chapter, keywords } => {
            let chapter = chapter_of(outline, chapter)?;
            chapter.keywords = fitting(keywords, MOST_OF_KEYWORDS)?;
        }
        OutlineEdit::Kind {
            chapter,
            date,
            what,
        } => {
            let day = day_of(chapter_of(outline, chapter)?, date)?;
            if is_recorded(day) || what.is_recorded() {
                return Err(OutlineEditError::Recorded);
            }
            day.what = what;
        }
        OutlineEdit::Move { from, to } => relocate(outline, input, from, to)?,
        OutlineEdit::Join { chapter } => join(outline, input, chapter)?,
        OutlineEdit::Split { chapter, from } => split(outline, chapter, from)?,
        OutlineEdit::LeaveOutChapter { chapter } => {
            let days = std::mem::take(&mut chapter_of(outline, chapter)?.days);
            let chapter = Some(chapter);
            let left_out = days.into_iter().map(|day| LeftOut { day, chapter });
            outline.left_out.extend(left_out);
        }
        OutlineEdit::LeaveOut(at) => {
            let chapter = match at {
                At::Day { chapter, .. } => Some(chapter),
                At::Between(_) | At::Loose(_) | At::LeftOut(_) => None,
            };
            let days = remove(outline, input, at)?;
            let day = as_one(days).ok_or(OutlineEditError::NotHere)?;
            outline.left_out.push(LeftOut { day, chapter });
        }
        OutlineEdit::TakeBack { at } => take_back(outline, input, at)?,
        OutlineEdit::Photo { at, photo, on } => {
            if !has_photo(outline, input, at, photo) {
                return Err(OutlineEditError::NotHere);
            }
            match on {
                true => outline.without.remove(&photo),
                false => outline.without.insert(photo),
            };
        }
    }
    Ok(())
}

fn has_photo(outline: &Outline, input: &ReviewInput, at: At, photo: Uuid) -> bool {
    let has = |day: &OutlineDay| day.photos.contains(&photo);
    let on = |days: &[OutlineDay], date| days.iter().any(|day| day.date == date && has(day));
    match at {
        At::Day { chapter, date } => {
            let mut chapters = outline.chapters.iter();
            chapters.any(|one| one.id == chapter && on(&one.days, date))
        }
        At::Loose(date) => on(&outline.loose, date),
        At::Between(id) => {
            outline.between.contains(&id) && days_in_between(outline, input, id).iter().any(has)
        }
        At::LeftOut(at) => outline.left_out.get(at).is_some_and(|left| has(&left.day)),
    }
}

fn chapter_of(outline: &mut Outline, id: Uuid) -> Result<&mut Chapter, OutlineEditError> {
    let mut chapters = outline.chapters.iter_mut();
    let found = chapters.find(|chapter| chapter.id == id);
    found.ok_or(OutlineEditError::NotHere)
}

fn day_of(chapter: &mut Chapter, date: Date) -> Result<&mut OutlineDay, OutlineEditError> {
    let found = chapter.days.iter_mut().find(|day| day.date == date);
    found.ok_or(OutlineEditError::NotHere)
}

/// Also a day on which a tour goes on that is told of on its first one.
fn is_recorded(day: &OutlineDay) -> bool {
    day.what.is_recorded() || day.recordings().next().is_some()
}

fn fitting(text: String, most: usize) -> Result<String, OutlineEditError> {
    match text.chars().count() > most {
        true => Err(OutlineEditError::TooLong { most }),
        false => Ok(text),
    }
}

/// By the user, also if it is what was proposed. An empty title is proposed again.
fn call(outline: &mut Outline, id: Uuid, title: &str) -> Result<(), OutlineEditError> {
    let title = fitting(title.to_owned(), MOST_OF_TITLE)?;
    let chapter = chapter_of(outline, id)?;
    (chapter.own_title, chapter.title) = (!title.is_empty(), title);
    Ok(())
}

fn relocate(
    outline: &mut Outline,
    input: &ReviewInput,
    from: At,
    to: Option<Uuid>,
) -> Result<(), OutlineEditError> {
    if let Some(to) = to {
        chapter_of(outline, to)?;
    }
    if let At::Day { chapter, date } = from {
        let chapter = chapter_of(outline, chapter)?;
        day_of(chapter, date)?;
        let is_only = chapter.days.len() == 1;
        if to == Some(chapter.id) {
            return Ok(());
        }
        if is_only && is_month(chapter) {
            return Err(OutlineEditError::OnlyDay);
        }
        // It has a chapter of its own.
        if is_only && to.is_none() {
            return Ok(());
        }
    }
    let mut days = remove(outline, input, from)?;
    if let At::Loose(_) = from {
        // It had no pages; now it is to have some.
        days.iter_mut().for_each(|day| day.ticked = true);
    }
    match to {
        Some(to) => {
            let chapter = chapter_of(outline, to)?;
            for day in days {
                put(&mut chapter.days, day, input);
            }
        }
        None => own_chapter(outline, days),
    }
    Ok(())
}

/// Takes what is there out of the list. A recording in between has a day for each of its
/// dates that has something to show, without the photos that are elsewhere in the list.
fn remove(
    outline: &mut Outline,
    input: &ReviewInput,
    at: At,
) -> Result<Vec<OutlineDay>, OutlineEditError> {
    let taken = |days: &mut Vec<OutlineDay>, date: Date| {
        let at = days.iter().position(|day| day.date == date);
        at.map(|at| vec![days.remove(at)])
    };
    let found = match at {
        At::Day { chapter, date } => taken(&mut chapter_of(outline, chapter)?.days, date),
        At::Loose(date) => taken(&mut outline.loose, date),
        At::Between(id) => {
            let at = outline.between.iter().position(|between| *between == id);
            let days = days_in_between(outline, input, id);
            at.filter(|_| !days.is_empty()).map(|at| {
                outline.between.remove(at);
                days
            })
        }
        At::LeftOut(_) => None,
    };
    found.ok_or(OutlineEditError::NotHere)
}

/// A recording over several days is left out as a whole.
fn as_one(days: Vec<OutlineDay>) -> Option<OutlineDay> {
    let mut days = days.into_iter();
    let mut first = days.next()?;
    first.photos.extend(days.flat_map(|day| day.photos));
    Some(first)
}

fn take_back(
    outline: &mut Outline,
    input: &ReviewInput,
    at: usize,
) -> Result<(), OutlineEditError> {
    if at >= outline.left_out.len() {
        return Err(OutlineEditError::NotHere);
    }
    let LeftOut { day, chapter } = outline.left_out.remove(at);
    let now = Now::of(input);
    let Some(id) = chapter else {
        put_back(outline, input, &now, day);
        return Ok(());
    };
    let emptied = outline.emptied.iter().position(|chapter| chapter.id == id);
    if let Some(at) = emptied {
        let chapter = outline.emptied.remove(at);
        outline.chapters.push(chapter);
    }
    // What it has may have got other dates while it was left out.
    let mut days = now.by_date(&day);
    if days.is_empty() {
        // All of it is gone, which only a new list tells.
        days.push(day);
    }
    match chapter_of(outline, id) {
        Ok(chapter) => {
            for day in days {
                put(&mut chapter.days, day, input);
            }
        }
        Err(_) => own_chapter(outline, days),
    }
    Ok(())
}

/// Without days and texts, which are private.
impl fmt::Debug for At {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            At::Day { .. } => "Day",
            At::Between(_) => "Between",
            At::Loose(_) => "Loose",
            At::LeftOut(_) => "LeftOut",
        })
    }
}

/// Only what is changed; how is private.
impl fmt::Debug for OutlineEdit {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(match self {
            OutlineEdit::TickChapter { .. } => "TickChapter",
            OutlineEdit::TickDay { .. } => "TickDay",
            OutlineEdit::TickBetween(_) => "TickBetween",
            OutlineEdit::Title { .. } => "Title",
            OutlineEdit::Keywords { .. } => "Keywords",
            OutlineEdit::Kind { .. } => "Kind",
            OutlineEdit::Move { .. } => "Move",
            OutlineEdit::Join { .. } => "Join",
            OutlineEdit::Split { .. } => "Split",
            OutlineEdit::LeaveOutChapter { .. } => "LeaveOutChapter",
            OutlineEdit::LeaveOut(_) => "LeaveOut",
            OutlineEdit::TakeBack { .. } => "TakeBack",
            OutlineEdit::Photo { .. } => "Photo",
        })
    }
}

#[cfg(test)]
pub(super) mod testing;
#[cfg(test)]
mod tests;
