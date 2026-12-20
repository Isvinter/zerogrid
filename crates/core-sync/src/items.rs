//! Envelope types of the synchronisation: items, their files and the exchange of changes.

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const KIND_TRACK: &str = "track";
pub const KIND_MEDIA: &str = "media";
pub const KIND_ROUTE: &str = "route";
pub const KIND_RECORDING: &str = "recording";
pub const KIND_FLIGHT: &str = "flight";
pub const KIND_GEAR: &str = "gear";
pub const KIND_PACK_MODULE: &str = "pack_module";
/// The packing list of a route; its parent is the route.
pub const KIND_PACK_LIST: &str = "pack_list";
/// A message between two users; its parent is none.
pub const KIND_MESSAGE: &str = "message";
/// One part of a message with an attachment: a photo of a tour sent along.
pub const KIND_MESSAGE_PART: &str = "message_part";
/// What one user has read in one chat.
pub const KIND_CHAT_STATE: &str = "chat_state";
/// The encrypted body data of an account; its parent is none.
pub const KIND_PROFILE: &str = "profile";
pub const ROLE_POINTS: &str = "points";
pub const ROLE_FILE: &str = "file";
pub const ROLE_PLAN: &str = "plan";
pub const ROLE_IGC: &str = "igc";

/// A file that belongs to an item.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileRef {
    pub role: String,
    /// 64 lower-case hex characters.
    pub sha256: String,
    pub size: u64,
    /// Set by the server: it holds the complete file. Ignored when sent.
    #[serde(default)]
    pub present: bool,
}

/// `kind` and `role` are text so that older apps and the server pass on kinds they do not know.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub kind: String,
    pub id: Uuid,
    #[serde(default)]
    pub parent: Option<Uuid>,
    pub updated_at_ms: i64,
    pub deleted: bool,
    pub format: u32,
    pub data: serde_json::Value,
    #[serde(default)]
    pub files: Vec<FileRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ServerItem {
    #[serde(flatten)]
    pub item: Item,
    pub seq: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Changes {
    pub items: Vec<ServerItem>,
    /// Pass as `since` of the next request.
    pub next: i64,
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushItems {
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PushOutcome {
    Accepted { seq: i64, files: Vec<FileRef> },
    Stale { current: ServerItem },
    Rejected { reason: String },
}

/// Same order as the request.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PushResult {
    pub results: Vec<PushOutcome>,
}

pub mod reason {
    pub const CLOCK_AHEAD: &str = "clock_ahead";
    pub const INVALID: &str = "invalid";
    pub const UNKNOWN_PARENT: &str = "unknown_parent";
    pub const NO_RECIPIENT: &str = "no_recipient";
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BeginFile {
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileState {
    pub received: u64,
    pub complete: bool,
}

fn file_key(file: &FileRef) -> (&str, &str, u64) {
    (&file.role, &file.sha256, file.size)
}

/// Same content: everything but `seq` and `FileRef::present`; `files` compared as a set.
pub fn same_content(a: &Item, b: &Item) -> bool {
    let mut files_a: Vec<_> = a.files.iter().map(file_key).collect();
    let mut files_b: Vec<_> = b.files.iter().map(file_key).collect();
    files_a.sort_unstable();
    files_a.dedup();
    files_b.sort_unstable();
    files_b.dedup();
    a.kind == b.kind
        && a.id == b.id
        && a.parent == b.parent
        && a.updated_at_ms == b.updated_at_ms
        && a.deleted == b.deleted
        && a.format == b.format
        && a.data == b.data
        && files_a == files_b
}

/// Lower-case hex of 32 bytes.
pub fn sha_hex(sha: &[u8; 32]) -> String {
    const DIGITS: &[u8; 16] = b"0123456789abcdef";
    let mut text = String::with_capacity(64);
    for byte in sha {
        text.push(char::from(DIGITS[usize::from(byte >> 4)]));
        text.push(char::from(DIGITS[usize::from(byte & 15)]));
    }
    text
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        _ => None,
    }
}

/// `None` unless the text is exactly 64 lower-case hex characters.
pub fn sha_from_hex(text: &str) -> Option<[u8; 32]> {
    let bytes = text.as_bytes();
    if bytes.len() != 64 {
        return None;
    }
    let mut sha = [0u8; 32];
    let (pairs, _) = bytes.as_chunks::<2>();
    for (slot, pair) in sha.iter_mut().zip(pairs) {
        *slot = hex_value(pair[0])? << 4 | hex_value(pair[1])?;
    }
    Some(sha)
}

#[cfg(test)]
mod tests {
    use super::*;
    use core_track::TrackStats;

    fn item() -> Item {
        Item {
            kind: KIND_TRACK.into(),
            id: Uuid::from_u128(1),
            parent: None,
            updated_at_ms: 1000,
            deleted: false,
            format: 1,
            data: serde_json::json!({"name": "Round"}),
            files: vec![
                FileRef {
                    role: ROLE_POINTS.into(),
                    sha256: "a".repeat(64),
                    size: 10,
                    present: false,
                },
                FileRef {
                    role: ROLE_FILE.into(),
                    sha256: "b".repeat(64),
                    size: 20,
                    present: false,
                },
            ],
        }
    }

    #[test]
    fn outcomes_read_by_status() {
        let accepted: PushOutcome =
            serde_json::from_str(r#"{"status":"accepted","seq":7,"files":[]}"#).unwrap();
        assert_eq!(
            accepted,
            PushOutcome::Accepted {
                seq: 7,
                files: vec![]
            }
        );

        let mut value = serde_json::to_value(item()).unwrap();
        value["seq"] = 9.into();
        let text = serde_json::json!({"status": "stale", "current": value}).to_string();
        let stale: PushOutcome = serde_json::from_str(&text).unwrap();
        assert_eq!(
            stale,
            PushOutcome::Stale {
                current: ServerItem {
                    item: item(),
                    seq: 9
                }
            }
        );

        let rejected: PushOutcome =
            serde_json::from_str(r#"{"status":"rejected","reason":"clock_ahead"}"#).unwrap();
        assert_eq!(
            rejected,
            PushOutcome::Rejected {
                reason: reason::CLOCK_AHEAD.into()
            }
        );
    }

    #[test]
    fn server_item_is_flat() {
        let value = serde_json::to_value(ServerItem {
            item: item(),
            seq: 3,
        })
        .unwrap();
        assert_eq!(value["seq"], 3);
        assert_eq!(value["kind"], "track");
        assert!(value.get("item").is_none());
    }

    #[test]
    fn same_content_ignores_seq_present_and_file_order() {
        let a = item();
        let mut b = item();
        b.files.reverse();
        for file in &mut b.files {
            file.present = true;
        }
        assert!(same_content(&a, &b));
    }

    #[test]
    fn same_content_tells_changes_apart() {
        let a = item();
        let mut b = item();
        b.deleted = true;
        assert!(!same_content(&a, &b));
        let mut b = item();
        b.parent = Some(Uuid::from_u128(2));
        assert!(!same_content(&a, &b));
        let mut b = item();
        b.updated_at_ms += 1;
        assert!(!same_content(&a, &b));
        let mut b = item();
        b.data = serde_json::json!({"name": "Other"});
        assert!(!same_content(&a, &b));
        let mut b = item();
        b.files[0].sha256 = "c".repeat(64);
        assert!(!same_content(&a, &b));
    }

    #[test]
    fn floats_survive() {
        let stats = TrackStats {
            distance_m: 0.1 + 0.2,
            ..TrackStats::default()
        };
        let value = serde_json::to_value(&stats).unwrap();
        let back: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&value).unwrap()).unwrap();
        assert_eq!(back, value);
        assert_eq!(back["distance_m"].as_f64(), Some(0.1 + 0.2));
    }

    #[test]
    fn sha_hex_round_trips() {
        let mut sha = [0u8; 32];
        for (i, byte) in sha.iter_mut().enumerate() {
            *byte = (i * 8 + 3) as u8;
        }
        let text = sha_hex(&sha);
        assert_eq!(text.len(), 64);
        assert_eq!(sha_from_hex(&text), Some(sha));
        assert_eq!(sha_from_hex(&text.to_uppercase()), None);
        assert_eq!(sha_from_hex(&text[..63]), None);
        assert_eq!(sha_from_hex(&format!("{}g", &text[..63])), None);
    }
}
