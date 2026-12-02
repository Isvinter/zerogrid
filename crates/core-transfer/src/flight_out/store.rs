//! Files of Sky's own, in one folder: `installation.json`, `pairing.json` and
//! `status.json`. A file that cannot be read counts as empty: the status is
//! then lost, or Sky is not paired. Every change writes the whole file next to
//! it as `<name>.<uuid>.part` and renames it, so a file is old or new.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::send::Sending;
use crate::wire::{self, hex32, sha256};
use crate::{MAX_IGC_BYTES, TransferError, recording_id};

const INSTALLATION: &str = "installation.json";
const PAIRING: &str = "pairing.json";
const STATUS: &str = "status.json";
const STATUS_VERSION: u32 = 1;

/// The Base Sky is paired with, as the app shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairedBase {
    pub base_id: Uuid,
    pub address: String,
    pub paired_at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FlightSendStatus {
    #[default]
    NotSent,
    Sent,
    ConfirmInBase,
    DeletedInBase,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FlightTransfer {
    pub file_name: String,
    /// `None` if the file is unreadable or too large.
    pub recording_id: Option<Uuid>,
    pub status: FlightSendStatus,
    /// Readable and at most `MAX_IGC_BYTES`.
    pub sendable: bool,
    /// Sendable, not sent yet, and a takeoff was detected.
    pub in_batch: bool,
}

/// A flight file of Sky, as the app tells the outbox.
#[derive(Debug, Clone)]
pub struct FlightFile {
    pub path: PathBuf,
    pub takeoff_detected: bool,
    pub readable: bool,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Pairing {
    pub base_id: Uuid,
    pub device_id: Uuid,
    #[serde(with = "hex32")]
    pub key: [u8; 32],
    pub address: String,
    pub paired_at_ms: i64,
}

impl std::fmt::Debug for Pairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pairing")
            .field("base_id", &self.base_id)
            .field("address", &self.address)
            .finish_non_exhaustive()
    }
}

/// An upload that began and may be resumed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct UploadRef {
    pub id: Uuid,
    pub size: u64,
    #[serde(with = "hex32")]
    pub sha256: [u8; 32],
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub status: FlightSendStatus,
    pub upload: Option<UploadRef>,
}

#[derive(Serialize, Deserialize)]
struct StatusFile {
    version: u32,
    bases: BTreeMap<String, BTreeMap<String, Entry>>,
}

impl Default for StatusFile {
    fn default() -> Self {
        StatusFile {
            version: STATUS_VERSION,
            bases: BTreeMap::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct Installation {
    installation_id: Uuid,
}

pub struct FlightOutbox {
    dir: PathBuf,
    /// Holds reading and changing of the files together.
    lock: Mutex<()>,
    /// Who sends or asks Base for answers.
    pub(super) sending: Sending,
}

impl FlightOutbox {
    /// Removes what a power failure left of earlier writes.
    pub fn open(dir: &Path) -> FlightOutbox {
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                if entry.file_name().to_string_lossy().ends_with(".part") {
                    let _ = fs::remove_file(entry.path());
                }
            }
        }
        FlightOutbox {
            dir: dir.to_path_buf(),
            lock: Mutex::new(()),
            sending: Sending::default(),
        }
    }

    pub fn paired(&self) -> Option<PairedBase> {
        self.pairing().map(|p| PairedBase {
            base_id: p.base_id,
            address: p.address,
            paired_at_ms: p.paired_at_ms,
        })
    }

    /// The status of every flight with the Base Sky is paired with. Without a
    /// pairing none is sent.
    pub fn statuses(&self, flights: &[FlightFile]) -> Vec<FlightTransfer> {
        let _guard = self.guard();
        let base = self.read_pairing().map(|p| p.base_id);
        let status = self.read_status();
        let entries = base.and_then(|b| status.bases.get(&b.to_string()));
        flights
            .iter()
            .map(|flight| {
                let recording_id = flight
                    .readable
                    .then(|| read_limited(&flight.path))
                    .flatten()
                    .map(|bytes| recording_id(&sha256(&bytes)));
                let status = recording_id
                    .and_then(|id| entries?.get(&id.to_string()))
                    .map(|e| e.status)
                    .unwrap_or_default();
                let sendable = recording_id.is_some();
                FlightTransfer {
                    file_name: flight
                        .path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    recording_id,
                    status,
                    sendable,
                    in_batch: sendable
                        && status == FlightSendStatus::NotSent
                        && flight.takeoff_detected,
                }
            })
            .collect()
    }

    /// Made at the first need, kept when Sky is unpaired.
    pub(crate) fn installation_id(&self) -> Result<Uuid, TransferError> {
        let _guard = self.guard();
        if let Some(Installation { installation_id }) = self.read_json(INSTALLATION) {
            return Ok(installation_id);
        }
        let installation_id = wire::random_id()?;
        self.write_json(INSTALLATION, &Installation { installation_id })?;
        Ok(installation_id)
    }

    pub(crate) fn pairing(&self) -> Option<Pairing> {
        let _guard = self.guard();
        self.read_pairing()
    }

    pub(crate) fn set_pairing(&self, pairing: Option<Pairing>) -> Result<(), TransferError> {
        let _guard = self.guard();
        match pairing {
            Some(pairing) => self.write_json(PAIRING, &pairing),
            None => match fs::remove_file(self.dir.join(PAIRING)) {
                Ok(()) => self.sync_dir().map_err(internal),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(internal(e)),
            },
        }
    }

    pub(crate) fn entry(&self, base: Uuid, recording: Uuid) -> Option<Entry> {
        let _guard = self.guard();
        self.read_status()
            .bases
            .get(&base.to_string())?
            .get(&recording.to_string())
            .cloned()
    }

    /// The entries with the Base `base`, by recording.
    pub(crate) fn entries(&self, base: Uuid) -> BTreeMap<Uuid, Entry> {
        let _guard = self.guard();
        let mut status = self.read_status();
        let entries = status.bases.remove(&base.to_string()).unwrap_or_default();
        entries
            .into_iter()
            .filter_map(|(id, entry)| Some((Uuid::parse_str(&id).ok()?, entry)))
            .collect()
    }

    /// Changes the entry (a new one if there is none) and writes the file.
    pub(crate) fn change_entry(
        &self,
        base: Uuid,
        recording: Uuid,
        change: impl FnOnce(&mut Entry),
    ) -> Result<(), TransferError> {
        let _guard = self.guard();
        let mut status = self.read_status();
        let entry = status
            .bases
            .entry(base.to_string())
            .or_default()
            .entry(recording.to_string())
            .or_default();
        change(entry);
        self.write_json(STATUS, &status)
    }

    fn guard(&self) -> MutexGuard<'_, ()> {
        self.lock.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn read_pairing(&self) -> Option<Pairing> {
        self.read_json(PAIRING)
    }

    fn read_status(&self) -> StatusFile {
        self.read_json::<StatusFile>(STATUS)
            .filter(|s| s.version == STATUS_VERSION)
            .unwrap_or_default()
    }

    fn read_json<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let bytes = fs::read(self.dir.join(name)).ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    fn write_json(&self, name: &str, value: &impl Serialize) -> Result<(), TransferError> {
        let bytes = serde_json::to_vec(value).map_err(|_| TransferError::Internal)?;
        let write = || -> io::Result<()> {
            fs::create_dir_all(&self.dir)?;
            let temp = self
                .dir
                .join(format!("{name}.{}.part", Uuid::now_v7().simple()));
            let result = (|| {
                let mut file = create_private(&temp)?;
                file.write_all(&bytes)?;
                file.sync_all()?;
                fs::rename(&temp, self.dir.join(name))
            })();
            if result.is_err() {
                let _ = fs::remove_file(&temp);
            }
            result?;
            self.sync_dir()
        };
        write().map_err(internal)
    }

    fn sync_dir(&self) -> io::Result<()> {
        File::open(&self.dir)?.sync_all()
    }
}

/// Creates a new file that only its owner may read and write (on Unix; `pairing.json`
/// holds the key).
fn create_private(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path)
}

fn internal(_: io::Error) -> TransferError {
    TransferError::Internal
}

/// The content of a file, or `None` if it cannot be read or is too large.
fn read_limited(path: &Path) -> Option<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_IGC_BYTES + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    (bytes.len() as u64 <= MAX_IGC_BYTES).then_some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wire::sha256;
    use std::fs;

    struct Dirs {
        outbox: PathBuf,
        flights: PathBuf,
    }

    impl Dirs {
        fn new() -> Dirs {
            let root = std::env::temp_dir().join(format!("zg-outbox-{}", Uuid::now_v7()));
            let d = Dirs {
                outbox: root.join("transfer"),
                flights: root.join("flights"),
            };
            fs::create_dir_all(&d.outbox).unwrap();
            fs::create_dir_all(&d.flights).unwrap();
            d
        }

        fn flight(&self, name: &str, content: &[u8], takeoff: bool) -> FlightFile {
            let path = self.flights.join(name);
            fs::write(&path, content).unwrap();
            FlightFile {
                path,
                takeoff_detected: takeoff,
                readable: true,
            }
        }
    }

    impl Drop for Dirs {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.outbox.parent().unwrap());
        }
    }

    fn pairing(base_id: Uuid) -> Pairing {
        Pairing {
            base_id,
            device_id: Uuid::now_v7(),
            key: [7; 32],
            address: "192.168.1.5:7000".into(),
            paired_at_ms: 1234,
        }
    }

    fn rec(file: &FlightFile) -> Uuid {
        recording_id(&sha256(&fs::read(&file.path).unwrap()))
    }

    fn mark_sent(outbox: &FlightOutbox, base: Uuid, recording: Uuid) {
        outbox
            .change_entry(base, recording, |e| e.status = FlightSendStatus::Sent)
            .unwrap();
    }

    #[test]
    fn status_survives_reopening() {
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let base = Uuid::now_v7();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(base))).unwrap();
        mark_sent(&outbox, base, rec(&f));
        let again = FlightOutbox::open(&d.outbox);
        assert_eq!(again.paired().unwrap().base_id, base);
        let t = again.statuses(&[f]);
        assert_eq!(t[0].status, FlightSendStatus::Sent);
        assert!(!t[0].in_batch);
    }

    #[cfg(unix)]
    #[test]
    fn files_are_only_for_their_owner() {
        use std::os::unix::fs::PermissionsExt;
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let base = Uuid::now_v7();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(base))).unwrap();
        mark_sent(&outbox, base, rec(&f));
        for name in [PAIRING, STATUS] {
            let mode = fs::metadata(d.outbox.join(name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
    }

    #[test]
    fn copies_share_one_status() {
        let d = Dirs::new();
        let a = d.flight("a.igc", b"same", true);
        let b = d.flight("b.igc", b"same", true);
        let base = Uuid::now_v7();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(base))).unwrap();
        mark_sent(&outbox, base, rec(&a));
        let t = outbox.statuses(&[a, b]);
        assert_eq!(t[0].recording_id, t[1].recording_id);
        assert!(t[0].recording_id.is_some());
        assert_eq!(t[0].status, FlightSendStatus::Sent);
        assert_eq!(t[1].status, FlightSendStatus::Sent);
    }

    #[test]
    fn status_follows_the_content() {
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let base = Uuid::now_v7();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(base))).unwrap();
        mark_sent(&outbox, base, rec(&f));
        let changed = d.flight("a.igc", b"two", true);
        let t = outbox.statuses(&[changed]);
        assert_eq!(t[0].status, FlightSendStatus::NotSent);
        assert!(t[0].in_batch);
    }

    #[test]
    fn status_is_kept_per_base() {
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let (a, b) = (Uuid::now_v7(), Uuid::now_v7());
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(a))).unwrap();
        mark_sent(&outbox, a, rec(&f));
        outbox.set_pairing(Some(pairing(b))).unwrap();
        assert_eq!(
            outbox.statuses(std::slice::from_ref(&f))[0].status,
            FlightSendStatus::NotSent
        );
        outbox.set_pairing(Some(pairing(a))).unwrap();
        assert_eq!(outbox.statuses(&[f])[0].status, FlightSendStatus::Sent);
    }

    #[test]
    fn no_pairing_means_not_sent() {
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let outbox = FlightOutbox::open(&d.outbox);
        let t = outbox.statuses(&[f]);
        assert_eq!(t[0].status, FlightSendStatus::NotSent);
        assert!(t[0].in_batch);
    }

    #[test]
    fn a_damaged_status_file_loses_only_the_status() {
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let base = Uuid::now_v7();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(base))).unwrap();
        mark_sent(&outbox, base, rec(&f));
        fs::write(d.outbox.join("status.json"), b"\xff garbage{").unwrap();
        assert_eq!(
            outbox.statuses(std::slice::from_ref(&f))[0].status,
            FlightSendStatus::NotSent
        );
        assert_eq!(outbox.paired().unwrap().base_id, base);
        mark_sent(&outbox, base, rec(&f));
        let text = fs::read_to_string(d.outbox.join("status.json")).unwrap();
        assert!(serde_json::from_str::<serde_json::Value>(&text).is_ok());
        assert_eq!(outbox.statuses(&[f])[0].status, FlightSendStatus::Sent);
    }

    #[test]
    fn a_damaged_pairing_file_means_not_paired() {
        let d = Dirs::new();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.set_pairing(Some(pairing(Uuid::now_v7()))).unwrap();
        fs::write(d.outbox.join("pairing.json"), b"{ nope").unwrap();
        assert!(outbox.paired().is_none());
        assert!(outbox.pairing().is_none());
    }

    #[test]
    fn installation_id_stays_after_unpairing() {
        let d = Dirs::new();
        let outbox = FlightOutbox::open(&d.outbox);
        let id = outbox.installation_id().unwrap();
        outbox.set_pairing(Some(pairing(Uuid::now_v7()))).unwrap();
        outbox.set_pairing(None).unwrap();
        assert!(outbox.paired().is_none());
        assert_eq!(FlightOutbox::open(&d.outbox).installation_id().unwrap(), id);
    }

    #[test]
    fn in_batch_needs_takeoff_and_not_sent() {
        let d = Dirs::new();
        let no_takeoff = d.flight("a.igc", b"one", false);
        let mut unreadable = d.flight("b.igc", b"two", true);
        unreadable.readable = false;
        let ok = d.flight("c.igc", b"three", true);
        let outbox = FlightOutbox::open(&d.outbox);
        let t = outbox.statuses(&[no_takeoff, unreadable, ok]);
        assert!(t[0].sendable && !t[0].in_batch);
        assert!(!t[1].sendable && !t[1].in_batch);
        assert_eq!(t[1].recording_id, None);
        assert!(t[2].sendable && t[2].in_batch);
    }

    #[test]
    fn too_large_files_are_not_sendable() {
        let d = Dirs::new();
        let big = d.flight("a.igc", &vec![b'x'; MAX_IGC_BYTES as usize + 1], true);
        let outbox = FlightOutbox::open(&d.outbox);
        let t = outbox.statuses(&[big]);
        assert!(!t[0].sendable && !t[0].in_batch);
        assert_eq!(t[0].recording_id, None);
    }

    #[test]
    fn left_over_parts_are_removed() {
        let d = Dirs::new();
        let part = d
            .outbox
            .join(format!("status.json.{}.part", Uuid::now_v7()));
        fs::write(&part, b"half").unwrap();
        fs::write(d.outbox.join("pairing.json"), b"x").unwrap();
        let _ = FlightOutbox::open(&d.outbox);
        assert!(!part.exists());
        assert!(d.outbox.join("pairing.json").exists());
    }

    #[test]
    fn nothing_is_written_into_the_flights_folder() {
        let d = Dirs::new();
        let f = d.flight("a.igc", b"one", true);
        let before = fs::read_dir(&d.flights).unwrap().count();
        let base = Uuid::now_v7();
        let outbox = FlightOutbox::open(&d.outbox);
        outbox.installation_id().unwrap();
        outbox.set_pairing(Some(pairing(base))).unwrap();
        mark_sent(&outbox, base, rec(&f));
        outbox.statuses(&[f]);
        outbox.set_pairing(None).unwrap();
        assert_eq!(fs::read_dir(&d.flights).unwrap().count(), before);
    }

    #[test]
    fn what_the_app_shows_is_serialised_with_snake_case_names() {
        let id = Uuid::nil();
        let transfer = FlightTransfer {
            file_name: "a.igc".to_owned(),
            recording_id: Some(id),
            status: FlightSendStatus::ConfirmInBase,
            sendable: true,
            in_batch: false,
        };
        assert_eq!(
            serde_json::to_value(&transfer).unwrap(),
            serde_json::json!({
                "file_name": "a.igc",
                "recording_id": id.to_string(),
                "status": "confirm_in_base",
                "sendable": true,
                "in_batch": false,
            })
        );
        let progress = super::super::FlightProgress {
            file_name: "a.igc".to_owned(),
            index: 0,
            total: 2,
            phase: super::super::FlightPhase::Uploading,
            done_bytes: 1,
            total_bytes: 3,
        };
        assert_eq!(
            serde_json::to_value(&progress).unwrap()["phase"],
            "uploading"
        );
    }
}
