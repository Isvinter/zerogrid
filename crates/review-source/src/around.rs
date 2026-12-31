//! Where somebody was around the period: only by this one knows where home is.

use core_app::MediaKind;
use core_book::LocalTime;
use core_book::review::{Been, ReviewTour};
use core_track::Activity;
use time::{Date, Duration};

use crate::SourceError;
use crate::tours::{Reader, stored_times};

/// So long before the period and after it, a holiday is a small part of all days.
const AROUND: Duration = Duration::days(365);

impl Reader<'_> {
    /// The places from a year before the period to a year after it, whatever is asked for,
    /// but for the begins of `tours`, which are in the review. No line is read.
    pub fn around(&self, tours: &[ReviewTour]) -> Result<Vec<Been>, SourceError> {
        let asked = self.asked;
        let first = asked.from.checked_sub(AROUND).unwrap_or(Date::MIN);
        let last = asked.to.checked_add(AROUND).unwrap_or(Date::MAX);
        let days = first..=last;
        let been = |day: Date, at: [f64; 2], begin: bool| Been {
            day,
            at,
            begin,
            within: asked.has(day),
        };
        let mut around = Vec::new();
        for photo in &self.folders.photos {
            let day = photo.taken.map(|taken| LocalTime(taken.local_ms).date());
            let day = day.filter(|day| days.contains(day));
            around.extend(day.zip(photo.place).map(|(day, at)| been(day, at, false)));
        }
        let begins = self.app.tour_begins()?;
        let day_of = |ms: i64| LocalTime::from_utc(ms, (self.zone)(ms)).date();
        let tracks = self.app.tours_overview()?.tracks.into_iter();
        let tracks = tracks.filter(|track| track.counts && track.activity != Activity::Flight);
        for track in tracks {
            let Some((begin, _)) = stored_times(&track) else {
                continue;
            };
            let day = day_of(begin);
            if !days.contains(&day) {
                continue;
            }
            if let Some(at) = begins.get(&track.id)
                && !tours.iter().any(|tour| tour.id == track.id)
            {
                around.push(been(day, *at, true));
            }
            for medium in self.app.track_media(track.id)? {
                if medium.kind != MediaKind::Photo {
                    continue;
                }
                let day = medium.time_ms.map_or(day, day_of);
                let at = medium.lat.zip(medium.lon).filter(|_| days.contains(&day));
                around.extend(at.map(|(lat, lon)| been(day, [lat, lon], false)));
            }
        }
        Ok(around)
    }
}
