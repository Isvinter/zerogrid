//! Accounts on this device: signing in at the server, locking and unlocking,
//! and taking over the entries that have no owner yet; and the key of the
//! body data of each account, made from its password whenever the device
//! has one that was checked.
//!
//! Whose entries the app sees is the scope of the storage (see
//! [`core_storage::Scope`]): `Unowned` while the device has no account,
//! `Owner` while one is signed in, `Nobody` while none is. The scope lives in
//! the storage and changes only under the lock of `Shared::inner`. Requests to
//! the server are made without any lock held.
//!
//! The device access (token) goes only to the address it was issued for, and
//! no returned value, error or `Debug` output holds a password, a code, the
//! access or the local check value.

use std::collections::HashMap;
use std::fmt;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use argon2::password_hash::phc::PasswordHash;
use argon2::{Algorithm, Argon2, Params, PasswordHasher, PasswordVerifier, Version};
use core_storage::{AccountRow, OwnedCounts, Scope, Storage, StorageError};
use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::link::login_link;
use core_sync::text::{normalize_address, normalize_login, normalize_password};
use core_sync::wire::{
    AppKind, ChangePassword, DeviceInfo, Login, NewDevice, RedeemDeviceCode, RedeemInvite, Session,
};
use serde::Serialize;
use uuid::Uuid;

use crate::app::{Inner, now_ms};
use crate::body::crypt::ProfileKey;
use crate::farewell::{self, Farewell};
use crate::sync::open_held;
use crate::{App, AppError, BodyState};

/// Argon2id cost of the local check value, the same as the server's: memory
/// in KiB, passes, lanes.
pub(crate) const ARGON_MEMORY_KIB: u32 = 19456;
pub(crate) const ARGON_PASSES: u32 = 2;
pub(crate) const ARGON_LANES: u32 = 1;
const SALT_LEN: usize = 16;

/// Wrong passwords in a row after which an account waits.
const FREE_TRIES: u32 = 5;
/// How long it waits then.
const PAUSE: Duration = Duration::from_secs(30);

/// Settings key of Trail's (and Sky's) server: the one its maps come from.
const MAP_SERVER_SETTING: &str = "maps.server_source";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// The device has no account; the app works as without accounts.
    NoAccounts,
    /// There are accounts, none is open.
    SignedOut,
    SignedIn,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountInfo {
    pub user_id: Uuid,
    pub login: String,
    pub display: String,
    /// The address of the server the account belongs to.
    pub server: String,
    /// The device still has its access to the server.
    pub connected: bool,
    /// When the account was last opened on this device (signed in or
    /// unlocked, in any way), in milliseconds since the epoch.
    pub last_login_at: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AccountsOverview {
    pub state: SessionState,
    pub current: Option<AccountInfo>,
    /// All accounts on this device, the first added first.
    pub accounts: Vec<AccountInfo>,
    /// What a first sign-in would take over; `None` if nothing.
    pub unowned: Option<OwnedCounts>,
}

/// How to sign in.
pub enum SignIn {
    Password {
        login: String,
        password: String,
    },
    Invite {
        code: String,
        password: String,
    },
    /// A code from "add device" on another device of the account.
    DeviceCode {
        code: String,
    },
}

// By hand: passwords and codes never show.
impl fmt::Debug for SignIn {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SignIn::Password { login, .. } => f
                .debug_struct("Password")
                .field("login", login)
                .field("password", &"<redacted>")
                .finish(),
            SignIn::Invite { .. } => f
                .debug_struct("Invite")
                .field("code", &"<redacted>")
                .field("password", &"<redacted>")
                .finish(),
            SignIn::DeviceCode { .. } => f
                .debug_struct("DeviceCode")
                .field("code", &"<redacted>")
                .finish(),
        }
    }
}

/// How an account was opened by [`App::unlock`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Unlocked {
    /// The server checked the password.
    Online,
    /// Checked with the verifier kept on this device.
    Offline,
    /// The account belongs to another server address than the one set;
    /// checked on this device only.
    OtherServer,
}

/// What the app keeps about accounts in memory, under `Shared::inner`.
pub(crate) struct AccountState {
    kind: AppKind,
    /// Wrong passwords of each account, in a row.
    failures: HashMap<Uuid, Failures>,
}

impl Default for AccountState {
    fn default() -> Self {
        AccountState {
            kind: AppKind::Base,
            failures: HashMap::new(),
        }
    }
}

#[derive(Default)]
struct Failures {
    count: u32,
    until: Option<Instant>,
}

impl AccountState {
    /// Which app this is, see [`App::set_app_kind`].
    pub(crate) fn kind(&self) -> AppKind {
        self.kind
    }

    /// Refuses while the account waits after too many wrong passwords.
    fn check_pause(&mut self, user: Uuid) -> Result<(), AppError> {
        let Some(failures) = self.failures.get_mut(&user) else {
            return Ok(());
        };
        let now = Instant::now();
        match failures.until {
            Some(until) if until > now => {
                let left = until.saturating_duration_since(now);
                let retry_after_s = left.as_secs() + u64::from(left.subsec_nanos() > 0);
                Err(AppError::Sync(SyncError::TooManyAttempts {
                    retry_after_s: retry_after_s.max(1),
                }))
            }
            Some(_) => {
                failures.until = None;
                Ok(())
            }
            None => Ok(()),
        }
    }

    fn failed(&mut self, user: Uuid) {
        let failures = self.failures.entry(user).or_default();
        failures.count += 1;
        if failures.count >= FREE_TRIES {
            failures.count = 0;
            failures.until = Some(Instant::now() + PAUSE);
        }
    }
}

/// The scope of the entries of `owner`; `None` is no account.
pub(crate) fn scope_of(owner: Option<Uuid>) -> Scope {
    owner.map_or(Scope::Unowned, Scope::Owner)
}

/// The setting that holds the address accounts use: Base publishes to its
/// server, the phones take their maps from theirs.
fn server_setting(kind: AppKind) -> &'static str {
    match kind {
        AppKind::Base => crate::publish::SERVER_SETTING,
        AppKind::Trail | AppKind::Sky => MAP_SERVER_SETTING,
    }
}

/// The address accounts use, normalised; empty if none (or none usable) is set.
pub(crate) fn address_in(storage: &Storage, kind: AppKind) -> Result<String, AppError> {
    let raw = storage.setting(server_setting(kind))?.unwrap_or_default();
    Ok(normalize_address(&raw).unwrap_or_default())
}

fn info(row: &AccountRow) -> AccountInfo {
    AccountInfo {
        user_id: row.user_id,
        login: row.login.clone(),
        display: row.display.clone(),
        server: row.server.clone(),
        connected: row.token.is_some(),
        last_login_at: row.last_login_at,
    }
}

fn is_empty(counts: &OwnedCounts) -> bool {
    *counts == OwnedCounts::default()
}

fn overview(storage: &Storage) -> Result<AccountsOverview, AppError> {
    let rows = storage.list_accounts()?;
    let current = match storage.scope() {
        Scope::Owner(user) => rows.iter().find(|row| row.user_id == user).map(info),
        Scope::Unowned | Scope::Nobody => None,
    };
    let state = match (&current, rows.is_empty()) {
        (Some(_), _) => SessionState::SignedIn,
        (None, true) => SessionState::NoAccounts,
        (None, false) => SessionState::SignedOut,
    };
    let unowned = storage.unowned_counts()?;
    Ok(AccountsOverview {
        state,
        current,
        accounts: rows.iter().map(info).collect(),
        unowned: (!is_empty(&unowned)).then_some(unowned),
    })
}

pub(crate) fn argon2() -> Result<Argon2<'static>, AppError> {
    let params = Params::new(ARGON_MEMORY_KIB, ARGON_PASSES, ARGON_LANES, None)
        .map_err(|_| crate::TransferError::Internal)?;
    Ok(Argon2::new(Algorithm::Argon2id, Version::V0x13, params))
}

/// The PHC text of an Argon2id hash of a normalised password.
fn verifier(password: &str) -> Result<String, AppError> {
    let mut salt = [0u8; SALT_LEN];
    getrandom::fill(&mut salt).map_err(|_| crate::TransferError::Internal)?;
    let hash = argon2()?
        .hash_password_with_salt(password.as_bytes(), &salt)
        .map_err(|_| crate::TransferError::Internal)?;
    Ok(hash.to_string())
}

/// Checks a normalised password with the verifier kept on this device.
fn check_locally(row: &AccountRow, password: &str) -> Result<(), AppError> {
    let stored = row.verifier.as_deref().ok_or(AppError::NoLocalPassword)?;
    let (Ok(hash), Ok(argon)) = (PasswordHash::new(stored), argon2()) else {
        return Err(AppError::NoLocalPassword);
    };
    match argon.verify_password(password.as_bytes(), &hash) {
        Ok(()) => Ok(()),
        Err(_) => Err(AppError::WrongPassword),
    }
}

/// What a refusal of the server means for a signed-in account.
fn refusal(error: SyncError) -> AppError {
    match error {
        SyncError::SignedOut => AppError::AccountGone,
        SyncError::Disabled => AppError::AccountDisabled,
        error => AppError::Sync(error),
    }
}

/// An open account with its access, and a client for the address it was
/// issued for.
struct Access {
    row: AccountRow,
    token: String,
    client: AccountClient,
}

impl App {
    /// Which app this is; `Base` unless told otherwise. Called once after `open`.
    pub fn set_app_kind(&self, kind: AppKind) {
        self.shared.inner().account_state.kind = kind;
        // The phones sync in the foreground only, see `sync_resume`.
        self.shared
            .sync
            .set_always_foreground(kind == AppKind::Base);
    }

    pub fn accounts(&self) -> Result<AccountsOverview, AppError> {
        overview(&self.shared.inner().storage)
    }

    /// The address accounts use. Base: the setting `publish.server`; Trail: `maps.server_source`. Empty if none.
    pub fn account_server(&self) -> Result<String, AppError> {
        let inner = self.shared.inner();
        address_in(&inner.storage, inner.account_state.kind)
    }

    /// Writes the address to the same setting [`App::account_server`] reads
    /// and returns it as accounts use it (scheme and host); blank clears it.
    /// If the setting already names that server, it stays as it is, so a
    /// path publishing needs survives. Otherwise the address is stored the
    /// way the setting's own page stores it.
    pub fn set_account_server(&self, address: &str) -> Result<String, AppError> {
        let wanted = match address.trim() {
            "" => String::new(),
            address => normalize_address(address).ok_or(AppError::Sync(SyncError::BadAddress))?,
        };
        if !wanted.is_empty() && self.account_server()? == wanted {
            return Ok(wanted);
        }
        let kind = self.shared.inner().account_state.kind;
        match kind {
            // An empty key keeps the stored one.
            AppKind::Base => {
                self.set_publish_target(address, "")?;
            }
            AppKind::Trail | AppKind::Sky => self.set_server_source(address)?,
        }
        Ok(wanted)
    }

    /// Signs this device in at the server and opens the account here.
    /// `claim`: the user agreed that the entries without owner become this account's.
    pub fn sign_in(
        &self,
        how: SignIn,
        device_name: &str,
        claim: bool,
    ) -> Result<AccountInfo, AppError> {
        let (address, kind, existing) = {
            let inner = self.shared.inner();
            let kind = inner.account_state.kind;
            let address = address_in(&inner.storage, kind)?;
            if address.is_empty() {
                return Err(AppError::NoServerAddress);
            }
            // Asked before anything goes to the server.
            let unowned = inner.storage.unowned_counts()?;
            if !claim && !is_empty(&unowned) {
                return Err(AppError::ClaimNeeded(unowned));
            }
            (address, kind, inner.storage.list_accounts()?)
        };
        // A phone belongs to one account. By its login name another one is
        // known before asking; by an invitation or a code only after.
        let one_account = kind != AppKind::Base;
        if let (true, SignIn::Password { login, .. }) = (one_account, &how) {
            let login = normalize_login(login);
            if existing
                .iter()
                .any(|row| Some(&row.login) != login.as_ref())
            {
                return Err(AppError::OtherAccountOnDevice);
            }
        }
        let device = NewDevice {
            name: device_name.to_owned(),
            app: kind,
        };
        let client = AccountClient::new(&address).map_err(AppError::Sync)?;
        let (session, password) = match how {
            SignIn::Password { login, password } => {
                // No such password can be right.
                let password = normalize_password(&password)
                    .ok_or(AppError::Sync(SyncError::WrongCredentials))?;
                ready(&client)?;
                let login = Login {
                    login,
                    password: password.clone(),
                    device,
                };
                (client.login(&login), Some(password))
            }
            SignIn::Invite { code, password } => {
                let password =
                    normalize_password(&password).ok_or(AppError::Sync(SyncError::WeakPassword))?;
                ready(&client)?;
                let redeem = RedeemInvite {
                    code,
                    password: password.clone(),
                    device,
                };
                (client.redeem_invite(&redeem), Some(password))
            }
            SignIn::DeviceCode { code } => {
                ready(&client)?;
                let redeem = RedeemDeviceCode { code, device };
                (client.redeem_device_code(&redeem), None)
            }
        };
        let session = session.map_err(|error| match error {
            SyncError::Disabled => AppError::AccountDisabled,
            error => AppError::Sync(error),
        })?;
        let stored = (|| {
            if one_account && existing.iter().any(|row| row.user_id != session.user.id) {
                return Err(AppError::OtherAccountOnDevice);
            }
            let verifier = password.as_deref().map(verifier).transpose()?;
            // The server checked the password just now: the key is fresh.
            let key = password
                .as_deref()
                .map(|password| ProfileKey::derive(session.user.id, password))
                .transpose()?;
            self.store_session(&client, &session, verifier, key.as_ref(), claim)
        })();
        let (info, earlier) = match stored {
            Ok(stored) => stored,
            Err(error) => {
                // The device that just came to be goes again, as far as possible.
                let _ = client.remove_device(&session.token, session.device.id);
                return Err(error);
            }
        };
        // Signed in anew while the earlier access still works: that device
        // is the same one.
        if let Some(earlier) = earlier
            && earlier.token.is_some()
            && earlier.server == client.address()
            && earlier.device_id != session.device.id
        {
            let _ = client.remove_device(&session.token, earlier.device_id);
        }
        self.shared.settle_flights();
        Ok(info)
    }

    /// Stores the account of a new session, the fresh key of its body data
    /// if there is one (a sign-in by code has none and keeps one stored
    /// before), takes over the entries without owner and opens it, all in one
    /// transaction. Returns what was stored of the account before, if
    /// anything.
    fn store_session(
        &self,
        client: &AccountClient,
        session: &Session,
        verifier: Option<String>,
        key: Option<&ProfileKey>,
        claim: bool,
    ) -> Result<(AccountInfo, Option<AccountRow>), AppError> {
        let mut inner = self.shared.inner();
        let user = session.user.id;
        // The first account takes over a running recording with the rest.
        let claims_recording = inner.storage.scope() == Scope::Unowned;
        if !claims_recording {
            keeps_recording(&inner, Scope::Owner(user))?;
        }
        let earlier = inner.storage.account(user)?;
        let now = now_ms();
        let row = AccountRow {
            user_id: user,
            login: session.user.login.clone(),
            display: session.user.display.clone(),
            server: client.address().to_owned(),
            device_id: session.device.id,
            token: Some(session.token.clone()),
            verifier: verifier.or_else(|| earlier.as_ref().and_then(|e| e.verifier.clone())),
            cursor: earlier.as_ref().map_or(0, |e| e.cursor),
            added_at: earlier.as_ref().map_or(now, |e| e.added_at),
            last_login_at: Some(now),
            last_sync_at: earlier.as_ref().and_then(|e| e.last_sync_at),
            sync_level: earlier.as_ref().map_or(1, |e| e.sync_level),
        };
        let stored = inner.storage.transaction(|storage| {
            // Something may have come meanwhile.
            let unowned = storage.unowned_counts()?;
            if !claim && !is_empty(&unowned) {
                return Err(AppError::ClaimNeeded(unowned));
            }
            storage.save_account(&row)?;
            if let Some(key) = key {
                storage.set_profile_key(user, key.bytes(), true)?;
            }
            storage.claim_unowned(user)?;
            Ok(())
        });
        stored.map_err(|aborted| aborted.error)?;
        self.switch_scope(&mut inner, Scope::Owner(user));
        inner.account_state.failures.remove(&user);
        drop(inner);
        self.shared.live_changed();
        Ok((info(&row), earlier))
    }

    /// Base: opens an account already on this device after checking the password.
    pub fn unlock(&self, user: Uuid, password: &str) -> Result<Unlocked, AppError> {
        let (row, address) = {
            let mut inner = self.shared.inner();
            let row = inner.storage.account(user)?;
            let row = row.ok_or(StorageError::NotFound(user))?;
            keeps_recording(&inner, Scope::Owner(user))?;
            inner.account_state.check_pause(user)?;
            let address = address_in(&inner.storage, inner.account_state.kind)?;
            (row, address)
        };
        let result = self.check_password(&row, &address, password);
        {
            let mut inner = self.shared.inner();
            match &result {
                // A recording may have begun meanwhile.
                Ok(_) => keeps_recording(&inner, Scope::Owner(user))?,
                Err(AppError::WrongPassword) => inner.account_state.failed(user),
                Err(_) => {}
            }
            if result.is_ok() {
                inner.account_state.failures.remove(&user);
                // Online, offline or for another server: it was opened now.
                if let Some(mut row) = inner.storage.account(user)? {
                    row.last_login_at = Some(now_ms());
                    inner.storage.save_account(&row)?;
                }
                self.switch_scope(&mut inner, Scope::Owner(user));
            }
        }
        self.shared.live_changed();
        // A round of the account open before stops.
        self.shared.sync.wait_cancelled();
        if let Ok(how) = result {
            // Without a key the page of the body data asks for the password:
            // a failure here is not one of the unlocking.
            let _ = self.key_after_unlock(user, password, how);
            self.shared.settle_flights();
        }
        result
    }

    /// Makes the key of the body data of `user` from the password just
    /// checked (`how`), if the account has none here. Checked by the server,
    /// the password is the current one: a key of an older password (changed
    /// or reset elsewhere) is replaced, as fresh, like after a sign-in.
    fn key_after_unlock(&self, user: Uuid, password: &str, how: Unlocked) -> Result<(), AppError> {
        let online = how == Unlocked::Online;
        let stored = self.shared.inner().storage.profile_key(user)?;
        if stored.is_some() && !online {
            return Ok(());
        }
        let key = ProfileKey::derive(user, password)?;
        if stored.is_some_and(|(bytes, _)| bytes.as_slice() == key.bytes()) {
            return Ok(());
        }
        self.keep_profile_key(user, &key, online)
    }

    /// Stores `key` as the key of the body data of `user`; `fresh`: made from
    /// a password the server checked just now (the same key keeps being fresh
    /// if it was). An entry of the server held here opens with it if it can.
    fn keep_profile_key(&self, user: Uuid, key: &ProfileKey, fresh: bool) -> Result<(), AppError> {
        let mut inner = self.shared.inner_as(Some(Scope::Owner(user)));
        let stored = inner.storage.profile_key(user)?;
        let fresh =
            fresh || stored.is_some_and(|(bytes, was)| was && bytes.as_slice() == key.bytes());
        inner.storage.set_profile_key(user, key.bytes(), fresh)?;
        open_held(&mut inner.storage, user, key, now_ms())?;
        Ok(())
    }

    /// The password of the open account for its body data: checked like at
    /// [`App::unlock`] (at the server, without a connection with the check
    /// value on this device), then the key is made from it and an entry of
    /// the server held here is opened and merged with the body data here. A
    /// wrong password changes nothing. The key is fresh, and may replace an
    /// entry of another key, only if the server checked the password.
    pub fn give_body_password(&self, password: &str) -> Result<BodyState, AppError> {
        let (row, address) = {
            let mut inner = self.shared.inner();
            let Scope::Owner(user) = inner.storage.scope() else {
                return Err(AppError::NotSignedIn);
            };
            let row = inner.storage.account(user)?.ok_or(AppError::NotSignedIn)?;
            inner.account_state.check_pause(user)?;
            let address = address_in(&inner.storage, inner.account_state.kind)?;
            (row, address)
        };
        let user = row.user_id;
        let result = self.check_password(&row, &address, password);
        {
            let mut inner = self.shared.inner();
            match &result {
                Ok(_) => {
                    inner.account_state.failures.remove(&user);
                }
                Err(AppError::WrongPassword) => inner.account_state.failed(user),
                Err(_) => {}
            }
        }
        let how = result?;
        let key = ProfileKey::derive(user, password)?;
        self.keep_profile_key(user, &key, how == Unlocked::Online)?;
        self.shared.changed_locally();
        // A held entry of the server may have opened.
        self.shared.listener.on_body_changed();
        self.body_state()
    }

    /// Decides whether `password` opens the account of `row`, see `unlock`.
    fn check_password(
        &self,
        row: &AccountRow,
        address: &str,
        password: &str,
    ) -> Result<Unlocked, AppError> {
        let password = normalize_password(password).ok_or(AppError::WrongPassword)?;
        // Signed out at the server: nobody gets in any more, not even offline.
        let token = row.token.as_deref().ok_or(AppError::AccountGone)?;
        if row.server != address {
            // The access goes to nobody but the server it was issued by.
            check_locally(row, &password)?;
            return Ok(Unlocked::OtherServer);
        }
        let client = AccountClient::new(&row.server).map_err(AppError::Sync)?;
        match client.check_password(token, &password) {
            Ok(()) => {
                let verifier = verifier(&password)?;
                self.change_account(row.user_id, |row| row.verifier = Some(verifier))?;
                Ok(Unlocked::Online)
            }
            Err(SyncError::WrongCredentials) => Err(AppError::WrongPassword),
            Err(SyncError::SignedOut) => {
                self.change_account(row.user_id, |row| row.token = None)?;
                Err(AppError::AccountGone)
            }
            Err(SyncError::Disabled) => Err(AppError::AccountDisabled),
            Err(error @ SyncError::TooManyAttempts { .. }) => Err(AppError::Sync(error)),
            // The server cannot say.
            Err(_) => {
                check_locally(row, &password)?;
                Ok(Unlocked::Offline)
            }
        }
    }

    /// Changes the stored row of an account.
    fn change_account(
        &self,
        user: Uuid,
        change: impl FnOnce(&mut AccountRow),
    ) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        let mut row = inner
            .storage
            .account(user)?
            .ok_or(StorageError::NotFound(user))?;
        change(&mut row);
        inner.storage.save_account(&row)?;
        if row.token.is_none() {
            self.shared.live_access_gone(&mut inner, user);
            self.shared.calls.access_gone(user);
        }
        drop(inner);
        self.shared.live_changed();
        Ok(())
    }

    /// Opens an account of this device without asking for its password and
    /// without the server; see [`crate::testing::open_account`].
    pub(crate) fn open_unchecked(&self, user: Uuid) -> Result<(), AppError> {
        let mut inner = self.shared.inner();
        inner
            .storage
            .account(user)?
            .ok_or(StorageError::NotFound(user))?;
        keeps_recording(&inner, Scope::Owner(user))?;
        self.switch_scope(&mut inner, Scope::Owner(user));
        drop(inner);
        self.shared.live_changed();
        Ok(())
    }

    /// Base: back to the sign-in page; nothing is removed. Nothing happens
    /// without accounts on the device.
    pub fn lock(&self) -> Result<(), AppError> {
        {
            let mut inner = self.shared.inner();
            if inner.storage.list_accounts()?.is_empty() {
                return Ok(());
            }
            keeps_recording(&inner, Scope::Nobody)?;
            self.switch_scope(&mut inner, Scope::Nobody);
        }
        self.shared.live_changed();
        // The running round stops; what it does meanwhile stays its account's.
        self.shared.sync.wait_cancelled();
        Ok(())
    }

    /// Trail: opens the one account of this device without a password; no-op without one.
    pub fn resume_account(&self) -> Result<AccountsOverview, AppError> {
        let (overview, opened) = {
            let mut inner = self.shared.inner();
            let rows = inner.storage.list_accounts()?;
            let opened = match &rows[..] {
                [row] if inner.storage.scope() != Scope::Owner(row.user_id) => {
                    keeps_recording(&inner, Scope::Owner(row.user_id))?;
                    self.switch_scope(&mut inner, Scope::Owner(row.user_id));
                    true
                }
                _ => false,
            };
            (overview(&inner.storage)?, opened)
        };
        if opened {
            self.shared.live_changed();
            self.shared.settle_flights();
        }
        Ok(overview)
    }

    /// Trail: tells the server to forget this device (later, if it cannot be
    /// reached: [`App::finish_sign_outs`]) and drops the access here. With
    /// `keep_entries` the entries stay, and only the same account can sign in
    /// again; without, the account is removed from the device with everything
    /// it owns, see [`App::remove_account_from_device`]. A call and the own live
    /// position end first, and a running round stops.
    pub fn sign_out_device(&self, keep_entries: bool) -> Result<(), AppError> {
        if !keep_entries {
            return self.remove_account_from_device();
        }
        let _no_calls = self.shared.calls.end_before_sign_out();
        self.end_live_before_sign_out();
        // No round starts until the access is gone; a running one stops.
        let _hold = self.shared.sync.hold();
        let (row, address) = {
            let inner = self.shared.inner();
            let Scope::Owner(user) = inner.storage.scope() else {
                return Err(AppError::NotSignedIn);
            };
            let row = inner.storage.account(user)?.ok_or(AppError::NotSignedIn)?;
            (row, address_in(&inner.storage, inner.account_state.kind)?)
        };
        // Not to an address the access was not issued for.
        let token = row.token.as_ref().filter(|_| row.server == address);
        let unheard = token.and_then(|token| Farewell::say(&row.server, row.device_id, token));
        self.change_account(row.user_id, |row| row.token = None)?;
        // The device is signed out already: a failure here does not undo it.
        let _ = farewell::note(&mut self.shared.inner(), unheard);
        Ok(())
    }

    /// The open account with its access; [`AppError::NotSignedIn`] without.
    fn access(&self) -> Result<Access, AppError> {
        let inner = self.shared.inner();
        let Scope::Owner(user) = inner.storage.scope() else {
            return Err(AppError::NotSignedIn);
        };
        let row = inner.storage.account(user)?.ok_or(AppError::NotSignedIn)?;
        let token = row.token.clone().ok_or(AppError::NotSignedIn)?;
        let client = AccountClient::new(&row.server).map_err(AppError::Sync)?;
        Ok(Access { row, token, client })
    }

    /// What a refusal of the server means; a device the server no longer
    /// knows loses its access here, too.
    fn refused(&self, access: &Access, error: SyncError) -> AppError {
        let error = refusal(error);
        if matches!(error, AppError::AccountGone)
            && let Err(stored) = self.change_account(access.row.user_id, |row| row.token = None)
        {
            return stored;
        }
        error
    }

    pub fn account_devices(&self) -> Result<Vec<DeviceInfo>, AppError> {
        let access = self.access()?;
        let devices = access.client.devices(&access.token);
        devices.map_err(|error| self.refused(&access, error))
    }

    pub fn remove_account_device(&self, device: Uuid) -> Result<(), AppError> {
        let access = self.access()?;
        let removed = access.client.remove_device(&access.token, device);
        removed.map_err(|error| self.refused(&access, error))?;
        if device == access.row.device_id {
            self.change_account(access.row.user_id, |row| row.token = None)?;
        }
        Ok(())
    }

    /// `zerogrid://login?…` for "Gerät hinzufügen", and the seconds it is valid.
    pub fn device_login_link(&self) -> Result<(String, u64), AppError> {
        let access = self.access()?;
        let code = access.client.device_code(&access.token);
        let code = code.map_err(|error| self.refused(&access, error))?;
        Ok((
            login_link(&access.row.server, &code.code),
            code.expires_in_s,
        ))
    }

    /// Changes the password at the server. The new check value and the new
    /// key of the body data (and the key of the old password if an entry is
    /// held here) are made before (they follow from the passwords alone) and
    /// stored in one go once the server took the change; the body
    /// data then go up sealed with the new key, in place of the entry of the
    /// old one. An entry of another device held here is first opened with the
    /// key of the old password, which the server just checked, so that its
    /// changes are merged rather than replaced.
    pub fn change_account_password(&self, old: &str, new: &str) -> Result<(), AppError> {
        let old = normalize_password(old).ok_or(AppError::WrongPassword)?;
        let new = normalize_password(new).ok_or(AppError::Sync(SyncError::WeakPassword))?;
        let access = self.access()?;
        let user = access.row.user_id;
        let new_verifier = verifier(&new)?;
        let key = ProfileKey::derive(user, &new)?;
        // The key of the old password too, before the server's change: once
        // the server took it, only the storage writes follow, so that a crash
        // can hardly leave the device with the old key and check value.
        let held = {
            let inner = self.shared.inner_as(Some(Scope::Owner(user)));
            let body = inner.storage.body();
            body.is_ok_and(|row| row.is_some_and(|row| row.held_json.is_some()))
        };
        let old_key = match held {
            true => ProfileKey::derive(user, &old).ok(),
            false => None,
        };
        let change = ChangePassword { old, new };
        match access.client.change_password(&access.token, &change) {
            Ok(()) => {}
            Err(SyncError::WrongCredentials) => return Err(AppError::WrongPassword),
            Err(error) => return Err(self.refused(&access, error)),
        }
        if let Some(old_key) = old_key {
            // At best: without it the held entry is replaced, as it would be anyway.
            let mut inner = self.shared.inner_as(Some(Scope::Owner(user)));
            let _ = open_held(&mut inner.storage, user, &old_key, now_ms());
        }
        self.shared.inner().storage.store_new_password(
            user,
            &new_verifier,
            key.bytes(),
            now_ms(),
        )?;
        self.shared.changed_locally();
        Ok(())
    }
}

impl App {
    /// Sets the scope of the app; `inner` is its lock. Pairing codes shown
    /// until now become invalid: the device would belong to whoever saw
    /// the code before. A round of another account is cancelled; the caller waits for its
    /// end once `inner` is free, see `sync/runner.rs`. Its call and its live position end;
    /// once `inner` is free, the caller calls `Shared::live_changed`.
    pub(crate) fn switch_scope(&self, inner: &mut Inner, scope: Scope) {
        self.shared.live_scope_changed(inner, scope);
        inner.storage.set_scope(scope);
        self.shared.scope_changes.fetch_add(1, Ordering::SeqCst);
        self.shared.sync.scope_changed(scope);
        self.shared.calls.scope_changed(scope);
    }
}

/// Refuses to change to another scope while a recording runs: its track
/// would not be seen any more, and its next points would be lost.
fn keeps_recording(inner: &Inner, scope: Scope) -> Result<(), AppError> {
    if inner.recording_track().is_some() && inner.storage.scope() != scope {
        return Err(AppError::RecordingActive);
    }
    Ok(())
}

/// Asks the server first whether it is one that has accounts and speaks this
/// version (see [`AccountClient::status`]).
fn ready(client: &AccountClient) -> Result<(), AppError> {
    let status = client.status().map_err(AppError::Sync)?;
    if !status.accounts {
        return Err(AppError::Sync(SyncError::AccountsOff));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_verifier_takes_the_normalised_password() {
        let decomposed = normalize_password("pa\u{0308}ssword1").unwrap();
        let composed = normalize_password("p\u{00e4}ssword1").unwrap();
        let row = AccountRow {
            user_id: Uuid::nil(),
            login: "alex".into(),
            display: "Alex".into(),
            server: "http://h/".into(),
            device_id: Uuid::nil(),
            token: None,
            verifier: Some(verifier(&decomposed).unwrap()),
            cursor: 0,
            added_at: 0,
            last_login_at: None,
            last_sync_at: None,
            sync_level: 1,
        };
        check_locally(&row, &composed).unwrap();
        assert!(matches!(
            check_locally(&row, "another password"),
            Err(AppError::WrongPassword)
        ));
        let none = AccountRow {
            verifier: None,
            ..row
        };
        assert!(matches!(
            check_locally(&none, &composed),
            Err(AppError::NoLocalPassword)
        ));
    }

    #[test]
    fn five_failures_make_a_pause() {
        let mut state = AccountState::default();
        let user = Uuid::from_u128(1);
        for _ in 0..4 {
            state.failed(user);
            state.check_pause(user).unwrap();
        }
        state.failed(user);
        assert!(matches!(
            state.check_pause(user),
            Err(AppError::Sync(SyncError::TooManyAttempts {
                retry_after_s: 30
            }))
        ));
        state.check_pause(Uuid::from_u128(2)).unwrap();
    }
}
