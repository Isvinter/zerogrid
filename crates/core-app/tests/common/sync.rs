//! The world of the tests of a sync round: a Trail (`a`) and a Base (`b`)
//! of the same user in throw-away folders, a real test server, rounds run by
//! hand: the apps start none by themselves.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use core_app::{App, AppKind, SignIn};
use core_storage::{Scope, Storage};
use core_sync::items::{FileRef, Item, ServerItem};
use core_sync::round::{Policy, Report};
use core_sync::store::MAX_FILE_BYTES;
use core_sync::sync_client::SyncClient;
use uuid::Uuid;
use zerogrid_server::Config;
use zerogrid_server::testing::{RunningServer, spawn};

use super::{open, ramp_routing_dir, temp_dir};

pub const PASSWORD: &str = "correct horse";
pub const WIFI: Policy = Policy { large_files: true };
pub const MOBILE: Policy = Policy { large_files: false };

pub fn now_ms() -> i64 {
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    i64::try_from(elapsed.as_millis()).unwrap()
}

pub struct World {
    pub dir: PathBuf,
    pub b_dir: PathBuf,
    pub server: RunningServer,
    pub user: Uuid,
    pub a: App,
    pub b: App,
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
        let _ = std::fs::remove_dir_all(&self.b_dir);
    }
}

/// A Trail (`a`) and a Base (`b`) that are not signed in yet, and a server
/// with `alex`, invited by `code`.
pub struct Unsigned {
    pub dir: PathBuf,
    pub b_dir: PathBuf,
    pub server: RunningServer,
    pub code: String,
    pub a: App,
    pub b: App,
}

impl Unsigned {
    pub fn new(name: &str) -> Unsigned {
        let dir = temp_dir(&format!("sync-store-{name}"));
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("server/library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("server/data")),
            public_url: None,
            apple: None,
            calls: None,
        };
        let server = spawn(config).unwrap();
        let code = server
            .accounts()
            .unwrap()
            .add_user("alex", "Alex", now_ms())
            .unwrap();

        let b_dir = ramp_routing_dir(&format!("sync-store-{name}-b"));
        let b = open(&b_dir);
        // Rounds run by hand only.
        core_app::testing::set_sync_manual(&b, true);
        b.set_account_server(&server.url).unwrap();

        std::fs::create_dir_all(dir.join("a")).unwrap();
        let a = open(&dir.join("a"));
        core_app::testing::set_sync_manual(&a, true);
        a.set_app_kind(AppKind::Trail);
        a.set_account_server(&server.url).unwrap();
        Unsigned {
            dir,
            b_dir,
            server,
            code,
            a,
            b,
        }
    }

    /// Signs in on Base with the invitation, then on Trail; both keep what
    /// they hold.
    pub fn sign_in(self) -> World {
        let Unsigned {
            dir,
            b_dir,
            server,
            code,
            a,
            b,
        } = self;
        let way = SignIn::Invite {
            code,
            password: PASSWORD.into(),
        };
        let user = b.sign_in(way, "Base", true).unwrap().user_id;
        let way = SignIn::Password {
            login: "alex".into(),
            password: PASSWORD.into(),
        };
        a.sign_in(way, "Trail", true).unwrap();
        World {
            dir,
            b_dir,
            server,
            user,
            a,
            b,
        }
    }
}

impl World {
    /// A server with `alex`, signed in on a Trail and on a Base whose region
    /// has a terrain model.
    pub fn new(name: &str) -> World {
        Unsigned::new(name).sign_in()
    }

    pub fn a_dir(&self) -> PathBuf {
        self.dir.join("a")
    }

    pub fn round(&self, app: &App) -> Report {
        self.round_with(app, WIFI, MAX_FILE_BYTES)
    }

    pub fn round_with(&self, app: &App, policy: Policy, max_file_bytes: u64) -> Report {
        core_app::testing::sync_round(app, self.user, policy, max_file_bytes).unwrap()
    }

    /// The database of an app, seen from outside, with alex's entries.
    pub fn storage(dir: &Path, user: Uuid) -> Storage {
        let mut storage = Storage::open(&dir.join("app.sqlite")).unwrap();
        storage.set_scope(Scope::Owner(user));
        storage
    }

    pub fn a_storage(&self) -> Storage {
        World::storage(&self.a_dir(), self.user)
    }

    pub fn b_storage(&self) -> Storage {
        World::storage(&self.b_dir, self.user)
    }

    /// A client with the access of `a`.
    pub fn client(&self) -> SyncClient {
        let row = self.a_storage().account(self.user).unwrap().unwrap();
        SyncClient::new(&row.server, row.token.as_deref().unwrap()).unwrap()
    }

    /// Everything the server has of alex.
    pub fn server_items(&self) -> Vec<ServerItem> {
        let changes = self.client().changes(0).unwrap();
        assert!(!changes.more);
        changes.items
    }

    pub fn server_item(&self, id: Uuid) -> Option<Item> {
        let items = self.server_items().into_iter();
        items.map(|i| i.item).find(|item| item.id == id)
    }

    /// Where the server keeps a complete file of alex.
    pub fn stored(&self, file: &FileRef) -> PathBuf {
        self.dir
            .join("server/data/files")
            .join(self.user.to_string())
            .join(&file.sha256[..2])
            .join(&file.sha256)
    }

    /// The problems stored in the database of `dir` for `item`.
    pub fn problems(dir: &Path, item: Uuid) -> Vec<String> {
        let conn = rusqlite::Connection::open(dir.join("app.sqlite")).unwrap();
        let mut stmt = conn
            .prepare("SELECT reason FROM sync_problems WHERE item_id = ?1")
            .unwrap();
        let rows = stmt.query_map([item], |row| row.get(0)).unwrap();
        rows.collect::<Result<_, _>>().unwrap()
    }

    pub fn requests_since(&self, start: usize) -> Vec<String> {
        self.server.log_lines()[start..].to_vec()
    }

    /// A round of the account `user` on `app`.
    pub fn round_of(&self, app: &App, user: Uuid) -> Report {
        core_app::testing::sync_round(app, user, WIFI, MAX_FILE_BYTES).unwrap()
    }

    /// A second account at the server, `login` named `display`, signed in
    /// on a Base (`one`) and a Trail (`two`) in folders of their own.
    pub fn second_account(&self, login: &str, display: &str) -> Account {
        let code = self
            .server
            .accounts()
            .unwrap()
            .add_user(login, display, now_ms())
            .unwrap();
        let device = |name: &str, kind: AppKind| {
            let dir = self.dir.join(login).join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let app = open(&dir);
            core_app::testing::set_sync_manual(&app, true);
            app.set_app_kind(kind);
            app.set_account_server(&self.server.url).unwrap();
            app
        };
        let one = device("one", AppKind::Base);
        let two = device("two", AppKind::Trail);
        let way = SignIn::Invite {
            code,
            password: PASSWORD.into(),
        };
        let user = one.sign_in(way, "Base", true).unwrap().user_id;
        let way = SignIn::Password {
            login: login.into(),
            password: PASSWORD.into(),
        };
        two.sign_in(way, "Trail", true).unwrap();
        Account { user, one, two }
    }
}

/// Another account of the world: a Base (`one`) and a Trail (`two`).
pub struct Account {
    pub user: Uuid,
    pub one: App,
    pub two: App,
}

/// A round that did nothing.
pub fn quiet() -> Report {
    Report::default()
}

/// Puts `files` into the server's stored entry `id` of the user, as a newer
/// state with the next number.
pub fn put_files_at_the_server(world: &World, id: Uuid, files: serde_json::Value) {
    let path = world.dir.join("server/data/zerogrid.sqlite");
    let conn = rusqlite::Connection::open(path).unwrap();
    let user = world.user;
    conn.execute(
        "UPDATE sync_seq SET last = last + 1 WHERE user_id = ?1",
        [user],
    )
    .unwrap();
    let changed = conn
        .execute(
            "UPDATE items SET files = ?3, updated_at = updated_at + 1000,
                 seq = (SELECT last FROM sync_seq WHERE user_id = ?1)
             WHERE user_id = ?1 AND id = ?2",
            rusqlite::params![user, id, files.to_string()],
        )
        .unwrap();
    assert_eq!(changed, 1);
}

/// Uploads `bytes` as alex's file `sha`, as another device would.
pub fn upload(world: &World, sha: &[u8; 32], bytes: &[u8]) {
    let cancel = std::sync::atomic::AtomicBool::new(false);
    let mut source = std::io::Cursor::new(bytes);
    world
        .client()
        .upload(
            sha,
            bytes.len() as u64,
            &mut source,
            &cancel,
            &mut |_, _| {},
        )
        .unwrap();
}
