//! The JSON bodies of the account interface.

use std::fmt;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const API: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    Base,
    Trail,
    Sky,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewDevice {
    pub name: String,
    pub app: AppKind,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserInfo {
    pub id: Uuid,
    pub login: String,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceInfo {
    pub id: Uuid,
    pub name: String,
    pub app: AppKind,
    pub created_at_ms: i64,
    pub last_seen_ms: i64,
    pub current: bool,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub user: UserInfo,
    pub device: DeviceInfo,
    pub token: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Me {
    pub user: UserInfo,
    pub device: DeviceInfo,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RedeemInvite {
    pub code: String,
    pub password: String,
    pub device: NewDevice,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Login {
    pub login: String,
    pub password: String,
    pub device: NewDevice,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct RedeemDeviceCode {
    pub code: String,
    pub device: NewDevice,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceCode {
    pub code: String,
    pub expires_in_s: u64,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct ChangePassword {
    pub old: String,
    pub new: String,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CheckPassword {
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Status {
    pub api: u32,
    pub server: String,
    pub free_bytes: u64,
    #[serde(default)]
    pub accounts: bool,
    /// The server has a data folder and synchronises items.
    #[serde(default)]
    pub sync: bool,
    /// The server delivers messages between users.
    #[serde(default)]
    pub messages: bool,
    /// The server takes messages with attachments.
    #[serde(default)]
    pub attachments: bool,
    /// The server holds the live positions of users.
    #[serde(default)]
    pub live: bool,
    /// The server wakes iPhones through Apple when a message comes.
    #[serde(default)]
    pub wake: bool,
    /// The app id the server wakes, so an app knows before it asks whether
    /// it is the one.
    #[serde(default)]
    pub wake_topic: Option<String>,
    /// The server connects voice calls.
    #[serde(default)]
    pub calls: bool,
}

/// A user other than oneself, as the contact list shows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Contact {
    pub id: Uuid,
    pub display: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ErrorBody {
    pub error: String,
    #[serde(default)]
    pub retry_after_s: Option<u64>,
}

/// A live sharing is over this many seconds after its last report that was
/// taken, whatever end it has: at the server, at the sender and for whoever
/// sees it.
pub const LIVE_SILENT_S: u32 = 12 * 3600;
/// The end of a live sharing may be this many seconds off at most.
pub const LIVE_LONGEST_S: u32 = 24 * 3600;

/// A position a device reports to share it live. Only time spans travel,
/// never a clock time: the server measures them with its own clock.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveReport {
    /// Names one sharing; a device makes a new one each time it starts.
    pub share: Uuid,
    /// The users who may see it, 1 to 50.
    pub recipients: Vec<Uuid>,
    pub lat: f64,
    pub lon: f64,
    pub accuracy_m: Option<f32>,
    pub course_deg: Option<f32>,
    /// How old the position already is.
    pub age_ms: u64,
    /// Seconds until the sharing ends, [`LIVE_LONGEST_S`] at most; `None`
    /// until it is ended.
    pub ends_in_s: Option<u64>,
}

/// The live position of another user, as the server hands it out.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveSeen {
    pub user: Uuid,
    pub lat: f64,
    pub lon: f64,
    pub accuracy_m: Option<f32>,
    pub course_deg: Option<f32>,
    /// How old the position is now.
    pub age_ms: u64,
    /// Seconds until the sharing ends, `None` until it is ended.
    pub ends_in_s: Option<u64>,
}

/// A device that wants to be woken through Apple when a message comes.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct PushDevice {
    /// Apple's device token, 32 to 200 hex characters.
    pub token: String,
    /// Apple's test environment, for an app installed from Xcode.
    pub sandbox: bool,
    /// The app id, which must be the server's `wake_topic`.
    pub topic: String,
    /// 32 random bytes as 64 hex characters; with it the device fetches the
    /// preview of a wake-up and nothing else.
    pub preview_key: String,
}

/// A device that wants to be woken through Apple when a call comes.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct CallPushDevice {
    /// Apple's device token for calls, 32 to 200 hex characters. It is not
    /// the one of [`PushDevice`].
    pub token: String,
    /// Apple's test environment, for an app installed from Xcode.
    pub sandbox: bool,
    /// The app id, which must be the server's `wake_topic`, without the
    /// `.voip` that Apple wants behind it.
    pub topic: String,
}

/// What a woken device may show of the new message. A place, a tour or a
/// route is told only by its kind.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct WakePreview {
    pub from: Uuid,
    /// The display name of the sender.
    pub name: String,
    pub chat: Uuid,
    /// The text, at most [`WAKE_TEXT_MAX`] characters.
    pub text: String,
    /// The kind of the attachment as the list of chats calls it: `image`,
    /// `point`, `route`, `tour`, `live`, `live_end` or `unknown`.
    pub attachment: Option<String>,
}

/// Characters (Unicode scalars) of the text of a [`WakePreview`] at most.
pub const WAKE_TEXT_MAX: usize = 500;

/// The values of `ErrorBody::error` of the account interface.
pub mod code {
    pub const UNAUTHORIZED: &str = "unauthorized";
    pub const WRONG_CREDENTIALS: &str = "wrong_credentials";
    pub const INVALID_CODE: &str = "invalid_code";
    pub const EXPIRED_CODE: &str = "expired_code";
    pub const TOO_MANY_ATTEMPTS: &str = "too_many_attempts";
    pub const WEAK_PASSWORD: &str = "weak_password";
    pub const DISABLED: &str = "disabled";
    pub const ACCOUNTS_OFF: &str = "accounts_off";
    pub const BAD_REQUEST: &str = "bad_request";
    pub const NOT_FOUND: &str = "not_found";
    pub const WRONG_OFFSET: &str = "wrong_offset";
    pub const CHECKSUM: &str = "checksum_mismatch";
    pub const INCOMPLETE: &str = "incomplete";
    pub const TOO_LARGE: &str = "too_large";
    pub const NO_SPACE: &str = "no_space";
    /// The sharing was ended or replaced; reports of it are not taken.
    pub const LIVE_ENDED: &str = "live_ended";
    /// None of the recipients can see a live position.
    pub const NO_RECIPIENT: &str = "no_recipient";
    /// The device may not do this, such as an app other than Trail asking
    /// to be woken.
    pub const FORBIDDEN: &str = "forbidden";
    /// The app id is not the one the server wakes.
    pub const WRONG_TOPIC: &str = "wrong_topic";
    /// The server holds as many connections for calls as it can.
    pub const TOO_MANY_CONNECTIONS: &str = "too_many_connections";
}

/// `Debug` for the types that carry a secret: the secret fields print as `<redacted>`.
macro_rules! redacted_debug {
    ($ty:ident { $($shown:ident),* ; $($secret:ident),* }) => {
        impl fmt::Debug for $ty {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.debug_struct(stringify!($ty))
                    $(.field(stringify!($shown), &self.$shown))*
                    $(.field(stringify!($secret), &"<redacted>"))*
                    .finish()
            }
        }
    };
}

redacted_debug!(Session { user, device ; token });
redacted_debug!(RedeemInvite { device ; code, password });
redacted_debug!(Login { login, device ; password });
redacted_debug!(RedeemDeviceCode { device ; code });
redacted_debug!(DeviceCode { expires_in_s ; code });
redacted_debug!(ChangePassword { ; old, new });
redacted_debug!(CheckPassword { ; password });

// A place is as private as a password: it never reaches a log.
redacted_debug!(LiveReport { share, recipients, accuracy_m, course_deg, age_ms, ends_in_s ; lat, lon });
redacted_debug!(LiveSeen { user, accuracy_m, course_deg, age_ms, ends_in_s ; lat, lon });

redacted_debug!(PushDevice { sandbox, topic ; token, preview_key });
redacted_debug!(CallPushDevice { sandbox, topic ; token });
// What someone wrote stays out of logs as well.
redacted_debug!(WakePreview { from, chat, attachment ; name, text });

#[cfg(test)]
mod tests {
    use super::*;

    fn device() -> NewDevice {
        NewDevice {
            name: "Kim's laptop".into(),
            app: AppKind::Base,
        }
    }

    #[test]
    fn status_without_accounts_field_reads_as_false() {
        let status: Status =
            serde_json::from_str(r#"{"api":1,"server":"0.1.0","free_bytes":5}"#).unwrap();
        assert!(!status.accounts);
        assert_eq!(status.free_bytes, 5);
    }

    #[test]
    fn an_old_status_has_no_messages() {
        let status: Status =
            serde_json::from_str(r#"{"api":1,"server":"x","free_bytes":0}"#).unwrap();
        assert!(!status.messages);
    }

    #[test]
    fn an_old_status_has_no_attachments() {
        let status: Status =
            serde_json::from_str(r#"{"api":1,"server":"x","free_bytes":0,"messages":true}"#)
                .unwrap();
        assert!(status.messages);
        assert!(!status.attachments);
    }

    #[test]
    fn an_old_status_has_no_live() {
        let status: Status =
            serde_json::from_str(r#"{"api":1,"server":"x","free_bytes":0}"#).unwrap();
        assert!(!status.live);
    }

    #[test]
    fn debug_shows_no_place() {
        let report = LiveReport {
            share: Uuid::nil(),
            recipients: vec![Uuid::nil()],
            lat: 51.123456,
            lon: 13.654321,
            accuracy_m: None,
            course_deg: None,
            age_ms: 0,
            ends_in_s: None,
        };
        let seen = LiveSeen {
            user: Uuid::nil(),
            lat: 51.123456,
            lon: 13.654321,
            accuracy_m: None,
            course_deg: None,
            age_ms: 0,
            ends_in_s: None,
        };
        for out in [format!("{report:?}"), format!("{seen:?}")] {
            assert!(!out.contains("51.12") && !out.contains("13.65"), "{out}");
            assert!(out.contains("<redacted>"), "{out}");
        }
    }

    #[test]
    fn an_old_status_has_no_wake() {
        let status: Status =
            serde_json::from_str(r#"{"api":1,"server":"x","free_bytes":0}"#).unwrap();
        assert!(!status.wake);
        assert_eq!(status.wake_topic, None);
        assert!(!status.calls);
    }

    #[test]
    fn debug_shows_no_token_key_name_or_text() {
        let device = PushDevice {
            token: "SECRET-TOKEN".into(),
            sandbox: true,
            topic: "de.zeibig.zerogrid.trail".into(),
            preview_key: "SECRET-KEY".into(),
        };
        let for_calls = CallPushDevice {
            token: "SECRET-TOKEN".into(),
            sandbox: true,
            topic: "de.zeibig.zerogrid.trail".into(),
        };
        let preview = WakePreview {
            from: Uuid::nil(),
            name: "SECRET-NAME".into(),
            chat: Uuid::nil(),
            text: "SECRET-TEXT".into(),
            attachment: Some("point".into()),
        };
        for out in [
            format!("{device:?}"),
            format!("{for_calls:?}"),
            format!("{preview:?}"),
        ] {
            assert!(!out.contains("SECRET"), "{out}");
            assert!(out.contains("<redacted>"), "{out}");
        }
    }

    #[test]
    fn status_without_sync_reads_as_false() {
        let status: Status =
            serde_json::from_str(r#"{"api":1,"server":"0.1.0","free_bytes":5}"#).unwrap();
        assert!(!status.sync);
    }

    #[test]
    fn app_kind_uses_snake_case() {
        assert_eq!(
            serde_json::to_string(&AppKind::Trail).unwrap(),
            r#""trail""#
        );
    }

    #[test]
    fn error_body_without_retry_reads() {
        let body: ErrorBody = serde_json::from_str(r#"{"error":"invalid_code"}"#).unwrap();
        assert_eq!(body.error, code::INVALID_CODE);
        assert_eq!(body.retry_after_s, None);
    }

    #[test]
    fn debug_hides_secrets() {
        let user = UserInfo {
            id: Uuid::nil(),
            login: "kim".into(),
            display: "Kim".into(),
        };
        let device_info = DeviceInfo {
            id: Uuid::nil(),
            name: "Kim's laptop".into(),
            app: AppKind::Base,
            created_at_ms: 1,
            last_seen_ms: 2,
            current: true,
        };
        let outputs = [
            format!(
                "{:?}",
                Session {
                    user,
                    device: device_info,
                    token: "SECRET-TOKEN".into()
                }
            ),
            format!(
                "{:?}",
                Login {
                    login: "kim".into(),
                    password: "SECRET-PASSWORD".into(),
                    device: device()
                }
            ),
            format!(
                "{:?}",
                RedeemInvite {
                    code: "SECRET-CODE".into(),
                    password: "SECRET-PASSWORD".into(),
                    device: device()
                }
            ),
            format!(
                "{:?}",
                ChangePassword {
                    old: "SECRET-PASSWORD".into(),
                    new: "SECRET-PASSWORD".into()
                }
            ),
            format!(
                "{:?}",
                CheckPassword {
                    password: "SECRET-PASSWORD".into()
                }
            ),
            format!(
                "{:?}",
                DeviceCode {
                    code: "SECRET-CODE".into(),
                    expires_in_s: 600
                }
            ),
            format!(
                "{:?}",
                RedeemDeviceCode {
                    code: "SECRET-CODE".into(),
                    device: device()
                }
            ),
        ];
        for out in outputs {
            assert!(!out.contains("SECRET"), "{out}");
            assert!(out.contains("<redacted>"), "{out}");
        }
    }
}
