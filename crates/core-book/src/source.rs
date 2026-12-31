//! What a book is made of, wherever it comes from, and its days.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use core_track::{Activity, Track, TrackStats};
use serde::{Deserialize, Serialize};
use time::Date;
use uuid::Uuid;

use crate::when::LocalTime;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Source {
    pub title: Option<String>,
    pub tours: Vec<Tour>,
    pub photos: Vec<Photo>,
    pub notes: Vec<Note>,
    /// What could not be read, to tell the user.
    pub problems: Vec<Problem>,
    /// Photos whose words tell that nothing on them is private; those of a folder have no
    /// words.
    #[serde(default)]
    pub checked: BTreeSet<Uuid>,
}

/// Something of the source that is not in the book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    /// So many photos whose files are gone.
    MissingFiles(usize),
    /// So many photos of days their tour was not on.
    OtherDays(usize),
    /// So many photos that are none for a book by their words.
    Unsuitable(usize),
    /// So many voice notes without a text.
    NoTranscript(usize),
    /// The points of the tour with this name are not on this computer.
    NoTrack(String),
    /// In German already.
    Other(String),
}

impl Problem {
    /// One German line, without advice for a command line.
    pub fn german(&self) -> String {
        match self {
            Problem::MissingFiles(1) => "1 Foto fehlt auf diesem Rechner".to_owned(),
            Problem::MissingFiles(n) => {
                format!("{n} Fotos fehlen auf diesem Rechner")
            }
            Problem::OtherDays(1) => "1 Foto ist von einem anderen Tag".to_owned(),
            Problem::OtherDays(n) => format!("{n} Fotos sind von anderen Tagen"),
            Problem::Unsuitable(1) => {
                "1 Foto zeigt nach seinen Stichworten Privates oder eine Buchseite und bleibt \
                 draußen"
                    .to_owned()
            }
            Problem::Unsuitable(n) => format!(
                "{n} Fotos zeigen nach ihren Stichworten Privates oder eine Buchseite und \
                 bleiben draußen"
            ),
            Problem::NoTranscript(1) => {
                "1 Sprachnotiz hat noch keinen Text und fehlt im Buch".to_owned()
            }
            Problem::NoTranscript(n) => {
                format!("{n} Sprachnotizen haben noch keinen Text und fehlen im Buch")
            }
            Problem::NoTrack(name) => {
                format!("„{name}“: Die Strecke ist noch nicht auf diesem Rechner")
            }
            Problem::Other(told) => told.clone(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Tour {
    pub id: Uuid,
    pub name: Option<String>,
    pub activity: Activity,
    pub track: Track,
    pub stats: TrackStats,
    /// How far the clocks on the spot were ahead of UTC, in minutes.
    pub offset_min: i32,
}

impl Tour {
    /// The times of the track as the clocks on the spot showed them.
    pub(crate) fn times(&self) -> impl Iterator<Item = LocalTime> {
        self.track
            .segments
            .iter()
            .flat_map(|s| &s.points)
            .filter_map(|p| p.time_ms)
            .map(|ms| LocalTime::from_utc(ms, self.offset_min))
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    pub id: Uuid,
    /// Not stored, so empty when read back: a book has its own copies.
    #[serde(skip)]
    pub file: PathBuf,
    pub tour: Option<Uuid>,
    pub taken: Option<LocalTime>,
    /// Longitude and latitude; kept for the later steps.
    pub place: Option<[f64; 2]>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Note {
    pub taken: Option<LocalTime>,
    pub tour: Option<Uuid>,
    pub text: String,
}

#[derive(Debug, Clone, Default)]
pub struct Day {
    /// `None` only if nothing in the source has a time.
    pub date: Option<Date>,
    pub tours: Vec<Uuid>,
    pub photos: Vec<Photo>,
    pub notes: Vec<Note>,
}

/// The days of a source in their order. A tour is on every day it has a time
/// on. A photo or note is on the day of its time, else on the first day of its
/// tour, else on the first day; so is a tour without times.
pub fn days(source: &Source) -> Vec<Day> {
    let mut tours: Vec<(Option<LocalTime>, BTreeSet<Date>, Uuid)> = source
        .tours
        .iter()
        .map(|t| {
            (
                t.times().min(),
                t.times().map(LocalTime::date).collect(),
                t.id,
            )
        })
        .collect();
    tours.sort_by_key(|(start, ..)| *start);
    let mut photos: Vec<&Photo> = source.photos.iter().collect();
    photos.sort_by(|a, b| (a.taken, &a.file).cmp(&(b.taken, &b.file)));
    let mut notes: Vec<&Note> = source.notes.iter().collect();
    notes.sort_by_key(|n| n.taken);

    let dates: BTreeSet<Date> = tours
        .iter()
        .flat_map(|(_, dates, _)| dates.iter().copied())
        .chain(photos.iter().filter_map(|p| Some(p.taken?.date())))
        .chain(notes.iter().filter_map(|n| Some(n.taken?.date())))
        .collect();
    let first = dates.first().copied();
    let first_of = |tour: Option<Uuid>| {
        tours
            .iter()
            .find(|(.., id)| Some(*id) == tour)
            .and_then(|(_, dates, _)| dates.first().copied())
            .or(first)
    };

    // The key `None` is there only if there are no dates at all.
    let mut days: BTreeMap<Option<Date>, Day> = BTreeMap::new();
    for (_, dates, id) in &tours {
        if dates.is_empty() {
            day(&mut days, first).tours.push(*id);
        }
        for date in dates {
            day(&mut days, Some(*date)).tours.push(*id);
        }
    }
    for photo in photos {
        let date = photo
            .taken
            .map(LocalTime::date)
            .or_else(|| first_of(photo.tour));
        day(&mut days, date).photos.push(photo.clone());
    }
    for note in notes {
        let date = note
            .taken
            .map(LocalTime::date)
            .or_else(|| first_of(note.tour));
        day(&mut days, date).notes.push(note.clone());
    }
    days.into_values().collect()
}

/// The day of `date`, made if it is not there yet.
fn day(days: &mut BTreeMap<Option<Date>, Day>, date: Option<Date>) -> &mut Day {
    days.entry(date).or_insert_with(|| Day {
        date,
        ..Day::default()
    })
}

#[cfg(test)]
mod tests {
    use core_track::{Segment, TrackPoint};

    use super::*;

    const HOUR: i64 = 3_600_000;
    const DAY: i64 = 24 * HOUR;

    fn tour(id: u128, times: &[i64]) -> Tour {
        let points = times
            .iter()
            .map(|&t| TrackPoint {
                time_ms: Some(t),
                ..TrackPoint::new(10.0, 20.0)
            })
            .collect();
        Tour {
            id: Uuid::from_u128(id),
            name: None,
            activity: Activity::Hike,
            track: Track {
                segments: vec![Segment {
                    points,
                    ..Segment::default()
                }],
                ..Track::default()
            },
            stats: TrackStats::default(),
            offset_min: 0,
        }
    }

    fn photo(file: &str, tour: Option<u128>, taken: Option<i64>) -> Photo {
        Photo {
            id: Uuid::nil(),
            file: file.into(),
            tour: tour.map(Uuid::from_u128),
            taken: taken.map(LocalTime),
            place: None,
        }
    }

    fn note(text: &str, tour: Option<u128>, taken: Option<i64>) -> Note {
        Note {
            taken: taken.map(LocalTime),
            tour: tour.map(Uuid::from_u128),
            text: text.into(),
        }
    }

    fn files(day: &Day) -> Vec<String> {
        day.photos
            .iter()
            .map(|p| p.file.display().to_string())
            .collect()
    }

    #[test]
    fn what_has_no_time_joins_the_first_day_of_its_tour() {
        let source = Source {
            tours: vec![tour(1, &[DAY]), tour(2, &[3 * DAY, 4 * DAY])],
            photos: vec![photo("a", Some(2), None), photo("b", None, None)],
            notes: vec![note("late", Some(2), None), note("loose", None, None)],
            ..Source::default()
        };
        let days = days(&source);
        assert_eq!(days.len(), 3);
        assert_eq!(files(&days[0]), ["b"]);
        assert_eq!(files(&days[1]), ["a"]);
        assert_eq!(days[0].notes[0].text, "loose");
        assert_eq!(days[1].notes[0].text, "late");
    }

    #[test]
    fn everything_is_in_the_order_of_time_then_file() {
        let source = Source {
            tours: vec![tour(1, &[2 * HOUR]), tour(2, &[HOUR])],
            photos: vec![
                photo("c", None, Some(HOUR)),
                photo("b", None, Some(2 * HOUR)),
                photo("a", None, Some(2 * HOUR)),
            ],
            notes: vec![
                note("second", None, Some(2 * HOUR)),
                note("first", None, Some(HOUR)),
            ],
            ..Source::default()
        };
        let days = days(&source);
        assert_eq!(days.len(), 1);
        assert_eq!(files(&days[0]), ["c", "a", "b"]);
        assert_eq!(days[0].tours, [Uuid::from_u128(2), Uuid::from_u128(1)]);
        assert_eq!(days[0].notes[0].text, "first");
    }

    #[test]
    fn a_tour_is_dated_in_its_own_zone() {
        let mut late = tour(1, &[DAY - HOUR]);
        late.offset_min = 120;
        let source = Source {
            tours: vec![late],
            ..Source::default()
        };
        assert_eq!(days(&source)[0].date.unwrap().to_string(), "1970-01-02");
    }

    #[test]
    fn a_source_is_read_back_as_it_was() {
        let mut source = Source {
            title: Some("Sommer".into()),
            tours: vec![tour(1, &[HOUR, DAY])],
            photos: vec![photo("/private/a.jpg", Some(1), Some(HOUR))],
            notes: vec![note("kurz und gut", Some(1), Some(HOUR))],
            problems: vec![
                Problem::MissingFiles(1),
                Problem::OtherDays(2),
                Problem::Unsuitable(2),
                Problem::NoTranscript(3),
                Problem::NoTrack("Am See".into()),
                Problem::Other("a.gpx: kaputt".into()),
            ],
            checked: BTreeSet::from([Uuid::nil()]),
        };
        source.photos[0].place = Some([20.0 + 1.0 / 3.0, 0.1]);
        let point = &mut source.tours[0].track.segments[0].points[0];
        point.lat = 10.000_123_456_789_012;
        point.speed_mps = Some(1.0 / 3.0);
        source.tours[0].stats.distance_m = 5_200.0 / 7.0;
        source.tours[0].offset_min = -90;

        let json = serde_json::to_string(&source).unwrap();
        assert!(!json.contains("private"), "{json}");
        let again: Source = serde_json::from_str(&json).unwrap();
        assert_eq!(again.title, source.title);
        assert_eq!(again.tours.len(), 1);
        let (tour, was) = (&again.tours[0], &source.tours[0]);
        assert_eq!((tour.id, &tour.name), (was.id, &was.name));
        assert_eq!(
            (tour.activity, tour.offset_min),
            (was.activity, was.offset_min)
        );
        assert_eq!(tour.track, was.track);
        assert_eq!(tour.stats, was.stats);
        // All but the file: where the photos are is nobody's business.
        assert_eq!(again.photos[0].file, PathBuf::new());
        source.photos[0].file = PathBuf::new();
        assert_eq!(again.photos, source.photos);
        assert_eq!(again.notes, source.notes);
        assert_eq!(again.problems, source.problems);
    }

    #[test]
    fn problems_give_no_advice_for_the_command_line() {
        for (problem, told) in [
            (Problem::MissingFiles(1), "1 Foto fehlt auf diesem Rechner"),
            (
                Problem::MissingFiles(2),
                "2 Fotos fehlen auf diesem Rechner",
            ),
            (Problem::OtherDays(1), "1 Foto ist von einem anderen Tag"),
            (Problem::OtherDays(12), "12 Fotos sind von anderen Tagen"),
            (
                Problem::NoTranscript(1),
                "1 Sprachnotiz hat noch keinen Text und fehlt im Buch",
            ),
            (
                Problem::NoTranscript(2),
                "2 Sprachnotizen haben noch keinen Text und fehlen im Buch",
            ),
            (
                Problem::NoTrack("Am See".into()),
                "„Am See“: Die Strecke ist noch nicht auf diesem Rechner",
            ),
            (Problem::Other("Etwas fehlt".into()), "Etwas fehlt"),
        ] {
            assert_eq!(problem.german(), told);
        }
    }

    #[test]
    fn an_empty_source_has_no_days() {
        assert!(days(&Source::default()).is_empty());
    }
}
