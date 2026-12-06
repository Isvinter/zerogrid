//! `account.json`: who Sky is signed in as, at which server, with which
//! device and access, and how far it read the server's changes. One that
//! cannot be read counts as signed out. `Debug` never shows the access.

use std::fmt;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::AccountInfo;
use crate::state::{read_json, remove_file, write_json};

pub(crate) const ACCOUNT_FILE: &str = "account.json";

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Account {
    pub user: Uuid,
    pub login: String,
    pub display: String,
    /// `http://host:port/`, as `normalize_address` writes it; the access goes nowhere else.
    pub server: String,
    pub device: Uuid,
    /// The device token; `None` once the server no longer knows this device.
    pub token: Option<String>,
    /// Where the next round goes on reading the server's changes.
    pub cursor: i64,
    pub last_sync_at_ms: Option<i64>,
}

impl fmt::Debug for Account {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Account")
            .field("user", &self.user)
            .field("login", &self.login)
            .field("display", &self.display)
            .field("device", &self.device)
            .field("signed_in", &self.token.is_some())
            .field("cursor", &self.cursor)
            .field("last_sync_at_ms", &self.last_sync_at_ms)
            .finish_non_exhaustive()
    }
}

impl Account {
    pub fn read(dir: &Path) -> Option<Account> {
        read_json(dir, ACCOUNT_FILE)
    }

    pub fn write(&self, dir: &Path) -> io::Result<()> {
        write_json(dir, ACCOUNT_FILE, self)
    }

    pub fn remove(dir: &Path) -> io::Result<()> {
        remove_file(dir, ACCOUNT_FILE)
    }

    pub fn info(&self) -> AccountInfo {
        AccountInfo {
            login: self.login.clone(),
            display: self.display.clone(),
            server: self.server.clone(),
        }
    }

    /// The same sign-in: the same user with the same device of the server.
    pub fn same_device(&self, other: &Account) -> bool {
        self.user == other.user && self.device == other.device && self.server == other.server
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::temp_dir;

    const TOKEN: &str = "secret-device-token-1234";

    pub(crate) fn account() -> Account {
        Account {
            user: Uuid::from_u128(1),
            login: "alex".into(),
            display: "Alex".into(),
            server: "http://127.0.0.1:8770/".into(),
            device: Uuid::from_u128(2),
            token: Some(TOKEN.into()),
            cursor: 17,
            last_sync_at_ms: Some(1_700_000_000_000),
        }
    }

    #[test]
    fn account_is_written_and_read() {
        let dir = temp_dir("account-round-trip");
        assert_eq!(Account::read(&dir), None);
        account().write(&dir).unwrap();
        assert_eq!(Account::read(&dir), Some(account()));
        Account::remove(&dir).unwrap();
        assert_eq!(Account::read(&dir), None);
        Account::remove(&dir).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unreadable_account_is_signed_out() {
        let dir = temp_dir("account-unreadable");
        std::fs::write(dir.join(ACCOUNT_FILE), b"{\"user\":").unwrap();
        assert_eq!(Account::read(&dir), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn debug_hides_the_access() {
        let text = format!("{:?}", account());
        assert!(!text.contains(TOKEN), "{text}");
        assert!(text.contains("alex"), "{text}");
    }

    #[cfg(unix)]
    #[test]
    fn only_the_owner_reads_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("account-private");
        account().write(&dir).unwrap();
        let mode = std::fs::metadata(dir.join(ACCOUNT_FILE))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
