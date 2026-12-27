//! A book as data: what the user can change is kept apart from what was
//! suggested, and belongs to the photo, the day or the book, not to a place on
//! a page. So it outlives every new layout.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use core_track::geo::haversine_m;
use core_track::{
    Activity, Segment, SegmentReason, StatsParams, Track, TrackPoint, TrackStats,
    compute_section_stats, filter_segment,
};
use serde::{Deserialize, Deserializer, Serialize};
use time::Date;
use uuid::Uuid;

use crate::checks::QUOTE_CHARS;
use crate::picture::{Crop, Measured};
use crate::select::{Amount, Picked, Rated, cover};
use crate::source::{Day, Photo, Source, Tour, days};
use crate::templates::{Spot, spots};
use crate::when::LocalTime;
use crate::write::{DayTexts, Texts};
use crate::{layout, texts};

/// Of the shape a [`Book`] is stored in; to be raised when it changes.
pub(crate) const BOOK_VERSION: u32 = 3;
/// The oldest that can still be read: version 2 has no table of tours.
pub(crate) const OLDEST_BOOK_VERSION: u32 = 2;

/// The most points of a height profile.
const PROFILE_MOST: usize = 500;

/// What was suggested, and what the user made of it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Choice<T> {
    pub suggested: T,
    /// Only written if there is one: a quote the user took away is `null`,
    /// which is not the same as an unchanged one.
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "edited"
    )]
    pub edited: Option<T>,
    /// Whether `edited` was written by a model and only taken over: then it is
    /// no proof of anything. Only written if true.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_model: bool,
}

fn edited<'de, T: Deserialize<'de>, D: Deserializer<'de>>(from: D) -> Result<Option<T>, D::Error> {
    T::deserialize(from).map(Some)
}

impl<T> Choice<T> {
    pub fn shown(&self) -> &T {
        self.edited.as_ref().unwrap_or(&self.suggested)
    }

    /// What the user made of it with words of their own.
    pub(crate) fn by_user(&self) -> Option<&T> {
        self.edited.as_ref().filter(|_| !self.by_model)
    }

    /// Back to what was suggested.
    pub fn reset(&mut self) {
        self.edited = None;
        self.by_model = false;
    }
}

impl<T> From<T> for Choice<T> {
    fn from(suggested: T) -> Self {
        Choice {
            suggested,
            edited: None,
            by_model: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    Tourenbuch,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Book {
    pub version: u32,
    pub id: Uuid,
    pub style: Style,
    pub amount: Amount,
    pub title: Choice<String>,
    /// Empty if nothing has a date.
    pub period: String,
    pub cover: Choice<Option<Uuid>>,
    /// The chosen photos, also those left out since.
    pub photos: BTreeMap<Uuid, BookPhoto>,
    /// All days of the source, also those that are on no spread.
    pub days: Vec<BookDay>,
    pub routes: Vec<Route>,
    pub spreads: Vec<Spread>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookPhoto {
    pub taken: Option<LocalTime>,
    pub width: u32,
    pub height: u32,
    /// The higher, the better; from 0 to 1, for people up to 1.4.
    pub score: f32,
    pub caption: Choice<String>,
    pub crop: Choice<Crop>,
    pub left_out: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BookDay {
    pub date: Option<Date>,
    pub heading: String,
    pub text: Choice<String>,
    pub quote: Choice<Option<String>>,
    /// The note the suggested quote is from, by its place in [`Day::notes`].
    pub quote_note: Option<usize>,
    /// One more quote, and its note.
    pub second: Choice<Option<String>>,
    pub second_note: Option<usize>,
    /// In the order of time: the chosen photos, and those that became known
    /// later to replace one.
    pub photos: Vec<Uuid>,
    /// The first and the last moment known from a track or a photo.
    pub from: Option<LocalTime>,
    pub to: Option<LocalTime>,
}

/// The way of one tour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Route {
    pub tour: Uuid,
    pub name: String,
    /// The day of the tour for the table, "12.07.2026"; empty if unknown, as in
    /// every book of version 2.
    #[serde(default)]
    pub date: String,
    /// Longitude and latitude, section by section.
    pub line: Vec<Vec<[f64; 2]>>,
    /// Metres along and metres high; empty if the heights are not known.
    pub profile: Vec<[f32; 2]>,
    /// What is known about it, as label and value.
    pub rows: Vec<(String, String)>,
    /// The plain file name of the map picture, a JPEG in the folder of the book.
    pub map: Option<String>,
    /// Whether a map was asked for, also if there is none.
    pub map_tried: bool,
    /// Whom the map is from.
    pub credit: Option<String>,
}

/// Two facing pages. `day` and `route` are places in [`Book::days`] and
/// [`Book::routes`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Spread {
    Day {
        day: usize,
        laid: Laid,
        /// By the user; so in the others.
        left_out: bool,
    },
    TwoDays {
        left: Half,
        right: Half,
        left_out: bool,
    },
    Route {
        route: usize,
        left_out: bool,
    },
    /// Tours without photos and notes, by their places in [`Book::routes`].
    Tours {
        routes: Vec<usize>,
        left_out: bool,
    },
}

/// A short day on one half of a spread.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Half {
    pub day: usize,
    pub laid: Laid,
}

/// The photos of a day on a spread or half of one, and how they are laid out.
/// A layout the user chose is a template together with its places.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Laid {
    pub template: Choice<String>,
    /// Which slot is in each place of the template, named by the photo
    /// *suggested* for it: so a photo that is replaced leaves the layout alone.
    pub places: Choice<Vec<Uuid>>,
    /// All of them in the order of time, also those left out.
    pub slots: Vec<Slot>,
}

/// Room for one photo.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    /// Edited, if the user put another one there.
    pub photo: Choice<Uuid>,
}

impl Spread {
    pub fn left_out(&self) -> bool {
        match self {
            Spread::Day { left_out, .. }
            | Spread::TwoDays { left_out, .. }
            | Spread::Route { left_out, .. }
            | Spread::Tours { left_out, .. } => *left_out,
        }
    }

    pub(crate) fn leave_out(&mut self, out: bool) {
        match self {
            Spread::Day { left_out, .. }
            | Spread::TwoDays { left_out, .. }
            | Spread::Route { left_out, .. }
            | Spread::Tours { left_out, .. } => *left_out = out,
        }
    }

    /// The days on it with their photos, from left to right.
    pub(crate) fn days(&self) -> Vec<(usize, &Laid)> {
        match self {
            Spread::Day { day, laid, .. } => vec![(*day, laid)],
            Spread::TwoDays { left, right, .. } => {
                vec![(left.day, &left.laid), (right.day, &right.laid)]
            }
            Spread::Route { .. } | Spread::Tours { .. } => Vec::new(),
        }
    }

    pub(crate) fn days_mut(&mut self) -> Vec<(usize, &mut Laid)> {
        match self {
            Spread::Day { day, laid, .. } => vec![(*day, laid)],
            Spread::TwoDays { left, right, .. } => {
                vec![(left.day, &mut left.laid), (right.day, &mut right.laid)]
            }
            Spread::Route { .. } | Spread::Tours { .. } => Vec::new(),
        }
    }
}

impl Laid {
    /// The photos to show, in the order of the slots.
    pub(crate) fn shown(&self, photos: &BTreeMap<Uuid, BookPhoto>) -> Vec<Uuid> {
        let shown = self.slots.iter().map(|slot| *slot.photo.shown());
        shown.filter(|id| is_in(photos, id)).collect()
    }

    /// The photo in each place of the template; `None` where it is left out.
    pub(crate) fn in_places(&self, photos: &BTreeMap<Uuid, BookPhoto>) -> Vec<Option<Uuid>> {
        let in_slot = |id: &Uuid| {
            let slot = self.slots.iter().find(|s| s.photo.suggested == *id);
            slot.map_or(*id, |slot| *slot.photo.shown())
        };
        let places = self.places.shown().iter().map(in_slot);
        places
            .map(|id| Some(id).filter(|id| is_in(photos, id)))
            .collect()
    }
}

/// Whether a photo is not left out. One that is not known counts as shown, so
/// that it is missed.
fn is_in(photos: &BTreeMap<Uuid, BookPhoto>, id: &Uuid) -> bool {
    photos.get(id).is_none_or(|photo| !photo.left_out)
}

/// Makes a book of the chosen photos. `picked[i]` belongs to `days(source)[i]`,
/// and so does `written.days[i]`. What is not written stays plain.
pub fn make(source: &Source, picked: &[Picked], amount: Amount, written: &Texts) -> Book {
    let source_days = days(source);
    // On which day a tour is last.
    let mut ends: BTreeMap<Uuid, usize> = BTreeMap::new();
    for (i, day) in source_days.iter().enumerate() {
        for tour in &day.tours {
            ends.insert(*tour, i);
        }
    }

    let mut book_days = Vec::new();
    let mut routes = Vec::new();
    let mut ended = Vec::new();
    for (i, day) in source_days.iter().enumerate() {
        let tours: Vec<&Tour> = day
            .tours
            .iter()
            .filter_map(|id| source.tours.iter().find(|t| t.id == *id))
            .collect();
        let stats: Vec<TrackStats> = tours.iter().map(|tour| of_day(tour, day.date).1).collect();
        let chosen = picked.get(i).map_or(&[][..], |p| &p.chosen);
        let words = written.days.get(i).cloned().unwrap_or_default();
        book_days.push(book_day(day, &tours, &stats, chosen, words));

        let mut ending = Vec::new();
        for tour in tours {
            if ends.get(&tour.id) == Some(&i)
                && let Some(route) = route(tour)
            {
                ending.push(routes.len());
                routes.push(route);
            }
        }
        ended.push(ending);
    }

    let in_table = bare(source, &source_days, &routes);
    let photos = picked
        .iter()
        .flat_map(|p| &p.chosen)
        .map(|rated| {
            let id = rated.photo.id;
            let caption = written.captions.get(&id).cloned().unwrap_or_default();
            let photo = BookPhoto::new(&rated.photo, &rated.measured, rated.score, caption);
            (id, photo)
        })
        .collect();
    let mut dates = book_days.iter().filter_map(|d| d.date);
    let first = dates.next();
    let last = dates.next_back().or(first);
    Book {
        version: BOOK_VERSION,
        id: Uuid::now_v7(),
        style: Style::Tourenbuch,
        amount,
        title: written
            .title
            .clone()
            .unwrap_or_else(|| texts::title(source))
            .into(),
        period: first
            .zip(last)
            .map(|(first, last)| texts::period(first, last))
            .unwrap_or_default(),
        cover: cover(picked).into(),
        spreads: layout::spreads(&book_days, &photos, &ended, &in_table),
        photos,
        days: book_days,
        routes,
    }
}

/// The places of the routes of which there is nothing but the way: no photo, not
/// even one that was not chosen, and no note with a text. In the order of their
/// starts, last what has no date. None if there is only one route.
fn bare(source: &Source, days: &[Day], routes: &[Route]) -> Vec<usize> {
    if routes.len() < 2 {
        return Vec::new();
    }
    let has_more = |tour: Uuid| {
        days.iter().any(|day| {
            // What names no tour, as in a folder, belongs to those of its day.
            let is_of = |of: Option<Uuid>| match of {
                Some(of) => of == tour,
                None => day.tours.contains(&tour),
            };
            let mut notes = day.notes.iter().filter(|n| !n.text.trim().is_empty());
            day.photos.iter().any(|p| is_of(p.tour)) || notes.any(|n| is_of(n.tour))
        })
    };
    let mut bare: Vec<usize> = (0..routes.len())
        .filter(|&i| !has_more(routes[i].tour))
        .collect();
    bare.sort_by_key(|&i| {
        let tour = source.tours.iter().find(|t| t.id == routes[i].tour);
        let day = tour.and_then(texts::day_of);
        (day.is_none(), day, tour.and_then(|tour| tour.times().min()))
    });
    bare
}

/// How many notes of `source` are not printed in `book`, which was made of it.
/// Two a day at most are, as its quotes, however the user changed their words.
/// A quote where none was suggested is none of the notes.
pub fn notes_left_out(source: &Source, book: &Book) -> usize {
    // The day and the place of each note that is printed.
    let printed: BTreeSet<(usize, usize)> = (0..book.spreads.len())
        .filter(|&spread| !book.spreads[spread].left_out())
        .flat_map(|spread| spots(book, spread))
        .filter_map(|(spot, _)| match spot {
            Spot::Quote(day) => Some((day, book.days.get(day)?.quote_note?)),
            Spot::Second(day) => Some((day, book.days.get(day)?.second_note?)),
            _ => None,
        })
        .collect();
    let left_out = |(i, day): (usize, &Day)| {
        let notes = day.notes.iter().enumerate();
        notes
            .filter(|(place, note)| !note.text.trim().is_empty() && !printed.contains(&(i, *place)))
            .count()
    };
    days(source).iter().enumerate().map(left_out).sum()
}

impl BookPhoto {
    pub(crate) fn new(photo: &Photo, measured: &Measured, score: f32, caption: String) -> Self {
        BookPhoto {
            taken: photo.taken,
            width: measured.width,
            height: measured.height,
            score,
            caption: caption.into(),
            crop: Crop {
                x: 0.5,
                y: measured.middle,
            }
            .into(),
            left_out: false,
        }
    }
}

/// `tours` are those of the day and `stats` their numbers on it.
fn book_day(
    day: &Day,
    tours: &[&Tour],
    stats: &[TrackStats],
    chosen: &[Rated],
    written: DayTexts,
) -> BookDay {
    // Not from notes: one dated by its file name has no time of day.
    let moments = || {
        tours
            .iter()
            .flat_map(|t| t.times())
            .chain(day.photos.iter().filter_map(|p| p.taken))
            .filter(|t| Some(t.date()) == day.date)
    };
    let (from, to) = (moments().min(), moments().max());
    let short = day
        .notes
        .iter()
        .map(|note| &note.text)
        .enumerate()
        .find(|(_, text)| !text.trim().is_empty() && text.chars().count() <= QUOTE_CHARS);
    let (quote_note, quote) = match written.quote {
        Some(quote) => (written.quote_note, Some(quote)),
        None => short.map(|(place, text)| (place, text.clone())).unzip(),
    };
    BookDay {
        date: day.date,
        heading: texts::heading(day.date),
        text: written
            .text
            .unwrap_or_else(|| texts::plain(&stats.iter().collect::<Vec<_>>(), from, to))
            .into(),
        quote: quote.into(),
        quote_note,
        second: written.second.into(),
        second_note: written.second_note,
        photos: chosen.iter().map(|r| r.photo.id).collect(),
        from,
        to,
    }
}

/// What of a tour is on the day `date`, and its numbers there: all of it, with
/// its own numbers, if it has no time on another day.
pub(crate) fn of_day(tour: &Tour, date: Option<Date>) -> (Cow<'_, Track>, TrackStats) {
    let Some(date) = date.filter(|&date| tour.times().any(|t| t.date() != date)) else {
        return (Cow::Borrowed(&tour.track), tour.stats.clone());
    };
    let on_day = |p: &&TrackPoint| {
        p.time_ms
            .is_some_and(|ms| LocalTime::from_utc(ms, tour.offset_min).date() == date)
    };
    let segments = tour
        .track
        .segments
        .iter()
        .map(|segment| Segment {
            points: segment.points.iter().filter(on_day).copied().collect(),
            ..*segment
        })
        .filter(|segment| !segment.points.is_empty())
        .collect();
    let track = Track {
        name: None,
        activity: tour.track.activity,
        segments,
    };
    let stats = compute_section_stats(&track, StatsParams::for_activity).0;
    (Cow::Owned(track), stats)
}

/// The page of a tour; `None` if there is nothing to show on it.
fn route(tour: &Tour) -> Option<Route> {
    let line: Vec<Vec<[f64; 2]>> = tour
        .track
        .segments
        .iter()
        .map(|segment| {
            let places = segment.points.iter().map(|p| [p.lon, p.lat]);
            places
                .filter(|p| p.iter().all(|degrees| degrees.is_finite()))
                .collect()
        })
        .filter(|section: &Vec<_>| !section.is_empty())
        .collect();
    let rows = texts::rows(&tour.stats);
    (!line.is_empty() || !rows.is_empty()).then(|| Route {
        tour: tour.id,
        name: texts::tour_name(tour),
        date: texts::day_of(tour)
            .map(texts::short_date)
            .unwrap_or_default(),
        line,
        profile: profile(&tour.track),
        rows,
        map: None,
        map_tried: false,
        credit: None,
    })
}

/// A piece of a way that goes on without a break, in one activity.
pub(crate) struct Stretch {
    pub activity: Activity,
    /// Each point with the metres along the way to it.
    pub points: Vec<(f64, TrackPoint)>,
}

/// The points of a track with the metres along the way to each. The way is measured as in the statistics of the
/// tour, so that both have the same length.
pub(crate) fn way(track: &Track) -> Vec<Stretch> {
    let mut stretches: Vec<Stretch> = Vec::new();
    let mut along = 0.0;
    // The last point that added to the way.
    let mut anchor: Option<TrackPoint> = None;
    for (i, segment) in track.segments.iter().enumerate() {
        let activity = track.segment_activity(i);
        let params = StatsParams::for_activity(activity);
        let runs = filter_segment(&segment.points, &params);
        if segment.is_rest() {
            // The way goes on from here, not through what is measured at rest.
            anchor = runs.first().and_then(|run| run.first()).copied();
            continue;
        }
        if segment.reason != SegmentReason::RestEnd {
            anchor = None;
        }
        for run in runs {
            for point in run {
                let step = anchor.map(|a| haversine_m(a.lat, a.lon, point.lat, point.lon));
                if step.is_none_or(|step| step >= params.min_move_m) {
                    along += step.unwrap_or(0.0);
                    anchor = Some(point);
                }
                match stretches.last_mut() {
                    Some(stretch) if step.is_some() && stretch.activity == activity => {
                        stretch.points.push((along, point));
                    }
                    _ => stretches.push(Stretch {
                        activity,
                        points: vec![(along, point)],
                    }),
                }
            }
            anchor = None;
        }
    }
    stretches
}

/// Metres along and metres high, thinned.
fn profile(track: &Track) -> Vec<[f32; 2]> {
    let profile: Vec<[f32; 2]> = way(track)
        .into_iter()
        .flat_map(|stretch| stretch.points)
        .filter_map(|(along, point)| {
            let ele = point.ele.filter(|e| e.is_finite())?;
            Some([along as f32, ele as f32])
        })
        .collect();
    match profile[..] {
        [[start, _], .., [end, _]] if end > start => thinned(&profile),
        _ => Vec::new(),
    }
}

/// At most `PROFILE_MOST` of the points, evenly, with the first, the last and
/// the highest.
fn thinned(profile: &[[f32; 2]]) -> Vec<[f32; 2]> {
    if profile.len() <= PROFILE_MOST {
        return profile.to_vec();
    }
    // One less than allowed, for the highest.
    let steps = PROFILE_MOST - 2;
    let mut kept: BTreeSet<usize> = (0..=steps)
        .map(|i| i * (profile.len() - 1) / steps)
        .collect();
    kept.extend((0..profile.len()).max_by(|&a, &b| profile[a][1].total_cmp(&profile[b][1])));
    kept.into_iter().map(|i| profile[i]).collect()
}

#[cfg(test)]
pub(crate) mod tests {
    use core_track::Activity;
    use serde_json::{Value, json};

    use super::*;
    use crate::source::Note;

    pub(crate) const HOUR: i64 = 3_600_000;
    pub(crate) const DAY: i64 = 24 * HOUR;
    /// Width and height of a landscape and of an upright photo.
    pub(crate) const L: (u32, u32) = (4000, 3000);
    pub(crate) const P: (u32, u32) = (3000, 4000);

    /// Photos of these sizes on the days from 1970-01-01 on, hourly from 8:00.
    pub(crate) fn source(shapes: &[&[(u32, u32)]]) -> Source {
        let mut photos = Vec::new();
        for (day, shapes) in shapes.iter().enumerate() {
            for (i, (w, h)) in shapes.iter().enumerate() {
                photos.push(Photo {
                    id: Uuid::from_u128((day * 100 + i + 1) as u128),
                    file: format!("{w}x{h}").into(),
                    tour: None,
                    taken: Some(LocalTime(day as i64 * DAY + (8 + i as i64) * HOUR)),
                    place: None,
                });
            }
        }
        Source {
            photos,
            ..Source::default()
        }
    }

    /// All photos of a source, chosen, all equally good.
    pub(crate) fn days_of(source: &Source) -> Vec<Picked> {
        let rated = |photo: &Photo| {
            let size = photo.file.to_str().unwrap().split_once('x').unwrap();
            Rated {
                photo: photo.clone(),
                measured: Measured {
                    width: size.0.parse().unwrap(),
                    height: size.1.parse().unwrap(),
                    sharpness: 1.0,
                    exposure: 1.0,
                    print: 0,
                    middle: 0.5,
                },
                score: 0.5,
                marked: false,
            }
        };
        days(source)
            .iter()
            .map(|day| Picked {
                chosen: day.photos.iter().map(rated).collect(),
                spare: Vec::new(),
            })
            .collect()
    }

    /// Dated by its file name only, so at 0:00.
    pub(crate) fn note(day: i64, text: &str) -> Note {
        Note {
            taken: Some(LocalTime(day * DAY)),
            tour: None,
            text: text.into(),
        }
    }

    /// A hike northwards, 111 m from each time to the next.
    pub(crate) fn tour(id: u128, times: &[i64]) -> Tour {
        let points = times
            .iter()
            .enumerate()
            .map(|(i, &t)| TrackPoint {
                time_ms: Some(t),
                ..TrackPoint::new(10.0 + i as f64 / 1000.0, 20.0)
            })
            .collect();
        of_segments(id, vec![segment(points, SegmentReason::Start)])
    }

    pub(crate) fn segment(points: Vec<TrackPoint>, reason: SegmentReason) -> Segment {
        Segment {
            points,
            activity: None,
            reason,
        }
    }

    pub(crate) fn of_segments(id: u128, segments: Vec<Segment>) -> Tour {
        let track = Track {
            segments,
            activity: Some(Activity::Hike),
            ..Track::default()
        };
        Tour {
            id: Uuid::from_u128(id),
            name: None,
            activity: Activity::Hike,
            stats: compute_section_stats(&track, StatsParams::for_activity).0,
            track,
            offset_min: 0,
        }
    }

    /// Points 11 m apart with these heights, 10 s from one to the next.
    fn climb(start: i64, first: usize, heights: &[Option<f64>]) -> Vec<TrackPoint> {
        heights
            .iter()
            .enumerate()
            .map(|(i, &ele)| TrackPoint {
                ele,
                time_ms: Some(start + i as i64 * 10_000),
                ..TrackPoint::new(10.0 + (first + i) as f64 / 10_000.0, 20.0)
            })
            .collect()
    }

    fn book(source: &Source) -> Book {
        make(source, &days_of(source), Amount::Normal, &Texts::default())
    }

    fn with_tour(tour: Tour) -> Book {
        book(&Source {
            tours: vec![tour],
            ..Source::default()
        })
    }

    fn quote(notes: &[&str]) -> Option<String> {
        let mut source = source(&[&[L]]);
        source.notes = notes.iter().map(|text| note(0, text)).collect();
        book(&source).days[0].quote.shown().clone()
    }

    #[test]
    fn a_quote_is_the_note_word_for_word_or_none() {
        assert_eq!(quote(&["kurz und gut"]), Some("kurz und gut".into()));
        assert_eq!(quote(&[&"x".repeat(161)]), None);
        // Characters count, not bytes.
        assert_eq!(quote(&[&"ü".repeat(160)]), Some("ü".repeat(160)));
        assert_eq!(
            quote(&[&"x".repeat(161), "zwei", "drei"]),
            Some("zwei".into())
        );
        assert_eq!(quote(&[" \n", "zwei"]), Some("zwei".into()));
        assert_eq!(quote(&[]), None);
    }

    #[test]
    fn notes_that_are_not_printed_are_counted() {
        let left_out = |photos: &[(u32, u32)], notes: &[&str]| {
            let mut source = source(&[photos]);
            source.notes = notes.iter().map(|text| note(0, text)).collect();
            notes_left_out(&source, &book(&source))
        };
        let long = "x".repeat(161);
        assert_eq!(left_out(&[L], &[]), 0);
        assert_eq!(left_out(&[L], &["kurz"]), 0);
        assert_eq!(left_out(&[L], &[&long]), 1);
        assert_eq!(left_out(&[L], &["kurz", "zwei"]), 1);
        assert_eq!(left_out(&[L], &[&long, "zwei", "drei"]), 2);
        // Beside many photos too there is a place for a quote.
        assert_eq!(left_out(&[L; 5], &["kurz"]), 0);
        assert_eq!(left_out(&[L; 6], &["kurz", "zwei"]), 1);
        // The font has no letters for it.
        assert_eq!(left_out(&[L], &["\u{1F44D}"]), 1);
        // There is nothing in it to miss.
        assert_eq!(left_out(&[L], &[" \n"]), 0);
        // A day that is not in the book at all.
        assert_eq!(left_out(&[], &[&long]), 1);
    }

    #[test]
    fn a_quote_knows_its_note() {
        let mut source = source(&[&[L]]);
        source.notes = vec![note(0, &"x".repeat(161)), note(0, "kurz und gut")];
        assert_eq!(book(&source).days[0].quote_note, Some(1));
        source.notes.pop();
        assert_eq!(book(&source).days[0].quote_note, None);
        // Those of a model.
        let day = DayTexts {
            quote: Some("Kurz.".into()),
            quote_note: Some(2),
            second: Some("Gut.".into()),
            second_note: Some(0),
            ..DayTexts::default()
        };
        let texts = Texts {
            days: vec![day],
            ..Texts::default()
        };
        let book = make(&source, &days_of(&source), Amount::Normal, &texts);
        let day = &book.days[0];
        assert_eq!((day.quote_note, day.second_note), (Some(2), Some(0)));
    }

    #[test]
    fn the_words_of_the_user_are_no_note() {
        let mut source = source(&[&[L]]);
        source.notes = vec![note(0, &"x".repeat(161))];
        let mut book = book(&source);
        // On the page, but nothing of what was said.
        book.days[0].quote.edited = Some(Some("Eigene Worte".into()));
        crate::relayout(&mut book, 0);
        assert!(
            spots(&book, 0)
                .iter()
                .any(|(s, _)| *s == crate::Spot::Quote(0))
        );
        assert_eq!(notes_left_out(&source, &book), 1);
    }

    #[test]
    fn a_note_on_a_spread_left_out_is_left_out() {
        let mut source = source(&[&[L; 3]]);
        source.notes = vec![note(0, "kurz")];
        let mut book = book(&source);
        assert_eq!(notes_left_out(&source, &book), 0);
        let Spread::Day { left_out, .. } = &mut book.spreads[0] else {
            unreachable!()
        };
        *left_out = true;
        assert_eq!(notes_left_out(&source, &book), 1);
    }

    #[test]
    fn a_quote_the_user_took_away_leaves_its_note_out() {
        let mut source = source(&[&[L]]);
        source.notes = vec![note(0, "kurz")];
        let mut book = book(&source);
        book.days[0].quote.edited = Some(None);
        assert_eq!(notes_left_out(&source, &book), 1);
        // Said in other words, it is still there.
        book.days[0].quote.edited = Some(Some("anders".into()));
        assert_eq!(notes_left_out(&source, &book), 0);
    }

    #[test]
    fn a_book_has_what_was_chosen() {
        let source = source(&[&[L, P], &[L]]);
        let mut picked = days_of(&source);
        let spare = picked[0].chosen.pop().unwrap();
        picked[0].spare.push(spare);
        let texts = Texts {
            captions: [(Uuid::from_u128(1), "Hütte am Hang".into())].into(),
            ..Texts::default()
        };
        let book = make(&source, &picked, Amount::Many, &texts);
        assert_eq!((book.version, book.amount), (3, Amount::Many));
        assert_eq!(book.id.get_version_num(), 7);
        let id = Uuid::from_u128;
        assert_eq!(
            book.photos.keys().copied().collect::<Vec<_>>(),
            [id(1), id(101)]
        );
        assert_eq!(book.days[0].photos, [id(1)]);
        let photo = &book.photos[&id(1)];
        assert_eq!((photo.width, photo.height, photo.score), (4000, 3000, 0.5));
        assert_eq!(photo.taken, Some(LocalTime(8 * HOUR)));
        assert_eq!(photo.caption.shown(), "Hütte am Hang");
        assert_eq!(book.photos[&id(101)].caption.shown(), "");
        assert_eq!(*photo.crop.shown(), Crop { x: 0.5, y: 0.5 });
        assert!(!photo.left_out);
        assert_eq!(*book.cover.shown(), Some(id(1)));
        assert_eq!(book.period, "1. bis 2. Januar 1970");
        assert_eq!(book.title.shown(), "Fotobuch");
        assert_eq!(book.days[1].heading, "Freitag, 2. Januar");
    }

    #[test]
    fn what_has_no_date_does_not_change_the_period() {
        let mut undated = source(&[&[L, L]]);
        undated.photos[0].taken = None;
        assert_eq!(book(&undated).period, "1. Januar 1970");
        undated.photos[1].taken = None;
        let book = book(&undated);
        assert_eq!(book.period, "");
        assert_eq!(book.days[0].heading, "Ohne Datum");
        assert_eq!((book.days[0].from, book.days[0].to), (None, None));
        assert_eq!(book.days[0].text.shown(), "");
    }

    #[test]
    fn an_empty_source_makes_an_empty_book() {
        let book = make(&Source::default(), &[], Amount::Normal, &Texts::default());
        assert_eq!(book.version, 3);
        assert_eq!(*book.cover.shown(), None);
        assert!(book.days.is_empty() && book.spreads.is_empty());
    }

    #[test]
    fn a_note_is_not_in_the_span_of_a_day() {
        let mut source = source(&[&[L, L]]);
        source.notes.push(note(0, "kurz und gut"));
        let day = &book(&source).days[0];
        assert_eq!(day.from, Some(LocalTime(8 * HOUR)));
        assert_eq!(day.to, Some(LocalTime(9 * HOUR)));
        assert_eq!(day.text.shown(), "08:00 bis 09:00 Uhr");
        source.photos.clear();
        let day = &book(&source).days[0];
        assert_eq!((day.from, day.to), (None, None));
        assert_eq!(day.text.shown(), "");
    }

    #[test]
    fn the_span_of_a_day_is_that_of_tracks_and_photos_on_the_spot() {
        let mut source = source(&[&[L]]);
        let mut tour = tour(1, &[8 * HOUR, 9 * HOUR]);
        tour.offset_min = 120;
        source.tours.push(tour);
        let day = &book(&source).days[0];
        assert_eq!(day.from.unwrap().clock(), "08:00");
        assert_eq!(day.to.unwrap().clock(), "11:00");
    }

    #[test]
    fn a_tour_of_one_day_gives_its_own_numbers() {
        let mut tour = tour(1, &[8 * HOUR, 9 * HOUR]);
        tour.stats = TrackStats {
            distance_m: 5_200.0,
            ascent_m: 940.0,
            ..TrackStats::default()
        };
        assert_eq!(
            with_tour(tour).days[0].text.shown(),
            "5,2 km, 940 m Aufstieg, 08:00 bis 09:00 Uhr"
        );
    }

    #[test]
    fn the_numbers_of_a_day_are_those_of_its_points() {
        // An hour ahead of UTC, so that the first day ends at 23:00 UTC. The
        // first day has a rest and goes on after it: that way counts too.
        let hour = |h: i64| h * HOUR;
        let flat = |start, first, n| climb(start, first, &vec![Some(100.0); n]);
        let mut tour = of_segments(
            1,
            vec![
                segment(flat(hour(8), 0, 51), SegmentReason::Start),
                segment(flat(hour(9), 50, 2), SegmentReason::Rest),
                segment(flat(hour(10), 100, 51), SegmentReason::RestEnd),
                // From 22:58:20 to 23:01:30 UTC, in one piece over midnight.
                segment(
                    climb(
                        hour(23) - 100_000,
                        150,
                        &(0..20)
                            .map(|i| Some(100.0 + 5.0 * f64::from(i)))
                            .collect::<Vec<_>>(),
                    ),
                    SegmentReason::Resume,
                ),
            ],
        );
        tour.offset_min = 60;
        // The numbers of the whole tour are not those of a day.
        tour.stats.distance_m = 99_000.0;
        let book = with_tour(tour);
        // 150 + 9 steps of 11.12 m; 9 steps of 5 m up, of which the
        // smoothing takes half a step at each end.
        let texts: Vec<&str> = book.days.iter().map(|d| d.text.shown().as_str()).collect();
        assert_eq!(
            texts,
            [
                "1,8 km, 40 m Aufstieg, 09:00 bis 23:59 Uhr",
                "0,1 km, 40 m Aufstieg, 00:00 bis 00:01 Uhr",
            ]
        );
    }

    #[test]
    fn a_route_has_line_profile_and_rows() {
        let mut up = climb(0, 0, &[Some(100.0), None, Some(120.0)]);
        up[1].lat = f64::NAN;
        let mut tour = of_segments(
            1,
            vec![segment(up, SegmentReason::Start), Segment::default()],
        );
        tour.name = Some("Rund um den See".into());
        tour.stats = TrackStats {
            distance_m: 5_200.0,
            ..TrackStats::default()
        };
        let book = with_tour(tour);
        let route = &book.routes[0];
        assert_eq!(route.name, "Rund um den See");
        assert_eq!(route.line, [[[20.0, 10.0], [20.0, 10.0002]]]);
        assert_eq!(route.profile.len(), 2);
        assert_eq!(route.profile[0], [0.0, 100.0]);
        assert!((route.profile[1][0] - 22.24).abs() < 0.01);
        assert_eq!(route.profile[1][1], 120.0);
        assert_eq!(route.rows, [("Strecke".to_owned(), "5,2 km".to_owned())]);
        assert_eq!(route.tour, Uuid::from_u128(1));
        assert_eq!((&route.map, route.map_tried), (&None, false));
        assert_eq!(route.credit, None);
    }

    #[test]
    fn a_profile_needs_two_heights_and_some_way() {
        let of = |heights: &[Option<f64>]| {
            let tour = of_segments(1, vec![segment(climb(0, 0, heights), SegmentReason::Start)]);
            with_tour(tour).routes[0].profile.len()
        };
        assert_eq!(of(&[None, None, None]), 0);
        assert_eq!(of(&[Some(1.0), None, None]), 0);
        assert_eq!(of(&[Some(1.0), None, Some(1.0)]), 2);
        let mut still = climb(0, 0, &[Some(1.0), Some(2.0)]);
        still[1].lat = still[0].lat;
        let tour = of_segments(1, vec![segment(still, SegmentReason::Start)]);
        assert!(with_tour(tour).routes[0].profile.is_empty());
    }

    #[test]
    fn a_long_profile_is_thinned_but_keeps_ends_and_top() {
        let mut heights: Vec<Option<f64>> = (0..5_000).map(|i| Some(f64::from(i % 7))).collect();
        // Not one of the evenly chosen points: 1234 is, its neighbours are not.
        heights[1_235] = Some(2_000.0);
        let tour = of_segments(
            1,
            vec![segment(climb(0, 0, &heights), SegmentReason::Start)],
        );
        let whole = tour.stats.distance_m as f32;
        let book = with_tour(tour);
        let profile = &book.routes[0].profile;
        assert!((490..=500).contains(&profile.len()), "{}", profile.len());
        assert!(profile.iter().any(|p| p[1] == 2_000.0));
        assert!(profile.is_sorted_by(|a, b| a[0] < b[0]));
        assert_eq!(profile[0][0], 0.0);
        assert!((profile[profile.len() - 1][0] - whole).abs() < 1.0);
        // The line is not.
        assert_eq!(book.routes[0].line[0].len(), 5_000);
    }

    #[test]
    fn a_profile_is_as_long_as_the_way_also_after_a_rest() {
        let flat = |start, first, n| climb(start, first, &vec![Some(100.0); n]);
        let tour = of_segments(
            1,
            vec![
                segment(flat(0, 0, 51), SegmentReason::Start),
                segment(flat(HOUR, 50, 9), SegmentReason::Rest),
                segment(flat(2 * HOUR, 100, 51), SegmentReason::RestEnd),
                // Carried on elsewhere after a pause: no way in between.
                segment(flat(3 * HOUR, 900, 51), SegmentReason::Resume),
            ],
        );
        let whole = tour.stats.distance_m as f32;
        let profile = with_tour(tour).routes.remove(0).profile;
        assert!((whole - 2_224.0).abs() < 1.0, "{whole}");
        assert!((profile[profile.len() - 1][0] - whole).abs() < 1.0);
    }

    #[test]
    fn a_tour_without_points_and_numbers_has_no_route() {
        let book = with_tour(of_segments(1, vec![Segment::default()]));
        assert!(book.routes.is_empty() && book.spreads.is_empty());
    }

    #[test]
    fn a_book_is_read_back_as_it_was() {
        let mut source = source(&[&[L, P, L], &[L], &[P]]);
        source.notes.push(note(0, "kurz und gut"));
        let heights = [Some(1.0 / 3.0), Some(700.1)];
        let mut points = climb(8 * HOUR, 0, &heights);
        points[1].lat = 10.000_123_456_789_012;
        points[1].lon = 20.0 + 1.0 / 30_000.0;
        source
            .tours
            .push(of_segments(1, vec![segment(points, SegmentReason::Start)]));
        let mut book = book(&source);
        book.days[0].quote.edited = Some(Some("anders".into()));
        assert_eq!(book.spreads.len(), 3);
        book.spreads.push(Spread::Tours {
            routes: vec![0],
            left_out: false,
        });
        for spread in &mut book.spreads {
            match spread {
                Spread::Day { laid, left_out, .. } => {
                    laid.slots[0].photo.edited = Some(Uuid::from_u128(9));
                    laid.template.edited = Some("line LL | P".into());
                    laid.places.edited = Some(laid.places.suggested.clone());
                    *left_out = true;
                }
                Spread::TwoDays { left_out, .. }
                | Spread::Route { left_out, .. }
                | Spread::Tours { left_out, .. } => {
                    *left_out = true;
                }
            }
        }
        book.routes[0].map = Some("map-0.png".into());
        book.routes[0].map_tried = true;
        book.routes[0].credit = Some("© somebody".into());
        let json = serde_json::to_string(&book).unwrap();
        assert_eq!(serde_json::from_str::<Book>(&json).unwrap(), book);
        assert!(json.contains(r#""date":"1970-01-01""#), "{json}");
    }

    #[test]
    fn a_cleared_quote_is_still_cleared_when_read_back() {
        let mut source = source(&[&[L]]);
        source.notes.push(note(0, "kurz und gut"));
        let mut book = book(&source);
        book.days[0].quote.edited = Some(None);
        let json = serde_json::to_string(&book).unwrap();
        let read: Book = serde_json::from_str(&json).unwrap();
        assert_eq!(*read.days[0].quote.shown(), None);
    }

    #[test]
    fn the_same_source_makes_the_same_book() {
        let source = source(&[&[L, P, L, L, P, L, L], &[L], &[P]]);
        let (a, mut b) = (book(&source), book(&source));
        assert_ne!(a.id, b.id);
        b.id = a.id;
        assert_eq!(a, b);
    }

    #[test]
    fn a_reset_shows_the_suggestion() {
        let mut choice = Choice::from("vorher");
        choice.edited = Some("nachher");
        choice.by_model = true;
        assert_eq!(*choice.shown(), "nachher");
        choice.reset();
        assert_eq!(choice, Choice::from("vorher"));
    }

    /// Three days with all a book of step 1 was made of.
    fn invented() -> (Source, Vec<Picked>) {
        let mut source = source(&[&[L, P, L, L, P], &[L], &[P, L, L]]);
        source.photos[8].taken = None;
        let up: Vec<Option<f64>> = (0..60).map(|i| Some(500.0 + f64::from(i) * 4.0)).collect();
        source.tours = vec![
            of_segments(
                1,
                vec![
                    segment(climb(8 * HOUR, 0, &up), SegmentReason::Start),
                    segment(climb(9 * HOUR, 59, &[Some(736.0); 9]), SegmentReason::Rest),
                    segment(climb(10 * HOUR, 60, &up), SegmentReason::RestEnd),
                ],
            ),
            tour(2, &[DAY + 20 * HOUR, 2 * DAY + 2 * HOUR]),
        ];
        source.tours[0].name = Some("Rund um den See".into());
        source.notes = vec![
            note(0, &"weit ".repeat(40)),
            note(0, "kurz und gut"),
            note(1, "Regen, aber schön"),
        ];
        let picked = days(&source).into_iter().map(|day| {
            let photos = day.photos.into_iter().enumerate().map(|(i, photo)| {
                let size = photo.file.to_str().unwrap().split_once('x').unwrap();
                let measured = Measured {
                    width: size.0.parse().unwrap(),
                    height: size.1.parse().unwrap(),
                    sharpness: 1.0 + i as f32,
                    exposure: 0.75,
                    print: 0xFFFF << (8 * i),
                    middle: 0.25,
                };
                (photo, measured, None)
            });
            crate::select::pick(photos.collect(), Amount::Short)
        });
        let picked = picked.collect();
        (source, picked)
    }

    /// A book of version 1 in the shape of this one, with what it did not know:
    /// the notes of its quotes, and the tours of its routes with their days.
    fn reshaped(mut book: Value, quote_notes: &[Option<usize>], tours: &[(Uuid, &str)]) -> Book {
        fn laid(of: &mut Value) {
            let of = of.as_object_mut().unwrap();
            let slot = |id: &Value| json!({"photo": {"suggested": id}});
            let photos = of.remove("photos").unwrap();
            let slots: Vec<Value> = photos.as_array().unwrap().iter().map(slot).collect();
            let laid = json!({
                "template": {"suggested": of.remove("template")},
                "places": {"suggested": of.remove("places")},
                "slots": slots,
            });
            of.insert("laid".into(), laid);
        }
        book["version"] = 3.into();
        for spread in book["spreads"].as_array_mut().unwrap() {
            let (kind, spread) = spread.as_object_mut().unwrap().iter_mut().next().unwrap();
            match kind.as_str() {
                "Day" => laid(spread),
                "TwoDays" => ["left", "right"].iter().for_each(|h| laid(&mut spread[h])),
                _ => {}
            }
            spread["left_out"] = false.into();
        }
        let days = book["days"].as_array_mut().unwrap();
        for (day, note) in days.iter_mut().zip(quote_notes) {
            day["quote_note"] = json!(note);
            day["second"] = json!({"suggested": null});
        }
        let routes = book["routes"].as_array_mut().unwrap();
        for (route, (tour, date)) in routes.iter_mut().zip(tours) {
            route["tour"] = json!(tour);
            route["date"] = json!(date);
            route["map_tried"] = false.into();
        }
        serde_json::from_value(book).unwrap()
    }

    #[test]
    fn without_texts_the_book_is_that_of_step_1() {
        // Written by the code of step 1 (23a2989e) for the same source.
        let stored = include_str!("../../../fixtures/books/step-1.json");
        let tours = [(1, "01.01.1970"), (2, "02.01.1970")];
        let tours = tours.map(|(id, date)| (Uuid::from_u128(id), date));
        let stored = serde_json::from_str(stored).unwrap();
        let stored = reshaped(stored, &[Some(1), Some(0), None], &tours);
        let (source, picked) = invented();
        let mut book = make(&source, &picked, Amount::Short, &Texts::default());
        book.id = stored.id;
        assert_eq!(book, stored);
    }

    #[test]
    fn written_texts_come_before_the_plain_ones() {
        let (source, picked) = invented();
        let day = DayTexts {
            text: Some("Früh los. Spät heim.".into()),
            quote: Some("Kurz und gut!".into()),
            second: Some("Es war weit.".into()),
            ..DayTexts::default()
        };
        let texts = Texts {
            days: vec![day],
            title: Some("Am See".into()),
            ..Texts::default()
        };
        let book = make(&source, &picked, Amount::Short, &texts);
        assert_eq!(book.title.shown(), "Am See");
        assert_eq!(book.days[0].text.shown(), "Früh los. Spät heim.");
        assert_eq!(book.days[0].quote.shown().as_deref(), Some("Kurz und gut!"));
        assert_eq!(book.days[0].second.shown().as_deref(), Some("Es war weit."));
        // Nothing was written for the next day.
        assert_eq!(
            book.days[1].quote.shown().as_deref(),
            Some("Regen, aber schön")
        );
        assert_eq!(*book.days[1].second.shown(), None);
    }
}
