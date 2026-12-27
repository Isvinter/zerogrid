//! What the user can change in a finished book, and how each change is taken
//! back.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::book::{Book, BookPhoto, Choice, Laid, Slot, Spread};
use crate::layout::{Layout, choices, relayout_since};
use crate::picture::{Crop, Measured};
use crate::render::is_printable;
use crate::source::Photo;
use crate::templates::{Rect, Spot, is_printed, spots};
use crate::write::Which;

#[cfg(test)]
mod tests;

/// The most characters of what the user writes.
pub const TITLE_MOST: usize = 80;
pub const CAPTION_MOST: usize = 120;
pub const DAY_TEXT_MOST: usize = 900;
pub const QUOTE_MOST: usize = 240;
/// For a photo nobody has judged: neither good nor bad.
const UNJUDGED: f32 = 0.5;

/// `None` always means: back to what was suggested. An empty text means: none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Edit {
    Title(Option<String>),
    Cover(Option<Uuid>),
    Caption {
        photo: Uuid,
        text: Option<String>,
    },
    DayText {
        day: usize,
        text: Option<String>,
    },
    Quote {
        day: usize,
        second: bool,
        text: Option<String>,
    },
    /// Takes over what [`crate::rewrite`] gave: as if typed, but never counted
    /// as words of the user.
    Take {
        which: Which,
        text: String,
    },
    /// Holds for the photo wherever it is, also on the cover.
    Crop {
        photo: Uuid,
        crop: Option<Crop>,
    },
    /// Only by a photo of the same day. If that one is in the book already, the
    /// two change places; if it was left out, the other one is afterwards.
    /// Without `with`, `photo` is the one shown, or the one suggested for its
    /// place. [`EditError::NoOther`] if no photo would move.
    Replace {
        spread: usize,
        photo: Uuid,
        with: Option<Uuid>,
    },
    LeaveOut {
        spread: usize,
        photo: Uuid,
        out: bool,
    },
    /// True: the next layout that fits.
    Layout {
        spread: usize,
        next: bool,
    },
    LeaveOutSpread {
        spread: usize,
        out: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum EditError {
    #[error("this is not at that place in the book")]
    NotHere,
    #[error("without its last photo there would be nothing on the page")]
    LastPhoto,
    #[error("a book needs at least one spread")]
    LastSpread,
    #[error("this spread would look as before")]
    NoOther,
    /// With the most characters there may be.
    #[error("the text is longer than {0} characters")]
    TooLong(usize),
}

/// Changes a book; if that fails, nothing of it.
pub fn apply(book: &mut Book, edit: Edit) -> Result<(), EditError> {
    let of_photos = matches!(edit, Edit::Replace { .. } | Edit::LeaveOut { .. });
    let puts_there = matches!(edit, Edit::Replace { with: Some(_), .. });
    let mut new = book.clone();
    let touched = change(&mut new, edit)?;
    for &spread in &touched {
        relayout_since(book, &mut new, spread);
    }
    // Words may be cleared all the same, even if only the date is left then: the
    // user sees that at once, and can leave out the spread.
    if of_photos && touched.iter().any(|&spread| is_emptied(book, &new, spread)) {
        return Err(EditError::LastPhoto);
    }
    // Two photos of different shapes may each fit only where they were. One that
    // is taken back is never refused for that: it could not be got rid of.
    if puts_there
        && let [spread] = touched[..]
        && photo_spots(book, spread) == photo_spots(&new, spread)
    {
        return Err(EditError::NoOther);
    }
    *book = new;
    Ok(())
}

/// The photos seen on a spread and their places, in a fixed order.
fn photo_spots(book: &Book, spread: usize) -> Vec<(Uuid, Rect)> {
    let spots = spots(book, spread).into_iter();
    let photos = spots.filter_map(|(spot, place)| match spot {
        Spot::Photo(id) => Some((id, place)),
        _ => None,
    });
    let mut photos: Vec<_> = photos.collect();
    photos.sort_by_key(|(id, _)| *id);
    photos
}

/// Makes a photo known that was not chosen, before it can replace one. `day` is
/// its place in [`Book::days`], which are those of [`crate::days`] of the
/// source. Nothing changes if the photo is known, or if there is no such day.
pub fn add_photo(book: &mut Book, day: usize, photo: &Photo, measured: &Measured) {
    let Some(day) = book.days.get_mut(day) else {
        return;
    };
    if book.photos.contains_key(&photo.id) {
        return;
    }
    let taken = |id: &Uuid| book.photos.get(id).and_then(|photo| photo.taken);
    let at = day.photos.partition_point(|id| taken(id) <= photo.taken);
    day.photos.insert(at, photo.id);
    let new = BookPhoto::new(photo, measured, UNJUDGED, String::new());
    book.photos.insert(photo.id, new);
}

/// Does the change but for the layout, and names the spreads that may need
/// another one, from the first to the last.
fn change(book: &mut Book, edit: Edit) -> Result<Vec<usize>, EditError> {
    use EditError::NotHere;
    match edit {
        Edit::Title(text) => return put(book, Which::Title, text, false),
        Edit::Caption { photo, text } => return put(book, Which::Caption(photo), text, false),
        Edit::DayText { day, text } => return put(book, Which::DayText(day), text, false),
        Edit::Quote { day, second, text } => {
            return put(book, Which::Quote { day, second }, text, false);
        }
        Edit::Take { which, text } => return put(book, which, Some(text), true),
        Edit::Cover(photo) => {
            if photo.is_some_and(|id| !book.photos.contains_key(&id)) {
                return Err(NotHere);
            }
            choose(&mut book.cover, photo.map(Some));
        }
        Edit::Crop { photo, crop } => {
            let photo = book.photos.get_mut(&photo).ok_or(NotHere)?;
            choose(&mut photo.crop, crop.map(inside));
        }
        Edit::Replace {
            spread,
            photo,
            with: Some(with),
        } => {
            let place = place_of(book, photo).filter(|place| place.spread == spread);
            let place = place.filter(|_| !is_left_out(book, photo));
            return exchange(book, place.ok_or(NotHere)?, with);
        }
        Edit::Replace {
            spread,
            photo,
            with: None,
        } => {
            let shown = place_of(book, photo).filter(|place| place.spread == spread);
            let suggested = || {
                let mut places = places(book).into_iter();
                places.find(|(p, slot)| p.spread == spread && slot.photo.suggested == photo)
            };
            let place = shown.or_else(|| Some(suggested()?.0)).ok_or(NotHere)?;
            let slot = slot_at(book, place).ok_or(NotHere)?;
            if slot.photo.edited.is_none() {
                return Err(EditError::NoOther);
            }
            let first = slot.photo.suggested;
            return exchange(book, place, first);
        }
        Edit::LeaveOut { spread, photo, out } => return leave_out(book, spread, photo, out),
        Edit::Layout { spread, next } => {
            let halves = if next {
                next_layout(book, spread)?.into_iter().map(Some).collect()
            } else {
                vec![None; 2]
            };
            let this = book.spreads.get_mut(spread).ok_or(NotHere)?;
            for ((_, laid), layout) in this.days_mut().into_iter().zip(halves) {
                let suggested = (&laid.template.suggested, &laid.places.suggested);
                let layout = layout.filter(|(name, places)| (name, places) != suggested);
                (laid.template.edited, laid.places.edited) = layout.unzip();
            }
        }
        Edit::LeaveOutSpread { spread, out } => {
            if spread >= book.spreads.len() {
                return Err(NotHere);
            }
            let mut others = book.spreads.iter().enumerate();
            if out && others.all(|(i, other)| i == spread || other.left_out()) {
                return Err(EditError::LastSpread);
            }
            if let Some(this) = book.spreads.get_mut(spread) {
                this.leave_out(out);
            }
        }
    }
    Ok(Vec::new())
}

/// Puts a text, of the user or `by_model`, in its place, and names the spreads
/// that may need another layout.
fn put(
    book: &mut Book,
    which: Which,
    text: Option<String>,
    by_model: bool,
) -> Result<Vec<usize>, EditError> {
    use EditError::NotHere;
    match which {
        Which::Title => write_in(&mut book.title, words(text, TITLE_MOST)?, by_model),
        Which::Caption(photo) => {
            let photo = book.photos.get_mut(&photo).ok_or(NotHere)?;
            write_in(&mut photo.caption, words(text, CAPTION_MOST)?, by_model);
        }
        Which::DayText(day) => {
            let first = *spreads_of(book, day).first().ok_or(NotHere)?;
            let day = book.days.get_mut(day).ok_or(NotHere)?;
            write_in(&mut day.text, words(text, DAY_TEXT_MOST)?, by_model);
            return Ok(vec![first]);
        }
        Which::Quote { day, second } => {
            // The layout of the first spread also minds the second quote, which
            // stands on the next one.
            let wanted = if second { 2 } else { 1 };
            let mut on = spreads_of(book, day);
            on.truncate(wanted);
            let day = book.days.get_mut(day).filter(|_| on.len() == wanted);
            let day = day.ok_or(NotHere)?;
            let quote = if second {
                &mut day.second
            } else {
                &mut day.quote
            };
            let text = words(text, QUOTE_MOST)?;
            let text = text.map(|text| Some(text).filter(|t| !t.is_empty()));
            write_in(quote, text, by_model);
            return Ok(on);
        }
    }
    Ok(Vec::new())
}

/// The texts of the days that belong to a spread, also if there is none or it
/// has no place there: those that can be changed.
pub fn texts_on(book: &Book, spread: usize) -> Vec<Which> {
    let on = book.spreads.get(spread).map(Spread::days);
    let of_day = |(day, _): (usize, &Laid)| {
        let nth = spreads_of(book, day).iter().position(|on| *on == spread);
        match nth {
            Some(0) => vec![Which::DayText(day), Which::Quote { day, second: false }],
            Some(1) => vec![Which::Quote { day, second: true }],
            _ => Vec::new(),
        }
    };
    on.into_iter().flatten().flat_map(of_day).collect()
}

/// As [`choose`], and minds who wrote it. A text of the model that comes back
/// as it is was only looked at: it stays that of the model.
fn write_in<T: PartialEq>(choice: &mut Choice<T>, new: Option<T>, by_model: bool) {
    let untouched = choice.by_model && choice.edited == new;
    choose(choice, new);
    choice.by_model = choice.edited.is_some() && (by_model || untouched);
}

/// What is the same as suggested is no change.
fn choose<T: PartialEq>(choice: &mut Choice<T>, new: Option<T>) {
    choice.edited = new.filter(|new| *new != choice.suggested);
}

/// What the user wrote, without blanks around it.
fn words(text: Option<String>, most: usize) -> Result<Option<String>, EditError> {
    let text = text.map(|text| text.trim().to_owned());
    match text {
        Some(text) if text.chars().count() > most => Err(EditError::TooLong(most)),
        text => Ok(text),
    }
}

/// A book with a number that is none could not be stored.
fn inside(crop: Crop) -> Crop {
    let inside = |at: f32| if at.is_nan() { 0.5 } else { at.clamp(0.0, 1.0) };
    Crop {
        x: inside(crop.x),
        y: inside(crop.y),
    }
}

/// Where a slot is.
#[derive(Clone, Copy, PartialEq)]
struct Place {
    spread: usize,
    /// 1 for the right one of two days.
    half: usize,
    slot: usize,
    day: usize,
}

/// All slots of the book.
fn places(book: &Book) -> Vec<(Place, &Slot)> {
    let mut places = Vec::new();
    for (spread, on) in book.spreads.iter().enumerate() {
        for (half, (day, laid)) in on.days().into_iter().enumerate() {
            for (slot, of) in laid.slots.iter().enumerate() {
                let place = Place {
                    spread,
                    half,
                    slot,
                    day,
                };
                places.push((place, of));
            }
        }
    }
    places
}

/// Where a photo is, also one that is left out.
fn place_of(book: &Book, photo: Uuid) -> Option<Place> {
    let mut places = places(book).into_iter();
    places
        .find(|(_, slot)| *slot.photo.shown() == photo)
        .map(|(place, _)| place)
}

fn slot_at(book: &mut Book, place: Place) -> Option<&mut Slot> {
    let mut halves = book.spreads.get_mut(place.spread)?.days_mut().into_iter();
    let (_, laid) = halves.nth(place.half)?;
    laid.slots.get_mut(place.slot)
}

/// The spreads a day is on, in their order.
fn spreads_of(book: &Book, day: usize) -> Vec<usize> {
    let has_day = |spread: &Spread| spread.days().iter().any(|(on, _)| *on == day);
    let spreads = book.spreads.iter().enumerate();
    spreads
        .filter(|(_, spread)| has_day(spread))
        .map(|(i, _)| i)
        .collect()
}

fn is_left_out(book: &Book, photo: Uuid) -> bool {
    book.photos.get(&photo).is_some_and(|p| p.left_out)
}

/// Puts `with` at a place, and the photo that was there where `with` was, if
/// that was anywhere.
fn exchange(book: &mut Book, at: Place, with: Uuid) -> Result<Vec<usize>, EditError> {
    let of_day = book.days.get(at.day);
    let of_day = of_day.is_some_and(|day| day.photos.contains(&with));
    if !of_day || !book.photos.contains_key(&with) {
        return Err(EditError::NotHere);
    }
    let from = place_of(book, with);
    let slot = slot_at(book, at).ok_or(EditError::NotHere)?;
    let gone = *slot.photo.shown();
    choose(&mut slot.photo, Some(with));
    if let Some(slot) = from.and_then(|from| slot_at(book, from)) {
        choose(&mut slot.photo, Some(gone));
    }
    // What comes in for a photo that is seen is seen.
    if is_left_out(book, with) && !is_left_out(book, gone) {
        for (photo, out) in [(with, false), (gone, true)] {
            if let Some(photo) = book.photos.get_mut(&photo) {
                photo.left_out = out;
            }
        }
    }
    // One that is nowhere is not left out of anything.
    if from.is_none()
        && let Some(gone) = book.photos.get_mut(&gone)
    {
        gone.left_out = false;
    }
    let mut touched = vec![at.spread];
    touched.extend(from.map(|from| from.spread));
    touched.sort_unstable();
    touched.dedup();
    Ok(touched)
}

fn leave_out(
    book: &mut Book,
    spread: usize,
    photo: Uuid,
    out: bool,
) -> Result<Vec<usize>, EditError> {
    let known = book.photos.get_mut(&photo).ok_or(EditError::NotHere)?;
    let was_out = std::mem::replace(&mut known.left_out, out);
    let place = place_of(book, photo);
    if !out {
        // It may have changed its place since it was left out.
        return Ok(place
            .filter(|_| was_out)
            .map(|p| p.spread)
            .into_iter()
            .collect());
    }
    let place = place.filter(|place| place.spread == spread);
    place.ok_or(EditError::NotHere)?;
    Ok(vec![spread])
}

/// Whether a day on a spread had something to show before, and has nothing now.
fn is_emptied(before: &Book, now: &Book, spread: usize) -> bool {
    let bare = bare_days(before, spread).into_iter();
    let mut both = bare.zip(bare_days(now, spread));
    both.any(|(before, now)| now && !before)
}

/// For each day on a spread whether nothing is there but its date, or not even
/// that.
fn bare_days(book: &Book, spread: usize) -> Vec<bool> {
    let days = book.spreads.get(spread).map(Spread::days);
    let is_bare = |(day, laid): (usize, &Laid)| {
        let first = spreads_of(book, day).first() == Some(&spread);
        let day = book.days.get(day).filter(|_| first);
        let has_words = day.is_some_and(|d| is_printable(d.text.shown()) || is_printed(&d.quote));
        laid.shown(&book.photos).is_empty() && !has_words
    };
    days.into_iter().flatten().map(is_bare).collect()
}

/// For each half of a spread that after the one shown; the first again after the
/// last.
fn next_layout(book: &Book, spread: usize) -> Result<Vec<Layout>, EditError> {
    let this = book.spreads.get(spread).ok_or(EditError::NotHere)?;
    let shown: Vec<&String> = this
        .days()
        .iter()
        .map(|(_, l)| l.template.shown())
        .collect();
    let is_shown = |halves: &Vec<Layout>| halves.iter().map(|(name, _)| name).eq(shown.clone());
    let mut all = choices(book, spread);
    let next = all.iter().position(is_shown).map_or(0, |i| i + 1) % all.len().max(1);
    if all.get(next).is_none_or(is_shown) {
        return Err(EditError::NoOther);
    }
    Ok(all.swap_remove(next))
}
