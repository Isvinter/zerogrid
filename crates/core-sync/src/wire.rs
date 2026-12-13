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
