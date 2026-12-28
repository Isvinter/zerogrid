//! Which photos share a spread, and which template shows them best.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use uuid::Uuid;

use crate::book::{Book, BookDay, BookPhoto, Half, Laid, Slot, Spread};
use crate::picture::WIDE;
use crate::templates::{Rect, Start, Template, full, half, is_printed, named};

/// The most photos of a spread.
const FULL_MOST: usize = 6;
/// The most photos of a day that shares its spread with another.
const HALF_MOST: usize = 2;
/// What it costs to cut off a whole photo. So much that one photo in a place
/// of the wrong shape costs more than all else together.
const CUT_OFF: f32 = 30.0;
/// The share a landscape photo alone on a page may lose above and below to
/// fill it: 4:3 loses 24 %.
const TRIMMED: f32 = 0.25;
/// What it costs to look like the page of a day before.
const SAME_AGAIN: f32 = 0.9;
/// What it costs that a photo stands before an earlier one.
const OUT_OF_ORDER: f32 = 0.15;
/// What a spread without a single photo would cost for its empty room.
const EMPTY: f32 = 3.0;
/// What it costs that the quote of a day has no place: more than emptier
/// pages, less than to cut off a good part of a photo.
const NO_QUOTE: f32 = 5.0;
/// What it costs that the second note of a day has no place: enough for it to
/// stand wherever a landscape photo would be alone. That one gets smaller, so
/// all others weigh up to 0.3 more.
const NO_SECOND: f32 = 0.5;
/// Places of one shape differ by less than this share.
const SAME_SHAPE: f32 = 0.01;
/// Up to this length of its longer side, measured by the other one, a photo is
/// nearly square: it suits upright places and landscape ones.
const NEARLY_SQUARE: f32 = 1.15;

/// The room for photos on both pages of a spread, in mm².
const SPREAD_AREA: f32 = 2.0 * 268.0 * 153.0;

/// The most tours in the table on a spread.
const TABLE_MOST: usize = 12;

type Photos = BTreeMap<Uuid, BookPhoto>;

/// The name of a template, and which slot is in each of its places, as in
/// [`Laid::places`].
pub(crate) type Layout = (String, Vec<Uuid>);
/// The templates for a number of photos and what the page begins with.
type Templates = fn(usize, Start) -> Vec<Template>;

/// The spreads of a book. `routes[i]` are the routes that end on day `i`. Those
/// that are `in_table` have no spread of their own, but share the last ones.
pub(crate) fn spreads(
    days: &[BookDay],
    photos: &Photos,
    routes: &[Vec<usize>],
    in_table: &[usize],
) -> Vec<Spread> {
    // Whether a day fits on half a spread, and has something to show there.
    let short =
        |day: Option<&BookDay>| day.is_some_and(|d| d.photos.len() <= HALF_MOST && is_shown(d));
    let mut spreads = Vec::new();
    let mut day = 0;
    while let Some(this) = days.get(day) {
        let mut next = day + 1;
        if short(Some(this)) && short(days.get(next)) {
            let left = half_of(day, this, photos, last_template(&spreads));
            let previous = Some(left.laid.template.shown().as_str());
            let right = half_of(next, &days[next], photos, previous);
            spreads.push(Spread::TwoDays {
                left,
                right,
                left_out: false,
            });
            next += 1;
        } else if is_shown(this) {
            let n = this.photos.len();
            let parts = n.div_ceil(FULL_MOST).max(1);
            for part in 0..parts {
                // Where they are not equal, the first ones have fewer photos:
                // that leaves room for the quote.
                let photos_here = &this.photos[part * n / parts..(part + 1) * n / parts];
                let words = Words::on(this, part);
                spreads.push(Spread::Day {
                    day,
                    laid: laid(photos, photos_here, full, words, last_template(&spreads)),
                    left_out: false,
                });
            }
        }
        let ended = routes.iter().take(next).skip(day).flatten();
        let ended = ended.filter(|route| !in_table.contains(route));
        spreads.extend(ended.map(|&route| Spread::Route {
            route,
            left_out: false,
        }));
        day = next;
    }
    let (n, parts) = (in_table.len(), in_table.len().div_ceil(TABLE_MOST));
    spreads.extend((0..parts).map(|part| Spread::Tours {
        routes: in_table[part * n / parts..(part + 1) * n / parts].to_vec(),
        left_out: false,
    }));
    spreads
}

/// Lays out one spread anew after a photo of it was replaced or left out, or the
/// text or a quote of its day changed: they need room. The first spread of a day
/// also depends on whether there is a second note, though that one stands on the
/// next. No other spread is touched, and texts, captions and crops stay. So does
/// a layout the user chose, as long as it has a fitting place for every photo and
/// room for the words.
pub fn relayout(book: &mut Book, spread: usize) {
    lay_out(book, spread, None);
}

/// As [`relayout`], but where nothing that differs from `before` asks for
/// another layout, the one there stays, even if by now the pages before it
/// would make another one a little better.
pub(crate) fn relayout_since(before: &Book, book: &mut Book, spread: usize) {
    lay_out(book, spread, Some(before));
}

fn lay_out(book: &mut Book, spread: usize, before: Option<&Book>) {
    let Some((earlier, [this, ..])) = book.spreads.split_at_mut_checked(spread) else {
        return;
    };
    let (templates, part) = (templates_of(this), part_of(earlier, this));
    let mut previous = last_template(earlier).map(str::to_owned);
    for (half, (day, laid)) in this.days_mut().into_iter().enumerate() {
        let lay_in = |days: &[BookDay], photos: &Photos, slots: &[Slot]| {
            let words = Words::of(days, day, part);
            lay(photos, slots, templates, words, previous.as_deref())
        };
        let new = lay_in(&book.days, &book.photos, &laid.slots);
        let old = before.and_then(|before| {
            let days = before.spreads.get(spread)?.days();
            let (_, laid) = days.get(half)?;
            Some(lay_in(&before.days, &before.photos, &laid.slots))
        });
        let words = Words::of(&book.days, day, part);
        let fits = fits(laid, &book.photos, words, has_quote(&new.0));
        if !fits || old.as_ref() != Some(&new) {
            suggest(laid, new, fits);
        }
        previous = Some(laid.template.shown().clone());
    }
}

/// How many spreads of its day come before a spread; 0 for one that is shared.
fn part_of(earlier: &[Spread], this: &Spread) -> usize {
    let Spread::Day { day, .. } = this else {
        return 0;
    };
    let same = |s: &&Spread| matches!(s, Spread::Day { day: other, .. } if other == day);
    earlier.iter().filter(same).count()
}

fn templates_of(spread: &Spread) -> Templates {
    match spread {
        Spread::TwoDays { .. } => half,
        _ => full,
    }
}

fn has_quote(template: &str) -> bool {
    named(template).is_some_and(|template| template.quote.is_some())
}

/// Changes what is suggested. What the user chose stays as it looked, if it
/// still `fits`.
fn suggest(laid: &mut Laid, (template, places): Layout, fits: bool) {
    let chosen = laid.template.edited.is_some() || laid.places.edited.is_some();
    if chosen && fits {
        // Where only one of the two was chosen, the other goes with it.
        laid.template.edited = Some(laid.template.shown().clone());
        laid.places.edited = Some(laid.places.shown().clone());
    } else {
        laid.template.reset();
        laid.places.reset();
    }
    laid.template.suggested = template;
    laid.places.suggested = places;
}

/// The layouts that fit the photos and words of a spread, in a fixed order: that
/// of [`crate::Edit::Layout`], which goes from the last one to the first again.
/// Each is named as its template. For two days on a spread, each layout of the
/// left one is there with each of the right one, their names parted by " || ".
/// None for a way and a table of tours.
pub fn layouts(book: &Book, spread: usize) -> Vec<String> {
    let name = |halves: Vec<Layout>| {
        let names: Vec<String> = halves.into_iter().map(|(name, _)| name).collect();
        names.join(" || ")
    };
    choices(book, spread).into_iter().map(name).collect()
}

/// The same as [`layouts`], each with a layout for each half of the spread.
pub(crate) fn choices(book: &Book, spread: usize) -> Vec<Vec<Layout>> {
    let Some((earlier, [this, ..])) = book.spreads.split_at_checked(spread) else {
        return Vec::new();
    };
    let (templates, part) = (templates_of(this), part_of(earlier, this));
    let of_halves = this.days().into_iter().map(|(day, laid)| {
        let words = Words::of(&book.days, day, part);
        layouts_of(laid, &book.photos, templates, words)
    });
    let with_each = |all: Vec<Vec<Layout>>, half: Vec<Layout>| {
        let longer = |start: &Vec<Layout>| {
            let start = start.clone();
            let longer = |next: &Layout| [&start[..], std::slice::from_ref(next)].concat();
            half.iter().map(longer).collect::<Vec<_>>()
        };
        all.iter().flat_map(longer).collect()
    };
    let all = of_halves.fold(vec![Vec::new()], with_each);
    // Without a day there is one layout of nothing.
    all.into_iter()
        .filter(|halves| !halves.is_empty())
        .collect()
}

/// The layouts of one day on a spread: the suggested one, and all that fit and
/// have a place for a quote just as that one has.
fn layouts_of(laid: &Laid, photos: &Photos, templates: Templates, words: Words) -> Vec<Layout> {
    let visible = Visible::of(photos, &laid.slots);
    let suggested = (&laid.template.suggested, &laid.places.suggested);
    let quoted = has_quote(suggested.0);
    let layout_in = |template: Template| {
        if template.name == *suggested.0 {
            return Some((template.name, suggested.1.clone()));
        }
        let fits = template.quote.is_some() == quoted && has_room(&template, words, quoted);
        let suits = |template: &Template, order: &[usize], photos: &[&BookPhoto]| {
            suit(template, order.iter().map(|&i| photos[i]))
        };
        fits.then(|| visible.best(&[template], words, None, &suits))?
    };
    let templates = templates(visible.slots.len(), words.start);
    templates.into_iter().filter_map(layout_in).collect()
}

/// Whether the layout shown has a place for each photo that is not left out, of
/// its shape, and room for the words. `quoted`: whether a quote can have a place.
fn fits(laid: &Laid, photos: &Photos, words: Words, quoted: bool) -> bool {
    let shown = laid.shown(photos);
    let in_places: Option<Vec<Uuid>> = laid.in_places(photos).into_iter().collect();
    let Some((template, in_places)) = named(laid.template.shown()).zip(in_places) else {
        return false;
    };
    let of_places: Vec<&BookPhoto> = in_places.iter().filter_map(|id| photos.get(id)).collect();
    of_places.len() == template.places.len()
        && of_places.len() == shown.len()
        && shown.iter().all(|id| in_places.contains(id))
        && suit(&template, of_places.into_iter())
        && has_room(&template, words, quoted)
}

/// Whether none of the photos, in the order of the places, stands upright where
/// it is not, or the other way round.
fn suit<'a>(template: &Template, photos: impl Iterator<Item = &'a BookPhoto>) -> bool {
    let suits = |(photo, place): (&BookPhoto, &Rect)| {
        let shape = shape(photo);
        is_nearly_square(shape) || (shape > 1.0) == (place.w > place.h)
    };
    photos.zip(&template.places).all(suits)
}

/// The photo suggested for a slot, in the shape of the one shown there if that
/// one does not suit the same places. A small difference, as between 4:3 and
/// 3:2, must not move it.
fn shaped_as(suggested: &BookPhoto, shown: &BookPhoto) -> BookPhoto {
    let (wanted, given) = (shape(suggested), shape(shown));
    let same = !is_nearly_square(wanted) && (wanted > 1.0) == (given > 1.0);
    let (width, height) = if same || is_nearly_square(given) {
        (suggested.width, suggested.height)
    } else {
        (shown.width, shown.height)
    };
    BookPhoto {
        width,
        height,
        ..suggested.clone()
    }
}

fn is_nearly_square(shape: f32) -> bool {
    shape.max(1.0 / shape) <= NEARLY_SQUARE
}

/// Whether a template has room for the text of a day, and for its quote if that
/// can have a place, and no hole for one that is not there.
fn has_room(template: &Template, words: Words, quoted: bool) -> bool {
    let start = template.start();
    let for_text = start == words.start || (start, words.start) == (Start::Text, Start::Line);
    let for_quote = match (&template.quote, words.quote) {
        (None, _) => !quoted,
        (Some(_), Quote::None) => false,
        (Some(_), Quote::AtText) => !template.quote_on_right(),
        (Some(_), Quote::OnEither | Quote::Second) => true,
    };
    for_text && for_quote
}

/// The words of a day that need room on a spread.
#[derive(Clone, Copy)]
struct Words {
    start: Start,
    quote: Quote,
}

/// Which quote is on a spread, and where it may stand.
#[derive(Clone, Copy)]
enum Quote {
    None,
    /// That of the day, on the page of its text.
    AtText,
    /// The same beside a photo of the other page too. Only for a day with a
    /// second note: books of before must not change.
    OnEither,
    /// The second note, if no photo loses more of its edges for it.
    Second,
}

impl Quote {
    /// What it costs that it has no place.
    fn missing(self) -> f32 {
        match self {
            Quote::None => 0.0,
            Quote::AtText | Quote::OnEither => NO_QUOTE,
            Quote::Second => NO_SECOND,
        }
    }
}

impl Words {
    const NONE: Words = Words {
        start: Start::Photos,
        quote: Quote::None,
    };

    fn of(days: &[BookDay], day: usize, part: usize) -> Words {
        days.get(day)
            .map_or(Words::NONE, |day| Words::on(day, part))
    }

    /// Those on a spread of a day, of which the first is 0.
    fn on(day: &BookDay, part: usize) -> Words {
        let (quote, second) = (is_printed(&day.quote), is_printed(&day.second));
        match part {
            0 => Words {
                start: Start::of(day.text.shown()),
                quote: match (quote, second) {
                    (false, _) => Quote::None,
                    (true, false) => Quote::AtText,
                    (true, true) => Quote::OnEither,
                },
            },
            1 if second => Words {
                quote: Quote::Second,
                ..Words::NONE
            },
            _ => Words::NONE,
        }
    }
}

fn is_shown(day: &BookDay) -> bool {
    !day.photos.is_empty() || is_printed(&day.quote)
}

fn half_of(day: usize, of: &BookDay, photos: &Photos, previous: Option<&str>) -> Half {
    let laid = laid(photos, &of.photos, half, Words::on(of, 0), previous);
    Half { day, laid }
}

/// The template of the last page of a day that is printed.
fn last_template(spreads: &[Spread]) -> Option<&str> {
    let printed = spreads.iter().rev().filter(|s| !s.left_out());
    printed
        .filter_map(|s| s.days().pop())
        .map(|(_, laid)| laid.template.shown().as_str())
        .next()
}

fn slots(ids: &[Uuid]) -> Vec<Slot> {
    let slot = |&id: &Uuid| Slot { photo: id.into() };
    ids.iter().map(slot).collect()
}

/// Photos laid out for the first time; the rest is as in [`lay`].
fn laid(
    photos: &Photos,
    ids: &[Uuid],
    templates: Templates,
    words: Words,
    previous: Option<&str>,
) -> Laid {
    let slots = slots(ids);
    let (template, places) = lay(photos, &slots, templates, words, previous);
    Laid {
        template: template.into(),
        places: places.into(),
        slots,
    }
}

/// The best layout for those of `slots` whose photo is not left out. They are in
/// the order of time. There is one for every number of photos a spread or half
/// of one is given.
fn lay(
    photos: &Photos,
    slots: &[Slot],
    templates: Templates,
    words: Words,
    previous: Option<&str>,
) -> Layout {
    let visible = Visible::of(photos, slots);
    let templates = templates(visible.slots.len(), words.start);
    // Room for a quote that is not there would be a hole.
    let plain = |template: &Template, _: &[usize], _: &[&BookPhoto]| template.quote.is_none();
    let best = |allowed: Allowed| visible.best(&templates, words, previous, allowed);
    let best = match words.quote {
        Quote::None => best(&plain),
        Quote::AtText => best(&|template, _, _| !template.quote_on_right()),
        Quote::OnEither => best(&|_, _, _| true),
        Quote::Second => best(&plain).and_then(|(name, places)| {
            let of_places = |id: &Uuid| visible.slots.iter().position(|slot| slot == id);
            let plain: Vec<usize> = places.iter().filter_map(of_places).collect();
            let without = templates.iter().find(|t| t.name == name)?;
            best(&|template, order, photos| {
                let lost = cut_offs(template, order, photos);
                let before = cut_offs(without, &plain, photos);
                let mut both = lost.iter().zip(&before);
                template.quote.is_none() || both.all(|(lost, before)| *lost < before + SAME_SHAPE)
            })
        }),
    };
    best.unwrap_or((String::new(), visible.slots))
}

/// Says whether photos, given in the order of time, may stand in this order in
/// the places of a template.
type Allowed<'a> = &'a dyn Fn(&Template, &[usize], &[&BookPhoto]) -> bool;

/// The slots whose photo is not left out, in the order of time.
struct Visible<'a> {
    /// Named as in [`Laid::places`].
    slots: Vec<Uuid>,
    shown: Vec<&'a BookPhoto>,
    /// The photos suggested for them.
    suggested: Vec<&'a BookPhoto>,
}

impl<'a> Visible<'a> {
    fn of(photos: &'a Photos, slots: &[Slot]) -> Self {
        let mut visible = Visible {
            slots: Vec::new(),
            shown: Vec::new(),
            suggested: Vec::new(),
        };
        for Slot { photo } in slots {
            let shown = photos.get(photo.shown()).filter(|photo| !photo.left_out);
            let Some(shown) = shown else { continue };
            visible.slots.push(photo.suggested);
            visible.shown.push(shown);
            let suggested = photos.get(&photo.suggested);
            visible.suggested.push(suggested.unwrap_or(shown));
        }
        visible
    }

    /// The best layout is that for the suggested photos, so that one the user put
    /// in the place of another really stands there and is not moved for its
    /// score. Only if a photo does not suit its place, its own shape counts, but
    /// never its score: another photo the user put there is not to move for it.
    fn best(
        &self,
        templates: &[Template],
        words: Words,
        previous: Option<&str>,
        allowed: Allowed,
    ) -> Option<Layout> {
        let best = |photos: &[&BookPhoto]| best(templates, photos, words, previous, allowed);
        let suits = |(template, order): &(&Template, Vec<usize>)| {
            suit(template, order.iter().map(|&i| self.shown[i]))
        };
        let (template, order) = best(&self.suggested).filter(suits).or_else(|| {
            let shaped = self.suggested.iter().zip(&self.shown);
            let shaped: Vec<BookPhoto> = shaped.map(|(a, b)| shaped_as(a, b)).collect();
            best(&shaped.iter().collect::<Vec<_>>())
        })?;
        let places = order.iter().map(|&i| self.slots[i]).collect();
        Some((template.name.clone(), places))
    }
}

/// The template that costs least, with the order of the photos in its places.
fn best<'t>(
    templates: &'t [Template],
    photos: &[&BookPhoto],
    words: Words,
    previous: Option<&str>,
    allowed: Allowed,
) -> Option<(&'t Template, Vec<usize>)> {
    // The first of the least cost wins: templates come in their order, and
    // orders with fewer photos out of time first.
    let orders = ORDERS.get(photos.len())?;
    let best = templates
        .iter()
        .flat_map(|template| orders.iter().map(move |order| (template, order)))
        .filter(|(template, (_, order))| allowed(template, order, photos))
        .min_by_key(|(template, (swapped, order))| {
            let when = |costly: bool, cost: f32| if costly { cost } else { 0.0 };
            let again = when(previous == Some(template.name.as_str()), SAME_AGAIN);
            let missing = when(template.quote.is_none(), words.quote.missing());
            let in_places = order.iter().map(|&i| photos[i]);
            let cost = cost(template, in_places, words.quote)
                + again
                + missing
                + OUT_OF_ORDER * *swapped as f32;
            // Rounded, as the same summands in another order may differ a bit.
            (cost * 10_000.0).round() as i64
        });
    best.map(|(template, (_, order))| (template, order.clone()))
}

/// The [`orders`] of 0 to [`FULL_MOST`] photos: no template has places for more.
static ORDERS: LazyLock<Vec<Vec<Order>>> = LazyLock::new(|| (0..=FULL_MOST).map(orders).collect());

/// An order of things, and before it how many pairs of them are out of order.
type Order = (usize, Vec<usize>);

/// All orders of `n` things, by the pairs out of order, then by the first
/// things.
fn orders(n: usize) -> Vec<Order> {
    let mut orders = vec![(0, Vec::new())];
    for _ in 0..n {
        orders = orders
            .iter()
            .flat_map(|(swapped, order)| {
                (0..n).filter(|i| !order.contains(i)).map(move |i| {
                    let later = order.iter().filter(|&&o| o > i).count();
                    (swapped + later, [&order[..], &[i]].concat())
                })
            })
            .collect();
    }
    orders.sort();
    orders
}

/// How badly photos suit the places of a template: by what is cut off, by weak
/// photos in big places, and by the room that stays empty. `photos` are in the
/// order of the places.
fn cost<'a>(template: &Template, photos: impl Iterator<Item = &'a BookPhoto>, quote: Quote) -> f32 {
    let area = |place: &Rect| place.w * place.h;
    let largest = template.places.iter().map(area).fold(0.0, f32::max);
    // A second note fills the room that its photo leaves.
    let note = match quote {
        Quote::Second => template.quote.as_ref().map_or(0.0, area),
        _ => 0.0,
    };
    let filled = (template.places.iter().map(area).sum::<f32>() + note) / SPREAD_AREA;
    let suited: f32 = template
        .places
        .iter()
        .zip(photos)
        .map(|(place, photo)| {
            CUT_OFF * too_much_cut_off(photo, place) + area(place) / largest * (1.0 - photo.score)
        })
        .sum();
    suited + EMPTY * (1.0 - filled)
}

/// As [`cut_off`], but nothing where a photo is trimmed on purpose.
fn too_much_cut_off(photo: &BookPhoto, place: &Rect) -> f32 {
    let lost = cut_off(photo, place);
    let wide = place.w / place.h > WIDE - 0.01;
    if wide && lost <= TRIMMED { 0.0 } else { lost }
}

/// What each of `photos` loses in a template, where they are in this order.
fn cut_offs(template: &Template, order: &[usize], photos: &[&BookPhoto]) -> Vec<f32> {
    let mut lost = vec![0.0; photos.len()];
    for (&i, place) in order.iter().zip(&template.places) {
        lost[i] = cut_off(photos[i], place);
    }
    lost
}

/// The share of a photo that is lost when it fills a place in its own shape.
fn cut_off(photo: &BookPhoto, place: &Rect) -> f32 {
    let (shape, wanted) = (shape(photo), place.w / place.h);
    1.0 - (shape / wanted).min(wanted / shape)
}

/// The width of a photo by its height.
fn shape(photo: &BookPhoto) -> f32 {
    photo.width.max(1) as f32 / photo.height.max(1) as f32
}

#[cfg(test)]
mod tests {
    use rayon::prelude::*;

    use super::*;
    use crate::book::tests::{DAY, HOUR, L, P, days_of, note, source, tour};
    use crate::book::{Choice, make, notes_left_out};
    use crate::picture::Crop;
    use crate::select::{Amount, Picked};
    use crate::source::{Note, Source, Tour};
    use crate::templates::{Spot, spots};
    use crate::write::{DayTexts, Texts};

    fn book(source: &Source) -> Book {
        make(source, &days_of(source), Amount::Normal, &Texts::default())
    }

    /// D: a day, T: two days, R: a route, O: other tours, in a table.
    fn kinds(book: &Book) -> String {
        let kind = |s: &Spread| match s {
            Spread::Day { .. } => 'D',
            Spread::TwoDays { .. } => 'T',
            Spread::Route { .. } => 'R',
            Spread::Tours { .. } => 'O',
        };
        book.spreads.iter().map(kind).collect()
    }

    /// The templates of a spread, parted by "|".
    fn template(book: &Book, spread: usize) -> String {
        match &book.spreads[spread] {
            Spread::Day { laid, .. } => laid.template.shown().clone(),
            Spread::TwoDays { left, right, .. } => {
                let of = |half: &Half| half.laid.template.shown().clone();
                format!("{}|{}", of(left), of(right))
            }
            Spread::Route { .. } | Spread::Tours { .. } => String::new(),
        }
    }

    fn shown(book: &Book, spread: usize) -> Vec<Uuid> {
        match &book.spreads[spread] {
            Spread::Day { laid, .. } => laid.places.shown().clone(),
            Spread::TwoDays { left, right, .. } => [&left.laid, &right.laid]
                .map(|l| &l.places.shown()[..])
                .concat(),
            Spread::Route { .. } | Spread::Tours { .. } => Vec::new(),
        }
    }

    /// The layout of a spread of one day.
    fn day(book: &mut Book, spread: usize) -> &mut Laid {
        let Spread::Day { laid, .. } = &mut book.spreads[spread] else {
            unreachable!()
        };
        laid
    }

    fn places(book: &Book) -> Vec<usize> {
        (0..book.spreads.len())
            .map(|i| shown(book, i).len())
            .collect()
    }

    fn ids(numbers: &[u128]) -> Vec<Uuid> {
        numbers.iter().copied().map(Uuid::from_u128).collect()
    }

    #[test]
    fn eight_photos_of_a_day_make_two_spreads_of_four() {
        let book = book(&source(&[&[L; 8]]));
        assert_eq!(places(&book), [4, 4]);
        assert_eq!(shown(&book, 0), ids(&[1, 2, 3, 4]));
        assert_eq!(shown(&book, 1), ids(&[5, 6, 7, 8]));
    }

    #[test]
    fn the_photos_of_a_day_are_spread_evenly() {
        let of = |n: usize| places(&book(&source(&[&vec![L; n]])));
        assert_eq!(of(6), [6]);
        // The first spread has the quote, for which few photos leave room.
        assert_eq!(of(7), [3, 4]);
        assert_eq!(of(13), [4, 4, 5]);
        assert_eq!(of(15), [5, 5, 5]);
    }

    #[test]
    fn a_portrait_gets_an_upright_place() {
        assert_eq!(template(&book(&source(&[&[L, P, L]])), 0), "line LP | L");
        assert_eq!(template(&book(&source(&[&[L, L, L]])), 0), "line LL | L");
        assert_eq!(template(&book(&source(&[&[P]])), 0), "line | P");
        assert_eq!(template(&book(&source(&[&[L], &[P]])), 0), "line L|line P");
    }

    #[test]
    fn the_better_photo_gets_the_bigger_place() {
        // Square photos lose as much in every place, so the marks decide.
        let source = source(&[&[(3000, 3000); 6]]);
        let mut picked = days_of(&source);
        picked[0].chosen.iter_mut().for_each(|r| r.score = 1.0);
        for bad in 0..6 {
            let mut picked = picked.clone();
            picked[0].chosen[bad].score = 0.0;
            let weak = picked[0].chosen[bad].photo.id;
            let spots = spots(
                &make(&source, &picked, Amount::Normal, &Texts::default()),
                0,
            );
            let areas = spots.iter().filter_map(|(spot, place)| match spot {
                Spot::Photo(id) => Some((*id, place.w * place.h)),
                _ => None,
            });
            let largest = areas.clone().map(|(_, area)| area).fold(0.0, f32::max);
            let (_, its) = areas.into_iter().find(|(id, _)| *id == weak).unwrap();
            assert!(its < largest / 4.0, "{bad}: {its} of {largest}");
        }
    }

    /// Every order of `n` landscape and upright photos with at most `uprights`.
    fn mixes(n: usize, uprights: u32) -> Vec<Vec<(u32, u32)>> {
        (0..1_u32 << n)
            .filter(|mix| mix.count_ones() <= uprights)
            .map(|mix| {
                let shape = |i| if mix >> i & 1 == 1 { P } else { L };
                (0..n).map(shape).collect()
            })
            .collect()
    }

    /// The photos of a spread that lose more than a tenth.
    fn cropped(book: &Book, spread: usize) -> Vec<String> {
        let mut found = Vec::new();
        for (spot, place) in spots(book, spread) {
            if let Spot::Photo(id) = spot {
                let photo = &book.photos[&id];
                let lost = too_much_cut_off(photo, &place);
                if lost > 0.1 {
                    found.push(format!("{}: {} loses {lost}", template(book, spread), id));
                }
            }
        }
        found
    }

    #[test]
    fn no_mix_of_shapes_is_cropped_much() {
        let mut bad = Vec::new();
        let mut spreads = Vec::new();
        for (n, uprights) in [(1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 6)] {
            for mix in mixes(n, uprights) {
                spreads.push(vec![mix]);
            }
        }
        for left in [mixes(1, 1), mixes(2, 2)].concat() {
            for right in [mixes(1, 1), mixes(2, 2)].concat() {
                spreads.push(vec![left.clone(), right]);
            }
        }
        // Equally good photos, weak ones and mixed ones.
        for scores in [[0.5; 6], [0.0; 6], [0.1, 0.9, 0.4, 1.0, 0.0, 0.7]] {
            for days in &spreads {
                let days: Vec<&[(u32, u32)]> = days.iter().map(Vec::as_slice).collect();
                let source = source(&days);
                let mut picked = days_of(&source);
                for day in &mut picked {
                    for (photo, score) in day.chosen.iter_mut().zip(scores) {
                        photo.score = score;
                    }
                }
                let book = make(&source, &picked, Amount::Normal, &Texts::default());
                for photo in cropped(&book, 0) {
                    bad.push(format!("{scores:?} {days:?} {photo}"));
                }
                // Equally good photos of one shape are in the order of time.
                for shape in [L, P] {
                    let mut same = shown(&book, 0);
                    same.retain(|id| (book.photos[id].width, book.photos[id].height) == shape);
                    assert!(same.is_sorted() || scores[0] != scores[1], "{days:?}");
                }
                let again = make(&source, &picked, Amount::Normal, &Texts::default());
                assert_eq!(again.spreads, book.spreads);
            }
        }
        assert!(bad.is_empty(), "{bad:#?}");
    }

    /// The second of two such days must not look like the first, and a longer
    /// text and a quote take their room.
    #[test]
    fn no_mix_is_cropped_beside_words_or_on_a_second_day() {
        let mut bad = Vec::new();
        for (long, quoted) in [(false, false), (false, true), (true, false), (true, true)] {
            for mix in (1..=6).flat_map(|n| mixes(n, 6)) {
                let mut source = source(&[&mix, &mix]);
                if quoted {
                    source.notes = vec![note(0, "kurz"), note(1, "gut")];
                }
                for score in [0.0, 0.5] {
                    let mut picked = days_of(&source);
                    let photos = picked.iter_mut().flat_map(|p| &mut p.chosen);
                    photos.for_each(|r| r.score = score);
                    let mut book = make(&source, &picked, Amount::Normal, &Texts::default());
                    if long {
                        for day in &mut book.days {
                            day.text.edited = Some("Weit hinauf. ".repeat(20));
                        }
                        (0..book.spreads.len()).for_each(|i| relayout(&mut book, i));
                    }
                    let cropped = (0..book.spreads.len()).flat_map(|i| cropped(&book, i));
                    bad.extend(cropped.map(|c| format!("{long} {quoted} {score} {mix:?} {c}")));
                }
            }
        }
        assert!(bad.is_empty(), "{} {bad:#?}", bad.len());
    }

    /// A book of which each day has a second note.
    fn with_second(source: &Source) -> Book {
        let day = DayTexts {
            second: Some("Der Bus war voll.".into()),
            second_note: Some(1),
            ..DayTexts::default()
        };
        let texts = Texts {
            days: vec![day; 3],
            ..Texts::default()
        };
        make(source, &days_of(source), Amount::Normal, &texts)
    }

    /// What each photo of a spread loses, also where it is trimmed on purpose.
    fn lost(book: &Book, spread: usize) -> BTreeMap<Uuid, f32> {
        spots(book, spread)
            .into_iter()
            .filter_map(|(spot, place)| match spot {
                Spot::Photo(id) => Some((id, cut_off(&book.photos[&id], &place))),
                _ => None,
            })
            .collect()
    }

    fn has_second(book: &Book, spread: usize) -> bool {
        let spots = spots(book, spread);
        spots.iter().any(|(s, _)| matches!(s, Spot::Second(_)))
    }

    #[test]
    fn a_second_note_stands_beside_a_photo_that_is_whole() {
        let book = with_second(&source(&[&[L; 8]]));
        assert!(template(&book, 1).contains("L quote"));
        assert!(lost(&book, 1).values().all(|lost| *lost < 0.01));
        // Only there: neither on the first nor on a third spread.
        let book = with_second(&source(&[&[L; 13]]));
        let shown = [0, 1, 2].map(|spread| has_second(&book, spread));
        assert_eq!(shown, [false, true, false]);
    }

    #[test]
    fn without_a_second_note_the_photo_fills_its_page() {
        let book = book(&source(&[&[L; 8]]));
        assert!(!template(&book, 1).contains("quote"));
        assert!(lost(&book, 1).values().any(|lost| *lost > 0.2));
    }

    /// On a second spread, whatever its photos are.
    #[test]
    fn a_second_note_stands_wherever_a_landscape_photo_is_alone() {
        // Two full spreads, of which the second gets other photos.
        let source = source(&[&[L; 12]]);
        let books = [book(&source), with_second(&source)];
        let scores = [
            [0.5; 6],
            [0.0; 6],
            [1.0; 6],
            [0.1, 0.9, 0.4, 1.0, 0.0, 0.7],
            [0.4, 0.6, 0.5, 0.7, 0.3, 0.5],
        ];
        let all: Vec<_> = (1..=6)
            .flat_map(|n| mixes(n, 6))
            .flat_map(|mix| scores.map(|scores| (mix.clone(), scores)))
            .collect();
        let alone = all.par_iter().filter(|(mix, scores)| {
            let [without, with] = books.clone().map(|mut book| {
                for (i, photo) in book.photos.values_mut().skip(6).enumerate() {
                    photo.score = scores[i];
                    photo.left_out = i >= mix.len();
                    (photo.width, photo.height) = *mix.get(i).unwrap_or(&L);
                }
                relayout(&mut book, 1);
                book
            });
            assert!(!template(&without, 1).contains("quote"));
            assert_eq!(template(&with, 1).contains("quote"), has_second(&with, 1));
            // It never costs a photo more of its edges.
            let before = lost(&without, 1);
            for (id, now) in lost(&with, 1) {
                assert!(now < before[&id] + 0.01, "{mix:?} {scores:?} {id}");
            }
            if !has_second(&with, 1) {
                assert_eq!(with.spreads, without.spreads);
            }
            let alone = template(&without, 1).split(" | ").any(|page| page == "L");
            assert!(!alone || has_second(&with, 1), "{mix:?} {scores:?}");
            alone
        });
        assert!(alone.count() > 100);
    }

    #[test]
    fn a_quote_stands_on_the_other_page_only_if_there_is_a_second_note() {
        let mut source = source(&[&[L; 4]]);
        source.notes = vec![note(0, "kurz und gut")];
        assert_eq!(template(&book(&source), 0), "line L quote | LLLa");
        assert_eq!(template(&with_second(&source), 0), "line LLL | L quote");
        let quote = (Spot::Quote(0), 521.0);
        let on_right = |(s, place): &(Spot, Rect)| (*s, place.x) == quote;
        assert!(spots(&with_second(&source), 0).iter().any(on_right));
        for (long, score) in [(false, 0.5), (false, 0.0), (true, 0.5), (true, 0.0)] {
            for mix in (1..=6).flat_map(|n| mixes(n, 6)) {
                let mut source = self::source(&[&mix]);
                source.notes = vec![note(0, "kurz und gut")];
                let mut book = with_second(&source);
                let photos = book.photos.values_mut();
                photos.for_each(|photo| photo.score = score);
                if long {
                    book.days[0].text.edited = Some("Weit hinauf. ".repeat(20));
                }
                relayout(&mut book, 0);
                let cropped = cropped(&book, 0);
                assert!(cropped.is_empty(), "{long} {score} {mix:?} {cropped:?}");
                assert!(!has_second(&book, 0));
            }
        }
    }

    #[test]
    fn a_printed_second_note_is_not_left_out() {
        let mut source = source(&[&[L; 8]]);
        source.notes = vec![note(0, "kurz und gut"), note(0, "Der Bus war voll.")];
        let mut book = with_second(&source);
        assert_eq!(notes_left_out(&source, &book), 0);
        book.days[0].second.edited = Some(None);
        assert_eq!(notes_left_out(&source, &book), 1);
        // A spread without photos has no place for it.
        let mut book = with_second(&source);
        for slot in day(&mut book, 1).slots.clone() {
            book.photos.get_mut(slot.photo.shown()).unwrap().left_out = true;
        }
        relayout(&mut book, 1);
        assert!(!has_second(&book, 1));
        assert_eq!(notes_left_out(&source, &book), 1);
        // There is no second spread for it.
        source.photos.truncate(4);
        assert_eq!(notes_left_out(&source, &with_second(&source)), 1);
    }

    #[test]
    fn a_cleared_second_note_gives_its_room_back() {
        let source = source(&[&[L; 8]]);
        let mut book = with_second(&source);
        assert!(template(&book, 1).contains("quote"));
        let before = book.spreads.clone();
        for nothing in [None, Some("\u{1F44D}".to_owned())] {
            book.days[0].second.edited = Some(nothing);
            relayout(&mut book, 1);
            assert!(!template(&book, 1).contains("quote"));
            assert_eq!(book.spreads, self::book(&source).spreads);
            book.days[0].second.edited = Some(Some("Es war weit.".into()));
            relayout(&mut book, 1);
            assert_eq!(book.spreads, before);
        }
    }

    #[test]
    fn a_quote_without_printable_letters_gets_no_room() {
        let mut source = source(&[&[L, L]]);
        source.notes.push(note(0, "\u{1F44D}"));
        assert!(!template(&book(&source), 0).contains("quote"));
    }

    #[test]
    fn orders_are_all_there_and_those_near_to_time_come_first() {
        assert_eq!(orders(0), [(0, vec![])]);
        let three: Vec<(usize, Vec<usize>)> = orders(3);
        let expected = [
            (0, [0, 1, 2]),
            (1, [0, 2, 1]),
            (1, [1, 0, 2]),
            (2, [1, 2, 0]),
            (2, [2, 0, 1]),
            (3, [2, 1, 0]),
        ];
        assert_eq!(three, expected.map(|(n, order)| (n, order.to_vec())));
        assert_eq!(orders(6).len(), 720);
    }

    #[test]
    fn an_upright_first_photo_stays_whole() {
        let mut book = book(&source(&[&[P, L, L]]));
        assert!(cropped(&book, 0).is_empty());
        // The spread still knows the order of time.
        assert_ne!(shown(&book, 0), ids(&[1, 2, 3]));
        assert_eq!(day(&mut book, 0).slots, slots(&ids(&[1, 2, 3])));
    }

    #[test]
    fn neighbours_do_not_look_the_same() {
        for n in 3..=6 {
            let day = vec![L; n];
            let book = book(&source(&[&day[..]; 3]));
            let of = |spread| template(&book, spread);
            assert_ne!(of(0), of(1), "{n} photos");
            assert_ne!(of(1), of(2), "{n} photos");
            for spread in 0..3 {
                assert!(cropped(&book, spread).is_empty());
            }
        }
    }

    #[test]
    fn two_short_days_share_a_spread() {
        let book = book(&source(&[&[L, L], &[L]]));
        assert_eq!(kinds(&book), "T");
        assert_eq!(shown(&book, 0), ids(&[1, 2, 101]));
        // The third one stands alone.
        let three = self::book(&source(&[&[L], &[L], &[L]]));
        assert_eq!(kinds(&three), "TD");
    }

    #[test]
    fn a_short_day_between_long_ones_fills_its_spread() {
        let book = book(&source(&[&[L; 3], &[L], &[L; 3]]));
        assert_eq!(kinds(&book), "DDD");
        assert_eq!(template(&book, 1), "line | L");
    }

    #[test]
    fn a_tour_without_photos_has_only_its_route() {
        let book = book(&Source {
            tours: vec![tour(1, &[HOUR, 2 * HOUR])],
            ..Source::default()
        });
        assert!(matches!(book.spreads[..], [Spread::Route { route: 0, .. }]));
    }

    #[test]
    fn a_day_with_only_a_note_shows_its_quote() {
        let mut source = Source {
            notes: vec![note(0, "kurz und gut")],
            ..Source::default()
        };
        assert_eq!(template(&book(&source), 0), "line quote | ");
        source.notes = vec![note(0, &"x".repeat(161))];
        assert_eq!(kinds(&book(&source)), "");
    }

    #[test]
    fn a_day_with_only_a_note_shares_a_spread_too() {
        let mut source = source(&[&[L]]);
        source.notes.push(note(1, "kurz und gut"));
        assert_eq!(template(&book(&source), 0), "line L|line quote");
    }

    #[test]
    fn a_day_with_nothing_to_show_keeps_two_short_days_apart() {
        let mut source = source(&[&[L], &[], &[L]]);
        source.tours = vec![tour(1, &[DAY + HOUR])];
        assert_eq!(kinds(&book(&source)), "DRD");
        // Days without anything are not in the book at all.
        source.tours.clear();
        assert_eq!(kinds(&book(&source)), "T");
    }

    #[test]
    fn short_days_of_two_tours_are_followed_by_both_routes() {
        let mut source = source(&[&[L], &[L]]);
        source.tours = vec![tour(2, &[DAY + HOUR]), tour(1, &[HOUR])];
        source.tours[0].name = Some("zweite".into());
        source.tours[1].name = Some("erste".into());
        let book = book(&source);
        assert_eq!(kinds(&book), "TRR");
        let names: Vec<&str> = book.routes.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["erste", "zweite"]);
        assert_eq!(
            book.spreads[1..],
            [0, 1].map(|route| Spread::Route {
                route,
                left_out: false
            })
        );
    }

    #[test]
    fn the_route_follows_the_last_day_of_its_tour() {
        let mut source = source(&[&[L; 3], &[L; 3], &[L; 3]]);
        source.tours = vec![tour(1, &[HOUR, DAY + HOUR]), tour(2, &[2 * DAY + HOUR])];
        assert_eq!(kinds(&book(&source)), "DDRDR");
    }

    /// Tours on one day after the other, without anything else.
    fn bare(tours: u128) -> Vec<Tour> {
        (0..tours)
            .map(|i| tour(i + 1, &[i as i64 * DAY + HOUR, i as i64 * DAY + 2 * HOUR]))
            .collect()
    }

    fn timeless(id: u128) -> Tour {
        let mut tour = tour(id, &[0, HOUR]);
        for point in &mut tour.track.segments[0].points {
            point.time_ms = None;
        }
        tour
    }

    fn of_tour(tour: u128, note: Note) -> Note {
        Note {
            tour: Some(Uuid::from_u128(tour)),
            ..note
        }
    }

    /// Four tours on four days: the first has photos, the third a note.
    fn mixed(note: Note) -> Source {
        let mut source = source(&[&[L; 3]]);
        for photo in &mut source.photos {
            photo.tour = Some(Uuid::from_u128(1));
        }
        source.tours = bare(4);
        source.notes = vec![of_tour(3, note)];
        source
    }

    fn tables(book: &Book) -> Vec<&[usize]> {
        let routes = |s: &'_ Spread| matches!(s, Spread::Tours { .. });
        let tables = book.spreads.iter().filter(|s| routes(s));
        tables
            .map(|s| match s {
                Spread::Tours { routes, .. } => &routes[..],
                _ => &[],
            })
            .collect()
    }

    #[test]
    fn tours_without_photos_and_notes_share_a_table() {
        // Too long to be printed, but there.
        let book = book(&mixed(note(2, &"x".repeat(161))));
        assert_eq!(kinds(&book), "DRRO");
        assert_eq!(tables(&book), [[1, 3]]);
        assert!(matches!(book.spreads[1], Spread::Route { route: 0, .. }));
        assert!(matches!(book.spreads[2], Spread::Route { route: 2, .. }));
        assert_eq!(book.routes[3].date, "04.01.1970");
    }

    #[test]
    fn a_single_tour_keeps_its_way() {
        let source = Source {
            tours: bare(1),
            ..Source::default()
        };
        assert_eq!(kinds(&book(&source)), "R");
    }

    #[test]
    fn a_note_without_text_does_not_count() {
        let book = book(&mixed(note(2, " \n")));
        assert_eq!(kinds(&book).chars().last(), Some('O'));
        assert_eq!(tables(&book), [[1, 2, 3]]);
    }

    #[test]
    fn a_tour_of_which_no_photo_was_chosen_keeps_its_way() {
        let source = mixed(note(2, "kurz"));
        let nothing = vec![Picked::default(); 4];
        let book = make(&source, &nothing, Amount::Normal, &Texts::default());
        assert!(matches!(book.spreads[0], Spread::Route { route: 0, .. }));
        assert_eq!(tables(&book), [[1, 3]]);
    }

    #[test]
    fn what_names_no_tour_belongs_to_the_tours_of_its_day() {
        // As in a folder, where no photo and no note knows its tour.
        let mut source = source(&[&[L; 3]]);
        source.tours = bare(3);
        source.notes = vec![note(1, &"x".repeat(161))];
        let book = book(&source);
        assert_eq!(kinds(&book), "DRRO");
        assert_eq!(tables(&book), [[2]]);
    }

    #[test]
    fn many_tours_are_spread_evenly() {
        let rows_per_spread = |tours| -> Vec<usize> {
            let book = book(&Source {
                tours: bare(tours),
                ..Source::default()
            });
            assert!(tables(&book).concat().into_iter().eq(0..tours as usize));
            tables(&book).iter().map(|t| t.len()).collect()
        };
        assert_eq!(rows_per_spread(25), [8, 8, 9]);
        assert_eq!(rows_per_spread(12), [12]);
        assert_eq!(rows_per_spread(13), [6, 7]);
    }

    #[test]
    fn a_table_is_in_the_order_of_the_starts() {
        // The first one ends after the others.
        let tours = vec![
            tour(1, &[HOUR, 2 * DAY + HOUR]),
            tour(2, &[DAY + 2 * HOUR]),
            tour(3, &[DAY + HOUR]),
            // Without a time, but with a line; only the second has a day.
            Tour {
                name: Some("Am See".into()),
                ..timeless(4)
            },
            Tour {
                name: Some("1970-01-02 10:05 Wandern".into()),
                ..timeless(5)
            },
        ];
        let book = book(&Source {
            tours,
            ..Source::default()
        });
        let [table] = tables(&book)[..] else {
            unreachable!()
        };
        let of = |&route: &usize| book.routes[route].tour;
        assert_eq!(
            table.iter().map(of).collect::<Vec<_>>(),
            ids(&[1, 5, 3, 2, 4])
        );
        assert_eq!(
            table
                .iter()
                .map(|&r| book.routes[r].date.as_str())
                .collect::<Vec<_>>(),
            ["01.01.1970", "02.01.1970", "02.01.1970", "02.01.1970", ""]
        );
    }

    #[test]
    fn edits_survive_a_new_layout() {
        let mut source = source(&[&[L, P, L], &[L; 4]]);
        source.notes.push(note(0, "kurz und gut"));
        let mut book = book(&source);
        let (id, other) = (Uuid::from_u128(1), Uuid::from_u128(2));
        let before = book.spreads.clone();
        let photo = book.photos.get_mut(&id).unwrap();
        photo.caption.edited = Some("Mein Text".into());
        photo.crop.edited = Some(Crop { x: 0.2, y: 0.5 });
        book.days[0].text.edited = Some("Eigener Text".into());
        book.days[0].quote.edited = Some(Some("Eigenes Zitat".into()));
        book.title.edited = Some("Eigener Titel".into());

        book.photos.get_mut(&other).unwrap().left_out = true;
        relayout(&mut book, 0);
        assert_eq!(template(&book, 0), "line L quote | L");
        assert_eq!(shown(&book, 0), ids(&[1, 3]));
        assert_eq!(book.spreads[1], before[1]);

        book.photos.get_mut(&other).unwrap().left_out = false;
        relayout(&mut book, 0);
        assert_eq!(book.spreads, before);
        assert_eq!(book.photos[&id].caption.shown(), "Mein Text");
        assert_eq!(book.photos[&id].crop.shown().x, 0.2);
        assert_eq!(book.days[0].text.shown(), "Eigener Text");
        assert_eq!(book.days[0].quote.shown().as_deref(), Some("Eigenes Zitat"));
        assert_eq!(book.title.shown(), "Eigener Titel");
    }

    fn of_a_line() -> Words {
        Words {
            start: Start::Line,
            ..Words::NONE
        }
    }

    /// A book of one spread with these photos, for which the user chose the last
    /// layout that is not the suggested one.
    fn chosen(shapes: &[(u32, u32)]) -> (Book, Choice<String>, Choice<Vec<Uuid>>) {
        let mut book = book(&source(&[shapes]));
        let places = shown(&book, 0);
        let suggested = template(&book, 0);
        let others = full(shapes.len(), Start::Line).into_iter().rev();
        let photos = book.photos.clone();
        let laid = day(&mut book, 0);
        for other in others.filter(|t| t.quote.is_none() && t.name != suggested) {
            laid.template.edited = Some(other.name);
            laid.places.edited = Some(places.clone());
            if fits(laid, &photos, of_a_line(), false) {
                break;
            }
        }
        let (template, places) = (laid.template.clone(), laid.places.clone());
        assert!(template.edited.is_some());
        (book, template, places)
    }

    #[test]
    fn a_new_layout_keeps_the_choice_of_the_user_if_it_fits() {
        let (mut book, template, places) = chosen(&[L; 4]);
        let first = Uuid::from_u128(1);
        // Of the same shape.
        let spare = Uuid::from_u128(9);
        let photo = book.photos[&first].clone();
        book.photos.insert(spare, photo);
        day(&mut book, 0).slots[0].photo.edited = Some(spare);
        // Now the biggest place is for another one, so another layout is suggested.
        book.photos.values_mut().for_each(|p| p.score = 0.0);
        book.photos.get_mut(&Uuid::from_u128(2)).unwrap().score = 1.0;
        relayout(&mut book, 0);
        let laid = day(&mut book, 0);
        assert_ne!(
            (&laid.template.suggested, &laid.places.suggested),
            (&template.suggested, &places.suggested)
        );
        assert_eq!(laid.template.edited, template.edited);
        assert_eq!(laid.places.edited, places.edited);
        assert_eq!(laid.slots[0].photo.edited, Some(spare));
        assert!(
            spots(&book, 0)
                .iter()
                .any(|(s, _)| *s == Spot::Photo(spare))
        );
    }

    #[test]
    fn a_choice_for_another_number_or_shape_of_photos_is_dropped() {
        let first = Uuid::from_u128(1);
        type Change = fn(&mut BookPhoto);
        let changes: [Change; 2] = [
            |photo| photo.left_out = true,
            |photo| (photo.width, photo.height) = P,
        ];
        for change in changes {
            let (mut book, ..) = chosen(&[L; 4]);
            change(book.photos.get_mut(&first).unwrap());
            relayout(&mut book, 0);
            let laid = day(&mut book, 0);
            assert_eq!((&laid.template.edited, &laid.places.edited), (&None, &None));
            assert!(cropped(&book, 0).is_empty());
        }
    }

    #[test]
    fn a_choice_without_room_for_the_words_is_dropped() {
        let (mut long, ..) = chosen(&[L; 4]);
        long.days[0].text.edited = Some("Weit hinauf. ".repeat(20));
        let (mut quoted, ..) = chosen(&[L; 4]);
        quoted.days[0].quote.edited = Some(Some("kurz und gut".into()));
        for (book, has) in [(&mut long, "text"), (&mut quoted, "quote")] {
            relayout(book, 0);
            assert_eq!(day(book, 0).template.edited, None);
            assert!(template(book, 0).contains(has), "{}", template(book, 0));
        }
    }

    #[test]
    fn a_choice_with_more_room_than_the_text_needs_stays() {
        let mut book = book(&source(&[&[L; 4]]));
        book.days[0].text.edited = Some("Weit hinauf. ".repeat(20));
        relayout(&mut book, 0);
        let other = layouts(&book, 0)
            .into_iter()
            .rfind(|t| *t != template(&book, 0));
        day(&mut book, 0).template.edited = other.clone();
        book.days[0].text.edited = Some("Weit hinauf.".into());
        relayout(&mut book, 0);
        assert_eq!(day(&mut book, 0).template.edited, other);
    }

    /// Every layout offered is one that the next [`relayout`] leaves alone, and
    /// the suggested one is among them.
    #[test]
    fn what_is_offered_is_not_thrown_away() {
        let near = [(1120, 1000), (1000, 1120), (3000, 3000)];
        let mut sizes: Vec<Vec<(u32, u32)>> = (1..=6).flat_map(|n| mixes(n, 6)).collect();
        for n in 1..=5 {
            for mix in mixes(n, 5) {
                sizes.extend(near.map(|size| [&mix[..], &[size]].concat()));
            }
        }
        let texts = ["", &"Weit hinauf. ".repeat(20)];
        let quotes = [None, Some("kurz und gut".to_owned())];
        let bad: Vec<String> = sizes
            .par_iter()
            .flat_map_iter(|sizes| {
                // The second one is laid out as a later spread of a day.
                let days: [&[(u32, u32)]; 2] = [sizes, &[L, P]];
                let mut bad = Vec::new();
                for (text, quote) in texts
                    .iter()
                    .flat_map(|t| quotes.iter().map(move |q| (t, q)))
                {
                    let mut book = book(&source(&days));
                    book.days[0].text.edited = Some((*text).to_owned());
                    book.days[0].quote.edited = Some(quote.clone());
                    relayout(&mut book, 0);
                    let quoted = has_quote_spot(&book);
                    let all = choices(&book, 0);
                    let suggested = book.spreads[0].days().into_iter();
                    let suggested: Vec<Layout> = suggested
                        .map(|(_, l)| (l.template.suggested.clone(), l.places.suggested.clone()))
                        .collect();
                    if !all.contains(&suggested) {
                        bad.push(format!("{sizes:?}: not among {}", template(&book, 0)));
                    }
                    for halves in all {
                        let mut book = book.clone();
                        for ((_, laid), (name, places)) in
                            book.spreads[0].days_mut().into_iter().zip(halves)
                        {
                            laid.template.edited = Some(name);
                            laid.places.edited = Some(places);
                        }
                        let before = book.clone();
                        relayout(&mut book, 0);
                        if book != before || has_quote_spot(&book) != quoted {
                            bad.push(format!("{sizes:?} {}", template(&before, 0)));
                        }
                    }
                }
                bad
            })
            .collect();
        assert!(
            bad.is_empty(),
            "{} {:#?}",
            bad.len(),
            &bad[..bad.len().min(40)]
        );
    }

    fn has_quote_spot(book: &Book) -> bool {
        let spots = spots(book, 0);
        spots.iter().any(|(s, _)| matches!(s, Spot::Quote(_)))
    }

    /// The page advises to leave out a photo, as another layout does not help.
    #[test]
    fn only_fewer_photos_bring_a_quote_its_place() {
        let mut lost = 0;
        for mix in (3..=5).flat_map(|n| mixes(n, 6)) {
            let mut source = source(&[&mix]);
            source.notes = vec![note(0, "kurz und gut")];
            let mut book = with_second(&source);
            book.days[0].text.edited = Some("Weit hinauf. ".repeat(20));
            relayout(&mut book, 0);
            if has_quote_spot(&book) {
                continue;
            }
            lost += 1;
            let others = layouts(&book, 0);
            assert!(others.iter().all(|name| !has_quote(name)), "{mix:?}");
            for photo in book.photos.values_mut().skip(1) {
                photo.left_out = true;
            }
            relayout(&mut book, 0);
            assert!(has_quote_spot(&book), "{mix:?}");
        }
        assert!(lost > 0);
    }

    #[test]
    fn a_chosen_layout_keeps_the_photos_where_they_were() {
        // Only the template was chosen, while another order was suggested.
        let mut book = book(&source(&[&[L; 3]]));
        let before = ids(&[1, 3, 2]);
        day(&mut book, 0).places = before.clone().into();
        day(&mut book, 0).template.edited = Some("line L | LLc".into());
        relayout(&mut book, 0);
        assert_ne!(day(&mut book, 0).places.suggested, before);
        assert_eq!(template(&book, 0), "line L | LLc");
        assert_eq!(shown(&book, 0), before);
    }

    #[test]
    fn a_square_photo_fits_every_place() {
        let (mut book, template, _) = chosen(&[L; 4]);
        let photo = book.photos.get_mut(&Uuid::from_u128(1)).unwrap();
        (photo.width, photo.height) = (3000, 3000);
        relayout(&mut book, 0);
        assert_eq!(day(&mut book, 0).template.edited, template.edited);
    }

    #[test]
    fn half_a_spread_keeps_its_choice_too() {
        let mut book = book(&source(&[&[L, L], &[P]]));
        let halves = |book: &mut Book| {
            let Spread::TwoDays { left, right, .. } = book.spreads[0].clone() else {
                unreachable!()
            };
            [left.laid, right.laid].map(|laid| laid.template.edited)
        };
        let Spread::TwoDays { left, .. } = &mut book.spreads[0] else {
            unreachable!()
        };
        left.laid.template.edited = Some("text LL".into());
        relayout(&mut book, 0);
        assert_eq!(halves(&mut book), [Some("text LL".into()), None]);
        book.photos.get_mut(&Uuid::from_u128(2)).unwrap().left_out = true;
        relayout(&mut book, 0);
        assert_eq!(halves(&mut book), [None, None]);
    }

    #[test]
    fn a_spread_left_out_is_no_page_before() {
        // Days alike take turns with their templates.
        let mut book = book(&source(&[&[L; 5][..]; 3]));
        let names = |book: &Book| [0, 1, 2].map(|spread| template(book, spread));
        let before = names(&book);
        assert_ne!(before[1], before[2]);
        let Spread::Day { left_out, .. } = &mut book.spreads[1] else {
            unreachable!()
        };
        *left_out = true;
        relayout(&mut book, 2);
        assert_ne!(template(&book, 2), before[0]);
        assert_eq!(template(&book, 2), before[1]);
    }

    #[test]
    fn a_new_layout_minds_the_page_before() {
        // Two days alike take turns with their templates.
        let source = source(&[&[(3000, 3000); 6], &[(3000, 3000); 6]]);
        let mut picked = days_of(&source);
        let photos = picked.iter_mut().flat_map(|p| &mut p.chosen);
        photos.for_each(|r| r.score = 1.0);
        let mut book = make(&source, &picked, Amount::Normal, &Texts::default());
        let before = book.spreads.clone();
        assert_ne!(template(&book, 0), template(&book, 1));
        relayout(&mut book, 1);
        relayout(&mut book, 0);
        assert_eq!(book.spreads, before);
    }

    #[test]
    fn a_spread_without_photos_stays_and_can_be_filled_again() {
        for (days, empty) in [
            (vec![&[L; 3][..]], "line | "),
            (vec![&[L][..], &[P]], "line|line"),
        ] {
            let mut book = book(&source(&days));
            let before = book.spreads.clone();
            book.photos.values_mut().for_each(|p| p.left_out = true);
            relayout(&mut book, 0);
            assert_eq!(template(&book, 0), empty);
            assert!(shown(&book, 0).is_empty());
            book.photos.values_mut().for_each(|p| p.left_out = false);
            relayout(&mut book, 0);
            assert_eq!(book.spreads, before);
        }
    }

    #[test]
    fn a_route_or_a_spread_that_is_not_there_stays_as_it_is() {
        let mut book = book(&Source {
            tours: vec![tour(1, &[HOUR, 2 * HOUR])],
            ..Source::default()
        });
        let before = book.clone();
        relayout(&mut book, 0);
        relayout(&mut book, 9);
        assert_eq!(book, before);
    }
}
