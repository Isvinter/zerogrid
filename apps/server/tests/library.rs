#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use zerogrid_server::library::{Library, LibraryError, Received};

const DAY: Duration = Duration::from_secs(24 * 3600);
const KEEP_OLD: Duration = DAY;
const V1: &str = "202612010000";
const V2: &str = "202612020000";

const BASEMAP: &[u8] = b"basemap bytes of the test package";
const DEM: &[u8] = b"elevation";

/// A fresh, empty directory for one test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("zg-server-lib-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn sha256_hex(data: &[u8]) -> String {
    Sha256::digest(data)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// A valid manifest with real checksums for `files`.
fn package(id: &str, version: &str, files: &[(&str, &[u8])]) -> Vec<u8> {
    let list: Vec<Value> = files
        .iter()
        .map(|(name, data)| json!({"name": name, "size": data.len(), "sha256": sha256_hex(data)}))
        .collect();
    let size: usize = files.iter().map(|(_, data)| data.len()).sum();
    let manifest = json!({
        "format": 1, "id": id, "name": format!("Region {id}"),
        "bbox": [11.54, 47.57, 11.56, 47.58], "version": version,
        "attribution": ["© OpenStreetMap-Mitwirkende (ODbL)"],
        "template": "outdoor", "files": list, "size": size,
    });
    serde_json::to_vec_pretty(&manifest).unwrap()
}

fn mini(version: &str) -> Vec<u8> {
    package(
        "mini",
        version,
        &[("basemap.pmtiles", BASEMAP), ("dem.pmtiles", DEM)],
    )
}

fn open(root: &Path, now: SystemTime) -> Library {
    Library::open(root, KEEP_OLD, 0, now).unwrap()
}

/// Appends `data` to upload file `name` at `offset`, as the HTTP layer will.
fn append(lib: &Library, version: &str, name: &str, offset: u64, data: &[u8]) {
    let (path, remaining) = lib.upload_target("mini", version, name, offset).unwrap();
    assert!(data.len() as u64 <= remaining);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    file.write_all(data).unwrap();
}

/// Uploads and commits package `mini` in `version`.
fn publish(lib: &Library, version: &str, now: SystemTime) {
    lib.begin_upload(&mini(version), now).unwrap();
    append(lib, version, "basemap.pmtiles", 0, BASEMAP);
    append(lib, version, "dem.pmtiles", 0, DEM);
    lib.commit("mini", version, now).unwrap();
}

fn catalog(lib: &Library) -> Value {
    serde_json::from_slice(&lib.catalog_json().unwrap()).unwrap()
}

/// `(id, version, path)` of every catalog entry.
fn entries(lib: &Library) -> Vec<(String, String, String)> {
    catalog(lib)["regions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| {
            let s = |k: &str| e[k].as_str().unwrap().to_string();
            (s("id"), s("version"), s("path"))
        })
        .collect()
}

fn listed(version: &str) -> Vec<(String, String, String)> {
    vec![(
        "mini".into(),
        version.into(),
        format!("packages/mini/{version}"),
    )]
}

fn received(list: &[Received]) -> Vec<(&str, u64)> {
    list.iter().map(|r| (r.name.as_str(), r.received)).collect()
}

fn unix(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn secs(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH).unwrap().as_secs()
}

#[test]
fn library_is_send_and_sync() {
    fn check<T: Send + Sync>() {}
    check::<Library>();
}

#[test]
fn empty_library_has_empty_catalog() {
    let root = temp_dir("empty");
    let lib = open(&root, SystemTime::now());
    assert_eq!(catalog(&lib), json!({"format": 1, "regions": []}));
    assert!(root.join("packages").is_dir());
    assert!(root.join("uploads").is_dir());
    assert!(lib.free_bytes().unwrap() > 0);
}

#[test]
fn committed_upload_appears_in_catalog() {
    let root = temp_dir("commit");
    let lib = open(&root, SystemTime::now());
    publish(&lib, V1, SystemTime::now());

    assert_eq!(entries(&lib), listed(V1));
    let cat = catalog(&lib);
    let entry = &cat["regions"][0];
    assert_eq!(entry["size"], BASEMAP.len() + DEM.len());
    assert_eq!(entry["template"], "outdoor");

    let (path, len) = lib.package_file("mini", V1, "manifest.json").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), mini(V1));
    assert_eq!(len, mini(V1).len() as u64);
    let (path, len) = lib.package_file("mini", V1, "basemap.pmtiles").unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), BASEMAP);
    assert_eq!(len, BASEMAP.len() as u64);

    // The catalog on disk says the same, and the upload is gone.
    let on_disk: Value =
        serde_json::from_slice(&std::fs::read(root.join("catalog.json")).unwrap()).unwrap();
    assert_eq!(on_disk, cat);
    assert!(!root.join("uploads/mini").exists());
}

#[test]
fn upload_resumes_after_reopen() {
    let root = temp_dir("resume");
    let now = SystemTime::now();
    let lib = open(&root, now);
    let (manifest, got) = lib.begin_upload(&mini(V1), now).unwrap();
    assert_eq!(manifest.version, V1);
    assert_eq!(
        received(&got),
        vec![("basemap.pmtiles", 0), ("dem.pmtiles", 0)]
    );
    let half = BASEMAP.len() / 2;
    append(&lib, V1, "basemap.pmtiles", 0, &BASEMAP[..half]);
    drop(lib);

    let lib = open(&root, now);
    let (_, got) = lib.begin_upload(&mini(V1), now).unwrap();
    assert_eq!(
        received(&got),
        vec![("basemap.pmtiles", half as u64), ("dem.pmtiles", 0)]
    );
    append(&lib, V1, "basemap.pmtiles", half as u64, &BASEMAP[half..]);
    append(&lib, V1, "dem.pmtiles", 0, DEM);
    lib.commit("mini", V1, now).unwrap();
    assert_eq!(entries(&lib), listed(V1));
}

#[test]
fn wrong_offset_reports_received() {
    let root = temp_dir("offset");
    let lib = open(&root, SystemTime::now());
    lib.begin_upload(&mini(V1), SystemTime::now()).unwrap();
    append(&lib, V1, "basemap.pmtiles", 0, &BASEMAP[..5]);
    for offset in [0, 4, 6, 1000] {
        match lib.upload_target("mini", V1, "basemap.pmtiles", offset) {
            Err(LibraryError::WrongOffset { received: 5 }) => {}
            other => panic!("offset {offset}: {other:?}"),
        }
    }
    let (_, remaining) = lib.upload_target("mini", V1, "basemap.pmtiles", 5).unwrap();
    assert_eq!(remaining, BASEMAP.len() as u64 - 5);
    assert!(matches!(
        lib.upload_target("mini", V1, "outdoor.pmtiles", 0),
        Err(LibraryError::UnknownFile)
    ));
    assert!(matches!(
        lib.upload_target("mini", V2, "basemap.pmtiles", 0),
        Err(LibraryError::UnknownUpload)
    ));
    assert!(matches!(
        lib.upload_target("other", V1, "basemap.pmtiles", 0),
        Err(LibraryError::UnknownUpload)
    ));
}

#[test]
fn complete_file_allows_no_more_bytes() {
    let root = temp_dir("complete");
    let lib = open(&root, SystemTime::now());
    lib.begin_upload(&mini(V1), SystemTime::now()).unwrap();
    append(&lib, V1, "dem.pmtiles", 0, DEM);
    let (_, remaining) = lib
        .upload_target("mini", V1, "dem.pmtiles", DEM.len() as u64)
        .unwrap();
    assert_eq!(remaining, 0);
}

#[test]
fn upload_file_has_one_writer_at_a_time() {
    let root = temp_dir("one-writer");
    let lib = open(&root, SystemTime::now());
    let guard = lib.claim_upload_file("mini", V1, "dem.pmtiles").unwrap();
    assert!(matches!(
        lib.claim_upload_file("mini", V1, "dem.pmtiles"),
        Err(LibraryError::UploadBusy)
    ));
    // Other files are free.
    drop(
        lib.claim_upload_file("mini", V1, "basemap.pmtiles")
            .unwrap(),
    );
    drop(guard);
    assert!(lib.claim_upload_file("mini", V1, "dem.pmtiles").is_ok());
}

#[test]
fn overlong_file_is_rejected_and_deleted_by_commit() {
    let root = temp_dir("overlong");
    let now = SystemTime::now();
    let lib = open(&root, now);
    lib.begin_upload(&mini(V1), now).unwrap();
    append(&lib, V1, "dem.pmtiles", 0, DEM);
    let part = root.join(format!("uploads/mini/{V1}/basemap.pmtiles.part"));
    std::fs::write(&part, [BASEMAP, b"more"].concat()).unwrap();
    match lib.commit("mini", V1, now) {
        Err(LibraryError::FilesRejected(files)) => assert_eq!(files, ["basemap.pmtiles"]),
        other => panic!("{other:?}"),
    }
    assert!(!part.exists());
    append(&lib, V1, "basemap.pmtiles", 0, BASEMAP);
    lib.commit("mini", V1, now).unwrap();
}

#[test]
fn bad_checksum_is_rejected_and_file_deleted() {
    let root = temp_dir("checksum");
    let now = SystemTime::now();
    let lib = open(&root, now);
    lib.begin_upload(&mini(V1), now).unwrap();
    let mut wrong = BASEMAP.to_vec();
    wrong[0] ^= 1;
    append(&lib, V1, "basemap.pmtiles", 0, &wrong);
    append(&lib, V1, "dem.pmtiles", 0, DEM);
    match lib.commit("mini", V1, now) {
        Err(LibraryError::FilesRejected(names)) => assert_eq!(names, ["basemap.pmtiles"]),
        other => panic!("{other:?}"),
    }
    assert_eq!(entries(&lib), vec![]);

    // The upload stays open: only the broken file has to come again.
    let (_, got) = lib.begin_upload(&mini(V1), now).unwrap();
    assert_eq!(
        received(&got),
        vec![("basemap.pmtiles", 0), ("dem.pmtiles", DEM.len() as u64)]
    );
    append(&lib, V1, "basemap.pmtiles", 0, BASEMAP);
    lib.commit("mini", V1, now).unwrap();
    assert_eq!(entries(&lib), listed(V1));
}

#[test]
fn incomplete_upload_cannot_be_committed() {
    let root = temp_dir("incomplete");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    lib.begin_upload(&mini(V2), now).unwrap();
    append(&lib, V2, "basemap.pmtiles", 0, &BASEMAP[..3]);
    match lib.commit("mini", V2, now) {
        Err(LibraryError::FilesRejected(names)) => {
            assert_eq!(names, ["basemap.pmtiles", "dem.pmtiles"])
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(entries(&lib), listed(V1));
    // Incomplete files are kept for resuming.
    let (_, got) = lib.begin_upload(&mini(V2), now).unwrap();
    assert_eq!(
        received(&got),
        vec![("basemap.pmtiles", 3), ("dem.pmtiles", 0)]
    );
    assert!(matches!(
        lib.commit("mini", "202612090000", now),
        Err(LibraryError::UnknownUpload)
    ));
}

/// Aborted and begun again with the same manifest while the checksums ran:
/// the upload directory then holds no files, and nothing may be listed.
#[test]
fn upload_begun_again_during_commit_is_not_published_empty() {
    let root = temp_dir("begun-again");
    let now = SystemTime::now();
    let lib = open(&root, now);
    lib.begin_upload(&mini(V1), now).unwrap();
    append(&lib, V1, "basemap.pmtiles", 0, BASEMAP);
    append(&lib, V1, "dem.pmtiles", 0, DEM);
    lib.after_commit_check(move |lib| {
        lib.abort_upload("mini", V1).unwrap();
        lib.begin_upload(&mini(V1), now).unwrap();
    });
    match lib.commit("mini", V1, now) {
        Err(LibraryError::FilesRejected(names)) => {
            assert_eq!(names, ["basemap.pmtiles", "dem.pmtiles"])
        }
        other => panic!("{other:?}"),
    }
    assert!(entries(&lib).is_empty());
    assert!(!root.join("packages/mini").join(V1).exists());
    // The upload is still there to be sent again, and then publishes.
    let (_, got) = lib.begin_upload(&mini(V1), now).unwrap();
    assert_eq!(
        received(&got),
        vec![("basemap.pmtiles", 0), ("dem.pmtiles", 0)]
    );
    append(&lib, V1, "basemap.pmtiles", 0, BASEMAP);
    append(&lib, V1, "dem.pmtiles", 0, DEM);
    lib.commit("mini", V1, now).unwrap();
    assert_eq!(entries(&lib), listed(V1));
}

#[test]
fn new_version_replaces_old_and_old_stays_readable_for_24h() {
    let root = temp_dir("replace");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    publish(&lib, V2, now);
    assert_eq!(entries(&lib), listed(V2));

    let stamp =
        std::fs::read_to_string(root.join("packages/mini").join(V1).join(".retired")).unwrap();
    assert_eq!(stamp.trim(), secs(now).to_string());
    assert!(
        !root
            .join("packages/mini")
            .join(V2)
            .join(".retired")
            .exists()
    );

    // The old version is still served, the mark never.
    let (path, _) = lib.package_file("mini", V1, "basemap.pmtiles").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), BASEMAP);
    assert!(lib.package_file("mini", V1, "manifest.json").is_some());
    assert!(lib.package_file("mini", V1, ".retired").is_none());

    lib.cleanup(now + KEEP_OLD - Duration::from_secs(60))
        .unwrap();
    assert!(lib.package_file("mini", V1, "basemap.pmtiles").is_some());
}

#[test]
fn retired_version_is_deleted_after_24h_not_before() {
    let root = temp_dir("retire");
    let now = unix(secs(SystemTime::now()));
    let lib = open(&root, now);
    publish(&lib, V1, now);
    publish(&lib, V2, now);
    let old = root.join("packages/mini").join(V1);

    lib.cleanup(now + KEEP_OLD - Duration::from_secs(60))
        .unwrap();
    assert!(old.is_dir());
    lib.cleanup(now + KEEP_OLD).unwrap();
    assert!(!old.exists());
    assert!(lib.package_file("mini", V1, "basemap.pmtiles").is_none());
    assert!(lib.package_file("mini", V2, "basemap.pmtiles").is_some());
    assert_eq!(entries(&lib), listed(V2));
}

#[test]
fn retired_stamp_in_the_future_is_reset_not_deleted() {
    let root = temp_dir("future");
    let now = unix(secs(SystemTime::now()));
    let lib = open(&root, now);
    publish(&lib, V1, now);
    lib.remove_package("mini", now).unwrap();
    let dir = root.join("packages/mini").join(V1);
    // The clock was wrong when the version was retired.
    std::fs::write(dir.join(".retired"), (secs(now) + 400 * 86400).to_string()).unwrap();

    lib.cleanup(now + 2 * DAY).unwrap();
    assert!(dir.is_dir());
    let stamp = std::fs::read_to_string(dir.join(".retired")).unwrap();
    assert_eq!(stamp.trim(), secs(now + 2 * DAY).to_string());

    lib.cleanup(now + 3 * DAY - Duration::from_secs(1)).unwrap();
    assert!(dir.is_dir());
    lib.cleanup(now + 3 * DAY).unwrap();
    assert!(!dir.exists());
    assert!(!root.join("packages/mini").exists());
}

#[test]
fn removed_package_leaves_catalog_at_once() {
    let root = temp_dir("remove");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    lib.remove_package("mini", now).unwrap();
    assert_eq!(entries(&lib), vec![]);
    // The files follow after keep_old.
    assert!(lib.package_file("mini", V1, "dem.pmtiles").is_some());
    assert!(matches!(
        lib.remove_package("mini", now),
        Err(LibraryError::UnknownPackage)
    ));
    assert!(matches!(
        lib.remove_package("../x", now),
        Err(LibraryError::UnknownPackage)
    ));
    // Stays out after reopening.
    drop(lib);
    let lib = open(&root, now);
    assert_eq!(entries(&lib), vec![]);
}

#[test]
fn stale_upload_is_deleted_after_seven_days() {
    let root = temp_dir("stale");
    let now = SystemTime::now();
    let lib = open(&root, now);
    lib.begin_upload(&mini(V1), now).unwrap();
    append(&lib, V1, "basemap.pmtiles", 0, &BASEMAP[..4]);
    let upload = root.join("uploads/mini");

    lib.cleanup(now + 6 * DAY).unwrap();
    assert!(upload.join(V1).is_dir());
    lib.cleanup(now + 8 * DAY).unwrap();
    assert!(!upload.exists());
    assert!(matches!(
        lib.upload_target("mini", V1, "basemap.pmtiles", 0),
        Err(LibraryError::UnknownUpload)
    ));
}

#[test]
fn catalog_is_rebuilt_when_missing_or_garbage() {
    let root = temp_dir("rebuild");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    publish(&lib, V2, now);
    // A second region, removed again: must not come back.
    lib.begin_upload(&package("gone", V1, &[("dem.pmtiles", DEM)]), now)
        .unwrap();
    let (path, _) = lib.upload_target("gone", V1, "dem.pmtiles", 0).unwrap();
    std::fs::write(path, DEM).unwrap();
    lib.commit("gone", V1, now).unwrap();
    lib.remove_package("gone", now).unwrap();
    // A version with a broken manifest is skipped.
    let broken = root.join("packages/mini/202612090000");
    std::fs::create_dir_all(&broken).unwrap();
    std::fs::write(broken.join("manifest.json"), b"{").unwrap();
    drop(lib);

    std::fs::remove_file(root.join("catalog.json")).unwrap();
    let lib = open(&root, now);
    assert_eq!(entries(&lib), listed(V2));
    assert!(root.join("catalog.json").is_file());
    drop(lib);

    std::fs::write(root.join("catalog.json"), b"not json").unwrap();
    let lib = open(&root, now);
    assert_eq!(entries(&lib), listed(V2));
}

#[test]
fn crash_between_move_and_catalog_is_healed_on_open() {
    let root = temp_dir("crash");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    lib.begin_upload(&mini(V2), now).unwrap();
    append(&lib, V2, "basemap.pmtiles", 0, BASEMAP);
    append(&lib, V2, "dem.pmtiles", 0, DEM);
    drop(lib);

    // What commit does before it writes the catalog.
    let upload = root.join("uploads/mini").join(V2);
    for name in ["basemap.pmtiles", "dem.pmtiles"] {
        std::fs::rename(upload.join(format!("{name}.part")), upload.join(name)).unwrap();
    }
    std::fs::rename(&upload, root.join("packages/mini").join(V2)).unwrap();

    let lib = open(&root, now);
    assert_eq!(entries(&lib), listed(V2));
    // The version it replaced is retired like after a normal commit.
    assert!(
        root.join("packages/mini")
            .join(V1)
            .join(".retired")
            .is_file()
    );
}

#[test]
fn catalog_naming_a_missing_version_is_rebuilt() {
    let root = temp_dir("missing");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    publish(&lib, V2, now);
    drop(lib);
    std::fs::remove_dir_all(root.join("packages/mini").join(V2)).unwrap();
    // V1 is retired, so nothing is left to offer.
    let lib = open(&root, now);
    assert_eq!(entries(&lib), vec![]);
}

#[test]
fn same_version_again_is_already_published() {
    let root = temp_dir("again");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    assert!(matches!(
        lib.begin_upload(&mini(V1), now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: true
        })
    ));
    let other = package("mini", V1, &[("dem.pmtiles", DEM)]);
    assert!(matches!(
        lib.begin_upload(&other, now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: false
        })
    ));
    assert!(!root.join("uploads/mini").exists());
}

#[test]
fn other_version_discards_running_upload() {
    let root = temp_dir("discard");
    let now = SystemTime::now();
    let lib = open(&root, now);
    lib.begin_upload(&mini(V1), now).unwrap();
    append(&lib, V1, "basemap.pmtiles", 0, &BASEMAP[..4]);
    lib.begin_upload(&mini(V2), now).unwrap();
    assert!(!root.join("uploads/mini").join(V1).exists());
    assert!(matches!(
        lib.upload_target("mini", V1, "basemap.pmtiles", 4),
        Err(LibraryError::UnknownUpload)
    ));

    // Same version with another manifest starts afresh too.
    append(&lib, V2, "dem.pmtiles", 0, DEM);
    let changed = package("mini", V2, &[("dem.pmtiles", DEM), ("slope.pmtiles", b"s")]);
    let (_, got) = lib.begin_upload(&changed, now).unwrap();
    assert_eq!(
        received(&got),
        vec![("dem.pmtiles", 0), ("slope.pmtiles", 0)]
    );

    lib.abort_upload("mini", V2).unwrap();
    assert!(!root.join("uploads/mini").exists());
    assert!(matches!(
        lib.abort_upload("mini", V2),
        Err(LibraryError::UnknownUpload)
    ));
}

#[test]
fn manifest_naming_a_file_twice_or_manifest_json_is_invalid() {
    let root = temp_dir("names");
    let lib = open(&root, SystemTime::now());
    let invalid = |json: &[u8]| {
        matches!(
            lib.begin_upload(json, SystemTime::now()),
            Err(LibraryError::InvalidManifest(_))
        )
    };
    assert!(invalid(&package(
        "mini",
        V1,
        &[("dem.pmtiles", DEM), ("dem.pmtiles", DEM)]
    )));
    assert!(invalid(&package("mini", V1, &[("manifest.json", DEM)])));
    // Size must be the sum of the files.
    let mut wrong: Value = serde_json::from_slice(&mini(V1)).unwrap();
    wrong["size"] = json!(1);
    assert!(invalid(&serde_json::to_vec(&wrong).unwrap()));
    // An empty file would never be sent, so the upload could not end.
    assert!(invalid(&package(
        "mini",
        V1,
        &[("basemap.pmtiles", BASEMAP), ("dem.pmtiles", b"")]
    )));
    assert!(invalid(b"not json"));
    assert!(invalid(&[0xff, 0xfe]));
    assert!(!root.join("uploads/mini").exists());
}

#[test]
fn version_with_slash_or_dots_is_invalid() {
    let root = temp_dir("version");
    let lib = open(&root, SystemTime::now());
    for version in ["../x", "a/b", "1.2", "..", "", "A1"] {
        assert!(
            matches!(
                lib.begin_upload(&mini(version), SystemTime::now()),
                Err(LibraryError::InvalidManifest(_))
            ),
            "{version:?}"
        );
    }
    assert_eq!(std::fs::read_dir(root.join("uploads")).unwrap().count(), 0);
}

#[test]
fn package_file_refuses_unlisted_names() {
    let root = temp_dir("unlisted");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    publish(&lib, V2, now);
    std::fs::write(root.join("packages/mini").join(V2).join("x.part"), b"x").unwrap();
    for name in [".retired", "../x", "x.part", "outdoor.pmtiles", "", "."] {
        assert!(lib.package_file("mini", V1, name).is_none(), "{name:?}");
        assert!(lib.package_file("mini", V2, name).is_none(), "{name:?}");
    }
    assert!(lib.package_file("mini", "..", "manifest.json").is_none());
    assert!(lib.package_file("..", V1, "manifest.json").is_none());
    assert!(
        lib.package_file("mini", "202612090000", "manifest.json")
            .is_none()
    );
}

#[test]
fn too_little_space_is_refused() {
    let root = temp_dir("space");
    let lib = Library::open(&root, KEEP_OLD, u64::MAX, SystemTime::now()).unwrap();
    match lib.begin_upload(&mini(V1), SystemTime::now()) {
        Err(LibraryError::NoSpace {
            needed_bytes,
            free_bytes,
        }) => assert!(needed_bytes > free_bytes),
        other => panic!("{other:?}"),
    }
    assert!(!root.join("uploads/mini").exists());
}

#[test]
fn retired_version_with_same_manifest_is_listed_again() {
    let root = temp_dir("relist");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    publish(&lib, V2, now);
    assert!(matches!(
        lib.begin_upload(&mini(V1), now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: true
        })
    ));
    assert_eq!(entries(&lib), listed(V1));
    assert!(
        !root
            .join("packages/mini")
            .join(V1)
            .join(".retired")
            .exists()
    );
    assert!(
        root.join("packages/mini")
            .join(V2)
            .join(".retired")
            .is_file()
    );
    assert!(!root.join("uploads/mini").exists());

    // Also after removing the region.
    lib.remove_package("mini", now).unwrap();
    assert!(matches!(
        lib.begin_upload(&mini(V1), now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: true
        })
    ));
    assert_eq!(entries(&lib), listed(V1));
    drop(lib);
    assert_eq!(entries(&open(&root, now)), listed(V1));
}

#[test]
fn retired_version_with_other_manifest_waits_for_cleanup() {
    let root = temp_dir("reuse");
    let now = unix(secs(SystemTime::now()));
    let lib = open(&root, now);
    publish(&lib, V1, now);
    lib.remove_package("mini", now).unwrap();
    let other = package("mini", V1, &[("dem.pmtiles", b"other elevation")]);
    assert!(matches!(
        lib.begin_upload(&other, now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: false
        })
    ));
    assert_eq!(entries(&lib), vec![]);
    assert!(!root.join("uploads/mini").exists());
    let (path, _) = lib.package_file("mini", V1, "dem.pmtiles").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), DEM);

    lib.cleanup(now + KEEP_OLD).unwrap();
    lib.begin_upload(&other, now + KEEP_OLD).unwrap();
    append(&lib, V1, "dem.pmtiles", 0, b"other elevation");
    lib.commit("mini", V1, now + KEEP_OLD).unwrap();
    assert_eq!(entries(&lib), listed(V1));
    let (path, _) = lib.package_file("mini", V1, "dem.pmtiles").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), b"other elevation");
}

/// Puts an upload of `files` with manifest `manifest` in place by hand, as if
/// it had been begun before the version got its retired copy.
fn hand_made_upload(root: &Path, manifest: &[u8], files: &[(&str, &[u8])]) {
    let dir = root.join("uploads/mini").join(V1);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manifest.json"), manifest).unwrap();
    for (name, data) in files {
        std::fs::write(dir.join(format!("{name}.part")), data).unwrap();
    }
}

#[test]
fn commit_never_replaces_a_retired_copy() {
    let root = temp_dir("commit-retired");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    lib.remove_package("mini", now).unwrap();

    let files: &[(&str, &[u8])] = &[("dem.pmtiles", b"other elevation")];
    hand_made_upload(&root, &package("mini", V1, files), files);
    assert!(matches!(
        lib.commit("mini", V1, now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: false
        })
    ));
    assert_eq!(entries(&lib), vec![]);
    let (path, _) = lib.package_file("mini", V1, "dem.pmtiles").unwrap();
    assert_eq!(std::fs::read(path).unwrap(), DEM);

    let files: &[(&str, &[u8])] = &[("basemap.pmtiles", BASEMAP), ("dem.pmtiles", DEM)];
    std::fs::remove_dir_all(root.join("uploads/mini")).unwrap();
    hand_made_upload(&root, &mini(V1), files);
    assert!(matches!(
        lib.commit("mini", V1, now),
        Err(LibraryError::AlreadyPublished {
            same_manifest: true
        })
    ));
    assert_eq!(entries(&lib), listed(V1));
    assert!(!root.join("uploads/mini").exists());
}

#[test]
fn version_with_truncated_file_is_not_listed_on_open() {
    let root = temp_dir("truncated");
    let now = SystemTime::now();
    let lib = open(&root, now);
    publish(&lib, V1, now);
    drop(lib);
    let file = root.join("packages/mini").join(V1).join("basemap.pmtiles");
    std::fs::write(&file, &BASEMAP[..3]).unwrap();
    let lib = open(&root, now);
    assert_eq!(entries(&lib), vec![]);
    assert!(
        root.join("packages/mini")
            .join(V1)
            .join(".retired")
            .is_file()
    );
}
