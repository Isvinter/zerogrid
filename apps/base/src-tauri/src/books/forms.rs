//! The books as the page has them.

use core_book::{
    Amount, Book, Entry, Order, Progress, Spot, Spread, Unread, Why, part_key, spots_of_part,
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

pub(super) fn open_parts(book: &Book) -> Vec<OpenPart> {
    let open = |part| OpenPart {
        key: part_key(book, part),
        left_out: match part {
            core_book::Part::Spread(i) => book.spreads.get(i).is_some_and(|s| s.left_out()),
            _ => false,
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
    };
    parts(book).into_iter().map(open).collect()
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
