//! What stands where on the pages, in millimetres on the double page.

use serde::Serialize;
use uuid::Uuid;

use super::axis::{AXIS, Axis, LEFT_AXIS, RIGHT_AXIS};
use super::fonts::clean;
use super::route::route_items;
use super::table::table_items;
use crate::BookError;
use crate::book::{Book, Choice, Route, Spread};
use crate::picture::Crop;
use crate::store::PHOTOS;
use crate::templates::{Rect, Spot, cover_places, spots};
use crate::when::LocalTime;

pub(super) const COVER: &str = "Einband";

/// The fold of a double page; no text comes nearer to it than 8 mm.
pub(super) const FOLD: f32 = 297.0;
pub(super) const TEXT_MARGIN: f32 = 8.0;

pub(super) const HEADING_HEIGHT: f32 = 10.2;
/// From the top of a heading to the text below it.
pub(super) const BELOW_HEADING: f32 = 16.0;
pub(super) const CAPTION_GAP: f32 = 2.0;

/// What the template gets.
#[derive(Serialize)]
pub(super) struct Data {
    pub(super) title: String,
    pub(super) bleed: f32,
    /// The front, if it is to be drawn.
    pub(super) cover: Option<Vec<Item>>,
    pub(super) spreads: Vec<Vec<Item>>,
    /// Whether the back is to be drawn.
    pub(super) back: bool,
}

/// Something on a double page, in millimetres.
#[derive(Serialize)]
pub(super) struct Item {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
    #[serde(flatten)]
    pub(super) what: What,
}

#[derive(Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub(super) enum What {
    Photo {
        file: String,
    },
    Text {
        style: &'static str,
        clock: Option<String>,
        text: String,
    },
    /// The title of the book, and the period `below` mm from its top.
    Title {
        text: String,
        period: String,
        below: f32,
    },
    Axis,
    Rule,
    Dot,
    /// Points from the upper left corner of the item, as those of a profile.
    Track {
        sections: Vec<Vec<[f32; 2]>>,
        start: [f32; 2],
        goal: [f32; 2],
    },
    /// In the same place as the track, of which only one is drawn.
    Map {
        file: String,
        credit: String,
    },
    Profile {
        points: Vec<[f32; 2]>,
    },
}

/// The part of a photo or a map that is on a page.
#[derive(Serialize)]
pub(super) struct Cut {
    /// Its name for the template.
    pub(super) file: String,
    /// What it is cut from, in the folder of the book.
    pub(super) from: String,
    pub(super) crop: Crop,
    pub(super) w: f32,
    pub(super) h: f32,
    /// The day a photo is named by if it is missing; a map may be.
    #[serde(skip)]
    pub(super) day: Option<String>,
}

pub(super) const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

pub(super) fn item(place: Rect, what: What) -> Item {
    let Rect { x, y, w, h } = place;
    Item { x, y, w, h, what }
}

pub(super) fn text(style: &'static str, place: Rect, text: &str) -> Item {
    // Only the text of a day and a quote may have lines of their own.
    let text = clean(text, matches!(style, "body" | "quote"));
    let clock = None;
    item(place, What::Text { style, clock, text })
}

fn photo(book: &Book, photo: Uuid, place: Rect, day: String, cuts: &mut Vec<Cut>) -> Item {
    let crop = book.photos.get(&photo).map(|p| *p.crop.shown());
    let from = format!("{PHOTOS}/{photo}.jpg");
    let file = cut_from(from, crop.unwrap_or_default(), place, Some(day), cuts);
    item(place, What::Photo { file })
}

/// Has `place` filled from a file of the book, and names what comes of it.
pub(super) fn cut_from(
    from: String,
    crop: Crop,
    place: Rect,
    day: Option<String>,
    cuts: &mut Vec<Cut>,
) -> String {
    let file = format!("{}.jpg", cuts.len());
    cuts.push(Cut {
        file: file.clone(),
        from,
        crop,
        w: place.w,
        h: place.h,
        day,
    });
    file
}

/// Whether a tour of the book has pages of its own.
fn has_ways(book: &Book) -> bool {
    let mut spreads = book.spreads.iter();
    spreads.any(|spread| matches!(spread, Spread::Route { .. }))
}

/// The day a photo is on in a spread: one the user put there was not chosen for
/// any day.
pub(super) fn name_of_day(book: &Book, spread: usize, photo: Uuid) -> String {
    let days = book.spreads.get(spread).map(Spread::days);
    let mut days = days.unwrap_or_default().into_iter();
    days.find(|(_, laid)| laid.shown(&book.photos).contains(&photo))
        .and_then(|(day, _)| book.days.get(day))
        .map(|day| day.heading.clone())
        .unwrap_or_default()
}

pub(super) fn cover(book: &Book, cuts: &mut Vec<Cut>) -> Vec<Item> {
    let (place, shown) = cover_places(book);
    let title = clean(book.title.shown(), false);
    let mut period = clean(&book.period, false);
    // The name given to a tour without one has its day in it.
    if says(&title, &period) {
        period.clear();
    }
    let mut items = vec![item(
        place,
        What::Title {
            text: title,
            period,
            below: 18.0,
        },
    )];
    if let Some((id, place)) = shown {
        items.push(photo(book, id, place, COVER.to_owned(), cuts));
    }
    items
}

/// Whether `words` are in `text`, and not as a part of longer ones: "11. Mai"
/// does not say "1. Mai".
fn says(text: &str, words: &str) -> bool {
    text.match_indices(words).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + words.len()..].chars().next();
        ![before, after]
            .into_iter()
            .flatten()
            .any(char::is_alphanumeric)
    })
}

pub(super) fn spread(
    book: &Book,
    index: usize,
    cuts: &mut Vec<Cut>,
) -> Result<Vec<Item>, BookError> {
    let day_of = |day: usize| {
        let missing = || BookError::Typeset(format!("there is no day {day} in the book"));
        book.days.get(day).ok_or_else(missing)
    };
    let missing = || BookError::Typeset(format!("there is no spread {index} in the book"));
    let this = book.spreads.get(index).ok_or_else(missing)?;
    let route_of = |route: usize| {
        let missing = || BookError::Typeset(format!("there is no route {route} in the book"));
        book.routes.get(route).ok_or_else(missing)
    };
    let axes = match this {
        Spread::Day { .. } => &[AXIS][..],
        Spread::TwoDays { .. } => &[LEFT_AXIS, RIGHT_AXIS],
        Spread::Route { route, .. } => {
            let several = book.routes.len() > 1;
            return Ok(route_items(route_of(*route)?, several, cuts));
        }
        Spread::Tours { routes, .. } => {
            let tours: Vec<&Route> = routes
                .iter()
                .map(|route| route_of(*route))
                .collect::<Result<_, _>>()?;
            return Ok(table_items(&tours, has_ways(book)));
        }
    };
    let mut items = Vec::new();
    let spots = spots(book, index);
    for ((day, laid), &(x, w)) in this.days().into_iter().zip(axes) {
        let day = day_of(day)?;
        let shown = laid.shown(&book.photos);
        for id in &shown {
            // A photo must not be missing without a word.
            if !spots.iter().any(|(spot, _)| *spot == Spot::Photo(*id)) {
                let (day, n) = (&day.heading, shown.len());
                let template = laid.template.shown();
                return Err(BookError::Typeset(format!(
                    "{day}: the layout \"{template}\" has no places for {n} photos"
                )));
            }
        }
        if let Some(axis) = Axis::of(day, x, w) {
            let photos: Vec<Uuid> = laid.in_places(&book.photos).into_iter().flatten().collect();
            items.extend(axis.items(book, &photos));
        }
    }
    for (spot, place) in spots {
        match spot {
            Spot::Photo(id) => {
                items.push(photo(book, id, place, name_of_day(book, index, id), cuts))
            }
            Spot::Caption(id) => items.extend(caption(book, id, place)),
            Spot::DayText(day) => {
                let day = day_of(day)?;
                let heading = Rect {
                    h: HEADING_HEIGHT,
                    ..place
                };
                items.push(text("heading", heading, &day.heading));
                items.push(text("body", below_heading(place), day.text.shown()));
            }
            Spot::Quote(day) => items.extend(quote(&day_of(day)?.quote, place)),
            Spot::Second(day) => items.extend(quote(&day_of(day)?.second, place)),
            // Not on a spread.
            Spot::Title | Spot::Cover(_) => {}
        }
    }
    Ok(items)
}

fn quote(quote: &Choice<Option<String>>, place: Rect) -> Option<Item> {
    let quote = quote.shown().as_deref()?;
    Some(text("quote", place, quote))
}

fn caption(book: &Book, photo: Uuid, room: Rect) -> Option<Item> {
    let photo = book.photos.get(&photo)?;
    let clock = photo.taken.map(LocalTime::clock);
    Some(caption_text(room, clock, photo.caption.shown()))
}

pub(super) fn caption_text(room: Rect, clock: Option<String>, text: &str) -> Item {
    let place = Rect {
        y: room.y + CAPTION_GAP,
        h: room.h - CAPTION_GAP,
        ..room
    };
    let (style, text) = ("caption", clean(text, false));
    item(place, What::Text { style, clock, text })
}

/// The room for the text of a day in that for heading and text.
pub(super) fn below_heading(place: Rect) -> Rect {
    Rect {
        y: place.y + BELOW_HEADING,
        h: place.h - BELOW_HEADING,
        ..place
    }
}
