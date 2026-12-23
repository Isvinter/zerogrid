//! The `data` of track, media, route, recording, flight, gear, packing module
//! and packing list items, for `format == 1`.

use core_track::{Activity, RulesVersion, SegmentReason, TourSections, TrackStats};
use serde::{Deserialize, Deserializer, Serialize};
use uuid::Uuid;

use crate::items::{ROLE_FILE, ROLE_PLAN, ROLE_POINTS};

pub const TRACK_FORMAT: u32 = 1;
pub const MEDIA_FORMAT: u32 = 1;
pub const ROUTE_FORMAT: u32 = 1;
pub const RECORDING_FORMAT: u32 = 1;
pub const LOGBOOK_FORMAT: u32 = 1;
pub const GEAR_FORMAT: u32 = 1;
pub const PACK_MODULE_FORMAT: u32 = 1;
pub const PACK_LIST_FORMAT: u32 = 1;
/// A message without an attachment, which older apps read.
pub const MESSAGE_TEXT_FORMAT: u32 = 1;
/// A message that may carry an attachment.
pub const MESSAGE_FORMAT: u32 = 2;
pub const MESSAGE_PART_FORMAT: u32 = 1;
pub const CHAT_STATE_FORMAT: u32 = 1;
pub const PROFILE_FORMAT: u32 = 1;
/// Longest message text, in Unicode scalars after `trim`.
pub const MESSAGE_TEXT_MAX: usize = 4000;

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
    /// The values of the sections; `None` from older apps and when they
    /// cannot be read, which leaves the rest of the tour readable.
    #[serde(default, deserialize_with = "lenient")]
    pub values: Option<TrackValues>,
    /// Where a tour taken from a message came from; `None` for own tours.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken: Option<TakenData>,
    /// Extra load carried on the tour in grams; `None` for none and from
    /// older apps. Only between the devices of the account: never in a
    /// message, a package or a GPX file.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extra_load_g: Option<u32>,
}

/// The origin of a tour taken from a message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TakenData {
    /// Name of the sender, as text.
    pub from: String,
    /// Whether the tour counts in statistics and records.
    pub counts: bool,
}

/// The values of the sections of a tour as they travel.
#[derive(Debug, Clone, PartialEq)]
pub enum TrackValues {
    /// Made under the rules of this build or older ones.
    Known(TourSections),
    /// Made under newer rules ([`RulesVersion::is_newer`]): kept as they came
    /// and passed on unchanged, also what this build cannot read of them.
    Newer(serde_json::Value),
}

impl TrackValues {
    /// The values in stored JSON; `None` if they cannot be read.
    pub fn from_json(json: &str) -> Option<TrackValues> {
        serde_json::from_str(json).ok()
    }

    /// The values as JSON to store, those of newer rules as they came.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string(self)
    }
}

impl Serialize for TrackValues {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            TrackValues::Known(sections) => sections.serialize(serializer),
            TrackValues::Newer(value) => value.serialize(serializer),
        }
    }
}

impl<'de> Deserialize<'de> for TrackValues {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = serde_json::Value::deserialize(deserializer)?;
        // The version first: values of newer rules may have another shape.
        let newer = RulesVersion::deserialize(&value).is_ok_and(RulesVersion::is_newer);
        if newer {
            return Ok(TrackValues::Newer(value));
        }
        TourSections::deserialize(value)
            .map(TrackValues::Known)
            .map_err(serde::de::Error::custom)
    }
}

/// `None` for a value this version cannot read, instead of an error.
fn lenient<'de, D, T>(deserializer: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(deserializer)?;
    Ok(serde_json::from_value(value).ok())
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
    /// Name of the sender of a route taken from a message.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub taken_from: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingData {
    pub file_name: String,
    #[serde(default)]
    pub device: Option<String>,
    /// First and last point of the file.
    pub first_ms: i64,
    pub last_ms: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HandData {
    pub date: String,
    #[serde(default)]
    pub start_ms: Option<i64>,
    #[serde(default)]
    pub duration_s: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordingRef {
    pub id: Uuid,
    /// Takeoff and landing as the pilot set them; `None`: the detected ones.
    #[serde(default)]
    pub start_ms: Option<i64>,
    #[serde(default)]
    pub end_ms: Option<i64>,
}

/// The entry of a flight in the log; kind `flight`, id of its track.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogbookData {
    pub created_at_ms: i64,
    pub name: String,
    pub by_hand: bool,
    pub confirmed: bool,
    #[serde(default)]
    pub hand: Option<HandData>,
    #[serde(default)]
    pub pilot: Option<String>,
    #[serde(default)]
    pub glider: Option<String>,
    /// As stored in the column `launch`.
    #[serde(default)]
    pub launch: Option<String>,
    #[serde(default)]
    pub launch_text: Option<String>,
    #[serde(default)]
    pub takeoff_site: Option<String>,
    #[serde(default)]
    pub landing_site: Option<String>,
    /// The recording that gives the flight its track; one of `recordings`.
    #[serde(default)]
    pub active: Option<Uuid>,
    /// Sorted by id.
    #[serde(default)]
    pub recordings: Vec<RecordingRef>,
    /// Recordings the pilot said are not of this flight; sorted.
    #[serde(default)]
    pub apart: Vec<Uuid>,
}

/// A piece of gear; kind `gear`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GearData {
    pub name: String,
    /// The category as stored, e.g. `clothing`.
    pub category: String,
    pub weight_g: Option<u32>,
    pub worn: bool,
    pub created_at_ms: i64,
}

/// A packing module; kind `pack_module`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackModuleData {
    pub name: String,
    pub created_at_ms: i64,
    /// What the module stores besides its name, with its own `format`, as
    /// stored (see `core_pack::ModuleData`).
    pub module: serde_json::Value,
}

/// The packing list of a route; kind `pack_list`, parent the route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PackListData {
    pub created_at_ms: i64,
    /// What the user set on the list, with its own `format`, as stored (see
    /// `core_pack::ListData`).
    pub list: serde_json::Value,
}

/// A message; kind `message`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MessageData {
    pub chat: Uuid,
    pub from: Uuid,
    /// The other user, set when the message is stored on the server.
    #[serde(default)]
    pub peer: Option<Uuid>,
    pub sent_at_ms: i64,
    /// Set by the server on delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_at_ms: Option<i64>,
    pub text: String,
    /// The attachment as stored, so that types of newer apps stay readable;
    /// see [`MessageData::known_attachment`].
    #[serde(default)]
    pub attachment: Option<serde_json::Value>,
}

impl MessageData {
    /// The attachment, if this build knows its type and it can be read.
    pub fn known_attachment(&self) -> Option<Attachment> {
        serde_json::from_value(self.attachment.clone()?).ok()
    }
}

/// What a message carries along.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Attachment {
    /// A picture; its size is the one after rotation, `ext` lower case
    /// without the dot.
    Image {
        width: u32,
        height: u32,
        ext: String,
    },
    Point {
        lat: f64,
        lon: f64,
        name: String,
        address: Option<String>,
    },
    Route {
        name: String,
        profile: String,
        distance_m: f64,
        ascent_m: Option<f64>,
    },
    Tour {
        name: Option<String>,
        activity: Activity,
        started_at_ms: Option<i64>,
        ended_at_ms: Option<i64>,
        stats: Option<TrackStats>,
        sections: Vec<SectionData>,
        #[serde(default, deserialize_with = "lenient")]
        values: Option<TrackValues>,
        /// Number of `message_part` items (photos) that belong to it.
        parts: u32,
    },
    /// A live position: it starts or ends the sharing named by `share`. The
    /// position itself never travels in a message. `until_ms` is the time
    /// the sharing was meant to end, as the sender's clock said.
    Live {
        share: Uuid,
        begins: bool,
        until_ms: Option<i64>,
    },
    /// The line a voice call leaves in the conversation; only the server
    /// writes it. `duration_s` is how long the two talked.
    Call {
        call: Uuid,
        outcome: CallOutcome,
        duration_s: Option<u32>,
    },
}

/// How a voice call ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallOutcome {
    Answered,
    NoAnswer,
    Declined,
    Busy,
    Cancelled,
    Failed,
}

impl CallOutcome {
    /// Whether the one called missed it.
    pub fn missed(self) -> bool {
        matches!(
            self,
            CallOutcome::NoAnswer | CallOutcome::Cancelled | CallOutcome::Busy
        )
    }
}

/// Characters of the name of a place, route or tour in a message at most.
pub const ATTACHMENT_NAME_MAX: usize = 200;
/// Characters of the address of a place in a message at most.
pub const ATTACHMENT_ADDRESS_MAX: usize = 300;
const EXT_MAX: usize = 8;

impl Attachment {
    /// The `type` as it travels.
    pub fn kind(&self) -> &'static str {
        match self {
            Attachment::Image { .. } => "image",
            Attachment::Point { .. } => "point",
            Attachment::Route { .. } => "route",
            Attachment::Tour { .. } => "tour",
            Attachment::Live { .. } => "live",
            Attachment::Call { .. } => "call",
        }
    }

    /// The role of the file of the message, `None` if it has none.
    pub fn role(&self) -> Option<&'static str> {
        match self {
            Attachment::Image { .. } => Some(ROLE_FILE),
            Attachment::Route { .. } => Some(ROLE_PLAN),
            Attachment::Tour { .. } => Some(ROLE_POINTS),
            Attachment::Point { .. } | Attachment::Live { .. } | Attachment::Call { .. } => None,
        }
    }

    /// Whether the values are in range; the server refuses what is not.
    pub fn valid(&self) -> bool {
        match self {
            Attachment::Image { width, height, ext } => {
                *width > 0
                    && *height > 0
                    && (1..=EXT_MAX).contains(&ext.len())
                    && ext
                        .bytes()
                        .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
            }
            Attachment::Point {
                lat,
                lon,
                name,
                address,
            } => {
                lat.is_finite()
                    && lon.is_finite()
                    && lat.abs() <= 90.0
                    && lon.abs() <= 180.0
                    && name.chars().count() <= ATTACHMENT_NAME_MAX
                    && address
                        .as_ref()
                        .is_none_or(|a| a.chars().count() <= ATTACHMENT_ADDRESS_MAX)
            }
            Attachment::Route {
                name,
                distance_m,
                ascent_m,
                ..
            } => {
                distance_m.is_finite()
                    && ascent_m.is_none_or(f64::is_finite)
                    && name.chars().count() <= ATTACHMENT_NAME_MAX
            }
            Attachment::Tour { name, activity, .. } => {
                *activity != Activity::Flight
                    && name
                        .as_ref()
                        .is_none_or(|n| n.chars().count() <= ATTACHMENT_NAME_MAX)
            }
            Attachment::Live { .. } | Attachment::Call { .. } => true,
        }
    }
}

/// How far a user has read one chat; kind `chat_state`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChatStateData {
    pub chat: Uuid,
    pub read_until_ms: i64,
}

/// The body data of an account, sealed on the device; kind `profile`. The
/// server holds only this; `key` says which key sealed it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileData {
    pub v: u32,
    /// Key mark (16 hex characters), not the key.
    pub key: String,
    /// Base64 (standard, padded) of the 24-byte nonce.
    pub nonce: String,
    /// Base64 (standard, padded) of the ciphertext with its tag.
    pub ct: String,
}

#[cfg(test)]
mod tests {
    use core_track::SectionValues;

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
            values: Some(TrackValues::Known(TourSections {
                v: 1,
                sections: vec![SectionValues {
                    activity: Activity::Hike,
                    rest: false,
                    start_ms: Some(1_000),
                    distance_m: 0.1 + 0.2,
                    ascent_m: 12.5,
                    descent_m: 3.0,
                    dem_ascent_m: Some(11.0),
                    dem_descent_m: None,
                    total_time_s: 60.0,
                    moving_time_s: 50.0,
                    max_speed_mps: 1.5,
                    max_ele_m: Some(512.0),
                    energy: None,
                    dem_energy: None,
                }],
            })),
            taken: None,
            extra_load_g: None,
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
            taken_from: None,
        }
    }

    fn recording() -> RecordingData {
        RecordingData {
            file_name: "2026-11-29-flight.igc".into(),
            device: Some("vario-1".into()),
            first_ms: 1_700_000_000_000,
            last_ms: 1_700_000_003_600,
        }
    }

    fn logbook_by_hand() -> LogbookData {
        LogbookData {
            created_at_ms: 1_700_000_100_000,
            name: "Evening glide".into(),
            by_hand: true,
            confirmed: true,
            hand: Some(HandData {
                date: "2026-11-29".into(),
                start_ms: Some(1_700_000_000_000),
                duration_s: Some(1_800),
            }),
            pilot: Some("alex".into()),
            glider: None,
            launch: None,
            launch_text: None,
            takeoff_site: None,
            landing_site: None,
            active: None,
            recordings: vec![],
            apart: vec![],
        }
    }

    fn logbook_recorded() -> LogbookData {
        LogbookData {
            created_at_ms: 1_700_000_200_000,
            name: "Hill flight".into(),
            by_hand: false,
            confirmed: false,
            hand: None,
            pilot: Some("kim".into()),
            glider: Some("Glider".into()),
            launch: Some("winch".into()),
            launch_text: Some("Hill".into()),
            takeoff_site: Some("North slope".into()),
            landing_site: Some("Meadow".into()),
            active: Some(Uuid::from_u128(1)),
            recordings: vec![
                RecordingRef {
                    id: Uuid::from_u128(1),
                    start_ms: Some(1_700_000_010_000),
                    end_ms: Some(1_700_000_090_000),
                },
                RecordingRef {
                    id: Uuid::from_u128(2),
                    start_ms: None,
                    end_ms: None,
                },
            ],
            apart: vec![Uuid::from_u128(3)],
        }
    }

    #[test]
    fn recording_data_round_trips() {
        let data = recording();
        let text = serde_json::to_string(&data).unwrap();
        let back: RecordingData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn logbook_data_round_trips() {
        for data in [logbook_by_hand(), logbook_recorded()] {
            let text = serde_json::to_string(&data).unwrap();
            let back: LogbookData = serde_json::from_str(&text).unwrap();
            assert_eq!(back, data);
        }
    }

    #[test]
    fn logbook_defaults() {
        let back: LogbookData = serde_json::from_str(
            r#"{"created_at_ms":1,"name":"","by_hand":true,"confirmed":true}"#,
        )
        .unwrap();
        assert_eq!(back.created_at_ms, 1);
        assert!(back.by_hand && back.confirmed);
        assert_eq!(back.hand, None);
        assert_eq!(back.pilot, None);
        assert_eq!(back.glider, None);
        assert_eq!(back.launch, None);
        assert_eq!(back.launch_text, None);
        assert_eq!(back.takeoff_site, None);
        assert_eq!(back.landing_site, None);
        assert_eq!(back.active, None);
        assert!(back.recordings.is_empty());
        assert!(back.apart.is_empty());
    }

    #[test]
    fn gear_data_round_trips() {
        let data = GearData {
            name: "Regenjacke".into(),
            category: "clothing".into(),
            weight_g: Some(310),
            worn: true,
            created_at_ms: 1_700_000_000_000,
        };
        let text = serde_json::to_string(&data).unwrap();
        let back: GearData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
        let none = GearData {
            weight_g: None,
            ..data
        };
        let value = serde_json::to_value(&none).unwrap();
        assert_eq!(value["weight_g"], serde_json::Value::Null);
        assert_eq!(serde_json::from_value::<GearData>(value).unwrap(), none);
    }

    #[test]
    fn profile_data_round_trips() {
        let data = ProfileData {
            v: PROFILE_FORMAT,
            key: "0123456789abcdef".into(),
            nonce: "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA".into(),
            ct: "c2VhbGVk".into(),
        };
        let text = serde_json::to_string(&data).unwrap();
        let back: ProfileData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
    }

    #[test]
    fn pack_module_data_round_trips() {
        let module = serde_json::json!({
            "format": 1,
            "conditions": { "sports": ["hike"], "duration": "any" },
            "items": [{ "gear": Uuid::from_u128(7), "count": 2 }],
        });
        let data = PackModuleData {
            name: "Regen".into(),
            created_at_ms: 1_700_000_000_000,
            module: module.clone(),
        };
        let text = serde_json::to_string(&data).unwrap();
        let back: PackModuleData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
        assert_eq!(back.module, module);
    }

    #[test]
    fn pack_list_data_round_trips() {
        let list = serde_json::json!({
            "format": 1,
            "checked": [Uuid::from_u128(7)],
            "removed": [],
        });
        let data = PackListData {
            created_at_ms: 1_700_000_000_000,
            list: list.clone(),
        };
        let text = serde_json::to_string(&data).unwrap();
        let back: PackListData = serde_json::from_str(&text).unwrap();
        assert_eq!(back, data);
        assert_eq!(back.list, list);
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
    fn track_data_without_values_reads() {
        let mut value = serde_json::to_value(track()).unwrap();
        value.as_object_mut().unwrap().remove("values");
        let back: TrackData = serde_json::from_value(value).unwrap();
        assert_eq!(back.values, None);
        assert_eq!(back.sections, track().sections);
    }

    #[test]
    fn unreadable_values_read_as_none() {
        for values in [
            serde_json::json!({"v": "two", "sections": 3}),
            serde_json::json!([1, 2]),
            serde_json::Value::Null,
        ] {
            let mut value = serde_json::to_value(track()).unwrap();
            value["values"] = values;
            let back: TrackData = serde_json::from_value(value).unwrap();
            assert_eq!(back.values, None);
            assert_eq!(back.name, track().name);
        }
    }

    #[test]
    fn values_of_newer_rules_are_kept_as_they_came() {
        let newer = core_track::SECTION_RULES_VERSION + 1;
        for values in [
            serde_json::json!({"v": newer, "sections": {"other": "shape"}, "more": 1}),
            serde_json::json!({"v": newer}),
        ] {
            let mut value = serde_json::to_value(track()).unwrap();
            value["values"] = values.clone();
            let back: TrackData = serde_json::from_value(value).unwrap();
            assert_eq!(back.values, Some(TrackValues::Newer(values.clone())));
            let sent = serde_json::to_value(&back).unwrap();
            assert_eq!(sent["values"], values);
            let json = back.values.unwrap().to_json().unwrap();
            assert_eq!(
                TrackValues::from_json(&json),
                Some(TrackValues::Newer(values))
            );
        }
        // Older rules are read as known values, to be computed anew.
        let mut value = serde_json::to_value(track()).unwrap();
        value["values"]["v"] = 0.into();
        let back: TrackData = serde_json::from_value(value).unwrap();
        assert!(matches!(back.values, Some(TrackValues::Known(s)) if s.v == 0));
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

        let mut value = serde_json::to_value(recording()).unwrap();
        value["newer_field"] = true.into();
        let back: RecordingData = serde_json::from_value(value).unwrap();
        assert_eq!(back, recording());

        let mut value = serde_json::to_value(logbook_recorded()).unwrap();
        value["newer_field"] = true.into();
        value["hand"] =
            serde_json::json!({"date": "2026-11-29", "start_ms": null, "duration_s": null, "x": 1});
        value["recordings"][0]["colour"] = "red".into();
        let back: LogbookData = serde_json::from_value(value).unwrap();
        let mut expected = logbook_recorded();
        expected.hand = Some(HandData {
            date: "2026-11-29".into(),
            start_ms: None,
            duration_s: None,
        });
        assert_eq!(back, expected);
    }

    #[test]
    fn message_data_round_trips_without_server_time() {
        let data = MessageData {
            chat: Uuid::from_u128(1),
            from: Uuid::from_u128(2),
            peer: Some(Uuid::from_u128(3)),
            sent_at_ms: 1_700_000_000_000,
            server_at_ms: None,
            text: "Hallo".into(),
            attachment: None,
        };
        let value = serde_json::to_value(&data).unwrap();
        assert!(value.get("server_at_ms").is_none());
        assert_eq!(serde_json::from_value::<MessageData>(value).unwrap(), data);
        let mut value = serde_json::to_value(&data).unwrap();
        value["later_field"] = serde_json::json!(7);
        value["server_at_ms"] = serde_json::json!(5);
        let back: MessageData = serde_json::from_value(value).unwrap();
        assert_eq!(back.server_at_ms, Some(5));
    }

    fn attachments() -> Vec<Attachment> {
        vec![
            Attachment::Image {
                width: 1536,
                height: 2048,
                ext: "jpg".into(),
            },
            Attachment::Point {
                lat: 51.05,
                lon: 13.74,
                name: "Hut".into(),
                address: Some("Bergweg 1".into()),
            },
            Attachment::Route {
                name: "Lake loop".into(),
                profile: "bike".into(),
                distance_m: 1234.5,
                ascent_m: None,
            },
            Attachment::Tour {
                name: None,
                activity: Activity::Hike,
                started_at_ms: Some(1_000),
                ended_at_ms: None,
                stats: track().stats,
                sections: track().sections,
                values: track().values,
                parts: 3,
            },
            Attachment::Live {
                share: Uuid::from_u128(7),
                begins: true,
                until_ms: Some(9),
            },
            Attachment::Call {
                call: Uuid::from_u128(8),
                outcome: CallOutcome::NoAnswer,
                duration_s: None,
            },
        ]
    }

    #[test]
    fn attachments_round_trip() {
        for attachment in attachments() {
            let value = serde_json::to_value(&attachment).unwrap();
            assert_eq!(value["type"], attachment.kind());
            assert_eq!(
                serde_json::from_value::<Attachment>(value).unwrap(),
                attachment
            );
        }
        let point = serde_json::to_string(&attachments()[1]).unwrap();
        assert_eq!(
            point,
            r#"{"type":"point","lat":51.05,"lon":13.74,"name":"Hut","address":"Bergweg 1"}"#
        );
    }

    #[test]
    fn attachment_roles() {
        let roles: Vec<_> = attachments().iter().map(Attachment::role).collect();
        assert_eq!(
            roles,
            [Some("file"), None, Some("plan"), Some("points"), None, None]
        );
    }

    #[test]
    fn call_outcomes() {
        use CallOutcome::*;
        let cases = [
            (Answered, "answered", false),
            (NoAnswer, "no_answer", true),
            (Declined, "declined", false),
            (Busy, "busy", true),
            (Cancelled, "cancelled", true),
            (Failed, "failed", false),
        ];
        for (outcome, word, missed) in cases {
            assert_eq!(serde_json::to_value(outcome).unwrap(), word);
            assert_eq!(outcome.missed(), missed, "{word}");
        }
    }

    #[test]
    fn an_unknown_attachment_stays_readable() {
        let json = serde_json::json!({
            "chat": Uuid::from_u128(1), "from": Uuid::from_u128(2), "sent_at_ms": 5,
            "text": "", "attachment": {"type": "weather", "until_ms": 9},
        });
        let data: MessageData = serde_json::from_value(json.clone()).unwrap();
        assert_eq!(data.known_attachment(), None);
        assert_eq!(
            serde_json::to_value(&data).unwrap()["attachment"],
            json["attachment"]
        );
        let known = MessageData {
            attachment: Some(serde_json::to_value(&attachments()[0]).unwrap()),
            ..data
        };
        assert_eq!(known.known_attachment(), Some(attachments()[0].clone()));
    }

    #[test]
    fn what_is_not_valid() {
        assert!(attachments().iter().all(Attachment::valid));
        let point = |lat: f64, lon: f64, name: String, address: Option<String>| Attachment::Point {
            lat,
            lon,
            name,
            address,
        };
        assert!(!point(91.0, 0.0, "a".into(), None).valid());
        assert!(!point(0.0, -180.5, "a".into(), None).valid());
        assert!(!point(f64::NAN, 0.0, "a".into(), None).valid());
        assert!(!point(0.0, f64::INFINITY, "a".into(), None).valid());
        assert!(point(0.0, 0.0, "ä".repeat(200), None).valid());
        assert!(!point(0.0, 0.0, "ä".repeat(201), None).valid());
        assert!(!point(0.0, 0.0, "a".into(), Some("x".repeat(301))).valid());
        let image = |width: u32, height: u32, ext: &str| Attachment::Image {
            width,
            height,
            ext: ext.into(),
        };
        assert!(!image(0, 5, "jpg").valid());
        assert!(!image(5, 0, "jpg").valid());
        assert!(!image(5, 5, "../x").valid());
        assert!(!image(5, 5, "").valid());
        assert!(!image(5, 5, "JPG").valid());
        assert!(!image(5, 5, "abcdefghi").valid());
        let route = |distance_m: f64, name: String| Attachment::Route {
            name,
            profile: "bike".into(),
            distance_m,
            ascent_m: None,
        };
        assert!(!route(f64::NAN, "a".into()).valid());
        assert!(!route(1.0, "a".repeat(201)).valid());
        let mut tour = attachments().remove(3);
        if let Attachment::Tour { activity, .. } = &mut tour {
            *activity = Activity::Flight;
        }
        assert!(!tour.valid());
    }

    #[test]
    fn old_tracks_and_routes_read_without_origin() {
        let mut value = serde_json::to_value(track()).unwrap();
        assert!(value.get("taken").is_none());
        value.as_object_mut().unwrap().remove("taken");
        assert_eq!(
            serde_json::from_value::<TrackData>(value).unwrap().taken,
            None
        );
        let mut value = serde_json::to_value(route()).unwrap();
        assert!(value.get("taken_from").is_none());
        value.as_object_mut().unwrap().remove("taken_from");
        assert_eq!(
            serde_json::from_value::<RouteData>(value)
                .unwrap()
                .taken_from,
            None
        );
        let taken = TrackData {
            taken: Some(TakenData {
                from: "Kim".into(),
                counts: false,
            }),
            ..track()
        };
        let back: TrackData =
            serde_json::from_value(serde_json::to_value(&taken).unwrap()).unwrap();
        assert_eq!(back, taken);
    }

    #[test]
    fn track_data_without_the_field_reads() {
        // As an app from before the extra load sends it.
        let mut value = serde_json::to_value(track()).unwrap();
        assert!(value.get("extra_load_g").is_none());
        value.as_object_mut().unwrap().remove("extra_load_g");
        assert_eq!(
            serde_json::from_value::<TrackData>(value)
                .unwrap()
                .extra_load_g,
            None
        );
        let loaded = TrackData {
            extra_load_g: Some(7_500),
            ..track()
        };
        let value = serde_json::to_value(&loaded).unwrap();
        assert_eq!(value["extra_load_g"], 7_500);
        assert_eq!(serde_json::from_value::<TrackData>(value).unwrap(), loaded);
    }
}
