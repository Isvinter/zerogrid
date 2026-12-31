//! The fixed page templates, and what lies where on a spread.
//! Millimetres on the double page, from its upper left corner.
//!
//! A spread is put together from a template for each of its pages, so every
//! photo is on one page: in a glued book the fold would swallow a part of it.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::book::{Book, Choice, Laid};
use crate::render::is_printable;

/// How far the right page of a spread is from the left one, from margin to
/// margin.
const RIGHT: f32 = 296.0;
/// The room for the caption below a photo: two lines and a gap.
pub(crate) const CAPTION: f32 = 11.0;
/// The most characters of a text that is one line below the heading.
pub(crate) const SHORT_TEXT: usize = 60;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

const fn rect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    fn moved(self, right: f32) -> Rect {
        Rect {
            x: self.x + right,
            ..self
        }
    }
}

/// Places for photos, from left to right and from top to bottom.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub name: String,
    /// Heading and text of the day; none on its later spreads.
    pub text: Option<Rect>,
    pub places: Vec<Rect>,
    pub quote: Option<Rect>,
}

impl Template {
    pub(crate) fn quote_on_right(&self) -> bool {
        self.quote.is_some_and(|place| place.x > RIGHT)
    }

    /// What its first page begins with.
    pub(crate) fn start(&self) -> Start {
        match self.text {
            None => Start::Photos,
            Some(_) if self.name.starts_with("text") => Start::Text,
            Some(_) => Start::Line,
        }
    }
}

/// What a page begins with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Start {
    /// The heading of a day and one line.
    Line,
    /// The heading of a day and a longer text.
    Text,
    /// Photos only: a later spread of a day.
    Photos,
}

impl Start {
    /// That of the first page of a day with this text.
    pub(crate) fn of(text: &str) -> Start {
        if text.contains('\n') || text.chars().count() > SHORT_TEXT {
            Start::Text
        } else {
            Start::Line
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Photo(Uuid),
    Caption(Uuid),
    /// Heading and text of a day, by its place in [`Book::days`].
    DayText(usize),
    Quote(usize),
    /// The second note of a day, by the same.
    Second(usize),
    /// The title of the book on its cover.
    Title,
    /// The photo on the cover.
    Cover(Uuid),
}

/// What of a book is seen at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    /// The front of the cover.
    Cover,
    /// Two facing pages, by their place in [`Book::spreads`].
    Spread(usize),
    Back,
}

/// The template of one page, as the left one of its spread.
struct Page {
    name: &'static str,
    text: Option<Rect>,
    places: &'static [Rect],
    quote: Option<Rect>,
}

const fn page(
    name: &'static str,
    text: Option<Rect>,
    places: &'static [Rect],
    quote: Option<Rect>,
) -> Page {
    Page {
        name,
        text,
        places,
        quote,
    }
}

/// An upright photo as high as the page allows, on its right side.
const UPRIGHT: Rect = rect(168.0, 14.0, 115.0, 153.0);

/// Names: what the page begins with, the photos (L landscape, P upright), and
/// "quote" if there is a place for one.
static LINE: [Page; 12] = [
    page("line", Some(rect(15.0, 13.0, 268.0, 24.0)), &[], None),
    page(
        "line quote",
        Some(rect(15.0, 13.0, 268.0, 24.0)),
        &[],
        Some(rect(15.0, 60.0, 268.0, 80.0)),
    ),
    page(
        "line L",
        Some(rect(15.0, 13.0, 268.0, 24.0)),
        &[rect(61.0, 40.0, 222.0, 127.0)],
        None,
    ),
    page(
        "line L quote",
        Some(rect(15.0, 13.0, 268.0, 24.0)),
        &[rect(15.0, 40.0, 169.3, 127.0)],
        Some(rect(192.0, 40.0, 91.0, 127.0)),
    ),
    page(
        "line P",
        Some(rect(15.0, 13.0, 147.0, 24.0)),
        &[UPRIGHT],
        None,
    ),
    page(
        "line P quote",
        Some(rect(15.0, 13.0, 147.0, 24.0)),
        &[UPRIGHT],
        Some(rect(15.0, 60.0, 147.0, 80.0)),
    ),
    page(
        "line LL",
        Some(rect(15.0, 13.0, 131.0, 24.0)),
        &[
            rect(15.0, 68.75, 131.0, 98.25),
            rect(152.0, 14.0, 131.0, 98.25),
        ],
        None,
    ),
    page(
        "line LL quote",
        Some(rect(15.0, 13.0, 169.0, 24.0)),
        &[
            rect(15.0, 40.0, 169.3, 127.0),
            rect(190.0, 97.25, 93.0, 69.75),
        ],
        Some(rect(190.0, 14.0, 93.0, 72.0)),
    ),
    page(
        "line LP",
        Some(rect(15.0, 13.0, 147.0, 24.0)),
        &[rect(15.0, 56.75, 147.0, 110.25), UPRIGHT],
        None,
    ),
    page(
        "line PP",
        Some(rect(15.0, 13.0, 147.0, 24.0)),
        &[rect(67.0, 40.0, 95.0, 127.0), UPRIGHT],
        None,
    ),
    page(
        "line LP quote",
        Some(rect(15.0, 13.0, 147.0, 24.0)),
        &[rect(15.0, 78.5, 118.0, 88.5), UPRIGHT],
        Some(rect(15.0, 40.0, 147.0, 34.0)),
    ),
    page(
        "line PP quote",
        Some(rect(15.0, 13.0, 147.0, 24.0)),
        &[rect(15.0, 78.5, 66.4, 88.5), UPRIGHT],
        Some(rect(15.0, 40.0, 147.0, 34.0)),
    ),
];

/// Not for a day that shares its spread: it has at most two photos.
static LINE_THREE: [Page; 2] = [
    page(
        "line LLL",
        Some(rect(15.0, 13.0, 169.0, 24.0)),
        &[
            rect(15.0, 40.0, 169.3, 127.0),
            rect(190.0, 14.0, 93.0, 69.75),
            rect(190.0, 97.25, 93.0, 69.75),
        ],
        None,
    ),
    page(
        "line PPP",
        Some(rect(15.0, 13.0, 268.0, 24.0)),
        &[
            rect(15.0, 53.2, 85.3, 113.8),
            rect(106.3, 53.2, 85.3, 113.8),
            rect(197.6, 53.2, 85.3, 113.8),
        ],
        None,
    ),
];

static TEXT: [Page; 10] = [
    page("text", Some(rect(15.0, 13.0, 268.0, 75.0)), &[], None),
    page(
        "text quote",
        Some(rect(15.0, 13.0, 268.0, 75.0)),
        &[],
        Some(rect(15.0, 100.0, 268.0, 60.0)),
    ),
    page(
        "text L",
        Some(rect(15.0, 13.0, 118.0, 150.0)),
        &[rect(139.0, 14.0, 144.0, 108.0)],
        None,
    ),
    page(
        "text L quote",
        Some(rect(15.0, 13.0, 118.0, 95.0)),
        &[rect(139.0, 14.0, 144.0, 108.0)],
        Some(rect(15.0, 115.0, 118.0, 50.0)),
    ),
    page(
        "text P",
        Some(rect(15.0, 13.0, 147.0, 150.0)),
        &[UPRIGHT],
        None,
    ),
    page(
        "text P quote",
        Some(rect(15.0, 13.0, 147.0, 80.0)),
        &[UPRIGHT],
        Some(rect(15.0, 105.0, 147.0, 60.0)),
    ),
    page(
        "text LL",
        Some(rect(15.0, 13.0, 118.0, 62.0)),
        &[
            rect(15.0, 78.5, 118.0, 88.5),
            rect(139.0, 14.0, 144.0, 108.0),
        ],
        None,
    ),
    page(
        "text LL quote",
        Some(rect(15.0, 13.0, 118.0, 62.0)),
        &[
            rect(15.0, 78.5, 118.0, 88.5),
            rect(139.0, 14.0, 144.0, 108.0),
        ],
        Some(rect(139.0, 137.0, 144.0, 30.0)),
    ),
    page(
        "text LP",
        Some(rect(15.0, 13.0, 147.0, 62.0)),
        &[rect(15.0, 78.5, 118.0, 88.5), UPRIGHT],
        None,
    ),
    page(
        "text PP",
        Some(rect(15.0, 13.0, 147.0, 62.0)),
        &[rect(15.0, 78.5, 66.5, 88.5), UPRIGHT],
        None,
    ),
];

static TEXT_THREE: [Page; 2] = [
    page(
        "text LLL",
        Some(rect(15.0, 13.0, 168.0, 62.0)),
        &[
            rect(15.0, 78.5, 118.0, 88.5),
            rect(189.0, 14.0, 94.0, 70.5),
            rect(189.0, 96.5, 94.0, 70.5),
        ],
        None,
    ),
    page(
        "text PPP",
        Some(rect(15.0, 13.0, 268.0, 62.0)),
        &[
            rect(15.0, 78.5, 66.4, 88.5),
            rect(87.4, 78.5, 66.4, 88.5),
            rect(159.8, 78.5, 66.4, 88.5),
        ],
        None,
    ),
];

/// Pages with nothing but photos. An "a" and a "b" are mirrored. A landscape
/// photo alone is trimmed above and below to fill the page, or it is whole and
/// has a quote beside it.
static PHOTOS: [Page; 19] = [
    page("", None, &[], None),
    page("L", None, &[rect(15.0, 14.0, 268.0, 153.0)], None),
    page(
        "L quote",
        None,
        &[rect(15.0, 14.0, 204.0, 153.0)],
        Some(rect(225.0, 14.0, 58.0, 153.0)),
    ),
    page("P", None, &[rect(91.5, 14.0, 115.0, 153.0)], None),
    page(
        "LLa",
        None,
        &[
            rect(15.0, 14.0, 94.0, 70.5),
            rect(115.0, 41.0, 168.0, 126.0),
        ],
        None,
    ),
    page(
        "LLb",
        None,
        &[
            rect(15.0, 14.0, 168.0, 126.0),
            rect(189.0, 96.5, 94.0, 70.5),
        ],
        None,
    ),
    page(
        "LLc",
        None,
        &[
            rect(15.0, 14.0, 131.0, 98.25),
            rect(152.0, 68.75, 131.0, 98.25),
        ],
        None,
    ),
    page(
        "PP",
        None,
        &[
            rect(31.0, 14.0, 115.0, 153.0),
            rect(152.0, 14.0, 115.0, 153.0),
        ],
        None,
    ),
    page(
        "LP",
        None,
        &[rect(15.0, 56.75, 147.0, 110.25), UPRIGHT],
        None,
    ),
    page(
        "PL",
        None,
        &[
            rect(15.0, 14.0, 115.0, 153.0),
            rect(136.0, 14.0, 147.0, 110.25),
        ],
        None,
    ),
    page(
        "LLLa",
        None,
        &[
            rect(15.0, 14.0, 94.0, 70.5),
            rect(15.0, 96.5, 94.0, 70.5),
            rect(115.0, 41.0, 168.0, 126.0),
        ],
        None,
    ),
    page(
        "LLLb",
        None,
        &[
            rect(15.0, 14.0, 168.0, 126.0),
            rect(189.0, 14.0, 94.0, 70.5),
            rect(189.0, 96.5, 94.0, 70.5),
        ],
        None,
    ),
    page(
        "PPP",
        None,
        &[
            rect(15.0, 14.0, 85.3, 113.8),
            rect(106.3, 14.0, 85.3, 113.8),
            rect(197.6, 14.0, 85.3, 113.8),
        ],
        None,
    ),
    page(
        "LPP",
        None,
        &[
            rect(15.5, 45.0, 120.0, 90.0),
            rect(141.5, 45.0, 67.5, 90.0),
            rect(215.0, 45.0, 67.5, 90.0),
        ],
        None,
    ),
    page(
        "LLP",
        None,
        &[
            rect(26.5, 14.0, 94.0, 70.5),
            rect(26.5, 96.5, 94.0, 70.5),
            rect(126.5, 14.0, 115.0, 153.0),
        ],
        None,
    ),
    page(
        "PLL",
        None,
        &[
            rect(26.5, 14.0, 115.0, 153.0),
            rect(147.5, 14.0, 94.0, 70.5),
            rect(147.5, 96.5, 94.0, 70.5),
        ],
        None,
    ),
    page(
        "LLLLa",
        None,
        &[
            rect(15.0, 14.0, 58.0, 43.5),
            rect(15.0, 68.75, 58.0, 43.5),
            rect(15.0, 123.5, 58.0, 43.5),
            rect(79.0, 14.0, 204.0, 153.0),
        ],
        None,
    ),
    page(
        "LLLLb",
        None,
        &[
            rect(15.0, 14.0, 204.0, 153.0),
            rect(225.0, 14.0, 58.0, 43.5),
            rect(225.0, 68.75, 58.0, 43.5),
            rect(225.0, 123.5, 58.0, 43.5),
        ],
        None,
    ),
    page(
        "LLLLc",
        None,
        &[
            rect(52.0, 14.0, 94.0, 70.5),
            rect(152.0, 14.0, 94.0, 70.5),
            rect(52.0, 96.5, 94.0, 70.5),
            rect(152.0, 96.5, 94.0, 70.5),
        ],
        None,
    ),
];

/// The pages a spread, or the half of one, can begin with.
fn lefts(start: Start) -> impl Iterator<Item = &'static Page> {
    let (pages, more): (&[Page], &[Page]) = match start {
        Start::Line => (&LINE, &LINE_THREE),
        Start::Text => (&TEXT, &TEXT_THREE),
        Start::Photos => (&PHOTOS, &[]),
    };
    pages.iter().chain(more)
}

/// Two pages next to each other. Only one of them has a quote.
fn joined(left: &Page, right: &Page) -> Template {
    let moved = right.places.iter().map(|p| p.moved(RIGHT));
    Template {
        name: format!("{} | {}", left.name, right.name),
        text: left.text,
        places: left.places.iter().copied().chain(moved).collect(),
        quote: left.quote.or(right.quote.map(|place| place.moved(RIGHT))),
    }
}

fn alone(page: &Page) -> Template {
    Template {
        name: page.name.to_owned(),
        text: page.text,
        places: page.places.to_vec(),
        quote: page.quote,
    }
}

/// The templates of a whole spread for `n` photos; there are some for 0 to 6.
pub(crate) fn full(n: usize, start: Start) -> Vec<Template> {
    let fits = |left: &Page, right: &Page| {
        // No page is empty if there are photos enough; a single one is on the
        // right, next to the words.
        left.places.len() + right.places.len() == n
            && (n == 0 || !right.places.is_empty())
            && (n < 2 || !left.places.is_empty())
            && (left.quote.is_none() || right.quote.is_none())
    };
    lefts(start)
        .flat_map(|left| PHOTOS.iter().map(move |right| (left, right)))
        .filter(|(left, right)| fits(left, right))
        .map(|(left, right)| joined(left, right))
        .collect()
}

/// The templates of half a spread for `n` photos, as its left half; there are
/// some for 0 to 2.
pub(crate) fn half(n: usize, start: Start) -> Vec<Template> {
    lefts(start)
        .filter(|page| page.places.len() == n)
        .map(alone)
        .collect()
}

/// The template a spread or half of one names.
pub(crate) fn named(name: &str) -> Option<Template> {
    let find = |name: &str| {
        [Start::Line, Start::Text, Start::Photos]
            .into_iter()
            .flat_map(lefts)
            .find(|page| page.name == name)
    };
    match name.split_once(" | ") {
        Some((left, right)) => Some(joined(find(left)?, find(right)?)),
        None => find(name).map(alone),
    }
}

/// What lies where on a spread, for the setting and later for clicks in Base.
/// Nothing on the pages of routes. The text and the quote of a day are on its
/// first spread only, its second note on the second one. A spread that is left
/// out has its spots all the same, a photo that is left out has none.
pub fn spots(book: &Book, spread: usize) -> Vec<(Spot, Rect)> {
    let Some(spread) = book.spreads.get(spread) else {
        return Vec::new();
    };
    let days = spread.days().into_iter().zip([0.0, RIGHT]);
    days.flat_map(|((day, laid), moved)| spots_of(book, day, laid, moved))
        .collect()
}

/// What lies where on a part, from its upper left corner; on a spread as in
/// [`spots`], on the back nothing.
pub fn spots_of_part(book: &Book, part: Part) -> Vec<(Spot, Rect)> {
    match part {
        Part::Cover => {
            let (title, photo) = cover_places(book);
            let photo = photo.map(|(id, place)| (Spot::Cover(id), place));
            [(Spot::Title, title)].into_iter().chain(photo).collect()
        }
        Part::Spread(spread) => spots(book, spread),
        Part::Back => Vec::new(),
    }
}

/// The room for title and period on the cover, and the photo if there is one.
pub(crate) fn cover_places(book: &Book) -> (Rect, Option<(Uuid, Rect)>) {
    let photo = book.cover.shown().map(|id| {
        let upright = book.photos.get(&id).is_some_and(|p| p.height > p.width);
        let place = if upright {
            rect(102.5, 24.0, 92.0, 123.0)
        } else {
            rect(78.5, 38.0, 140.0, 105.0)
        };
        (id, place)
    });
    let top = if photo.is_some() { 156.0 } else { 90.0 };
    // For two lines and the period, with 8 mm to the edge below.
    (rect(20.0, top, 257.0, 46.0), photo)
}

/// Whether there is a quote of which something can be printed.
pub(crate) fn is_printed(quote: &Choice<Option<String>>) -> bool {
    quote.shown().as_deref().is_some_and(is_printable)
}

/// The spots of one day on a spread.
fn spots_of(book: &Book, day: usize, laid: &Laid, right: f32) -> Vec<(Spot, Rect)> {
    let Some(template) = named(laid.template.shown()) else {
        return Vec::new();
    };
    let text = template.text.map(|place| (Spot::DayText(day), place));
    let quote = template
        .quote
        .zip(book.days.get(day))
        .and_then(|(place, of)| {
            // Only the first spread of a day begins with its text.
            let (spot, quote) = if template.text.is_some() {
                (Spot::Quote(day), &of.quote)
            } else {
                (Spot::Second(day), &of.second)
            };
            is_printed(quote).then_some((spot, place))
        });
    let mut spots: Vec<(Spot, Rect)> = text.into_iter().chain(quote).collect();
    let photos = laid.in_places(&book.photos).into_iter();
    for (photo, &place) in photos.zip(&template.places) {
        let Some(photo) = photo else { continue };
        spots.push((Spot::Photo(photo), place));
        let below = Rect {
            y: place.y + place.h,
            h: CAPTION,
            ..place
        };
        spots.push((Spot::Caption(photo), below));
    }
    for (_, place) in &mut spots {
        *place = place.moved(right);
    }
    spots
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::book::tests::{L, P, days_of, note, source};
    use crate::book::{Spread, make};
    use crate::select::Amount;
    use crate::write::{DayTexts, Texts};

    const STARTS: [Start; 3] = [Start::Line, Start::Text, Start::Photos];

    /// Every template where it can lie: a half also on the right.
    pub(crate) fn all() -> Vec<Template> {
        let mut all = Vec::new();
        for start in STARTS {
            all.extend((0..=6).flat_map(|n| full(n, start)));
        }
        for start in [Start::Line, Start::Text] {
            for half in (0..=2).flat_map(|n| half(n, start)) {
                let moved = |p: Rect| p.moved(RIGHT);
                all.push(Template {
                    name: half.name.clone(),
                    text: half.text.map(moved),
                    places: half.places.iter().copied().map(moved).collect(),
                    quote: half.quote.map(moved),
                });
                all.push(half);
            }
        }
        all
    }

    fn overlap(a: &Rect, b: &Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn no_place_touches_fold_edge_or_axis() {
        for t in all() {
            // Words must not be cut in two either.
            for p in t.places.iter().chain(&t.quote).chain(&t.text) {
                assert!(
                    p.x >= 15.0 && p.x + p.w <= 579.01 && p.y >= 13.0 && p.y + p.h <= 167.01,
                    "{}: {p:?}",
                    t.name
                );
                assert!(p.x + p.w <= 283.01 || p.x >= 310.99, "{}: {p:?}", t.name);
            }
        }
    }

    #[test]
    fn no_two_places_overlap() {
        for t in all() {
            // With the room for captions, the quote and the text of the day.
            let areas: Vec<Rect> = t
                .places
                .iter()
                .map(|p| Rect {
                    h: p.h + CAPTION,
                    ..*p
                })
                .chain(t.quote)
                .chain(t.text)
                .collect();
            for (i, a) in areas.iter().enumerate() {
                for b in &areas[i + 1..] {
                    assert!(!overlap(a, b), "{}: {a:?} {b:?}", t.name);
                }
            }
        }
    }

    #[test]
    fn there_are_templates_for_every_number_of_photos() {
        for start in STARTS {
            for n in 0..=6 {
                assert!(!full(n, start).is_empty(), "{n} {start:?}");
            }
        }
        for start in [Start::Line, Start::Text] {
            for n in 0..=2 {
                assert!(!half(n, start).is_empty(), "{n} {start:?}");
            }
        }
    }

    #[test]
    fn every_template_is_found_by_its_name() {
        for start in STARTS {
            let halves = (0..=2).flat_map(|n| half(n, start));
            for t in (0..=6).flat_map(|n| full(n, start)).chain(halves) {
                assert_eq!(named(&t.name), Some(t));
            }
        }
        assert_eq!(named("3a"), None);
        assert_eq!(named("line | nothing"), None);
    }

    #[test]
    fn a_long_text_gets_more_room_than_a_line() {
        assert_eq!(Start::of(""), Start::Line);
        assert_eq!(Start::of(&"ä".repeat(60)), Start::Line);
        assert_eq!(Start::of(&"ä".repeat(61)), Start::Text);
        assert_eq!(Start::of("a\nb"), Start::Text);
    }

    #[test]
    fn spots_name_photo_caption_and_text() {
        let mut source = source(&[&[L, P, L]]);
        source.notes.push(note(0, "kurz und gut"));
        let book = make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        );
        let photos = book.days[0].photos.clone();
        let spots = spots(&book, 0);
        assert_eq!(spots.len(), 2 * photos.len() + 2);
        // Template "line LP quote | L".
        for (spot, place) in [
            (Spot::DayText(0), rect(15.0, 13.0, 147.0, 24.0)),
            (Spot::Quote(0), rect(15.0, 40.0, 147.0, 34.0)),
            (Spot::Photo(photos[1]), UPRIGHT),
            (Spot::Caption(photos[1]), rect(168.0, 167.0, 115.0, 11.0)),
        ] {
            assert!(spots.contains(&(spot, place)), "{spot:?} in {spots:?}");
        }
    }

    #[test]
    fn there_is_no_spot_for_a_quote_that_is_not_shown() {
        let mut source = source(&[&[L, P, L]]);
        source.notes.push(note(0, "kurz und gut"));
        let mut book = make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        );
        book.days[0].quote.edited = Some(None);
        assert!(!spots(&book, 0).iter().any(|(s, _)| *s == Spot::Quote(0)));
        book.days[0].quote.reset();
        assert!(spots(&book, 0).iter().any(|(s, _)| *s == Spot::Quote(0)));
    }

    #[test]
    fn a_second_note_has_a_spot_only_while_it_is_shown() {
        let source = source(&[&[L; 8]]);
        let day = DayTexts {
            second: Some("Der Bus war voll.".into()),
            ..DayTexts::default()
        };
        let texts = Texts {
            days: vec![day],
            ..Texts::default()
        };
        let mut book = make(&source, &days_of(&source), Amount::Normal, &texts);
        // On either page, with the room of the photo beside it.
        for (name, moved) in [("L quote | LLLb", 0.0), ("LLLa | L quote", RIGHT)] {
            let Spread::Day { laid, .. } = &mut book.spreads[1] else {
                unreachable!()
            };
            laid.template = name.to_owned().into();
            let second = (Spot::Second(0), rect(225.0 + moved, 14.0, 58.0, 153.0));
            assert_eq!(spots(&book, 1)[0], second);
            for nothing in [None, Some("\u{1F44D}".to_owned())] {
                book.days[0].second.edited = Some(nothing);
                assert_eq!(spots(&book, 1).len(), 8);
            }
            book.days[0].second.reset();
        }
    }

    #[test]
    fn no_spread_has_two_quotes() {
        for t in STARTS
            .into_iter()
            .flat_map(|start| (0..=6).flat_map(move |n| full(n, start)))
        {
            assert!(t.name.matches("quote").count() < 2, "{}", t.name);
            assert_eq!(t.name.contains("quote"), t.quote.is_some(), "{}", t.name);
        }
    }

    #[test]
    fn only_the_first_spread_of_a_day_has_its_text_and_quote() {
        let mut source = source(&[&[L; 8]]);
        source.notes.push(note(0, "kurz und gut"));
        let book = make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        );
        let texts = |spread| {
            spots(&book, spread)
                .iter()
                .filter(|(s, _)| matches!(s, Spot::DayText(_) | Spot::Quote(_)))
                .count()
        };
        assert_eq!((texts(0), texts(1)), (2, 0));
        assert_eq!(spots(&book, 1).len(), 8);
    }

    #[test]
    fn the_right_one_of_two_days_is_on_the_right() {
        let source = source(&[&[L], &[L]]);
        let book = make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        );
        let (left, right) = (book.days[0].photos[0], book.days[1].photos[0]);
        assert_eq!(
            spots(&book, 0),
            [
                (Spot::DayText(0), rect(15.0, 13.0, 268.0, 24.0)),
                (Spot::Photo(left), rect(61.0, 40.0, 222.0, 127.0)),
                (Spot::Caption(left), rect(61.0, 167.0, 222.0, 11.0)),
                (Spot::DayText(1), rect(311.0, 13.0, 268.0, 24.0)),
                (Spot::Photo(right), rect(357.0, 40.0, 222.0, 127.0)),
                (Spot::Caption(right), rect(357.0, 167.0, 222.0, 11.0)),
            ]
        );
    }

    #[test]
    fn ways_and_a_spread_that_is_not_there_have_no_spots() {
        let mut book = make(&source(&[]), &[], Amount::Normal, &Texts::default());
        book.title = Choice::from(String::new());
        book.spreads = vec![Spread::Route {
            route: 0,
            left_out: false,
        }];
        book.spreads.push(Spread::Tours {
            routes: vec![0],
            left_out: false,
        });
        assert!(spots(&book, 0).is_empty() && spots(&book, 1).is_empty());
        assert!(spots(&book, 7).is_empty());
    }

    #[test]
    fn the_title_and_the_photo_of_the_cover_can_be_hit() {
        let source = source(&[&[L, P]]);
        let mut book = make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        );
        for (photo, place) in [
            (book.days[0].photos[0], rect(78.5, 38.0, 140.0, 105.0)),
            (book.days[0].photos[1], rect(102.5, 24.0, 92.0, 123.0)),
        ] {
            book.cover.edited = Some(Some(photo));
            let title = (Spot::Title, rect(20.0, 156.0, 257.0, 46.0));
            assert_eq!(
                spots_of_part(&book, Part::Cover),
                [title, (Spot::Cover(photo), place)]
            );
        }
        book.cover.edited = Some(None);
        assert_eq!(
            spots_of_part(&book, Part::Cover),
            [(Spot::Title, rect(20.0, 90.0, 257.0, 46.0))]
        );
        assert!(spots_of_part(&book, Part::Back).is_empty());
    }

    #[test]
    fn a_part_that_is_left_out_can_be_hit_all_the_same() {
        let source = source(&[&[L, P]]);
        let mut book = make(
            &source,
            &days_of(&source),
            Amount::Normal,
            &Texts::default(),
        );
        let before = spots_of_part(&book, Part::Spread(0));
        assert_eq!(before, spots(&book, 0));
        assert_eq!(before.len(), 5);
        let Spread::Day { left_out, .. } = &mut book.spreads[0] else {
            unreachable!()
        };
        *left_out = true;
        assert_eq!(spots_of_part(&book, Part::Spread(0)), before);
        book.spreads = vec![Spread::Route {
            route: 0,
            left_out: false,
        }];
        assert!(spots_of_part(&book, Part::Spread(0)).is_empty());
        assert!(spots_of_part(&book, Part::Spread(7)).is_empty());
    }
}
