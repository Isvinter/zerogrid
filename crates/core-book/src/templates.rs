//! The fixed page templates, and what lies where on a spread.
//! Millimetres on the double page, from its upper left corner.

use uuid::Uuid;

use crate::book::{Book, Half, Spread};

/// How far the right half of a shared spread is from the left one.
const RIGHT: f32 = 292.0;
/// Heading and text of a day.
const DAY_TEXT: Rect = rect(20.0, 13.0, 118.0, 75.0);
/// The room for the caption below a photo.
const CAPTION: f32 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Template {
    pub name: &'static str,
    pub places: &'static [Rect],
    pub quote: Option<Rect>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Photo(Uuid),
    Caption(Uuid),
    /// Heading and text of a day, by its place in [`Book::days`].
    DayText(usize),
    Quote(usize),
}

static FULL: [Template; 30] = [
    Template {
        name: "6a",
        places: &[
            rect(20.0, 92.0, 100.0, 75.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(150.0, 132.0, 48.0, 36.0),
            rect(312.0, 20.0, 100.0, 75.0),
            rect(312.0, 109.0, 78.0, 58.0),
            rect(432.0, 20.0, 110.0, 147.0),
        ],
        quote: None,
    },
    Template {
        name: "6b",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 196.0, 147.0),
            rect(518.0, 20.0, 56.0, 42.0),
            rect(518.0, 72.0, 56.0, 42.0),
            rect(518.0, 125.0, 56.0, 42.0),
        ],
        quote: None,
    },
    Template {
        name: "6c",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 196.0, 147.0),
            rect(518.0, 20.0, 56.0, 42.0),
            rect(518.0, 72.0, 56.0, 42.0),
            rect(518.0, 125.0, 56.0, 42.0),
        ],
        quote: None,
    },
    Template {
        name: "6d",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 56.0, 42.0),
            rect(312.0, 72.0, 56.0, 42.0),
            rect(312.0, 125.0, 56.0, 42.0),
            rect(378.0, 20.0, 196.0, 147.0),
        ],
        quote: None,
    },
    Template {
        name: "6e",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 110.0, 147.0),
            rect(432.0, 20.0, 126.0, 94.0),
            rect(432.0, 127.0, 56.0, 42.0),
            rect(502.0, 127.0, 56.0, 42.0),
        ],
        quote: None,
    },
    Template {
        name: "6f",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(150.0, 132.0, 48.0, 36.0),
            rect(312.0, 20.0, 80.0, 107.0),
            rect(403.0, 20.0, 80.0, 107.0),
            rect(494.0, 20.0, 80.0, 107.0),
        ],
        quote: None,
    },
    Template {
        name: "5a",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 120.0, 90.0),
            rect(312.0, 124.0, 58.0, 43.0),
            rect(452.0, 20.0, 96.0, 128.0),
        ],
        quote: None,
    },
    Template {
        name: "5b",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 126.0, 94.0),
            rect(312.0, 127.0, 56.0, 42.0),
            rect(448.0, 20.0, 126.0, 94.0),
        ],
        quote: None,
    },
    Template {
        name: "5c",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 56.0, 42.0),
            rect(312.0, 72.0, 56.0, 42.0),
            rect(378.0, 20.0, 196.0, 147.0),
        ],
        quote: None,
    },
    Template {
        name: "5d",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 196.0, 147.0),
            rect(518.0, 20.0, 56.0, 42.0),
            rect(518.0, 72.0, 56.0, 42.0),
        ],
        quote: None,
    },
    Template {
        name: "5e",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 110.0, 147.0),
            rect(432.0, 20.0, 126.0, 94.0),
            rect(432.0, 127.0, 56.0, 42.0),
        ],
        quote: None,
    },
    Template {
        name: "5f",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 80.0, 107.0),
            rect(403.0, 20.0, 80.0, 107.0),
            rect(494.0, 20.0, 80.0, 107.0),
        ],
        quote: None,
    },
    Template {
        name: "5g",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 80.0, 107.0),
            rect(403.0, 20.0, 80.0, 107.0),
            rect(494.0, 20.0, 80.0, 107.0),
        ],
        quote: None,
    },
    Template {
        name: "4a",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 110.0, 147.0),
            rect(432.0, 20.0, 142.0, 106.0),
        ],
        quote: Some(rect(432.0, 140.0, 142.0, 30.0)),
    },
    Template {
        name: "4b",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 196.0, 147.0),
            rect(518.0, 20.0, 56.0, 42.0),
        ],
        quote: Some(rect(150.0, 134.0, 132.0, 34.0)),
    },
    Template {
        name: "4c",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 56.0, 42.0),
            rect(378.0, 20.0, 196.0, 147.0),
        ],
        quote: Some(rect(150.0, 134.0, 132.0, 34.0)),
    },
    Template {
        name: "4d",
        places: &[
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 80.0, 107.0),
            rect(403.0, 20.0, 80.0, 107.0),
            rect(494.0, 20.0, 80.0, 107.0),
        ],
        quote: Some(rect(312.0, 140.0, 262.0, 30.0)),
    },
    Template {
        name: "4e",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 126.0, 94.0),
            rect(448.0, 73.0, 126.0, 94.0),
        ],
        quote: Some(rect(312.0, 130.0, 126.0, 38.0)),
    },
    Template {
        name: "4f",
        places: &[
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 80.0, 107.0),
            rect(403.0, 20.0, 80.0, 107.0),
            rect(494.0, 20.0, 80.0, 107.0),
        ],
        quote: Some(rect(312.0, 140.0, 262.0, 30.0)),
    },
    Template {
        name: "3a",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 196.0, 147.0),
        ],
        quote: Some(rect(518.0, 20.0, 56.0, 120.0)),
    },
    Template {
        name: "3b",
        places: &[
            rect(20.0, 98.0, 92.0, 69.0),
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 196.0, 147.0),
        ],
        quote: Some(rect(150.0, 134.0, 132.0, 34.0)),
    },
    Template {
        name: "3c",
        places: &[
            rect(150.0, 45.0, 132.0, 99.0),
            rect(312.0, 20.0, 56.0, 42.0),
            rect(378.0, 20.0, 196.0, 147.0),
        ],
        quote: Some(rect(20.0, 110.0, 118.0, 50.0)),
    },
    Template {
        name: "3d",
        places: &[
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 110.0, 147.0),
            rect(432.0, 20.0, 110.0, 147.0),
        ],
        quote: Some(rect(20.0, 110.0, 118.0, 50.0)),
    },
    Template {
        name: "3e",
        places: &[
            rect(150.0, 20.0, 132.0, 99.0),
            rect(312.0, 20.0, 110.0, 147.0),
            rect(432.0, 20.0, 110.0, 147.0),
        ],
        quote: Some(rect(150.0, 134.0, 132.0, 34.0)),
    },
    Template {
        name: "2a",
        places: &[
            rect(150.0, 45.0, 132.0, 99.0),
            rect(312.0, 20.0, 196.0, 147.0),
        ],
        quote: Some(rect(20.0, 110.0, 118.0, 50.0)),
    },
    Template {
        name: "2b",
        places: &[
            rect(150.0, 20.0, 110.0, 147.0),
            rect(312.0, 20.0, 110.0, 147.0),
        ],
        quote: Some(rect(432.0, 20.0, 142.0, 60.0)),
    },
    Template {
        name: "2c",
        places: &[
            rect(150.0, 45.0, 132.0, 99.0),
            rect(312.0, 20.0, 110.0, 147.0),
        ],
        quote: Some(rect(20.0, 110.0, 118.0, 50.0)),
    },
    Template {
        name: "1a",
        places: &[rect(312.0, 20.0, 196.0, 147.0)],
        quote: Some(rect(150.0, 60.0, 132.0, 60.0)),
    },
    Template {
        name: "1b",
        places: &[rect(312.0, 20.0, 110.0, 147.0)],
        quote: Some(rect(150.0, 60.0, 132.0, 60.0)),
    },
    Template {
        name: "0a",
        places: &[],
        quote: Some(rect(312.0, 60.0, 262.0, 80.0)),
    },
];

static HALF: [Template; 6] = [
    Template {
        name: "half 2a",
        places: &[
            rect(20.0, 92.0, 100.0, 75.0),
            rect(150.0, 20.0, 132.0, 99.0),
        ],
        quote: None,
    },
    Template {
        name: "half 2b",
        places: &[
            rect(20.0, 92.0, 100.0, 75.0),
            rect(150.0, 20.0, 110.0, 147.0),
        ],
        quote: None,
    },
    Template {
        name: "half 2c",
        places: &[
            rect(20.0, 92.0, 56.0, 75.0),
            rect(150.0, 20.0, 110.0, 147.0),
        ],
        quote: None,
    },
    Template {
        name: "half 1a",
        places: &[rect(150.0, 20.0, 132.0, 99.0)],
        quote: None,
    },
    Template {
        name: "half 1b",
        places: &[rect(150.0, 20.0, 110.0, 147.0)],
        quote: None,
    },
    Template {
        name: "half 0a",
        places: &[],
        quote: Some(rect(150.0, 45.0, 132.0, 80.0)),
    },
];

/// The templates of a whole spread for `n` photos; there are some for 0 to 6.
pub fn full(n: usize) -> impl Iterator<Item = &'static Template> {
    FULL.iter().filter(move |t| t.places.len() == n)
}

/// The templates of half a spread for `n` photos, as its left half; there are
/// some for 0 to 2.
pub fn half(n: usize) -> impl Iterator<Item = &'static Template> {
    HALF.iter().filter(move |t| t.places.len() == n)
}

/// What lies where on a spread, for the setting and later for clicks in Base.
/// Nothing on the page of a route. The text and the quote of a day are on its
/// first spread only.
pub fn spots(book: &Book, spread: usize) -> Vec<(Spot, Rect)> {
    let (before, rest) = book.spreads.split_at(spread.min(book.spreads.len()));
    match rest.first() {
        Some(Spread::Day {
            day,
            template,
            places,
            ..
        }) => {
            let first = !before
                .iter()
                .any(|s| matches!(s, Spread::Day { day: other, .. } if other == day));
            page(book, *day, first, template, places, 0.0)
        }
        Some(Spread::TwoDays { left, right }) => {
            let of = |half: &Half, moved| {
                page(book, half.day, true, &half.template, &half.places, moved)
            };
            [of(left, 0.0), of(right, RIGHT)].concat()
        }
        Some(Spread::Route { .. }) | None => Vec::new(),
    }
}

/// The spots of one day, with its text and quote if `first`.
fn page(
    book: &Book,
    day: usize,
    first: bool,
    template: &str,
    photos: &[Uuid],
    right: f32,
) -> Vec<(Spot, Rect)> {
    let Some(template) = FULL.iter().chain(&HALF).find(|t| t.name == template) else {
        return Vec::new();
    };
    let mut spots = Vec::new();
    if first {
        spots.push((Spot::DayText(day), DAY_TEXT));
        let quoted = book
            .days
            .get(day)
            .is_some_and(|d| d.quote.shown().is_some());
        if let Some(place) = template.quote.filter(|_| quoted) {
            spots.push((Spot::Quote(day), place));
        }
    }
    for (&photo, &place) in photos.iter().zip(template.places) {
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
mod tests {
    use super::*;
    use crate::book::tests::{L, P, days_of, note, source};
    use crate::book::{Choice, make};
    use crate::select::Amount;

    /// Every template where it can lie: a half also on the right.
    fn all() -> Vec<(&'static str, Vec<Rect>, Option<Rect>, f32)> {
        let at = |t: &Template, right: f32| {
            let places = t.places.iter().map(|p| p.moved(right)).collect();
            (t.name, places, t.quote.map(|q| q.moved(right)), right)
        };
        FULL.iter()
            .chain(&HALF)
            .map(|t| at(t, 0.0))
            .chain(HALF.iter().map(|t| at(t, RIGHT)))
            .collect()
    }

    fn overlap(a: &Rect, b: &Rect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn no_place_touches_fold_edge_or_axis() {
        for (name, places, quote, _) in all() {
            // A quote must not be cut in two either.
            for p in places.into_iter().chain(quote) {
                assert!(
                    p.x >= 20.0 && p.x + p.w <= 574.0 && p.y >= 8.0 && p.y + p.h <= 170.0,
                    "{name}: {p:?}"
                );
                assert!(p.x + p.w <= 283.0 || p.x >= 311.0, "{name}: {p:?}");
            }
        }
    }

    #[test]
    fn no_two_places_overlap() {
        for (name, places, quote, right) in all() {
            // With the room for captions, the quote and the text of the day.
            let mut areas: Vec<Rect> = places
                .iter()
                .map(|p| Rect {
                    h: p.h + CAPTION,
                    ..*p
                })
                .collect();
            areas.extend(quote);
            areas.push(DAY_TEXT.moved(right));
            for (i, a) in areas.iter().enumerate() {
                for b in &areas[i + 1..] {
                    assert!(!overlap(a, b), "{name}: {a:?} {b:?}");
                }
            }
        }
    }

    #[test]
    fn there_are_templates_for_every_number_of_photos() {
        let names = |t: Vec<&Template>| t.iter().map(|t| t.name).collect::<Vec<_>>().join(" ");
        let fulls = (0..=6).map(|n| names(full(n).collect()));
        assert_eq!(
            fulls.collect::<Vec<_>>(),
            [
                "0a",
                "1a 1b",
                "2a 2b 2c",
                "3a 3b 3c 3d 3e",
                "4a 4b 4c 4d 4e 4f",
                "5a 5b 5c 5d 5e 5f 5g",
                "6a 6b 6c 6d 6e 6f"
            ]
        );
        let halves = (0..=2).map(|n| names(half(n).collect()));
        assert_eq!(
            halves.collect::<Vec<_>>(),
            ["half 0a", "half 1a half 1b", "half 2a half 2b half 2c"]
        );
    }

    #[test]
    fn spots_name_photo_caption_and_text() {
        let mut source = source(&[&[L, P, L]]);
        source.notes.push(note(0, "kurz und gut"));
        let book = make(&source, &days_of(&source), Amount::Normal);
        let photos = book.days[0].photos.clone();
        let spots = spots(&book, 0);
        assert_eq!(spots.len(), 2 * photos.len() + 2);
        // Template 3a.
        for (spot, place) in [
            (Spot::DayText(0), rect(20.0, 13.0, 118.0, 75.0)),
            (Spot::Quote(0), rect(518.0, 20.0, 56.0, 120.0)),
            (Spot::Photo(photos[1]), rect(150.0, 20.0, 110.0, 147.0)),
            (Spot::Caption(photos[1]), rect(150.0, 167.0, 110.0, 10.0)),
        ] {
            assert!(spots.contains(&(spot, place)), "{spot:?} in {spots:?}");
        }
    }

    #[test]
    fn there_is_no_spot_for_a_quote_that_is_not_shown() {
        let mut source = source(&[&[L, P, L]]);
        source.notes.push(note(0, "kurz und gut"));
        let mut book = make(&source, &days_of(&source), Amount::Normal);
        book.days[0].quote.edited = Some(None);
        assert!(!spots(&book, 0).iter().any(|(s, _)| *s == Spot::Quote(0)));
        book.days[0].quote.reset();
        assert!(spots(&book, 0).iter().any(|(s, _)| *s == Spot::Quote(0)));
    }

    #[test]
    fn only_the_first_spread_of_a_day_has_its_text_and_quote() {
        let mut source = source(&[&[L; 8]]);
        source.notes.push(note(0, "kurz und gut"));
        let book = make(&source, &days_of(&source), Amount::Normal);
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
        let book = make(&source, &days_of(&source), Amount::Normal);
        let (left, right) = (book.days[0].photos[0], book.days[1].photos[0]);
        assert_eq!(
            spots(&book, 0),
            [
                (Spot::DayText(0), rect(20.0, 13.0, 118.0, 75.0)),
                (Spot::Photo(left), rect(150.0, 20.0, 132.0, 99.0)),
                (Spot::Caption(left), rect(150.0, 119.0, 132.0, 10.0)),
                (Spot::DayText(1), rect(312.0, 13.0, 118.0, 75.0)),
                (Spot::Photo(right), rect(442.0, 20.0, 132.0, 99.0)),
                (Spot::Caption(right), rect(442.0, 119.0, 132.0, 10.0)),
            ]
        );
    }

    #[test]
    fn a_route_and_a_spread_that_is_not_there_have_no_spots() {
        let mut book = make(&source(&[]), &[], Amount::Normal);
        book.title = Choice::from(String::new());
        book.spreads = vec![Spread::Route { route: 0 }];
        assert!(spots(&book, 0).is_empty());
        assert!(spots(&book, 7).is_empty());
    }
}
