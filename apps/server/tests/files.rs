//! The files of users on the server, without HTTP.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use core_sync::items::{FileRef, FileState, Item, PushOutcome, sha_hex};
use rusqlite::{Connection, params};
use serde_json::json;
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::accounts::{Accounts, Caller};
use zerogrid_server::db::Db;
use zerogrid_server::files::{Files, FilesError, KEEP_INCOMING_MS, KEEP_UNUSED_MS, MAX_FILE_BYTES};
use zerogrid_server::items::Items;

const T: i64 = 1_800_000_000_000;

struct Setup {
    dir: TempDir,
    accounts: Accounts,
    items: Items,
    files: Files,
}

impl Setup {
    fn new() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let db: Arc<Db> = Db::open(&data).unwrap();
        Setup {
            accounts: Accounts::new(db.clone()),
            items: Items::new(db.clone()),
            files: Files::new(db, &data),
            dir,
        }
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn caller(&self, login: &str) -> Caller {
        self.accounts.add_user(login, login, T).unwrap();
        let user = self
            .accounts
            .users()
            .unwrap()
            .into_iter()
            .find(|row| row.user.login == login)
            .unwrap()
            .user;
        Caller {
            user,
            device: Uuid::now_v7(),
        }
    }

    /// Writes `bytes` at `offset` like the HTTP layer will.
    fn append(&self, caller: &Caller, sha: [u8; 32], offset: u64, bytes: &[u8]) {
        let (path, allowed) = self.files.append_target(caller, sha, offset).unwrap();
        assert!(bytes.len() as u64 <= allowed);
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .unwrap();
        file.write_all(bytes).unwrap();
    }

    fn upload(&self, caller: &Caller, bytes: &[u8], now_ms: i64) -> [u8; 32] {
        let sha = sha_of(bytes);
        let state = self
            .files
            .begin(caller, sha, bytes.len() as u64, now_ms)
            .unwrap();
        assert_eq!(state.received, 0);
        self.append(caller, sha, 0, bytes);
        self.files.commit(caller, sha, now_ms).unwrap();
        sha
    }

    fn read(&self, caller: &Caller, sha: [u8; 32]) -> Vec<u8> {
        let (mut file, size) = self.files.open(caller, sha).unwrap();
        let mut bytes = Vec::new();
        file.read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes.len() as u64, size);
        bytes
    }

    fn file_path(&self, caller: &Caller, sha: [u8; 32]) -> PathBuf {
        let hex = sha_hex(&sha);
        self.data()
            .join("files")
            .join(caller.user.id.to_string())
            .join(&hex[..2])
            .join(hex)
    }

    fn part_path(&self, caller: &Caller, sha: [u8; 32]) -> PathBuf {
        self.data()
            .join("incoming")
            .join(caller.user.id.to_string())
            .join(format!("{}.part", sha_hex(&sha)))
    }

    fn count(&self, table: &str, caller: &Caller) -> i64 {
        let conn = Connection::open(self.data().join("zerogrid.sqlite")).unwrap();
        conn.query_row(
            &format!("SELECT COUNT(*) FROM {table} WHERE user_id = ?1"),
            params![caller.user.id],
            |r| r.get(0),
        )
        .unwrap()
    }
}

fn sha_of(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

fn bytes(len: usize) -> Vec<u8> {
    (0..len).map(|i| (i % 251) as u8).collect()
}

fn tour(id: u128, at: i64, deleted: bool, sha: [u8; 32], size: u64) -> Item {
    Item {
        kind: "track".into(),
        id: Uuid::from_u128(id),
        parent: None,
        updated_at_ms: at,
        deleted,
        format: 1,
        data: json!({"name": "Round"}),
        files: vec![FileRef {
            role: "points".into(),
            sha256: sha_hex(&sha),
            size,
            present: false,
        }],
    }
}

fn file_count(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    entries
        .map(|e| {
            let e = e.unwrap();
            if e.file_type().unwrap().is_dir() {
                file_count(&e.path())
            } else {
                1
            }
        })
        .sum()
}

#[test]
fn upload_in_two_parts_then_commit() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(25);
    let sha = sha_of(&content);
    let size = content.len() as u64;

    let state = setup.files.begin(&alex, sha, size, T).unwrap();
    assert_eq!(
        state,
        FileState {
            received: 0,
            complete: false
        }
    );
    setup.append(&alex, sha, 0, &content[..10]);
    let state = setup.files.begin(&alex, sha, size, T).unwrap();
    assert_eq!(
        state,
        FileState {
            received: 10,
            complete: false
        }
    );
    let (_, allowed) = setup.files.append_target(&alex, sha, 10).unwrap();
    assert_eq!(allowed, 15);
    setup.append(&alex, sha, 10, &content[10..]);
    setup.files.commit(&alex, sha, T).unwrap();

    assert_eq!(setup.read(&alex, sha), content);
    assert!(setup.file_path(&alex, sha).is_file());
    assert!(!setup.part_path(&alex, sha).exists());
    assert_eq!(setup.count("incoming", &alex), 0);
    let state = setup.files.begin(&alex, sha, size, T).unwrap();
    assert!(state.complete);
    assert_eq!(state.received, size);
    // A second commit of a complete file is fine.
    setup.files.commit(&alex, sha, T).unwrap();
}

#[test]
fn commit_before_the_end_is_incomplete() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(20);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 20, T).unwrap();
    setup.append(&alex, sha, 0, &content[..7]);
    match setup.files.commit(&alex, sha, T) {
        Err(FilesError::Incomplete { received: 7 }) => {}
        other => panic!("not incomplete: {other:?}"),
    }
    // The upload goes on.
    setup.append(&alex, sha, 7, &content[7..]);
    setup.files.commit(&alex, sha, T).unwrap();
    assert_eq!(setup.read(&alex, sha), content);
}

#[test]
fn wrong_bytes_are_refused_and_start_over() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(20);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 20, T).unwrap();
    setup.append(&alex, sha, 0, &[7u8; 20]);
    match setup.files.commit(&alex, sha, T) {
        Err(FilesError::Checksum) => {}
        other => panic!("not a checksum error: {other:?}"),
    }
    assert!(!setup.part_path(&alex, sha).exists());
    assert_eq!(setup.count("incoming", &alex), 0);
    assert_eq!(setup.count("files", &alex), 0);
    assert!(matches!(
        setup.files.open(&alex, sha),
        Err(FilesError::NotFound)
    ));

    let state = setup.files.begin(&alex, sha, 20, T).unwrap();
    assert_eq!(state.received, 0);
    assert!(!state.complete);
}

#[test]
fn wrong_offset_tells_how_far() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(30);
    let sha = sha_of(&content);
    // Two devices of the same user upload the same file: there is one `.part`.
    let laptop = Caller {
        user: alex.user.clone(),
        device: Uuid::now_v7(),
    };
    setup.files.begin(&alex, sha, 30, T).unwrap();
    setup.files.begin(&laptop, sha, 30, T).unwrap();
    setup.append(&alex, sha, 0, &content[..12]);
    match setup.files.append_target(&laptop, sha, 0) {
        Err(FilesError::WrongOffset { received: 12 }) => {}
        other => panic!("not a wrong offset: {other:?}"),
    }
    match setup.files.append_target(&laptop, sha, 20) {
        Err(FilesError::WrongOffset { received: 12 }) => {}
        other => panic!("not a wrong offset: {other:?}"),
    }
    setup.append(&laptop, sha, 12, &content[12..]);
    setup.files.commit(&laptop, sha, T).unwrap();
    assert_eq!(setup.read(&alex, sha), content);
}

#[test]
fn commit_bumps_the_items_that_name_the_file() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(40);
    let sha = sha_of(&content);
    let item = tour(1, T, false, sha, 40);
    assert!(matches!(
        setup
            .items
            .push(&alex, std::slice::from_ref(&item), T)
            .unwrap()
            .outcomes[0],
        PushOutcome::Accepted { seq: 1, .. }
    ));
    let changes = setup.items.changes(&alex, 0, 0).unwrap();
    assert_eq!(changes.next, 1);
    assert!(!changes.items[0].item.files[0].present);

    setup.upload(&alex, &content, T);

    let changes = setup.items.changes(&alex, 1, 0).unwrap();
    assert_eq!(changes.items.len(), 1);
    let again = &changes.items[0];
    assert_eq!(again.seq, 2);
    assert!(again.item.files[0].present);
    let mut unchanged = again.item.clone();
    unchanged.files[0].present = false;
    assert_eq!(unchanged, item);
}

#[test]
fn same_file_twice_is_stored_once() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(16);
    let sha = sha_of(&content);
    setup
        .items
        .push(
            &alex,
            &[tour(1, T, false, sha, 16), tour(2, T, false, sha, 16)],
            T,
        )
        .unwrap();
    setup.upload(&alex, &content, T);

    assert_eq!(setup.count("files", &alex), 1);
    assert_eq!(file_count(&setup.data().join("files")), 1);
    let state = setup.files.begin(&alex, sha, 16, T).unwrap();
    assert!(state.complete);
    let changes = setup.items.changes(&alex, 2, 0).unwrap();
    assert_eq!(changes.items.len(), 2);
    assert!(changes.items.iter().all(|i| i.item.files[0].present));
}

#[test]
fn users_are_apart() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let kim = setup.caller("kim");
    let content = bytes(12);
    let sha = setup.upload(&alex, &content, T);

    assert!(matches!(
        setup.files.open(&kim, sha),
        Err(FilesError::NotFound)
    ));
    assert!(matches!(
        setup.files.append_target(&kim, sha, 0),
        Err(FilesError::NotFound)
    ));
    assert!(matches!(
        setup.files.commit(&kim, sha, T),
        Err(FilesError::NotFound)
    ));
    // kim has to upload it herself.
    let state = setup.files.begin(&kim, sha, 12, T).unwrap();
    assert!(!state.complete);
    // An upload of alex is not kim's either.
    let other = bytes(13);
    let other_sha = sha_of(&other);
    setup.files.begin(&alex, other_sha, 13, T).unwrap();
    assert!(matches!(
        setup.files.append_target(&kim, other_sha, 0),
        Err(FilesError::NotFound)
    ));

    setup.append(&kim, sha, 0, &content);
    setup.files.commit(&kim, sha, T).unwrap();
    assert_eq!(setup.read(&kim, sha), content);
    assert!(setup.file_path(&alex, sha).is_file());
    assert!(setup.file_path(&kim, sha).is_file());
    assert_ne!(setup.file_path(&alex, sha), setup.file_path(&kim, sha));
}

#[test]
fn too_large() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let sha = sha_of(b"big");
    assert!(matches!(
        setup.files.begin(&alex, sha, MAX_FILE_BYTES + 1, T),
        Err(FilesError::TooLarge)
    ));
    assert_eq!(setup.count("incoming", &alex), 0);
    assert!(!setup.part_path(&alex, sha).exists());
}

#[test]
fn other_size_drops_the_old_part() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(20);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 30, T).unwrap();
    setup.append(&alex, sha, 0, &[1u8; 10]);
    let state = setup.files.begin(&alex, sha, 20, T).unwrap();
    assert_eq!(state.received, 0);
    setup.append(&alex, sha, 0, &content);
    setup.files.commit(&alex, sha, T).unwrap();
    assert_eq!(setup.read(&alex, sha), content);
}

#[test]
fn cleanup_after_thirty_days() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let gone = bytes(10);
    let kept = bytes(11);
    let gone_sha = sha_of(&gone);
    let kept_sha = sha_of(&kept);
    setup
        .items
        .push(
            &alex,
            &[
                tour(1, T, false, gone_sha, 10),
                tour(2, T, false, kept_sha, 11),
            ],
            T,
        )
        .unwrap();
    setup.upload(&alex, &gone, T);
    setup.upload(&alex, &kept, T);

    let t = T + 1000;
    setup
        .items
        .push(&alex, &[tour(1, t, true, gone_sha, 10)], t)
        .unwrap();

    setup.files.cleanup(t + KEEP_UNUSED_MS - 1).unwrap();
    assert!(setup.file_path(&alex, gone_sha).is_file());
    assert_eq!(setup.count("files", &alex), 2);

    setup.files.cleanup(t + KEEP_UNUSED_MS).unwrap();
    assert!(!setup.file_path(&alex, gone_sha).exists());
    assert!(matches!(
        setup.files.open(&alex, gone_sha),
        Err(FilesError::NotFound)
    ));
    assert_eq!(setup.count("files", &alex), 1);

    // A file with a living item stays, however long.
    setup.files.cleanup(t + 10 * KEEP_UNUSED_MS).unwrap();
    assert_eq!(setup.read(&alex, kept_sha), kept);

    // A file nobody names is unneeded since its commit.
    let lone = bytes(9);
    let lone_sha = setup.upload(&alex, &lone, t);
    setup.files.cleanup(t + KEEP_UNUSED_MS - 1).unwrap();
    assert!(setup.file_path(&alex, lone_sha).is_file());
    setup.files.cleanup(t + KEEP_UNUSED_MS).unwrap();
    assert!(!setup.file_path(&alex, lone_sha).exists());

    // A file without its row, as after a crash, goes at the next clean-up.
    let stray = setup.file_path(&alex, sha_of(b"stray"));
    std::fs::create_dir_all(stray.parent().unwrap()).unwrap();
    std::fs::write(&stray, b"stray").unwrap();
    setup.files.cleanup(t).unwrap();
    assert!(!stray.exists());
    assert_eq!(setup.read(&alex, kept_sha), kept);
}

#[test]
fn cleanup_drops_stale_incoming() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let old = bytes(10);
    let fresh = bytes(11);
    let old_sha = sha_of(&old);
    let fresh_sha = sha_of(&fresh);
    setup.files.begin(&alex, old_sha, 10, T).unwrap();
    setup.append(&alex, old_sha, 0, &old[..4]);
    setup.files.begin(&alex, fresh_sha, 11, T + 1).unwrap();
    setup.append(&alex, fresh_sha, 0, &fresh[..4]);

    setup.files.cleanup(T + KEEP_INCOMING_MS - 1).unwrap();
    assert!(setup.part_path(&alex, old_sha).is_file());
    assert_eq!(setup.count("incoming", &alex), 2);

    setup.files.cleanup(T + KEEP_INCOMING_MS).unwrap();
    assert!(!setup.part_path(&alex, old_sha).exists());
    assert!(setup.part_path(&alex, fresh_sha).is_file());
    assert_eq!(setup.count("incoming", &alex), 1);
    assert!(matches!(
        setup.files.append_target(&alex, old_sha, 4),
        Err(FilesError::NotFound)
    ));
    let state = setup.files.begin(&alex, old_sha, 10, T).unwrap();
    assert_eq!(state.received, 0);
}

#[test]
fn used_bytes_in_user_rows() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    setup.caller("kim");
    setup.upload(&alex, &bytes(100), T);
    setup.upload(&alex, &bytes(23), T);
    // Begun uploads do not count.
    let sha = sha_of(&bytes(50));
    setup.files.begin(&alex, sha, 50, T).unwrap();
    setup.append(&alex, sha, 0, &bytes(50)[..20]);

    let rows = setup.accounts.users().unwrap();
    let used = |login: &str| {
        rows.iter()
            .find(|r| r.user.login == login)
            .unwrap()
            .used_bytes
    };
    assert_eq!(used("alex"), 123);
    assert_eq!(used("kim"), 0);
}

#[test]
fn two_devices_never_append_at_once() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let laptop = Caller {
        user: alex.user.clone(),
        device: Uuid::now_v7(),
    };
    let content = bytes(30);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 30, T).unwrap();

    // The phone passed the offset check and is still appending.
    let phone = setup.files.claim_append(&alex, sha, 0).unwrap();
    assert_eq!(phone.remaining, 30);
    match setup.files.claim_append(&laptop, sha, 0) {
        Err(FilesError::WrongOffset { received: 0 }) => {}
        other => panic!("laptop could append as well: {other:?}"),
    }
    std::fs::OpenOptions::new()
        .append(true)
        .open(&phone.path)
        .unwrap()
        .write_all(&content[..12])
        .unwrap();
    drop(phone);

    match setup.files.claim_append(&laptop, sha, 0) {
        Err(FilesError::WrongOffset { received: 12 }) => {}
        other => panic!("not a wrong offset: {other:?}"),
    }
    let laptop_turn = setup.files.claim_append(&laptop, sha, 12).unwrap();
    assert_eq!(laptop_turn.remaining, 18);
    drop(laptop_turn);
    setup.append(&laptop, sha, 12, &content[12..]);
    setup.files.commit(&laptop, sha, T).unwrap();
    assert_eq!(setup.read(&alex, sha), content);
}

#[test]
fn begin_again_recreates_a_missing_part() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(20);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 20, T).unwrap();
    // A crash between creating the row and the file, or a hand that removed it.
    std::fs::remove_file(setup.part_path(&alex, sha)).unwrap();

    let state = setup.files.begin(&alex, sha, 20, T).unwrap();
    assert_eq!(state.received, 0);
    assert!(setup.part_path(&alex, sha).is_file());
    setup.append(&alex, sha, 0, &content);
    setup.files.commit(&alex, sha, T).unwrap();
    assert_eq!(setup.read(&alex, sha), content);
}

#[test]
fn failed_check_keeps_an_upload_begun_again_meanwhile() {
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(20);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 20, T).unwrap();
    setup.append(&alex, sha, 0, &[7u8; 20]);
    // While the wrong bytes are hashed, another device begins the upload with
    // another size.
    let again = alex.clone();
    setup.files.after_commit_check(move |files| {
        files.begin(&again, sha, 21, T).unwrap();
    });
    match setup.files.commit(&alex, sha, T) {
        Err(FilesError::Checksum) => {}
        other => panic!("not a checksum error: {other:?}"),
    }
    assert!(setup.part_path(&alex, sha).is_file());
    assert_eq!(setup.count("incoming", &alex), 1);
    let (_, remaining) = setup.files.append_target(&alex, sha, 0).unwrap();
    assert_eq!(remaining, 21);
}

#[cfg(unix)]
#[test]
fn a_failed_claim_leaves_the_upload_free() {
    use std::os::unix::fs::PermissionsExt;
    let setup = Setup::new();
    let alex = setup.caller("alex");
    let content = bytes(20);
    let sha = sha_of(&content);
    setup.files.begin(&alex, sha, 20, T).unwrap();
    // The length of the part cannot be read for a moment.
    let dir = setup.part_path(&alex, sha).parent().unwrap().to_path_buf();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let failed = setup.files.claim_append(&alex, sha, 0);
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(failed, Err(FilesError::Io(_))), "{failed:?}");

    let claim = setup.files.claim_append(&alex, sha, 0).unwrap();
    assert_eq!(claim.remaining, 20);
    drop(claim);
    setup.append(&alex, sha, 0, &content);
    setup.files.commit(&alex, sha, T).unwrap();
    assert_eq!(setup.read(&alex, sha), content);
}
