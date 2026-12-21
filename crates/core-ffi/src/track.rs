//! Recording and tracks for the apps: the position fixes go in, the state of
//! the recording and the stored tracks come out.

use std::fmt;

use core_app::{
    EnergyStatus, LinePoint, RecordingPhase, RecordingStatus, SectionDetail, TourEnergyView,
    TrackDetail, TripSource, TripStatus,
};
use core_location::Fix;
use core_storage::TrackRecord;
use core_track::{Activity, RestParams, SegmentReason, TrackStats};
use uuid::Uuid;

use crate::media::{MediaItem, media_item};
use crate::sync::{serde_name, state_name, sync_name};
use crate::{CoreApp, CoreError, LatLon};

/// A position of the receiver.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct FixInput {
    pub lat: f64,
    pub lon: f64,
    pub ele: Option<f64>,
    /// UTC, milliseconds since the Unix epoch.
    pub time_ms: i64,
    pub h_accuracy_m: Option<f32>,
    pub speed_mps: Option<f32>,
    pub course_deg: Option<f32>,
}

/// A point of the line being recorded.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct LineVertex {
    pub segment: u32,
    pub lat: f64,
    pub lon: f64,
}

/// The state of the recording.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct RecordingInfo {
    /// "idle", "recording" or "paused".
    pub phase: String,
    pub track_id: Option<String>,
    /// Activity of the running section: "bike", "longboard", "mtb", "hike", "ski_tour" or "other" (a flight is refused).
    pub activity: Option<String>,
    /// Whether a rest is detected; told at once when it begins or ends.
    pub resting: bool,
    pub distance_m: f64,
    pub moving_s: f64,
    pub elapsed_s: f64,
    pub ascent_m: Option<f64>,
    /// Points recorded since the last status sent to the listener.
    pub appended: Vec<LineVertex>,
}

/// The figures of the trip so far: of the recording, else of the guidance.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TripInfo {
    /// "none", "recording" or "guidance".
    pub source: String,
    /// Of the last fix, if it is young and has a speed.
    pub speed_mps: Option<f64>,
    pub ele_m: Option<f64>,
    pub distance_m: f64,
    pub elapsed_s: f64,
    pub moving_s: f64,
    pub ascent_m: Option<f64>,
    pub descent_m: Option<f64>,
    pub avg_moving_speed_mps: Option<f64>,
    /// Only while guiding.
    pub to_destination_m: Option<f64>,
    /// Only while guiding along a route with times.
    pub arrival_ms: Option<i64>,
}

/// A stored track as shown in lists.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackSummary {
    pub id: String,
    pub name: Option<String>,
    pub activity: String,
    pub started_ms: i64,
    pub distance_m: f64,
    pub moving_s: f64,
    pub ascent_m: Option<f64>,
    /// Its synchronisation: empty if it is not synchronised (no account, a
    /// flight, not finished), else `synced`, `waiting` (something is still to
    /// send), `incomplete` (a file is neither here nor fetched yet) or `error`.
    pub sync: String,
    /// The name of the sender, for a tour taken from a message.
    pub taken_from: Option<String>,
    /// Whether it counts in statistics and records; a tour taken from a
    /// message does not until `set_track_counts` says so.
    pub counts: bool,
}

/// A stored track with its geometry.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackView {
    pub summary: TrackSummary,
    pub segments: Vec<Vec<LatLon>>,
    pub descent_m: Option<f64>,
    pub max_ele_m: Option<f64>,
    /// Distance divided by time in motion; `None` without statistics or when 0.
    pub avg_moving_speed_mps: Option<f64>,
    /// The fastest speed; `None` without statistics or when 0.
    pub max_speed_mps: Option<f64>,
    pub elapsed_s: f64,
    /// The sections, in the order of `segments`.
    pub sections: Vec<TrackSection>,
    /// Its photos and notes, by time.
    pub media: Vec<MediaItem>,
    /// False while the points of a synchronised tour are not fetched yet
    /// ("Track wird geholt …"); a tour that has no points says true.
    pub points_here: bool,
    /// The estimated energy of the tour, made anew each time.
    pub energy: TourEnergyInfo,
}

/// The energy of a tour, rounded by the core for display; the apps round and
/// compute nothing. Every number is an estimate above rest ("netto"), except
/// `gross_kcal`, which includes the basal metabolism. The `Debug` output
/// shows no values: they follow from the body data.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct TourEnergyInfo {
    /// `value`, `no_body`, `no_model`, `waiting`, `unavailable` or
    /// `not_counted`; the numbers are `Some` only for `value`.
    pub status: String,
    pub net_kcal: Option<f64>,
    pub net_kj: Option<f64>,
    pub gross_kcal: Option<f64>,
    /// Net kcal per section, in the order of `TrackView.sections`; `None`
    /// for a rest and a section without a value.
    pub sections: Vec<Option<f64>>,
    /// A section that is not a rest has no value while another has one.
    pub partial: bool,
    /// The extra load of the tour in grams, if one was given.
    pub extra_load_g: Option<u32>,
    /// The extra load can be given: a section has an activity with a model.
    pub asks_load: bool,
    /// The activity the extra load is preset by; `Some` exactly when
    /// `asks_load`.
    pub load_activity: Option<String>,
}

impl fmt::Debug for TourEnergyInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TourEnergyInfo")
            .field("status", &self.status)
            .field("partial", &self.partial)
            .field("asks_load", &self.asks_load)
            .finish_non_exhaustive()
    }
}

pub(crate) fn energy_status_name(status: EnergyStatus) -> String {
    serde_name(serde_json::to_value(status))
}

impl From<TourEnergyView> for TourEnergyInfo {
    fn from(view: TourEnergyView) -> Self {
        TourEnergyInfo {
            status: energy_status_name(view.status),
            net_kcal: view.net_kcal,
            net_kj: view.net_kj,
            gross_kcal: view.gross_kcal,
            sections: view.sections,
            partial: view.partial,
            extra_load_g: view.extra_load_g,
            asks_load: view.asks_load,
            load_activity: view.load_activity.map(|a| a.as_str().into()),
        }
    }
}

/// A section of a stored track.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TrackSection {
    /// Position among the segments.
    pub index: u32,
    pub activity: String,
    /// Whether it is a detected rest; its activity cannot be set.
    pub rest: bool,
    pub start_ms: i64,
    pub end_ms: i64,
    pub distance_m: f64,
    pub moving_s: f64,
    /// `None` without elevation, and for a rest.
    pub ascent_m: Option<f64>,
}

/// When standing counts as a rest.
#[derive(Debug, Clone, Copy, PartialEq, uniffi::Record)]
pub struct RestSettings {
    /// Time to stay within `radius_m` before a rest begins, in seconds.
    pub dwell_s: u32,
    pub radius_m: f64,
}

impl From<RestSettings> for RestParams {
    fn from(settings: RestSettings) -> Self {
        RestParams {
            dwell_ms: i64::from(settings.dwell_s) * 1000,
            radius_m: settings.radius_m,
        }
    }
}

impl From<&SectionDetail> for TrackSection {
    fn from(section: &SectionDetail) -> Self {
        let rest = section.reason == SegmentReason::Rest;
        let stats = &section.stats;
        TrackSection {
            index: u32::try_from(section.index).unwrap_or(u32::MAX),
            activity: section.activity.as_str().into(),
            rest,
            start_ms: section.start_ms,
            end_ms: section.end_ms,
            distance_m: stats.distance_m,
            moving_s: stats.moving_time_s,
            ascent_m: stats.max_ele_m.filter(|_| !rest).map(|_| stats.ascent_m),
        }
    }
}

impl From<FixInput> for Fix {
    fn from(fix: FixInput) -> Self {
        Fix {
            lat: fix.lat,
            lon: fix.lon,
            ele: fix.ele,
            time_ms: fix.time_ms,
            h_accuracy_m: fix.h_accuracy_m,
            speed_mps: fix.speed_mps,
            course_deg: fix.course_deg,
        }
    }
}

impl From<&LinePoint> for LineVertex {
    fn from(point: &LinePoint) -> Self {
        LineVertex {
            segment: u32::try_from(point.segment).unwrap_or(u32::MAX),
            lat: point.lat,
            lon: point.lon,
        }
    }
}

pub(crate) fn recording_info(status: &RecordingStatus) -> RecordingInfo {
    let stats = status.stats.as_ref();
    RecordingInfo {
        phase: match status.phase {
            RecordingPhase::Idle => "idle",
            RecordingPhase::Recording => "recording",
            RecordingPhase::Paused => "paused",
        }
        .into(),
        track_id: status.track_id.map(|id| id.to_string()),
        activity: status.activity.map(|a| a.as_str().into()),
        resting: status.resting,
        distance_m: stats.map_or(0.0, |s| s.distance_m),
        moving_s: stats.map_or(0.0, |s| s.moving_time_s),
        elapsed_s: stats.map_or(0.0, |s| s.total_time_s),
        ascent_m: stats.map(|s| s.ascent_m),
        appended: status.appended.iter().map(LineVertex::from).collect(),
    }
}

pub(crate) fn trip_info(trip: &TripStatus) -> TripInfo {
    TripInfo {
        source: match trip.source {
            TripSource::None => "none",
            TripSource::Recording => "recording",
            TripSource::Guidance => "guidance",
        }
        .into(),
        speed_mps: trip.speed_mps,
        ele_m: trip.ele_m,
        distance_m: trip.distance_m,
        elapsed_s: trip.elapsed_s,
        moving_s: trip.moving_s,
        ascent_m: trip.ascent_m,
        descent_m: trip.descent_m,
        avg_moving_speed_mps: trip.avg_moving_speed_mps,
        to_destination_m: trip.to_destination_m,
        arrival_ms: trip.arrival_ms,
    }
}

/// When a tour started, as the lists show it.
pub(crate) fn started_ms(record: &TrackRecord) -> i64 {
    record.started_at_ms.unwrap_or(record.created_at_ms)
}

fn summary(record: &TrackRecord, stats: Option<&TrackStats>) -> TrackSummary {
    TrackSummary {
        id: record.id.to_string(),
        name: record.name.clone(),
        activity: record.activity.as_str().into(),
        started_ms: started_ms(record),
        distance_m: stats.map_or(0.0, |s| s.distance_m),
        moving_s: stats.map_or(0.0, |s| s.moving_time_s),
        ascent_m: stats.map(|s| s.ascent_m),
        sync: String::new(),
        taken_from: record.taken_from.clone(),
        counts: record.counts,
    }
}

fn parse_activity(name: &str) -> Result<Activity, CoreError> {
    name.parse().map_err(|_| CoreError::Failed {
        code: "unknown_activity".into(),
        message: format!("unknown activity: {name}"),
    })
}

pub(crate) fn track_id(id: &str) -> Result<Uuid, CoreError> {
    Uuid::parse_str(id).map_err(|_| CoreError::Failed {
        code: "track_id".into(),
        message: format!("not a track id: {id}"),
    })
}

impl CoreApp {
    /// The `sync` of the summary of `track`. Empty if the states cannot be
    /// read: the call it belongs to has already done its work.
    fn sync_of(&self, track: Uuid) -> String {
        sync_name(&self.app.sync_states().unwrap_or_default(), track)
    }

    fn finished(&self, record: Option<TrackRecord>) -> Option<TrackSummary> {
        record.map(|r| TrackSummary {
            sync: self.sync_of(r.id),
            ..summary(&r, r.stats.as_ref())
        })
    }

    /// A track for the detail view; statistics use the terrain model's
    /// elevations where it covers the track.
    fn track_view(&self, detail: TrackDetail) -> TrackView {
        let stats = detail.dem_stats.as_ref().or(detail.record.stats.as_ref());
        TrackView {
            summary: TrackSummary {
                sync: self.sync_of(detail.record.id),
                ..summary(&detail.record, stats)
            },
            segments: detail
                .line
                .iter()
                .map(|segment| {
                    segment
                        .iter()
                        .map(|&[lon, lat]| LatLon { lat, lon })
                        .collect()
                })
                .collect(),
            descent_m: stats.map(|s| s.descent_m),
            max_ele_m: stats.and_then(|s| s.max_ele_m),
            avg_moving_speed_mps: stats.map(|s| s.avg_moving_speed_mps).filter(|&v| v > 0.0),
            max_speed_mps: stats.map(|s| s.max_speed_mps).filter(|&v| v > 0.0),
            elapsed_s: stats.map_or(0.0, |s| s.total_time_s),
            sections: detail.sections.iter().map(TrackSection::from).collect(),
            media: detail.media.iter().map(media_item).collect(),
            points_here: detail.points_here,
            energy: detail.energy.into(),
        }
    }
}

#[uniffi::export]
impl CoreApp {
    /// A position of the receiver: recorded if a recording runs, and followed
    /// by the guidance if it runs.
    pub fn handle_fix(&self, fix: FixInput) {
        self.app.handle_fix(fix.into());
    }

    /// Starts recording; `activity` is "bike", "longboard", "mtb", "hike" or "ski_tour".
    pub fn start_recording(&self, activity: String) -> Result<RecordingInfo, CoreError> {
        let status = self.app.start_recording(parse_activity(&activity)?)?;
        Ok(recording_info(&status))
    }

    /// Switches the activity of the running recording; the next fix begins a
    /// new section with it.
    pub fn switch_recording_activity(&self, activity: String) -> Result<RecordingInfo, CoreError> {
        let status = self
            .app
            .switch_recording_activity(parse_activity(&activity)?)?;
        Ok(recording_info(&status))
    }

    /// Turns rest detection on, or off with `None` (the default); applies at
    /// once and to recordings started or continued later. Not stored: set it
    /// on every launch.
    /// Settings without a time or a radius (0, negative, not a number) turn
    /// the detection off rather than calling everything a rest.
    pub fn set_rest_detection(&self, settings: Option<RestSettings>) {
        let usable =
            settings.filter(|s| s.dwell_s > 0 && s.radius_m.is_finite() && s.radius_m > 0.0);
        self.app.set_rest_detection(usable.map(RestParams::from));
    }

    pub fn pause_recording(&self) -> Result<RecordingInfo, CoreError> {
        Ok(recording_info(&self.app.pause_recording()?))
    }

    pub fn resume_recording(&self) -> Result<RecordingInfo, CoreError> {
        Ok(recording_info(&self.app.resume_recording()?))
    }

    /// Ends the recording; `None` if it recorded nothing worth keeping.
    pub fn stop_recording(&self) -> Result<Option<TrackSummary>, CoreError> {
        Ok(self.finished(self.app.stop_recording()?))
    }

    pub fn recording_status(&self) -> RecordingInfo {
        recording_info(&self.app.recording_status())
    }

    /// The figures of the trip at `now_ms`: of the recording, else of the
    /// running guidance, else only speed and elevation.
    pub fn trip_status(&self, now_ms: i64) -> TripInfo {
        trip_info(&self.app.trip_status(now_ms))
    }

    /// The line recorded so far, one list per segment.
    pub fn recording_line(&self) -> Vec<Vec<LatLon>> {
        self.app
            .recording_line()
            .into_iter()
            .map(|segment| {
                segment
                    .into_iter()
                    .map(|[lon, lat]| LatLon { lat, lon })
                    .collect()
            })
            .collect()
    }

    /// A recording that was in progress when the app last ended.
    pub fn interrupted_recording(&self) -> Result<Option<TrackSummary>, CoreError> {
        Ok(self
            .app
            .interrupted_recording()?
            .map(|r| summary(&r, r.stats.as_ref())))
    }

    pub fn continue_interrupted(&self) -> Result<RecordingInfo, CoreError> {
        Ok(recording_info(&self.app.continue_interrupted()?))
    }

    pub fn finish_interrupted(&self) -> Result<Option<TrackSummary>, CoreError> {
        Ok(self.finished(self.app.finish_interrupted()?))
    }

    pub fn list_tracks(&self) -> Result<Vec<TrackSummary>, CoreError> {
        let states = self.app.sync_states()?;
        Ok(self
            .app
            .list_tracks()?
            .iter()
            .map(|r| TrackSummary {
                sync: states
                    .get(&r.id)
                    .map_or_else(String::new, |s| state_name(*s)),
                ..summary(r, r.stats.as_ref())
            })
            .collect())
    }

    /// A track with its geometry; statistics use the terrain model's
    /// elevations where it covers the track.
    pub fn track_detail(&self, id: String) -> Result<TrackView, CoreError> {
        Ok(self.track_view(self.app.track_detail(track_id(&id)?)?))
    }

    /// Sets the activity of one section of a finished track (not of a rest:
    /// code "invalid_section") and computes its statistics anew.
    pub fn set_section_activity(
        &self,
        id: String,
        index: u32,
        activity: String,
    ) -> Result<TrackView, CoreError> {
        let index = usize::try_from(index).unwrap_or(usize::MAX);
        let detail =
            self.app
                .set_section_activity(track_id(&id)?, index, parse_activity(&activity)?)?;
        Ok(self.track_view(detail))
    }

    /// Sets the extra load of a tour in grams (`None` or 0 takes it away) and
    /// gives its energy anew. Code `body_extra_load` above 100 000 g, nothing
    /// changes; `recording_active` for the tour being recorded.
    pub fn set_track_extra_load(
        &self,
        id: String,
        grams: Option<u32>,
    ) -> Result<TourEnergyInfo, CoreError> {
        Ok(self.app.set_tour_extra_load(track_id(&id)?, grams)?.into())
    }

    /// Sets the activity of a finished track ("bike", "longboard", "mtb", "hike",
    /// "ski_tour" or "other") and computes its statistics anew.
    pub fn set_track_activity(
        &self,
        id: String,
        activity: String,
    ) -> Result<TrackSummary, CoreError> {
        let record = self
            .app
            .set_track_activity(track_id(&id)?, parse_activity(&activity)?)?;
        Ok(TrackSummary {
            sync: self.sync_of(record.id),
            ..summary(&record, record.stats.as_ref())
        })
    }

    /// Sets whether a tour taken from a message counts in statistics and
    /// records; `not_a_takeover` for an own tour, which always counts. Call it
    /// off the main thread.
    pub fn set_track_counts(&self, id: String, counts: bool) -> Result<(), CoreError> {
        Ok(self.app.set_track_counts(track_id(&id)?, counts)?)
    }

    pub fn rename_track(&self, id: String, name: String) -> Result<(), CoreError> {
        Ok(self.app.rename_track(track_id(&id)?, &name)?)
    }

    pub fn delete_track(&self, id: String) -> Result<(), CoreError> {
        Ok(self.app.delete_track(track_id(&id)?)?)
    }

    /// The track as GPX text.
    pub fn export_track_gpx(&self, id: String) -> Result<String, CoreError> {
        Ok(self.app.export_gpx(track_id(&id)?)?)
    }

    /// Writes the tour as a ZIP package (GPX, photos, voice notes, `tour.json`,
    /// `notizen.md`) to `path`. Takes seconds for a long tour; call it off the
    /// main thread. `utc_offset_min` is the offset of local time at its start.
    pub fn export_tour(
        &self,
        id: String,
        path: String,
        utc_offset_min: i32,
    ) -> Result<(), CoreError> {
        Ok(self
            .app
            .export_tour(track_id(&id)?, std::path::Path::new(&path), utc_offset_min)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn trip(source: TripSource) -> TripStatus {
        TripStatus {
            source,
            speed_mps: Some(1.5),
            ele_m: Some(800.0),
            distance_m: 12.0,
            elapsed_s: 30.0,
            moving_s: 20.0,
            ascent_m: Some(3.0),
            descent_m: Some(1.0),
            avg_moving_speed_mps: Some(0.6),
            to_destination_m: Some(500.0),
            arrival_ms: Some(42),
        }
    }

    fn energy() -> TourEnergyInfo {
        TourEnergyInfo {
            status: "value".into(),
            net_kcal: Some(1234.0),
            net_kj: Some(5163.0),
            gross_kcal: Some(1500.0),
            sections: vec![Some(1234.0), None],
            partial: false,
            extra_load_g: Some(8000),
            asks_load: true,
            load_activity: Some("bike".into()),
        }
    }

    #[test]
    fn debug_shows_no_values() {
        let text = format!("{:?}", energy());
        for value in ["1234", "5163", "1500", "8000"] {
            assert!(!text.contains(value), "{value} in {text}");
        }
        assert!(text.contains("value") && text.contains("asks_load"));
    }

    #[test]
    fn energy_status_words_are_the_serde_names() {
        for (status, word) in [
            (EnergyStatus::Value, "value"),
            (EnergyStatus::NoBody, "no_body"),
            (EnergyStatus::NoModel, "no_model"),
            (EnergyStatus::Waiting, "waiting"),
            (EnergyStatus::Unavailable, "unavailable"),
            (EnergyStatus::NotCounted, "not_counted"),
        ] {
            assert_eq!(energy_status_name(status), word);
        }
    }

    #[test]
    fn energy_view_maps_field_for_field() {
        let view = TourEnergyView {
            status: EnergyStatus::Value,
            net_kcal: Some(1.0),
            net_kj: Some(2.0),
            gross_kcal: Some(3.0),
            sections: vec![Some(1.0), None],
            partial: true,
            extra_load_g: Some(5),
            asks_load: true,
            load_activity: Some(Activity::Bike),
        };
        let info = TourEnergyInfo::from(view);
        assert_eq!(info.status, "value");
        assert_eq!(info.sections, vec![Some(1.0), None]);
        assert!(info.partial && info.asks_load);
        assert_eq!(info.extra_load_g, Some(5));
        assert_eq!(info.load_activity.as_deref(), Some("bike"));
    }

    #[test]
    fn trip_info_maps_source() {
        assert_eq!(trip_info(&trip(TripSource::None)).source, "none");
        assert_eq!(trip_info(&trip(TripSource::Recording)).source, "recording");
        let info = trip_info(&trip(TripSource::Guidance));
        assert_eq!(info.source, "guidance");
        assert_eq!(info.descent_m, Some(1.0));
        assert_eq!(info.arrival_ms, Some(42));
    }
}
