//! The tours and flights of the period, with the photos that hang on them.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use core_app::{App, FlightEntry, MediaKind, MediaSource, TourPhotos};
use core_book::review::{AwayRecording, PhotoFrom, ReviewFlight, ReviewTour, Standing};
use core_book::{LocalTime, read_place, read_taken};
use core_stats::{FlightInput, TourInput};
use core_storage::{MediaRecord, TrackRecord};
use core_track::{Activity, Hint};
use time::Date;
use time::format_description::well_known::Iso8601;
use uuid::Uuid;

use crate::folders::Folders;
use crate::missing::Missing;
use crate::way::{DAY_MS, OnWay, Way, midnight};
use crate::{Asked, SourceError};

/// Without `Debug`: it is private.
#[derive(Default)]
pub struct Recorded {
    pub tours: Vec<ReviewTour>,
    pub flights: Vec<ReviewFlight>,
    /// Those of both that photos can be of.
    pub ways: Vec<OnWay>,
    pub photos: Vec<Attached>,
    /// Those that are neither in `tours` nor in `flights`, but in `ways`. What was taken on
    /// them is still to be told.
    pub away: Vec<AwayRecording>,
}

/// A photo that hangs on a tour or a flight.
pub struct Attached {
    pub id: Uuid,
    /// If it is here.
    pub file: Option<PathBuf>,
    pub taken: Option<LocalTime>,
    /// Midnight, for one without a time: of the day its recording began, if that is known.
    /// Of one whose file is not here Base may know better.
    pub day: Option<LocalTime>,
    pub place: Option<[f64; 2]>,
    /// `None` if its recording is not in the review or left out.
    pub from: PhotoFrom,
}

/// A photo of a recording whose clock is not known yet.
struct Read {
    medium: MediaRecord,
    file: Option<PathBuf>,
    /// As its file says, with the offset.
    taken: Option<(LocalTime, Option<i32>)>,
}

/// What is read of a tour or a flight before it is known whether it is in the period.
struct Recording {
    way: Way,
    photos: Vec<Read>,
    notes: Vec<String>,
    /// Voice notes without a text.
    voice: usize,
}

pub struct Reader<'a> {
    pub app: &'a App,
    pub asked: &'a Asked,
    pub zone: &'a dyn Fn(i64) -> i32,
    pub folders: &'a Folders,
}

fn midnight_of(day: Date) -> LocalTime {
    LocalTime(day.midnight().assume_utc().unix_timestamp() * 1000)
}

impl Reader<'_> {
    pub fn read(
        &self,
        of_tours: &TourPhotos,
        missing: &mut Missing,
    ) -> Result<Recorded, SourceError> {
        let mut recorded = Recorded::default();
        let overview = self.app.tours_overview()?;
        if self.asked.tours {
            self.tours(&overview.tracks, of_tours, &mut recorded, missing)?;
        }
        if self.asked.flights {
            self.flights(&overview.flights, &mut recorded, missing)?;
        }
        recorded.tours.sort_by_key(|tour| (tour.start, tour.id));
        let flights = &mut recorded.flights;
        flights.sort_by_key(|flight| (flight.start, flight.values.id));
        Ok(recorded)
    }

    fn tours(
        &self,
        tracks: &[TrackRecord],
        of_tours: &TourPhotos,
        recorded: &mut Recorded,
        missing: &mut Missing,
    ) -> Result<(), SourceError> {
        let values = self.app.tour_inputs()?.into_iter();
        let mut values: HashMap<Uuid, TourInput> = values.map(|tour| (tour.id, tour)).collect();
        let suspects = self.app.check_tours()?.suspects.into_iter();
        let suspects: HashMap<Uuid, Hint> = suspects.map(|s| (s.id, s.hint)).collect();
        // A tour of another year can have photos of this one.
        let photos = of_tours.photos.iter().map(|(photo, _)| photo);
        let photos = photos.filter(|photo| self.may_have_photo(photo.time_ms));
        let with_photos: HashSet<Uuid> = photos.map(|photo| photo.track).collect();
        // One taken over from somebody else that does not count is not there at all.
        let tracks = tracks.iter().filter(|track| track.counts);
        for track in tracks.filter(|track| track.activity != Activity::Flight) {
            let Some(stored) = stored_times(track) else {
                missing.undated_tours += 1;
                if with_photos.contains(&track.id) {
                    recorded.attach(&self.recording(track.id, None), PhotoFrom::None, None);
                }
                continue;
            };
            // Not only by its begin: a clock may have been wrong for one point.
            let is_near = self.asked.may_have(stored);
            if !is_near && !with_photos.contains(&track.id) {
                continue;
            }
            let recording = self.recording(track.id, Some(stored));
            missing.unreadable += usize::from(is_near && !recording.way.is_readable);
            let standing = match suspects.get(&track.id) {
                None => Standing::Counts,
                Some(Hint::PartlyCar) => Standing::PartlyCar,
                Some(Hint::Car | Hint::Bike | Hint::Longboard) => Standing::LeftOut,
            };
            let values = values.remove(&track.id);
            self.tour(track, recording, standing, values, recorded, missing);
        }
        Ok(())
    }

    /// Adds a tour if it begins in the period, and its photos in any case. Without values, or
    /// if it cannot be read, it is away.
    fn tour(
        &self,
        track: &TrackRecord,
        recording: Recording,
        standing: Standing,
        values: Option<TourInput>,
        recorded: &mut Recorded,
        missing: &mut Missing,
    ) {
        let spans = &recording.way.spans;
        let Some((&(start, _), &(_, end))) = spans.first().zip(spans.last()) else {
            return;
        };
        if !self.asked.has(start.date()) {
            recorded.attach(&recording, PhotoFrom::None, Some(start));
            return;
        }
        let from = match standing {
            Standing::Counts | Standing::PartlyCar => PhotoFrom::Tour(track.id),
            Standing::LeftOut => PhotoFrom::None,
        };
        recorded.attach(&recording, from, Some(start));
        let Recording {
            mut way,
            notes,
            voice,
            ..
        } = recording;
        let tour = AwayRecording {
            id: track.id,
            activity: track.activity,
            start,
            end,
            line: std::mem::take(&mut way.line),
            notes,
            photos: Vec::new(),
        };
        match values.filter(|_| way.is_readable) {
            Some(values) => {
                missing.without_line += usize::from(tour.line.is_empty());
                missing.voice += if from == PhotoFrom::None { 0 } else { voice };
                recorded.tours.push(ReviewTour {
                    values,
                    standing,
                    ..tour.into()
                });
            }
            // Its points tell that, and it is on no page with values either.
            None if standing == Standing::LeftOut => recorded.tours.push(ReviewTour {
                standing,
                ..tour.into()
            }),
            None => {
                missing.without_values += usize::from(way.is_readable);
                recorded.away.push(tour);
            }
        }
        if from != PhotoFrom::None {
            let whole = (start, end);
            recorded.ways.push(OnWay { from, whole, way });
        }
    }

    fn flights(
        &self,
        entries: &[FlightEntry],
        recorded: &mut Recorded,
        missing: &mut Missing,
    ) -> Result<(), SourceError> {
        // Only of those that count.
        let values = self.app.flight_inputs()?.into_iter();
        let mut values: HashMap<Uuid, FlightInput> = values.map(|f| (f.id, f)).collect();
        for entry in entries {
            // As the user entered it; `None` with a recording.
            let day = entry.date.as_deref();
            let day = day.and_then(|day| Date::parse(day, &Iso8601::DATE).ok());
            let begin = entry.start_ms;
            let is_near = |ms| self.asked.may_have((ms, ms));
            let is_near = day.map_or_else(|| begin.is_some_and(is_near), |day| self.asked.has(day));
            // Without values one that counts is damaged.
            let counts = is_near && entry.confirmed;
            if !counts && !self.has_photos(entry.id) {
                continue;
            }
            let times = begin.map(|begin| (begin, end_of(begin, entry)));
            let mut recording = self.recording(entry.id, times);
            let way = &mut recording.way;
            let values = values.remove(&entry.id).filter(|_| way.is_readable);
            missing.unreadable += usize::from(counts && values.is_none());
            // Takeoff and landing: the points begin before and end after them.
            way.spans = times.into_iter().map(|times| way.local(times)).collect();
            // A time that is of another day here is that of a clock elsewhere.
            way.spans
                .retain(|(start, _)| day.is_none_or(|day| start.date() == day));
            let whole_day = day.map(|day| (midnight_of(day), midnight_of(day)));
            let span = way.spans.first().copied().or(whole_day);
            let in_it = span.filter(|(start, _)| counts && self.asked.has(start.date()));
            let Some((start, end)) = in_it else {
                let start = span.map(|(start, _)| start);
                recorded.attach(&recording, PhotoFrom::None, start);
                continue;
            };
            let from = PhotoFrom::Flight(entry.id);
            recorded.attach(&recording, from, Some(start));
            let mut way = recording.way;
            let flight = AwayRecording {
                id: entry.id,
                activity: Activity::Flight,
                start,
                end,
                line: std::mem::take(&mut way.line),
                notes: Vec::new(),
                photos: Vec::new(),
            };
            match values {
                Some(values) => recorded.flights.push(ReviewFlight {
                    values,
                    ..flight.into()
                }),
                None => recorded.away.push(flight),
            }
            let next_day = LocalTime(start.0 + DAY_MS);
            let whole = (start, if way.spans.is_empty() { next_day } else { end });
            recorded.ways.push(OnWay { from, whole, way });
        }
        Ok(())
    }

    /// Whether photos of the period may hang on a flight.
    fn has_photos(&self, flight: Uuid) -> bool {
        let media = self.app.track_media(flight).unwrap_or_default();
        let mut photos = media
            .iter()
            .filter(|medium| medium.kind == MediaKind::Photo);
        photos.any(|photo| self.may_have_photo(photo.time_ms))
    }

    /// One without a time may have one in its file.
    fn may_have_photo(&self, time_ms: Option<i64>) -> bool {
        time_ms.is_none_or(|ms| self.asked.may_have((ms, ms)))
    }

    /// `stored`: begin and end in UTC, if there are no points here.
    fn recording(&self, id: Uuid, stored: Option<(i64, i64)>) -> Recording {
        let (mut photos, mut notes, mut voice) = (Vec::new(), Vec::new(), 0);
        let media = self.app.track_media(id);
        let has_media = media.is_ok();
        for medium in media.unwrap_or_default() {
            let text = medium.text.as_deref().unwrap_or_default().trim();
            match medium.kind {
                MediaKind::Photo => {
                    let file = self.app.photo_file(medium.id);
                    let taken = file.as_deref().and_then(read_taken);
                    photos.push(Read {
                        taken: taken.map(|taken| (taken.local, taken.offset_min)),
                        file,
                        medium,
                    });
                }
                MediaKind::Voice if text.is_empty() => voice += 1,
                MediaKind::Text if text.is_empty() => {}
                MediaKind::Voice | MediaKind::Text => notes.push(text.to_owned()),
            }
        }
        let offsets = photos.iter().filter_map(|photo| {
            let (local, offset) = photo.taken?;
            Some((local, offset?))
        });
        let mut offsets: Vec<(LocalTime, i32)> = offsets.collect();
        offsets.sort_by_key(|(local, _)| *local);
        let mut way = Way::read(self.app, id, stored, offsets, self.folders, self.zone);
        way.is_readable &= has_media;
        Recording {
            way,
            photos,
            notes,
            voice,
        }
    }
}

impl Recorded {
    /// The photos of a recording that began at `start`, if it is known.
    fn attach(&mut self, recording: &Recording, from: PhotoFrom, start: Option<LocalTime>) {
        let offset_min = recording.way.offset_min;
        self.photos.extend(recording.photos.iter().map(|photo| {
            let medium = &photo.medium;
            let in_file = photo.taken.map(|(local, _)| local);
            let stored = medium.time_ms;
            let stored = stored.map(|ms| LocalTime::from_utc(ms, offset_min));
            // For an imported photo without a time, Base stores the start of the tour.
            let taken = match medium.source {
                MediaSource::Camera => stored.or(in_file),
                _ => in_file,
            };
            let begun = match photo.file {
                Some(_) => start,
                None => stored.or(start),
            };
            let place = medium.lat.zip(medium.lon).map(<[f64; 2]>::from);
            let in_file = || {
                let [lon, lat] = read_place(photo.file.as_deref()?)?;
                Some([lat, lon])
            };
            Attached {
                id: medium.id,
                file: photo.file.clone(),
                taken,
                day: begun.map(midnight),
                place: place.or_else(in_file),
                from,
            }
        }));
    }
}

/// Begin and end in UTC, as they were stored with a tour; `None` for one without times.
/// The begin is that of its points: if they are not here yet, its sections know it.
pub fn stored_times(track: &TrackRecord) -> Option<(i64, i64)> {
    let sections = track.sections.iter().flat_map(|all| &all.sections);
    let sections = sections.filter_map(|section| {
        let start = section.start_ms.filter(|ms| *ms > 0)?;
        let lasted_ms = (section.total_time_s * 1000.0) as i64;
        Some((start, start.saturating_add(lasted_ms)))
    });
    let first = sections.clone().map(|(start, _)| start).min();
    let last = sections.max().map(|(_, end)| end);
    let ended = track.ended_at_ms.filter(|ms| *ms > 0);
    let begin = track.started_at_ms.filter(|ms| *ms > 0);
    let begin = begin.or(first).or(ended)?;
    let end = ended.filter(|end| *end >= begin).or(last);
    Some((begin, end.map_or(begin, |end| end.max(begin))))
}

/// The begin itself if nobody knows how long it was.
fn end_of(begin: i64, entry: &FlightEntry) -> i64 {
    let seconds = entry.duration_s.map_or(0, i64::from);
    begin.saturating_add(seconds * 1000)
}
