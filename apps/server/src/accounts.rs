//! Users, invites and devices, stored in SQLite.
//!
//! Everything is synchronous and takes the time as an argument, so tests can
//! set the clock. Only hashes are stored: Argon2id of passwords, SHA-256 of
//! device tokens and codes. Nothing in here puts a secret into an error or a
//! `Debug` output.

use std::path::Path;
use std::sync::{Arc, MutexGuard};

use argon2::password_hash::phc::PasswordHash;
use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use core_sync::text::{
    CODE_ALPHABET, CODE_LEN, normalize_code, normalize_login, normalize_name, normalize_password,
};
use core_sync::wire::{
    AppKind, ChangePassword, Contact, DeviceCode, DeviceInfo, Login, Me, NewDevice,
    RedeemDeviceCode, RedeemInvite, Session, UserInfo,
};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::db::{Db, DbError};

/// How long an invite code can be redeemed.
pub const INVITE_VALID_MS: i64 = 7 * 24 * 3600 * 1000;
/// How long a device code can be redeemed.
pub const DEVICE_CODE_VALID_MS: i64 = 10 * 60 * 1000;

/// Argon2id cost: memory in KiB, passes, lanes.
const ARGON_MEMORY_KIB: u32 = 19456;
const ARGON_PASSES: u32 = 2;
const ARGON_LANES: u32 = 1;
const SALT_LEN: usize = 16;
/// `last_seen` is written at most this often per device.
const LAST_SEEN_STEP_MS: i64 = 60_000;
/// Hashed for a login name that does not exist, so it takes as long as a real one.
const DUMMY_PASSWORD: &str = "no such user, same effort";

/// What can go wrong. No variant holds a password, token or code.
#[derive(Debug, thiserror::Error)]
pub enum AccountsError {
    #[error("invalid login name")]
    InvalidLogin,
    #[error("invalid name")]
    InvalidName,
    #[error("login name already taken")]
    LoginTaken,
    #[error("unknown user")]
    UnknownUser,
    #[error("password too weak")]
    WeakPassword,
    #[error("wrong login or password")]
    WrongCredentials,
    #[error("invalid code")]
    InvalidCode,
    #[error("code expired or already used")]
    ExpiredCode,
    #[error("unauthorized")]
    Unauthorized,
    #[error("account disabled")]
    Disabled,
    #[error("unknown device")]
    UnknownDevice,
    /// No system randomness, or the password hash could not be computed.
    #[error("no system randomness or hash failure")]
    Random,
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("database error: {0}")]
    Db(#[from] rusqlite::Error),
    #[error("database schema {found} is newer than this program knows ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },
}

impl From<DbError> for AccountsError {
    fn from(e: DbError) -> Self {
        match e {
            DbError::Io(e) => AccountsError::Io(e),
            DbError::Sql(e) => AccountsError::Db(e),
            DbError::TooNew { found, supported } => {
                AccountsError::SchemaTooNew { found, supported }
            }
        }
    }
}

/// Who a request comes from, as returned by `authenticate`.
#[derive(Debug, Clone, PartialEq)]
pub struct Caller {
    pub user: UserInfo,
    pub device: Uuid,
}

/// A user as the operator sees them.
#[derive(Debug, Clone, PartialEq)]
pub struct UserRow {
    pub user: UserInfo,
    pub disabled: bool,
    pub devices: u32,
    pub password_set: bool,
    /// Sum of the sizes of the user's complete files.
    pub used_bytes: u64,
}

/// Users and devices in the server's database.
pub struct Accounts {
    db: Arc<Db>,
}

type Result<T> = std::result::Result<T, AccountsError>;

fn sha256(text: &str) -> [u8; 32] {
    Sha256::digest(text.as_bytes()).into()
}

fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0u8; N];
    getrandom::fill(&mut bytes).map_err(|_| AccountsError::Random)?;
    Ok(bytes)
}

/// 12 characters of the code alphabet.
fn new_code() -> Result<String> {
    let bytes = random_bytes::<CODE_LEN>()?;
    Ok(bytes
        .iter()
        .map(|b| char::from(CODE_ALPHABET[usize::from(b & 31)]))
        .collect())
}

fn argon2() -> Result<Argon2<'static>> {
    let params = Params::new(ARGON_MEMORY_KIB, ARGON_PASSES, ARGON_LANES, None)
        .map_err(|_| AccountsError::Random)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// The PHC text of an Argon2id hash of the normalized password.
fn hash_password(password: &str) -> Result<String> {
    let salt = random_bytes::<SALT_LEN>()?;
    let hash = argon2()?
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map_err(|_| AccountsError::Random)?;
    Ok(hash.to_string())
}

fn password_matches(password: &str, stored: &str) -> bool {
    let (Ok(hash), Ok(argon)) = (PasswordHash::new(stored), argon2()) else {
        return false;
    };
    argon.verify_password(password.as_bytes(), &hash).is_ok()
}

/// A wrong login always costs one hash, whatever the reason.
fn burn_hash() -> AccountsError {
    let _ = hash_password(DUMMY_PASSWORD);
    AccountsError::WrongCredentials
}

fn app_text(app: AppKind) -> &'static str {
    match app {
        AppKind::Base => "base",
        AppKind::Trail => "trail",
        AppKind::Sky => "sky",
    }
}

fn app_from_text(text: &str) -> Option<AppKind> {
    match text {
        "base" => Some(AppKind::Base),
        "trail" => Some(AppKind::Trail),
        "sky" => Some(AppKind::Sky),
        _ => None,
    }
}

fn app_column(row: &rusqlite::Row<'_>, index: usize) -> rusqlite::Result<AppKind> {
    let text: String = row.get(index)?;
    app_from_text(&text).ok_or(rusqlite::Error::InvalidColumnType(
        index,
        "app".into(),
        rusqlite::types::Type::Text,
    ))
}

fn user_info(row: &rusqlite::Row<'_>) -> rusqlite::Result<UserInfo> {
    Ok(UserInfo {
        id: row.get(0)?,
        login: row.get(1)?,
        display: row.get(2)?,
    })
}

/// Which table holds a kind of code, and how long its codes last.
#[derive(Clone, Copy)]
enum CodeKind {
    Invite,
    Device,
}

impl CodeKind {
    fn table(self) -> &'static str {
        match self {
            CodeKind::Invite => "invites",
            CodeKind::Device => "device_codes",
        }
    }

    fn valid_ms(self) -> i64 {
        match self {
            CodeKind::Invite => INVITE_VALID_MS,
            CodeKind::Device => DEVICE_CODE_VALID_MS,
        }
    }
}

/// The user a code belongs to, if the code can be used at `now_ms`.
///
/// A code counts while `created_at <= now_ms < created_at + validity` and
/// while unused. One issued in the future (the clock jumped) is `InvalidCode`
/// for now and stays in the table. Unknown, or of the other kind, is
/// `InvalidCode`; known but used or too old is `ExpiredCode`.
fn usable_code(conn: &Connection, kind: CodeKind, code: &str, now_ms: i64) -> Result<Uuid> {
    let sql = format!(
        "SELECT user_id, created_at, used_at FROM {} WHERE code_hash = ?1",
        kind.table()
    );
    let found: Option<(Uuid, i64, Option<i64>)> = conn
        .query_row(&sql, [sha256(code).as_slice()], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })
        .optional()?;
    let (user, created_at, used_at) = found.ok_or(AccountsError::InvalidCode)?;
    if used_at.is_some() {
        return Err(AccountsError::ExpiredCode);
    }
    if now_ms < created_at {
        return Err(AccountsError::InvalidCode);
    }
    if now_ms >= created_at.saturating_add(kind.valid_ms()) {
        return Err(AccountsError::ExpiredCode);
    }
    Ok(user)
}

fn use_code(tx: &Transaction<'_>, kind: CodeKind, code: &str, now_ms: i64) -> Result<()> {
    let sql = format!(
        "UPDATE {} SET used_at = ?2 WHERE code_hash = ?1",
        kind.table()
    );
    tx.execute(&sql, params![sha256(code).as_slice(), now_ms])?;
    Ok(())
}

fn issue_code(tx: &Transaction<'_>, kind: CodeKind, user: Uuid, now_ms: i64) -> Result<String> {
    let code = new_code()?;
    let sql = format!(
        "INSERT INTO {} (code_hash, user_id, created_at) VALUES (?1, ?2, ?3)",
        kind.table()
    );
    tx.execute(&sql, params![sha256(&code).as_slice(), user, now_ms])?;
    Ok(code)
}

struct UserAuth {
    info: UserInfo,
    password_hash: Option<String>,
    disabled: bool,
}

fn user_by_login(conn: &Connection, login: &str) -> Result<Option<UserAuth>> {
    Ok(conn
        .query_row(
            "SELECT id, login, display, password_hash, disabled FROM users WHERE login = ?1",
            [login],
            |r| {
                Ok(UserAuth {
                    info: user_info(r)?,
                    password_hash: r.get(3)?,
                    disabled: r.get::<_, i64>(4)? != 0,
                })
            },
        )
        .optional()?)
}

fn user_by_id(conn: &Connection, id: Uuid) -> Result<UserAuth> {
    conn.query_row(
        "SELECT id, login, display, password_hash, disabled FROM users WHERE id = ?1",
        [id],
        |r| {
            Ok(UserAuth {
                info: user_info(r)?,
                password_hash: r.get(3)?,
                disabled: r.get::<_, i64>(4)? != 0,
            })
        },
    )
    .optional()?
    .ok_or(AccountsError::Unauthorized)
}

/// Adds a device for `user` and returns the session with its new token.
fn create_session(
    tx: &Transaction<'_>,
    user: UserInfo,
    device: &NewDevice,
    name: &str,
    now_ms: i64,
) -> Result<Session> {
    let token = crate::config::new_key().map_err(|_| AccountsError::Random)?;
    let id = Uuid::now_v7();
    tx.execute(
        "INSERT INTO devices (id, user_id, name, app, token_hash, created_at, last_seen)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6)",
        params![
            id,
            user.id,
            name,
            app_text(device.app),
            sha256(&token).as_slice(),
            now_ms
        ],
    )?;
    let device = DeviceInfo {
        id,
        name: name.to_owned(),
        app: device.app,
        created_at_ms: now_ms,
        last_seen_ms: now_ms,
        current: true,
    };
    Ok(Session {
        user,
        device,
        token,
    })
}

fn device_name(device: &NewDevice) -> Result<String> {
    normalize_name(&device.name).ok_or(AccountsError::InvalidName)
}

impl Accounts {
    pub fn new(db: Arc<Db>) -> Accounts {
        Accounts { db }
    }

    /// `Db::open` and `new` in one: creates `<data>` and the database.
    pub fn open(data: &Path) -> Result<Accounts> {
        Ok(Accounts::new(Db::open(data)?))
    }

    /// The database, to share with the other parts of the server.
    pub fn db(&self) -> Arc<Db> {
        self.db.clone()
    }

    /// Never held while a password is hashed, so `authenticate` never waits for one.
    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.db.lock()
    }

    /// A new user without password; returns the invite code (not formatted).
    pub fn add_user(&self, login: &str, display: &str, now_ms: i64) -> Result<String> {
        let login = normalize_login(login).ok_or(AccountsError::InvalidLogin)?;
        let display = normalize_name(display).ok_or(AccountsError::InvalidName)?;
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        if user_by_login(&tx, &login)?.is_some() {
            return Err(AccountsError::LoginTaken);
        }
        let id = Uuid::now_v7();
        tx.execute(
            "INSERT INTO users (id, login, display, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![id, login, display, now_ms],
        )?;
        let code = issue_code(&tx, CodeKind::Invite, id, now_ms)?;
        tx.commit()?;
        Ok(code)
    }

    /// A fresh code for an existing user; older codes of that user end.
    pub fn invite(&self, login: &str, now_ms: i64) -> Result<String> {
        let login = normalize_login(login).ok_or(AccountsError::UnknownUser)?;
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let user = user_by_login(&tx, &login)?.ok_or(AccountsError::UnknownUser)?;
        tx.execute(
            "UPDATE invites SET used_at = ?2 WHERE user_id = ?1 AND used_at IS NULL",
            params![user.info.id, now_ms],
        )?;
        let code = issue_code(&tx, CodeKind::Invite, user.info.id, now_ms)?;
        tx.commit()?;
        Ok(code)
    }

    pub fn users(&self) -> Result<Vec<UserRow>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, login, display, disabled, password_hash IS NOT NULL,
                    (SELECT COUNT(*) FROM devices WHERE devices.user_id = users.id),
                    (SELECT COALESCE(SUM(size), 0) FROM files WHERE files.user_id = users.id)
             FROM users ORDER BY login",
        )?;
        let rows = statement
            .query_map([], |r| {
                Ok(UserRow {
                    user: user_info(r)?,
                    disabled: r.get::<_, i64>(3)? != 0,
                    password_set: r.get::<_, i64>(4)? != 0,
                    devices: r.get(5)?,
                    used_bytes: u64::try_from(r.get::<_, i64>(6)?).unwrap_or(0),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn set_disabled(&self, login: &str, disabled: bool) -> Result<()> {
        let login = normalize_login(login).ok_or(AccountsError::UnknownUser)?;
        let changed = self.lock().execute(
            "UPDATE users SET disabled = ?2 WHERE login = ?1",
            params![login, disabled],
        )?;
        if changed == 0 {
            return Err(AccountsError::UnknownUser);
        }
        Ok(())
    }

    /// Sets the password, keeps existing devices, and adds the new one. The
    /// code is used up only if the whole thing succeeds.
    ///
    /// The password is hashed without the lock; the write then checks the code
    /// again, so of two redeems of one code the second gets `ExpiredCode`.
    pub fn redeem_invite(&self, request: &RedeemInvite, now_ms: i64) -> Result<Session> {
        let code = normalize_code(&request.code).ok_or(AccountsError::InvalidCode)?;
        let user_id = usable_code(&self.lock(), CodeKind::Invite, &code, now_ms)?;
        let name = device_name(&request.device)?;
        let password = normalize_password(&request.password).ok_or(AccountsError::WeakPassword)?;
        if user_by_id(&self.lock(), user_id)?.disabled {
            return Err(AccountsError::Disabled);
        }
        let hash = hash_password(&password)?;
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let user_id = usable_code(&tx, CodeKind::Invite, &code, now_ms)?;
        let user = user_by_id(&tx, user_id)?;
        if user.disabled {
            return Err(AccountsError::Disabled);
        }
        tx.execute(
            "UPDATE users SET password_hash = ?2 WHERE id = ?1",
            params![user_id, hash],
        )?;
        use_code(&tx, CodeKind::Invite, &code, now_ms)?;
        let session = create_session(&tx, user.info, &request.device, &name, now_ms)?;
        tx.commit()?;
        Ok(session)
    }

    /// Checks the password without the lock; the write then checks that the
    /// password hash read before is still the one stored.
    pub fn login(&self, request: &Login, now_ms: i64) -> Result<Session> {
        let name = device_name(&request.device)?;
        let found = match normalize_login(&request.login) {
            Some(login) => user_by_login(&self.lock(), &login)?,
            None => None,
        };
        let (Some(user), Some(password)) = (found, normalize_password(&request.password)) else {
            return Err(burn_hash());
        };
        let Some(stored) = user.password_hash.as_deref() else {
            return Err(burn_hash());
        };
        if !password_matches(&password, stored) {
            return Err(AccountsError::WrongCredentials);
        }
        if user.disabled {
            return Err(AccountsError::Disabled);
        }
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let now = user_by_id(&tx, user.info.id).map_err(|e| match e {
            AccountsError::Unauthorized => AccountsError::WrongCredentials,
            e => e,
        })?;
        if now.password_hash.as_deref() != Some(stored) {
            return Err(AccountsError::WrongCredentials);
        }
        if now.disabled {
            return Err(AccountsError::Disabled);
        }
        let session = create_session(&tx, now.info, &request.device, &name, now_ms)?;
        tx.commit()?;
        Ok(session)
    }

    pub fn authenticate(&self, token: &str, now_ms: i64) -> Result<Caller> {
        let conn = self.lock();
        let hash = sha256(token);
        let found: Option<(Uuid, i64, UserInfo, bool)> = conn
            .query_row(
                "SELECT devices.id, devices.last_seen, users.id, users.login, users.display,
                        users.disabled
                 FROM devices JOIN users ON users.id = devices.user_id
                 WHERE devices.token_hash = ?1",
                [hash.as_slice()],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        UserInfo {
                            id: r.get(2)?,
                            login: r.get(3)?,
                            display: r.get(4)?,
                        },
                        r.get::<_, i64>(5)? != 0,
                    ))
                },
            )
            .optional()?;
        let (device, last_seen, user, disabled) = found.ok_or(AccountsError::Unauthorized)?;
        if disabled {
            return Err(AccountsError::Disabled);
        }
        if now_ms.saturating_sub(last_seen) >= LAST_SEEN_STEP_MS {
            conn.execute(
                "UPDATE devices SET last_seen = ?2 WHERE id = ?1",
                params![device, now_ms],
            )?;
        }
        Ok(Caller { user, device })
    }

    fn device_infos(&self, caller: &Caller) -> Result<Vec<DeviceInfo>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, name, app, created_at, last_seen FROM devices
             WHERE user_id = ?1 ORDER BY created_at, id",
        )?;
        let infos = statement
            .query_map([caller.user.id], |r| {
                let id: Uuid = r.get(0)?;
                Ok(DeviceInfo {
                    id,
                    name: r.get(1)?,
                    app: app_column(r, 2)?,
                    created_at_ms: r.get(3)?,
                    last_seen_ms: r.get(4)?,
                    current: id == caller.device,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(infos)
    }

    pub fn me(&self, caller: &Caller) -> Result<Me> {
        let device = self
            .device_infos(caller)?
            .into_iter()
            .find(|d| d.current)
            .ok_or(AccountsError::Unauthorized)?;
        Ok(Me {
            user: caller.user.clone(),
            device,
        })
    }

    pub fn device_code(&self, caller: &Caller, now_ms: i64) -> Result<DeviceCode> {
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let code = issue_code(&tx, CodeKind::Device, caller.user.id, now_ms)?;
        tx.commit()?;
        Ok(DeviceCode {
            code,
            expires_in_s: u64::try_from(DEVICE_CODE_VALID_MS / 1000).unwrap_or(0),
        })
    }

    pub fn redeem_device_code(&self, request: &RedeemDeviceCode, now_ms: i64) -> Result<Session> {
        let code = normalize_code(&request.code).ok_or(AccountsError::InvalidCode)?;
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let user_id = usable_code(&tx, CodeKind::Device, &code, now_ms)?;
        let name = device_name(&request.device)?;
        let user = user_by_id(&tx, user_id)?;
        if user.disabled {
            return Err(AccountsError::Disabled);
        }
        use_code(&tx, CodeKind::Device, &code, now_ms)?;
        let session = create_session(&tx, user.info, &request.device, &name, now_ms)?;
        tx.commit()?;
        Ok(session)
    }

    /// Everyone the caller can write to: the accounts that are not disabled,
    /// the caller not among them, by name.
    pub fn contacts(&self, caller: &Caller) -> Result<Vec<Contact>> {
        let conn = self.lock();
        let mut statement = conn.prepare(
            "SELECT id, display FROM users WHERE disabled = 0 AND id != ?1
             ORDER BY display, login",
        )?;
        let contacts = statement
            .query_map([caller.user.id], |r| {
                Ok(Contact {
                    id: r.get(0)?,
                    display: r.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(contacts)
    }

    /// Those of `users` that exist and are not disabled, in the order given.
    pub fn active_among(&self, users: &[Uuid]) -> Result<Vec<Uuid>> {
        let conn = self.lock();
        let mut statement =
            conn.prepare_cached("SELECT 1 FROM users WHERE id = ?1 AND disabled = 0")?;
        let mut active = Vec::new();
        for user in users {
            if statement.exists([user])? {
                active.push(*user);
            }
        }
        Ok(active)
    }

    /// Those of `devices` that exist and whose account is not disabled, in
    /// their order.
    pub fn devices_alive(&self, devices: &[Uuid]) -> Result<Vec<Uuid>> {
        let conn = self.lock();
        let mut statement = conn.prepare_cached(
            "SELECT 1 FROM devices JOIN users ON users.id = devices.user_id
             WHERE devices.id = ?1 AND users.disabled = 0",
        )?;
        let mut alive = Vec::new();
        for device in devices {
            if statement.exists([device])? {
                alive.push(*device);
            }
        }
        Ok(alive)
    }

    /// Whether the device still exists.
    pub fn device_exists(&self, device: Uuid) -> Result<bool> {
        Ok(self
            .lock()
            .prepare_cached("SELECT 1 FROM devices WHERE id = ?1")?
            .exists([device])?)
    }

    pub fn devices(&self, caller: &Caller) -> Result<Vec<DeviceInfo>> {
        self.device_infos(caller)
    }

    /// `UnknownDevice` for a device of another user, exactly as for one that does not exist.
    pub fn remove_device(&self, caller: &Caller, device: Uuid) -> Result<()> {
        let removed = self.lock().execute(
            "DELETE FROM devices WHERE id = ?1 AND user_id = ?2",
            params![device, caller.user.id],
        )?;
        if removed == 0 {
            return Err(AccountsError::UnknownDevice);
        }
        Ok(())
    }

    /// Hashes without the lock; returns the stored hash that matched.
    fn verify_caller_password(&self, caller: &Caller, password: &str) -> Result<String> {
        let stored: Option<Option<String>> = self
            .lock()
            .query_row(
                "SELECT password_hash FROM users WHERE id = ?1",
                [caller.user.id],
                |r| r.get(0),
            )
            .optional()?;
        let (Some(Some(stored)), Some(password)) = (stored, normalize_password(password)) else {
            return Err(burn_hash());
        };
        if password_matches(&password, &stored) {
            Ok(stored)
        } else {
            Err(AccountsError::WrongCredentials)
        }
    }

    pub fn check_password(&self, caller: &Caller, password: &str) -> Result<()> {
        self.verify_caller_password(caller, password).map(|_| ())
    }

    /// Hashes without the lock; the write then checks that the old password is
    /// still the one stored, so of two changes at once the second fails as it
    /// would have after the first.
    pub fn change_password(&self, caller: &Caller, request: &ChangePassword) -> Result<()> {
        let old = self.verify_caller_password(caller, &request.old)?;
        let new = normalize_password(&request.new).ok_or(AccountsError::WeakPassword)?;
        let hash = hash_password(&new)?;
        let mut conn = self.lock();
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let changed = tx.execute(
            "UPDATE users SET password_hash = ?2 WHERE id = ?1 AND password_hash = ?3",
            params![caller.user.id, hash, old],
        )?;
        if changed == 0 {
            return Err(AccountsError::WrongCredentials);
        }
        tx.commit()?;
        Ok(())
    }
}
