//! The books as the page has them.

use std::collections::BTreeMap;

use core_book::edit::{CAPTION_MOST, DAY_TEXT_MOST, QUOTE_MOST, TITLE_MOST};
use core_book::{
    Amount, Book, BookDay, BookPhoto, Choice, Crop, Entry, LocalTime, Order, Part, Progress, Spot,
    Spread, Unread, Which, Why, layouts, part_key, spots_of_part, texts_on,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::RunningBook;
use crate::book_pages::parts;

/// An [`Order`] as the page has it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderForm {
    pub(super) tours: Vec<Uuid>,
    pub(super) other_days: bool,
    pub(super) amount: AmountForm,
    pub(super) title: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum AmountForm {
    Short,
    Normal,
    Many,
}

impl From<OrderForm> for Order {
    fn from(form: OrderForm) -> Order {
        let title = form.title.map(|title| title.trim().to_owned());
        Order {
            tours: form.tours,
            other_days: form.other_days,
            amount: match form.amount {
                AmountForm::Short => Amount::Short,
                AmountForm::Normal => Amount::Normal,
                AmountForm::Many => Amount::Many,
            },
            title: title.filter(|title| !title.is_empty()),
        }
    }
}

impl From<Order> for OrderForm {
    fn from(order: Order) -> OrderForm {
        OrderForm {
            tours: order.tours,
            other_days: order.other_days,
            amount: match order.amount {
                Amount::Short => AmountForm::Short,
                Amount::Normal => AmountForm::Normal,
                Amount::Many => AmountForm::Many,
            },
            title: order.title,
        }
    }
}

/// A book in the list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct BookEntry {
    pub(super) id: Uuid,
    pub(super) title: String,
    pub(super) period: String,
    pub(super) pages: usize,
    /// The key of the picture of its cover.
    pub(super) cover: Option<String>,
    /// `finished`, or why it is not: `stopped`, `model_gone`, `failed`.
    /// `None`: nobody knows, and it can only be deleted.
    pub(super) stage: Option<&'static str>,
    pub(super) created_ms: Option<i64>,
    /// Why it cannot be read, if so: `damaged` or `newer`.
    pub(super) unread: Option<&'static str>,
}

impl From<Entry> for BookEntry {
    fn from(entry: Entry) -> BookEntry {
        BookEntry {
            id: entry.id,
            title: entry.title,
            period: entry.period,
            pages: entry.pages,
            cover: entry.cover,
            stage: entry.state.as_ref().map(|state| match state.stage {
                Progress::Finished => "finished",
                Progress::Unfinished(Why::Stopped) => "stopped",
                Progress::Unfinished(Why::ModelGone) => "model_gone",
                Progress::Unfinished(Why::Failed) => "failed",
            }),
            created_ms: entry.state.map(|state| state.created_ms),
            unread: entry.unread.map(|why| match why {
                Unread::Damaged => "damaged",
                Unread::Newer => "newer",
            }),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct BooksOverview {
    pub(super) books: Vec<BookEntry>,
    pub(super) running: Option<RunningBook>,
}

#[derive(Debug, Serialize)]
pub struct OpenBook {
    pub(super) entry: BookEntry,
    pub(super) order: OrderForm,
    pub(super) remarks: Vec<String>,
    pub(super) map_place: Size,
    /// None if the book is not finished.
    pub(super) parts: Vec<OpenPart>,
    pub(super) maps: Vec<WantedMap>,
    /// This and the rest: what can be changed, and what was suggested.
    pub(super) title: TextForm,
    pub(super) cover: PhotoChoice,
    /// All the book knows, also those left out or replaced.
    pub(super) photos: BTreeMap<Uuid, PhotoForm>,
    /// Named by their places here in spots, texts and edits.
    pub(super) days: Vec<DayForm>,
    pub(super) most: MostChars,
}

/// A text with its suggestion; an empty one is none.
#[derive(Debug, Default, PartialEq, Serialize)]
pub(super) struct TextForm {
    pub(super) suggested: String,
    /// `None`: as suggested.
    pub(super) edited: Option<String>,
    /// Whether `edited` was only taken over from the model.
    pub(super) by_model: bool,
}

impl From<&Choice<String>> for TextForm {
    fn from(text: &Choice<String>) -> TextForm {
        TextForm {
            suggested: text.suggested.clone(),
            edited: text.edited.clone(),
            by_model: text.by_model,
        }
    }
}

impl From<&Choice<Option<String>>> for TextForm {
    fn from(quote: &Choice<Option<String>>) -> TextForm {
        TextForm {
            suggested: quote.suggested.clone().unwrap_or_default(),
            edited: quote.edited.clone().map(Option::unwrap_or_default),
            by_model: quote.by_model,
        }
    }
}

/// The photo in a place, and the one suggested for it.
#[derive(Debug, Default, PartialEq, Serialize)]
pub(super) struct PhotoChoice {
    pub(super) photo: Option<Uuid>,
    pub(super) suggested: Option<Uuid>,
}

impl From<&Choice<Option<Uuid>>> for PhotoChoice {
    fn from(cover: &Choice<Option<Uuid>>) -> PhotoChoice {
        PhotoChoice {
            photo: *cover.shown(),
            suggested: cover.suggested,
        }
    }
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct PhotoForm {
    /// In pixels, of the copy in the book.
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) taken: Option<LocalTime>,
    pub(super) caption: TextForm,
    /// The one shown.
    pub(super) crop: Crop,
    pub(super) crop_edited: bool,
    pub(super) left_out: bool,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct DayForm {
    pub(super) heading: String,
    pub(super) text: TextForm,
    pub(super) quote: TextForm,
    pub(super) second: TextForm,
}

/// How many characters a text may have, without blanks around it.
#[derive(Debug, PartialEq, Serialize)]
pub(super) struct MostChars {
    title: usize,
    caption: usize,
    day_text: usize,
    quote: usize,
}

impl MostChars {
    pub(super) const ALLOWED: MostChars = MostChars {
        title: TITLE_MOST,
        caption: CAPTION_MOST,
        day_text: DAY_TEXT_MOST,
        quote: QUOTE_MOST,
    };
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Candidates {
    pub(super) photos: Vec<Candidate>,
    /// How many more there were that day which are not in Base any more.
    pub(super) gone: usize,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct Candidate {
    pub(super) photo: Uuid,
    /// Whether it is seen on a page that is not left out.
    pub(super) used: bool,
    pub(super) taken: Option<LocalTime>,
    /// Whether the book has a copy; else its tour has it.
    pub(super) in_book: bool,
}

/// In millimetres.
#[derive(Debug, PartialEq, Serialize)]
pub(super) struct Size {
    pub(super) width: f32,
    pub(super) height: f32,
}

#[derive(Debug, PartialEq, Serialize)]
pub(super) struct OpenPart {
    pub(super) key: String,
    pub(super) left_out: bool,
    pub(super) spots: Vec<OpenSpot>,
    /// How many layouts there are to choose from; 0 where there is no day.
    pub(super) layouts: usize,
    pub(super) layout_edited: bool,
    /// The photos of its places, also those left out; not that of the cover.
    pub(super) photos: Vec<PhotoChoice>,
    /// Those that belong here but for the captions, also one without words or
    /// without a place on the page.
    pub(super) texts: Vec<Which>,
}

/// In millimetres from the upper left corner of the part.
#[derive(Debug, PartialEq, Serialize)]
pub(super) struct OpenSpot {
    #[serde(flatten)]
    pub(super) what: SpotForm,
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) w: f32,
    pub(super) h: f32,
}

#[derive(Debug, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum SpotForm {
    Photo { photo: Uuid },
    Caption { photo: Uuid },
    DayText { day: usize },
    Quote { day: usize },
    Second { day: usize },
    Title,
    Cover { photo: Uuid },
}

impl From<Spot> for SpotForm {
    fn from(spot: Spot) -> SpotForm {
        match spot {
            Spot::Photo(photo) => SpotForm::Photo { photo },
            Spot::Caption(photo) => SpotForm::Caption { photo },
            Spot::DayText(day) => SpotForm::DayText { day },
            Spot::Quote(day) => SpotForm::Quote { day },
            Spot::Second(day) => SpotForm::Second { day },
            Spot::Title => SpotForm::Title,
            Spot::Cover(photo) => SpotForm::Cover { photo },
        }
    }
}

/// A way no map was drawn for yet.
#[derive(Debug, PartialEq, Serialize)]
pub(super) struct WantedMap {
    pub(super) route: usize,
    /// Longitude and latitude, section by section.
    pub(super) line: Vec<Vec<[f64; 2]>>,
}

pub(super) fn photo_forms(book: &Book) -> BTreeMap<Uuid, PhotoForm> {
    let form = |photo: &BookPhoto| PhotoForm {
        width: photo.width,
        height: photo.height,
        taken: photo.taken,
        caption: (&photo.caption).into(),
        crop: *photo.crop.shown(),
        crop_edited: photo.crop.edited.is_some(),
        left_out: photo.left_out,
    };
    let photos = book.photos.iter();
    photos.map(|(id, photo)| (*id, form(photo))).collect()
}

pub(super) fn day_forms(book: &Book) -> Vec<DayForm> {
    let form = |day: &BookDay| DayForm {
        heading: day.heading.clone(),
        text: (&day.text).into(),
        quote: (&day.quote).into(),
        second: (&day.second).into(),
    };
    book.days.iter().map(form).collect()
}

pub(super) fn open_parts(book: &Book) -> Vec<OpenPart> {
    parts(book)
        .into_iter()
        .map(|p| open_part(book, p))
        .collect()
}

fn open_part(book: &Book, part: Part) -> OpenPart {
    let spread = match part {
        Part::Spread(i) => book.spreads.get(i).map(|spread| (i, spread)),
        Part::Cover | Part::Back => None,
    };
    let days = spread.map(|(_, spread)| spread.days()).unwrap_or_default();
    let slots = days.iter().flat_map(|(_, laid)| &laid.slots);
    OpenPart {
        key: part_key(book, part),
        left_out: spread.is_some_and(|(_, spread)| spread.left_out()),
        layouts: spread.map_or(0, |(i, _)| layouts(book, i).len()),
        layout_edited: days
            .iter()
            .any(|(_, laid)| laid.template.edited.is_some() || laid.places.edited.is_some()),
        photos: slots
            .map(|slot| PhotoChoice {
                photo: Some(*slot.photo.shown()),
                suggested: Some(slot.photo.suggested),
            })
            .collect(),
        texts: match part {
            Part::Cover => vec![Which::Title],
            Part::Spread(i) => texts_on(book, i),
            Part::Back => Vec::new(),
        },
        spots: spots_of_part(book, part)
            .into_iter()
            .map(|(spot, place)| OpenSpot {
                what: spot.into(),
                x: place.x,
                y: place.y,
                w: place.w,
                h: place.h,
            })
            .collect(),
    }
}

/// None for the tours of the table: they are lines beside it.
pub(super) fn wanted_maps(book: &Book) -> Vec<WantedMap> {
    let in_table = |route: usize| {
        let mut spreads = book.spreads.iter();
        spreads.any(|s| matches!(s, Spread::Tours { routes, .. } if routes.contains(&route)))
    };
    let routes = book.routes.iter().enumerate();
    routes
        .filter(|(_, route)| route.map.is_none() && !route.map_tried)
        .filter(|(i, _)| !in_table(*i))
        .map(|(i, route)| WantedMap {
            route: i,
            line: route.line.clone(),
        })
        .collect()
}
