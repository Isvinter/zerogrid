//! The bytes behind synchronised entries: hashing a medium's file, the points
//! file of a track, and giving a fetched file its place in the media folder.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use core_storage::{Storage, StorageError};
use core_sync::items::FileRef;
use core_sync::items::sha_hex;
use core_sync::points::encode_points;
use core_track::TrackPoint;
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::media::MEDIA_DIR;

/// Folder of downloads not yet complete, inside the folder of the database.
pub(super) const SYNC_DIR: &str = "sync";

const HASH_STEP: usize = 1 << 16;

pub(super) fn sha_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

/// SHA-256 and size of a file, read in steps.
pub(super) fn hash_file(path: &Path) -> io::Result<([u8; 32], u64)> {
    let mut file = File::open(path)?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; HASH_STEP];
    let mut size = 0u64;
    loop {
        let n = file.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hash.update(&buffer[..n]);
        size += n as u64;
    }
    Ok((hash.finalize().into(), size))
}

pub(super) fn file_ref(role: &str, sha256: &[u8; 32], size: u64) -> FileRef {
    FileRef {
        role: role.to_owned(),
        sha256: sha_hex(sha256),
        size,
        present: false,
    }
}

/// The points file of a live track as it is stored, its sections in order.
pub(super) fn track_points(storage: &Storage, track: Uuid) -> Result<Vec<u8>, StorageError> {
    let loaded = storage.load_track(track)?;
    let sections: Vec<&[TrackPoint]> = loaded
        .segments
        .iter()
        .map(|segment| segment.points.as_slice())
        .collect();
    Ok(encode_points(&sections))
}

/// The lower-case extension of a medium's file name, if it is a plain one:
/// at most eight letters and digits.
pub(super) fn safe_ext(file: &str) -> Option<String> {
    let name = Path::new(file).file_name()?.to_str()?;
    let (_, ext) = name.rsplit_once('.')?;
    let plain = !ext.is_empty() && ext.len() <= 8 && ext.chars().all(|c| c.is_ascii_alphanumeric());
    plain.then(|| ext.to_ascii_lowercase())
}

/// The name of the file of medium `id`: `media/<id>.<ext>`.
pub(super) fn media_name(id: Uuid, ext: Option<&str>) -> String {
    match ext {
        Some(ext) => format!("{MEDIA_DIR}/{id}.{ext}"),
        None => format!("{MEDIA_DIR}/{id}"),
    }
}

/// Moves `source` to `media/<id>.<ext>`, or to `media/<id>-<unique>.<ext>`
/// if that is taken, as an import does: a file that is there already is
/// never replaced. Returns the name relative to `data_dir`.
pub(super) fn place(
    data_dir: &Path,
    source: &Path,
    id: Uuid,
    ext: Option<&str>,
) -> io::Result<String> {
    let mut target = media_name(id, ext);
    while data_dir.join(&target).symlink_metadata().is_ok() {
        let unique = Uuid::now_v7().simple();
        target = match ext {
            Some(ext) => format!("{MEDIA_DIR}/{id}-{unique}.{ext}"),
            None => format!("{MEDIA_DIR}/{id}-{unique}"),
        };
    }
    std::fs::rename(source, data_dir.join(&target))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_extensions_are_kept() {
        assert_eq!(safe_ext("media/a.JPG").as_deref(), Some("jpg"));
        assert_eq!(safe_ext("media/a.tar.gz").as_deref(), Some("gz"));
        assert_eq!(safe_ext("media/a"), None);
        assert_eq!(safe_ext("media/a."), None);
        assert_eq!(safe_ext("media/a.toolongext"), None);
        assert_eq!(safe_ext("media/a.j-g"), None);
    }

    #[test]
    fn a_taken_name_is_not_replaced() {
        let dir = std::env::temp_dir().join(format!("core-app-sync-place-{}", Uuid::now_v7()));
        std::fs::create_dir_all(dir.join(MEDIA_DIR)).unwrap();
        let id = Uuid::now_v7();
        std::fs::write(dir.join(media_name(id, Some("jpg"))), b"old").unwrap();
        std::fs::write(dir.join("new"), b"new").unwrap();
        let placed = place(&dir, &dir.join("new"), id, Some("jpg")).unwrap();
        assert_ne!(placed, media_name(id, Some("jpg")));
        assert!(placed.starts_with(&format!("{MEDIA_DIR}/{id}-")));
        assert_eq!(std::fs::read(dir.join(&placed)).unwrap(), b"new");
        assert_eq!(
            std::fs::read(dir.join(media_name(id, Some("jpg")))).unwrap(),
            b"old"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
