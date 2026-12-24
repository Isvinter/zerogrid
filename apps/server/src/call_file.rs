//! The calls that run while the server restarts: one file, written when the
//! server stops and read once when it starts.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::calls::SavedCall;

const NAME: &str = "calls.json";
/// Older calls are over: their devices have long stopped waiting, or the file
/// is from a backup.
const MAX_AGE: Duration = Duration::from_secs(120);

#[derive(Serialize, Deserialize)]
struct Saved {
    saved_at_ms: i64,
    calls: Vec<SavedCall>,
}

/// The file in the data folder of the server.
pub(crate) struct CallFile(PathBuf);

impl CallFile {
    pub(crate) fn new(data: &Path) -> CallFile {
        CallFile(data.join(NAME))
    }

    /// Writes `calls`; without any there is no file afterwards.
    pub(crate) fn save(&self, calls: Vec<SavedCall>, now_ms: i64) -> io::Result<()> {
        self.remove()?;
        if calls.is_empty() {
            return Ok(());
        }
        let saved = Saved {
            saved_at_ms: now_ms,
            calls,
        };
        let text = serde_json::to_vec(&saved)?;
        // It says who talks to whom.
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&self.0)?;
        file.write_all(&text)
    }

    /// The calls to go on with. The file is gone afterwards, whatever it says,
    /// so that no call comes back twice; if it cannot be removed, none does.
    pub(crate) fn take(&self, now_ms: i64) -> io::Result<Vec<SavedCall>> {
        let text = match fs::read(&self.0) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => {
                self.remove()?;
                return Err(e);
            }
        };
        self.remove()?;
        let useless = |why| io::Error::new(io::ErrorKind::InvalidData, why);
        // The text of the error could quote the file.
        let saved: Saved = serde_json::from_slice(&text).map_err(|_| useless("not readable"))?;
        let age = u64::try_from(now_ms.saturating_sub(saved.saved_at_ms));
        if age.is_ok_and(|age| Duration::from_millis(age) <= MAX_AGE) {
            Ok(saved.calls)
        } else {
            Err(useless("too old"))
        }
    }

    fn remove(&self) -> io::Result<()> {
        match fs::remove_file(&self.0) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::os::unix::fs::PermissionsExt;

    use serde_json::json;
    use uuid::Uuid;

    use super::*;

    const NOW: i64 = 1_000_000_000;

    fn calls() -> Vec<SavedCall> {
        let id = Uuid::from_u128;
        let call = json!({
            "id": id(1), "caller": id(2), "name": "Kim", "caller_device": id(3),
            "callee": id(4), "began_at_ms": NOW - 9000, "device": id(5),
            "replaces": null, "accepted_at_ms": NOW - 5000, "sound": true,
        });
        vec![serde_json::from_value(call).unwrap()]
    }

    fn file() -> (tempfile::TempDir, CallFile) {
        let dir = tempfile::tempdir().unwrap();
        let file = CallFile::new(dir.path());
        (dir, file)
    }

    #[test]
    fn calls_come_back_once() {
        let (_dir, file) = file();
        file.save(calls(), NOW).unwrap();
        let mode = fs::metadata(&file.0).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        assert_eq!(file.take(NOW + 120_000).unwrap(), calls());
        assert_eq!(file.take(NOW + 120_000).unwrap(), []);
    }

    #[test]
    fn old_calls_and_those_of_the_future_stay_away() {
        let (_dir, file) = file();
        for now in [NOW + 120_001, NOW - 1] {
            file.save(calls(), NOW).unwrap();
            assert_eq!(file.take(now).unwrap_err().to_string(), "too old");
            assert!(!file.0.exists());
        }
    }

    #[test]
    fn without_calls_there_is_no_file() {
        let (_dir, file) = file();
        file.save(calls(), NOW).unwrap();
        file.save(Vec::new(), NOW).unwrap();
        assert!(!file.0.exists());
    }

    #[test]
    fn an_unreadable_file_is_removed_and_not_quoted() {
        let (_dir, file) = file();
        fs::write(&file.0, r#"{"saved_at_ms": "SECRET"}"#).unwrap();
        let error = file.take(NOW).unwrap_err().to_string();
        assert!(!error.contains("SECRET"), "{error}");
        assert_eq!(file.take(NOW).unwrap(), []);
    }
}
