//! The `data` of track, media and route items, for `format == 1`.

use core_track::{Activity, SegmentReason, TrackStats};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const TRACK_FORMAT: u32 = 1;
pub const MEDIA_FORMAT: u32 = 1;
pub const ROUTE_FORMAT: u32 = 1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionData {
    pub id: Uuid,
    pub activity: Option<Activity>,
    pub reason: SegmentReason,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackData {
    pub name: Option<String>,
    pub activity: Activity,
    pub ended_at_ms: Option<i64>,
    pub created_at_ms: i64,
    pub stats: Option<TrackStats>,
    pub sections: Vec<SectionData>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MediaData {
    /// `photo`, `voice` or `text`.
    pub kind: String,
    /// `camera`, `library`, `spoken` or `typed`.
    pub source: String,
    pub time_ms: Option<i64>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
    pub section_id: Option<Uuid>,
    pub text: Option<String>,
    pub transcribed: bool,
    pub original_name: Option<String>,
    pub created_at_ms: i64,
    /// Lower-case extension of its file without the dot; `None` without a file.
    pub ext: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteData {
    pub name: String,
    /// The profiles of the route joined by `+`, as stored.
    pub profile: String,
    pub distance_m: f64,
    pub ascent_m: Option<f64>,
    pub created_at_ms: i64,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> TrackData {
        TrackData {
            name: Some("Morning round".into()),
            activity: Activity::Hike,
            ended_at_ms: Some(2_000),
            created_at_ms: 1_000,
            stats: Some(TrackStats {
                distance_m: 0.1 + 0.2,
                points_total: 3,
                ..TrackStats::default()
            }),
            sections: vec![
                SectionData {
                    id: Uuid::from_u128(1),
                    activity: None,
                    reason: SegmentReason::Start,
                },
                SectionData {
                    id: Uuid::from_u128(2),
                    activity: Some(Activity::Bike),
                    reason: SegmentReason::ActivityChange,
                },
            ],
        }
    }

    fn media() -> MediaData {
        MediaData {
            kind: "photo".into(),
            source: "camera".into(),
            time_ms: Some(1_500),
            lat: Some(48.1),
            lon: Some(11.5),
            section_id: Some(Uuid::from_u128(2)),
            text: Some("View".into()),
            transcribed: false,
            original_name: Some("view.jpg".into()),
            created_at_ms: 1_600,
            ext: Some("jpg".into()),
        }
    }

    fn route() -> RouteData {
        RouteData {
            name: "Lake loop".into(),
            profile: "bike+hike".into(),
            distance_m: 0.1 + 0.2,
            ascent_m: None,
            created_at_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn route_data_round_trips() {
        let data = route();
        let text = serde_json::to_string(&data).unwrap();
        let back: RouteData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
        assert_eq!(back.distance_m.to_bits(), (0.1f64 + 0.2).to_bits());
    }

    #[test]
    fn track_data_round_trips() {
        let data = track();
        let value = serde_json::to_value(&data).unwrap();
        let text = serde_json::to_string(&value).unwrap();
        let back: TrackData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn media_data_round_trips() {
        let data = media();
        let value = serde_json::to_value(&data).unwrap();
        let back: MediaData = serde_json::from_value(value).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let mut value = serde_json::to_value(track()).unwrap();
        value["newer_field"] = serde_json::json!({"x": 1});
        value["sections"][0]["colour"] = "red".into();
        let back: TrackData = serde_json::from_value(value).unwrap();
        assert_eq!(back, track());

        let mut value = serde_json::to_value(media()).unwrap();
        value["rating"] = 5.into();
        let back: MediaData = serde_json::from_value(value).unwrap();
        assert_eq!(back, media());

        let mut value = serde_json::to_value(route()).unwrap();
        value["newer_field"] = true.into();
        let back: RouteData = serde_json::from_value(value).unwrap();
        assert_eq!(back, route());
    }
}
