//! What the program does around serving: the library lock, the warning for
//! public listen addresses, and the `user` commands.

use std::fs::File;
use std::net::{IpAddr, SocketAddr};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use core_sync::link::invite_link;
use core_sync::text::display_code;

use crate::accounts::{Accounts, AccountsError};
use crate::config::Config;

/// Why a command or the start failed; the text goes to stderr as it is.
#[derive(Debug, thiserror::Error)]
pub enum OpsError {
    #[error("another zerogrid-server already serves this library")]
    LibraryInUse,
    #[error("cannot lock the library: {0}")]
    Lock(std::io::Error),
    #[error("no accounts: set \"data\" in the configuration file")]
    NoData,
    #[error("{}", account_message(.0))]
    Accounts(#[from] AccountsError),
}

fn account_message(error: &AccountsError) -> String {
    match error {
        AccountsError::InvalidLogin => {
            "invalid login name: use 2 to 32 of a-z, 0-9, '.', '_' and '-'".into()
        }
        AccountsError::InvalidName => "invalid display name: use 1 to 64 characters".into(),
        AccountsError::LoginTaken => "login name already taken".into(),
        AccountsError::UnknownUser => "unknown user".into(),
        other => other.to_string(),
    }
}

/// Takes the exclusive lock on `<library>/.lock` and keeps it as long as the
/// returned file lives. Needs the library directory to exist.
pub fn lock_library(library: &Path) -> Result<File, OpsError> {
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(library.join(".lock"))
        .map_err(OpsError::Lock)?;
    match rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive) {
        Ok(()) => Ok(file),
        Err(rustix::io::Errno::WOULDBLOCK) => Err(OpsError::LibraryInUse),
        Err(e) => Err(OpsError::Lock(e.into())),
    }
}

/// Loopback, private (RFC 1918), shared (100.64/10), link-local, or unique-local.
pub fn is_private(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => {
            let [a, b, ..] = ip.octets();
            ip.is_loopback()
                || a == 10
                || (a == 172 && (16..=31).contains(&b))
                || (a == 192 && b == 168)
                || (a == 100 && (64..=127).contains(&b))
                || (a == 169 && b == 254)
        }
        IpAddr::V6(ip) => {
            if let Some(v4) = ip.to_ipv4_mapped() {
                return is_private(IpAddr::V4(v4));
            }
            let first = ip.segments()[0];
            ip.is_loopback() || (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
        }
    }
}

/// The warning for a listen address that may be reachable from the internet.
pub fn listen_warning(listen: SocketAddr) -> Option<String> {
    (!is_private(listen.ip())).then(|| {
        format!(
            "warning: {listen} is not a private address; this server does not encrypt \
             and must not be reachable from the internet"
        )
    })
}

/// A command of `zerogrid-server user …`.
#[derive(Debug, Clone, PartialEq)]
pub enum UserCommand {
    Add {
        login: String,
        display: Option<String>,
    },
    Invite {
        login: String,
    },
    List,
    Disable {
        login: String,
    },
    Enable {
        login: String,
    },
}

fn now_ms() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

/// `0 B`, `950 B`, `12.3 MB`: decimal units, one place after the point.
fn decimal_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["kB", "MB", "GB", "TB", "PB"];
    if bytes < 1000 {
        return format!("{bytes} B");
    }
    // Precise enough for one place; sizes on a disk fit an f64 well.
    let mut value = bytes as f64 / 1000.0;
    let mut unit = 0;
    while value >= 999.95 && unit + 1 < UNITS.len() {
        value /= 1000.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

/// Runs the command on the account database and returns what goes to stdout.
pub fn run_user_command(config: &Config, command: &UserCommand) -> Result<String, OpsError> {
    let data = config.data.as_deref().ok_or(OpsError::NoData)?;
    let accounts = Accounts::open(data)?;
    let invite_text = |code: &str| {
        format!(
            "{}\n{}\nvalid for 7 days\n",
            display_code(code),
            invite_link(config.public_url.as_deref(), code)
        )
    };
    match command {
        UserCommand::Add { login, display } => {
            let code = accounts.add_user(login, display.as_deref().unwrap_or(login), now_ms())?;
            Ok(invite_text(&code))
        }
        UserCommand::Invite { login } => Ok(invite_text(&accounts.invite(login, now_ms())?)),
        UserCommand::List => {
            let mut out = String::new();
            for row in accounts.users()? {
                let mut state = Vec::new();
                if row.disabled {
                    state.push("disabled");
                }
                if !row.password_set {
                    state.push("no password");
                }
                out.push_str(&format!(
                    "{}\t{}\t{}\t{}\t{}\n",
                    row.user.login,
                    row.user.display,
                    row.devices,
                    decimal_size(row.used_bytes),
                    state.join(", ")
                ));
            }
            Ok(out)
        }
        UserCommand::Disable { login } => {
            accounts.set_disabled(login, true)?;
            Ok(String::new())
        }
        UserCommand::Enable { login } => {
            accounts.set_disabled(login, false)?;
            Ok(String::new())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private(text: &str) -> bool {
        is_private(text.parse().unwrap())
    }

    #[test]
    fn sizes_in_decimal_units() {
        assert_eq!(decimal_size(0), "0 B");
        assert_eq!(decimal_size(999), "999 B");
        assert_eq!(decimal_size(1000), "1.0 kB");
        assert_eq!(decimal_size(12_345_678), "12.3 MB");
        assert_eq!(decimal_size(999_999), "1.0 MB");
        assert_eq!(decimal_size(1 << 30), "1.1 GB");
    }

    #[test]
    fn private_ranges() {
        for ip in [
            "127.0.0.1",
            "10.8.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.5",
            "100.64.0.1",
            "100.127.255.255",
            "169.254.1.1",
            "::1",
            "fd00::1",
            "fc00::1",
            "fe80::1",
            "::ffff:10.0.0.1",
        ] {
            assert!(private(ip), "{ip}");
        }
        for ip in [
            "0.0.0.0",
            "8.8.8.8",
            "172.15.0.1",
            "172.32.0.1",
            "100.63.0.1",
            "100.128.0.1",
            "192.169.0.1",
            "::",
            "2001:db8::1",
            "fec0::1",
        ] {
            assert!(!private(ip), "{ip}");
        }
    }
}
