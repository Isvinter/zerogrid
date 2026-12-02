//! A log of pairing and sending, so that a failure can be understood later: the page
//! only gets the code of an error, not why a connection failed.
//!
//! Lines go to `transfer.log` in the app's data folder (on iOS "Application Support",
//! fetched with `devicectl device copy from`) and to stderr. Once the file is larger
//! than [`MAX_BYTES`] it becomes `transfer.log.1`, which replaces the one before.
//! Lines hold addresses and what went wrong, never a key or the pairing code.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

const FILE: &str = "transfer.log";
const OLD_FILE: &str = "transfer.log.1";
const MAX_BYTES: u64 = 256 * 1024;

/// The file, once set. Also keeps two threads from writing at the same time.
static LOG: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Writes the log in `dir` from now on, also the lines of `core-transfer`.
pub fn start(dir: &Path) {
    *LOG.lock().unwrap_or_else(PoisonError::into_inner) = Some(dir.join(FILE));
    core_transfer::log::set_sink(Some(Box::new(write)));
}

/// Adds a line with the time (UTC).
pub fn write(line: &str) {
    eprintln!("transfer: {line}");
    let log = LOG.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(path) = log.as_deref() else { return };
    let _ = append(path, &format!("{} {line}\n", utc_now()));
}

fn append(path: &Path, line: &str) -> std::io::Result<()> {
    if fs::metadata(path).is_ok_and(|meta| meta.len() > MAX_BYTES) {
        fs::rename(path, path.with_file_name(OLD_FILE))?;
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let mut file = OpenOptions::new().create(true).append(true).open(path)?;
    file.write_all(line.as_bytes())
}

fn utc_now() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_secs());
    utc(seconds)
}

/// `YYYY-MM-DD HH:MM:SS` of a time in seconds since 1970, in UTC.
fn utc(seconds: u64) -> String {
    let (days, rest) = (seconds / 86_400, seconds % 86_400);
    let (year, month, day) = civil(days as i64);
    let (h, m, s) = (rest / 3600, rest % 3600 / 60, rest % 60);
    format!("{year:04}-{month:02}-{day:02} {h:02}:{m:02}:{s:02}")
}

/// The date of a day since 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let year = yoe + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utc_dates() {
        assert_eq!(utc(0), "1970-01-01 00:00:00");
        // 2026-12-02 16:04:05 UTC.
        assert_eq!(utc(1_796_227_445), "2026-12-02 16:04:05");
        assert_eq!(utc(951_782_400), "2000-02-29 00:00:00");
    }

    #[test]
    fn writes_and_rolls_over() {
        let dir = std::env::temp_dir().join(format!("vario-transfer-log-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join(FILE);
        append(&path, "first\n").unwrap();
        append(&path, "second\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "first\nsecond\n");

        fs::write(&path, vec![b'x'; MAX_BYTES as usize + 1]).unwrap();
        append(&path, "third\n").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "third\n");
        let old = fs::metadata(dir.join(OLD_FILE)).unwrap().len();
        assert_eq!(old, MAX_BYTES + 1);
        fs::remove_dir_all(&dir).unwrap();
    }
}
