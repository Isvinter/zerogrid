//! Chat identifiers and text rules of messages between users.

use uuid::Uuid;

use crate::content::MESSAGE_TEXT_MAX;
use crate::items::{Item, same_content};

/// Namespace of all chat and chat-state identifiers; never changes.
pub const CHAT_NAMESPACE: Uuid = Uuid::from_u128(0xde07b091_9dac_4055_b781_a20c47ef598a);

/// The chat of two users: the same from both sides.
pub fn chat_id(a: Uuid, b: Uuid) -> Uuid {
    let (low, high) = if a.as_bytes() <= b.as_bytes() {
        (a, b)
    } else {
        (b, a)
    };
    let mut bytes = [0u8; 32];
    bytes[..16].copy_from_slice(low.as_bytes());
    bytes[16..].copy_from_slice(high.as_bytes());
    Uuid::new_v5(&CHAT_NAMESPACE, &bytes)
}

/// The read state of `user` in `chat`.
pub fn chat_state_id(user: Uuid, chat: Uuid) -> Uuid {
    let mut bytes = [0u8; 5 + 32];
    bytes[..5].copy_from_slice(b"state");
    bytes[5..21].copy_from_slice(user.as_bytes());
    bytes[21..].copy_from_slice(chat.as_bytes());
    Uuid::new_v5(&CHAT_NAMESPACE, &bytes)
}

/// The id of the line the call `call` leaves in its conversation.
pub fn call_line_id(call: Uuid) -> Uuid {
    let mut bytes = [0u8; 4 + 16];
    bytes[..4].copy_from_slice(b"call");
    bytes[4..].copy_from_slice(call.as_bytes());
    Uuid::new_v5(&CHAT_NAMESPACE, &bytes)
}

/// A message text is valid with 1 to `MESSAGE_TEXT_MAX` scalars after `trim`.
pub fn text_ok(text: &str) -> bool {
    (1..=MESSAGE_TEXT_MAX).contains(&text.trim().chars().count())
}

/// Like [`text_ok`], but with an attachment the text may also be empty.
pub fn message_text_ok(text: &str, has_attachment: bool) -> bool {
    let count = text.trim().chars().count();
    count <= MESSAGE_TEXT_MAX && (has_attachment || count >= 1)
}

/// The id of what `user` takes from `message`: the item made from `source`
/// (a file or part of the message). `attempt` counts up when an earlier id is
/// taken by something the user deleted.
pub fn taken_id(user: Uuid, message: Uuid, source: Uuid, attempt: u32) -> Uuid {
    let mut bytes = [0u8; 5 + 48 + 4];
    bytes[..5].copy_from_slice(b"taken");
    bytes[5..21].copy_from_slice(user.as_bytes());
    bytes[21..37].copy_from_slice(message.as_bytes());
    bytes[37..53].copy_from_slice(source.as_bytes());
    bytes[53..].copy_from_slice(&attempt.to_be_bytes());
    Uuid::new_v5(&CHAT_NAMESPACE, &bytes)
}

/// Like `same_content`, but the server time counts on neither side.
pub fn same_message(a: &Item, b: &Item) -> bool {
    fn without_server_time(item: &Item) -> Item {
        let mut item = item.clone();
        if let Some(map) = item.data.as_object_mut() {
            map.remove("server_at_ms");
        }
        item
    }
    same_content(&without_server_time(a), &without_server_time(b))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::items::{Item, KIND_MESSAGE};
    use uuid::Uuid;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    #[test]
    fn chat_id_is_the_same_from_both_sides() {
        assert_eq!(chat_id(id(1), id(2)), chat_id(id(2), id(1)));
        assert_ne!(chat_id(id(1), id(2)), chat_id(id(1), id(3)));
        assert_eq!(
            chat_id(id(1), id(2)).to_string(),
            "c59bdc61-ef10-5b65-a6b5-be5ded684c5b"
        );
    }

    #[test]
    fn state_ids_differ_per_user() {
        let chat = chat_id(id(1), id(2));
        assert_ne!(chat_state_id(id(1), chat), chat_state_id(id(2), chat));
        assert_ne!(chat_state_id(id(1), chat), chat);
        assert_ne!(chat_state_id(id(2), chat), chat);
    }

    #[test]
    fn text_limits() {
        assert!(!text_ok(""));
        assert!(!text_ok("  \n"));
        assert!(text_ok(&"ä".repeat(4000)));
        assert!(!text_ok(&"ä".repeat(4001)));
        assert!(text_ok("  hi  "));
    }

    #[test]
    fn text_may_be_empty_only_with_an_attachment() {
        assert!(!message_text_ok("", false));
        assert!(!message_text_ok("  ", false));
        assert!(message_text_ok("", true));
        assert!(message_text_ok("  ", true));
        assert!(message_text_ok("hi", false));
        assert!(!message_text_ok(&"ä".repeat(4001), true));
    }

    #[test]
    fn taken_ids_are_stable() {
        const FIXED: &str = "9bd7db2a-5f9a-5d18-93df-f4e978d0e0ef";
        let base = taken_id(id(1), id(2), id(3), 0);
        assert_eq!(base.to_string(), FIXED);
        assert_ne!(base, taken_id(id(9), id(2), id(3), 0));
        assert_ne!(base, taken_id(id(1), id(9), id(3), 0));
        assert_ne!(base, taken_id(id(1), id(2), id(9), 0));
        assert_ne!(base, taken_id(id(1), id(2), id(3), 1));
    }

    #[test]
    fn call_line_ids_are_stable() {
        let line = call_line_id(id(1));
        assert_eq!(line.to_string(), "303627f3-472f-5618-9f0a-ffa35ac4888e");
        assert_ne!(line, id(1));
        assert_ne!(line, call_line_id(id(2)));
    }

    fn message(server_at: Option<i64>, text: &str) -> Item {
        let mut data = serde_json::json!({"chat": id(9), "text": text});
        if let Some(at) = server_at {
            data["server_at_ms"] = serde_json::json!(at);
        }
        Item {
            kind: KIND_MESSAGE.into(),
            id: id(5),
            parent: None,
            updated_at_ms: 10,
            deleted: false,
            format: 1,
            data,
            files: Vec::new(),
        }
    }

    #[test]
    fn same_message_ignores_the_server_time() {
        assert!(same_message(&message(None, "a"), &message(Some(99), "a")));
        assert!(same_message(&message(Some(1), "a"), &message(Some(2), "a")));
        assert!(!same_message(&message(None, "a"), &message(None, "b")));
    }
}
