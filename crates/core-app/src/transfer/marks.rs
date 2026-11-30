//! The marks of a tour: what Base's import compares to decide whether a tour
//! has anything new. Trail computes them from its own tour, Base from the
//! tour it stored or from a package, and both see the same for the same tour.

use std::path::Path;

use core_storage::Storage;
use core_track::{Activity, SegmentReason, Track};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::tour_import::open_package;
use crate::{App, AppError};

/// One section of a tour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionMark {
    pub id: Uuid,
    pub activity: Activity,
    pub reason: SegmentReason,
    /// Number of points, not the points themselves.
    pub points: u64,
}

/// What of a tour matters for taking it over: its track (activity, sections,
/// their activities, reasons and numbers of points) and the ids of its media.
/// Name, texts and the order of the media do not.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TourMarks {
    pub tour_id: Uuid,
    pub activity: Option<Activity>,
    pub sections: Vec<SectionMark>,
    pub media: Vec<Uuid>,
}

impl TourMarks {
    /// Whether both have the same track, which is what the import compares
    /// (see `tour_import::differs`).
    pub fn same_track(&self, other: &TourMarks) -> bool {
        self.activity == other.activity && self.sections == other.sections
    }

    /// Whether the import would take over anything of `self` that `done`, what
    /// was already taken over, does not have: another track, or a medium whose
    /// id is not in `done`.
    pub fn has_news(&self, done: &TourMarks) -> bool {
        !self.same_track(done) || self.media.iter().any(|id| !done.media.contains(id))
    }

    /// The marks of a stored tour.
    pub(crate) fn stored(storage: &Storage, id: Uuid) -> Result<TourMarks, AppError> {
        let (activity, sections) = storage.track_marks(id)?;
        let media = storage.list_media(id)?.into_iter().map(|m| m.id);
        Ok(TourMarks {
            tour_id: id,
            activity,
            sections: sections
                .into_iter()
                .map(|(id, activity, reason, points)| SectionMark {
                    id,
                    activity,
                    reason,
                    points,
                })
                .collect(),
            media: media.collect(),
        })
    }

    /// The marks of a track as the import sees it: `section_ids` are the ids of
    /// its segments, in order.
    pub(crate) fn of_track(
        tour_id: Uuid,
        section_ids: &[Uuid],
        track: &Track,
        media: Vec<Uuid>,
    ) -> TourMarks {
        let sections = section_ids
            .iter()
            .zip(&track.segments)
            .enumerate()
            .map(|(i, (id, segment))| SectionMark {
                id: *id,
                activity: track.segment_activity(i),
                reason: segment.reason,
                points: segment.points.len() as u64,
            })
            .collect();
        TourMarks {
            tour_id,
            activity: track.activity,
            sections,
            media,
        }
    }
}

impl App {
    /// The marks of a tour in this app. Its activity is the one the import
    /// stores from a package, which Trail exports from the same value.
    pub fn tour_marks(&self, id: Uuid) -> Result<TourMarks, AppError> {
        TourMarks::stored(&self.shared.inner().storage, id)
    }
}

/// The marks of the tour in a package, without importing it.
// Used by the receiving side, which a later change adds.
#[cfg_attr(not(test), expect(dead_code))]
pub(crate) fn package_marks(zip: &Path) -> Result<TourMarks, AppError> {
    let package = open_package(zip)?;
    let manifest = &package.manifest;
    let section_ids: Vec<Uuid> = manifest.sections.iter().map(|s| s.id).collect();
    let media = manifest.media.iter().map(|m| m.id).collect();
    Ok(TourMarks::of_track(
        manifest.tour.id,
        &section_ids,
        &package.track,
        media,
    ))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::AppListener;

    struct Quiet;

    impl AppListener for Quiet {
        fn on_position(&self, _: &core_location::Fix) {}
        fn on_recording(&self, _: &crate::RecordingStatus) {}
        fn on_source_status(&self, _: &core_location::SourceStatus) {}
        fn on_error(&self, _: &str) {}
    }

    fn gpx() -> String {
        let seg = |lat: f64, activity: &str, reason: &str| {
            let points: String = (0..4)
                .map(|i| {
                    format!(
                        "<trkpt lat=\"{:.5}\" lon=\"11\"><time>2027-01-15T08:0{i}:00Z</time></trkpt>",
                        lat + f64::from(i) * 0.0001
                    )
                })
                .collect();
            format!(
                "<trkseg>{points}<extensions><zg:section activity=\"{activity}\" \
                 reason=\"{reason}\"/></extensions></trkseg>"
            )
        };
        format!(
            "<?xml version=\"1.0\"?><gpx version=\"1.1\" creator=\"t\" \
             xmlns=\"http://www.topografix.com/GPX/1/1\" xmlns:zg=\"urn:zerogrid:gpx:1\">\
             <trk><name>T</name><type>hike</type>{}{}</trk></gpx>",
            seg(47.0, "hike", "start"),
            seg(47.1, "bike", "activity_change"),
        )
    }

    #[test]
    fn package_marks_equal_the_marks_of_the_exported_tour() {
        let dir = std::env::temp_dir().join(format!(
            "core-app-package-marks-{}-{}",
            std::process::id(),
            Uuid::now_v7()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let app = App::open(&dir.join("app.sqlite"), Arc::new(Quiet)).unwrap();
        let id = app.import_gpx(&gpx(), None).unwrap()[0].id;
        let zip = dir.join("tour.zip");
        app.export_tour(id, &zip, 60).unwrap();
        assert_eq!(package_marks(&zip).unwrap(), app.tour_marks(id).unwrap());
        assert!(package_marks(&dir.join("missing.zip")).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
