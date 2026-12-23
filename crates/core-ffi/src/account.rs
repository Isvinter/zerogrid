//! Accounts for Trail: the sign-in page's calls, as types the bindings carry.
//!
//! A phone has one account. It is opened when the core opens; signing out
//! drops the access and keeps the entries, or removes the account with them. Passwords and codes only pass
//! through here: they are never kept, logged or put into an error.

use core_app::{AccountsOverview, AppError, SessionState, SignIn};
use core_sync::link::{CodeLink, parse_code_link};

use crate::{CoreApp, CoreError};

/// The account of this phone.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AccountStatus {
    /// `no_account`, `signed_in` or `disconnected` (the entries are here, the access is gone).
    pub state: String,
    pub login: String,
    pub display: String,
    /// The address of the account's server; without an account the address
    /// a sign-in would use (empty if none is set).
    pub server: String,
    /// What a first sign-in would take over.
    pub unowned_tours: u64,
    pub unowned_routes: u64,
}

/// What a scanned or pasted text is for.
#[derive(Debug, Clone, PartialEq, uniffi::Enum)]
pub enum ScannedCode {
    /// `zerogrid://invite?…`: a code for `account_redeem_invite`, and the
    /// server it is for if the link names one.
    Invite {
        code: String,
        server: Option<String>,
    },
    /// `zerogrid://login?…`: a code for `account_redeem_device_code`, and its server.
    Login { code: String, server: String },
    /// Anything else, for example a pairing code for Base.
    Other,
}

fn status(overview: &AccountsOverview, address: String) -> AccountStatus {
    let (unowned_tours, unowned_routes) = overview
        .unowned
        .map_or((0, 0), |counts| (counts.tours, counts.routes));
    // `accounts.first()`, not `current`: a phone has at most one account, and
    // it is this phone's one whether it is open or not. `current` is the open
    // one only; the same account is seen in `leave_account_server`.
    match overview.accounts.first() {
        Some(account) => AccountStatus {
            state: match (overview.state, account.connected) {
                (SessionState::SignedIn, true) => "signed_in",
                _ => "disconnected",
            }
            .into(),
            login: account.login.clone(),
            display: account.display.clone(),
            server: account.server.clone(),
            unowned_tours,
            unowned_routes,
        },
        None => AccountStatus {
            state: "no_account".into(),
            login: String::new(),
            display: String::new(),
            server: address,
            unowned_tours,
            unowned_routes,
        },
    }
}

#[uniffi::export]
impl CoreApp {
    pub fn account_status(&self) -> Result<AccountStatus, CoreError> {
        let overview = self.app.accounts()?;
        Ok(status(&overview, self.app.account_server()?))
    }

    /// Signs in with login name and password. `claim`: the user agreed that
    /// the entries without owner become the account's; without it,
    /// `CoreError::ClaimNeeded` comes before anything goes to the server.
    ///
    /// A phone has one account: with another login name than the account
    /// already here, this fails with `other_account_on_device` before any
    /// request. `too_many_attempts` carries the seconds to wait.
    pub fn account_sign_in(
        &self,
        login: String,
        password: String,
        device_name: String,
        claim: bool,
    ) -> Result<AccountStatus, CoreError> {
        self.app
            .sign_in(SignIn::Password { login, password }, &device_name, claim)?;
        self.account_status()
    }

    /// Signs in with an invitation code and the password the user chooses.
    ///
    /// A phone has one account: if the invitation is for another user than
    /// the account here, this fails with `other_account_on_device`, but only
    /// after the server answered. The new device on the server is removed
    /// again, yet the invitation is used up. The page should warn first.
    pub fn account_redeem_invite(
        &self,
        code: String,
        password: String,
        device_name: String,
        claim: bool,
    ) -> Result<AccountStatus, CoreError> {
        self.app
            .sign_in(SignIn::Invite { code, password }, &device_name, claim)?;
        self.account_status()
    }

    /// Signs in with a code from "add device" on another device.
    ///
    /// A phone has one account: if the code is for another user than the
    /// account here, this fails with `other_account_on_device`, but only
    /// after the server answered. The new device on the server is removed
    /// again, yet the code is used up. The page should warn first.
    pub fn account_redeem_device_code(
        &self,
        code: String,
        device_name: String,
        claim: bool,
    ) -> Result<AccountStatus, CoreError> {
        self.app
            .sign_in(SignIn::DeviceCode { code }, &device_name, claim)?;
        self.account_status()
    }

    /// Tells the server to forget this phone (if it cannot be reached, with
    /// `account_finish_sign_outs`) and drops the access here. With
    /// `keep_entries` the entries and the account stay: the status is `disconnected`, and a later sign-in of the same
    /// user connects it again. Without, the account is removed from the phone
    /// with all its tours, photos, notes and routes, and the status is
    /// `no_account` (not while recording: `recording_active`). Ask first,
    /// with `account_unsynced`. A running round stops.
    pub fn account_sign_out(&self, keep_entries: bool) -> Result<(), CoreError> {
        Ok(self.app.sign_out_device(keep_entries)?)
    }

    /// Tells the server of an earlier signing out it could not be told of
    /// then, so that it forgets this phone and stops waking it. True if
    /// nothing is left to tell; otherwise call it again later. Call it at the
    /// start and in the foreground, off the main thread: it blocks until the
    /// server answered or failed, and asks nobody if nothing is open.
    pub fn account_finish_sign_outs(&self) -> Result<bool, CoreError> {
        Ok(self.app.finish_sign_outs()?)
    }

    /// Asks the server whether this phone's access still holds, for the page
    /// "Konto" when it opens: an access the server no longer knows (the
    /// phone was signed out in Base) is dropped here, and the status says
    /// `disconnected`. Blocks until the server answered or failed.
    ///
    /// Without access, or when the server cannot be reached or answers
    /// otherwise, the status comes back as it is; only a locked account and
    /// a failure of the storage are errors.
    pub fn account_check(&self) -> Result<AccountStatus, CoreError> {
        match self.app.account_devices() {
            Ok(_)
            | Err(AppError::NotSignedIn)
            | Err(AppError::AccountGone)
            | Err(AppError::Sync(_)) => {}
            Err(error) => return Err(error.into()),
        }
        self.account_status()
    }

    /// What a scanned QR code or a pasted text is.
    pub fn account_scan(&self, text: String) -> ScannedCode {
        match parse_code_link(&text) {
            Some(CodeLink::Invite { server, code }) => ScannedCode::Invite { code, server },
            Some(CodeLink::Login { server, code }) => ScannedCode::Login { code, server },
            None => ScannedCode::Other,
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;
    use std::time::{SystemTime, UNIX_EPOCH};

    use zerogrid_server::Config;
    use zerogrid_server::config::Calls;
    use zerogrid_server::testing::{RunningServer, spawn};

    use crate::{
        CoreApp, CoreError, CoreListener, GuidanceInfo, RecordingInfo, ScannedCode, SyncInfo,
    };

    pub(crate) const PASSWORD: &str = "correct horse";

    pub(crate) struct Quiet;
    impl CoreListener for Quiet {
        fn on_error(&self, _message: String) {}
        fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
        fn on_recording(&self, _status: RecordingInfo) {}
        fn on_guidance(&self, _status: Option<GuidanceInfo>) {}
        fn on_sync(&self, _status: SyncInfo) {}
        fn on_tours_changed(&self, _tracks: Vec<String>) {}
        fn on_routes_changed(&self, _routes: Vec<String>) {}
        fn on_pack_changed(&self) {}
        fn on_messages_changed(&self) {}
        fn on_live(&self, _status: Option<crate::LiveInfo>, _ended: String) {}
        fn on_live_positions(&self) {}
        fn on_body_changed(&self) {}
    }

    /// A throwaway folder, removed again at the end.
    pub(crate) struct Dir(PathBuf);

    impl Dir {
        pub(crate) fn new(name: &str) -> Dir {
            let dir =
                std::env::temp_dir().join(format!("core-ffi-acc-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }

        pub(crate) fn sub(&self, name: &str) -> PathBuf {
            let dir = self.0.join(name);
            std::fs::create_dir_all(&dir).unwrap();
            dir
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Without the watcher: these tests keep no request open at the server.
    pub(crate) fn open(data: &Path) -> Arc<CoreApp> {
        let app = CoreApp::open(data.display().to_string(), Arc::new(Quiet)).unwrap();
        let timing = core_app::testing::SyncTiming {
            watch_wait: std::time::Duration::ZERO,
            ..core_app::testing::SyncTiming::default()
        };
        core_app::testing::set_sync_timing(&app.app, timing);
        app
    }

    /// A server that can do everything but wake phones.
    pub(crate) fn server(dir: &Path) -> RunningServer {
        let turn_secret_file = dir.join("turn-secret");
        std::fs::write(&turn_secret_file, "0123456789abcdef".repeat(3)).unwrap();
        spawn(Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.join("data")),
            public_url: None,
            apple: None,
            calls: Some(Calls {
                turn_url: "turn:192.0.2.1:3478".into(),
                turn_secret_file,
            }),
        })
        .unwrap()
    }

    fn now_ms() -> i64 {
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        i64::try_from(elapsed.as_millis()).unwrap()
    }

    pub(crate) fn invite(server: &RunningServer, login: &str) -> String {
        let display = format!("{}{}", login[..1].to_uppercase(), &login[1..]);
        server
            .accounts()
            .unwrap()
            .add_user(login, &display, now_ms())
            .unwrap()
    }

    fn account_requests(server: &RunningServer) -> Vec<String> {
        let lines = server.log_lines();
        lines.into_iter().filter(|l| l.contains("/api/")).collect()
    }

    fn code(error: CoreError) -> String {
        error.code().to_owned()
    }

    #[test]
    fn status_without_account() {
        let dir = Dir::new("none");
        let app = open(&dir.sub("app"));
        let status = app.account_status().unwrap();
        assert_eq!(status.state, "no_account");
        assert_eq!(status.login, "");
        assert_eq!(status.unowned_tours, 0);
        assert_eq!(status.unowned_routes, 0);
        // Signing out without an account is an error, not a crash.
        assert_eq!(
            code(app.account_sign_out(true).unwrap_err()),
            "not_signed_in"
        );
    }

    #[test]
    fn scan_tells_the_kinds() {
        let dir = Dir::new("scan");
        let app = open(&dir.sub("app"));
        let ScannedCode::Invite { code, server } = app.account_scan(
            "zerogrid://invite?v=1&server=http%3A%2F%2F192.0.2.1%3A8080&code=abcd-efgh-jkmn".into(),
        ) else {
            panic!("an invitation");
        };
        assert_eq!(server.as_deref(), Some("http://192.0.2.1:8080"));
        assert!(!code.is_empty());
        assert!(matches!(
            app.account_scan("zerogrid://invite?v=1&code=abcd-efgh-jkmn".into()),
            ScannedCode::Invite { server: None, .. }
        ));
        assert!(matches!(
            app.account_scan(
                "zerogrid://login?v=1&server=http%3A%2F%2F192.0.2.1%3A8080&code=abcd-efgh-jkmn"
                    .into()
            ),
            ScannedCode::Login { .. }
        ));
        // Pairing a tour to Base is none of the accounts' business.
        assert!(matches!(
            app.account_scan("zerogrid://pair?v=1&host=192.0.2.2&code=123456".into()),
            ScannedCode::Other
        ));
        assert!(matches!(
            app.account_scan("hello".into()),
            ScannedCode::Other
        ));
    }

    #[test]
    fn signing_in_and_out_keeps_the_account() {
        let dir = Dir::new("flow");
        let server = server(&dir.sub("a"));
        let data = dir.sub("app");
        let app = open(&data);
        // No server address yet.
        let error = app
            .account_sign_in("alex".into(), PASSWORD.into(), "Phone".into(), false)
            .unwrap_err();
        assert_eq!(code(error), "no_server_address");
        app.set_server_source(server.url.clone()).unwrap();

        let invite = invite(&server, "alex");
        let status = app
            .account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        assert_eq!(status.state, "signed_in");
        assert_eq!(status.login, "alex");
        assert_eq!(status.display, "Alex");
        assert!(status.server.starts_with("http://127.0.0.1:"));

        app.account_sign_out(true).unwrap();
        assert_eq!(app.account_status().unwrap().state, "disconnected");
        assert_eq!(app.account_status().unwrap().login, "alex");

        // Opening again, the account is still there but without access.
        drop(app);
        let app = open(&data);
        assert_eq!(app.account_status().unwrap().state, "disconnected");

        let wrong = app
            .account_sign_in("alex".into(), "not the one".into(), "Phone".into(), false)
            .unwrap_err();
        assert_eq!(code(wrong), "wrong_credentials");
        let status = app
            .account_sign_in(" Alex ".into(), PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        assert_eq!(status.state, "signed_in");
        drop(app);
        // Open at start: the account is resumed without asking the server.
        let app = open(&data);
        assert_eq!(app.account_status().unwrap().state, "signed_in");
    }

    #[test]
    fn a_second_account_is_refused_before_any_request() {
        let dir = Dir::new("second");
        let server = server(&dir.sub("a"));
        let app = open(&dir.sub("app"));
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        let before = account_requests(&server).len();
        let error = app
            .account_sign_in("kim".into(), PASSWORD.into(), "Phone".into(), false)
            .unwrap_err();
        assert_eq!(code(error), "other_account_on_device");
        assert_eq!(account_requests(&server).len(), before);
    }

    #[test]
    fn changing_the_server_disconnects() {
        let dir = Dir::new("change");
        let old = server(&dir.sub("old"));
        let new = server(&dir.sub("new"));
        let app = open(&dir.sub("app"));
        app.set_server_source(old.url.clone()).unwrap();
        let invite = invite(&old, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        assert_eq!(app.account_status().unwrap().state, "signed_in");

        app.set_server_source(format!("{}/", new.url)).unwrap();
        let status = app.account_status().unwrap();
        assert_eq!(status.state, "disconnected");
        assert_eq!(status.login, "alex");
        // The new address never heard from the account.
        assert!(account_requests(&new).is_empty());
        // The old server was told to forget the device.
        assert!(
            old.log_lines().iter().any(|l| l.contains("DELETE")),
            "{:?}",
            old.log_lines()
        );
    }

    #[test]
    fn the_same_server_written_another_way_keeps_the_account() {
        let dir = Dir::new("same");
        let server = server(&dir.sub("a"));
        let app = open(&dir.sub("app"));
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        app.set_server_source(format!("{}/", server.url)).unwrap();
        assert_eq!(app.account_status().unwrap().state, "signed_in");
        // Clearing the address does not make the account lose its access.
        app.set_server_source(String::new()).unwrap();
        assert_eq!(app.account_status().unwrap().state, "signed_in");
    }

    #[test]
    fn the_check_notices_a_phone_signed_out_elsewhere() {
        let dir = Dir::new("check");
        let server = server(&dir.sub("a"));
        let phone = open(&dir.sub("phone"));
        phone.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        phone
            .account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        // Nothing changed at the server: the check keeps the access.
        assert_eq!(phone.account_check().unwrap().state, "signed_in");

        // Another device of the same user signs the phone out.
        let other = open(&dir.sub("other"));
        other.set_server_source(server.url.clone()).unwrap();
        other
            .account_sign_in("alex".into(), PASSWORD.into(), "Other".into(), false)
            .unwrap();
        let devices = other.app.account_devices().unwrap();
        let theirs = devices.iter().find(|d| !d.current).unwrap();
        other.app.remove_account_device(theirs.id).unwrap();

        // The local status alone does not know yet; the check does.
        assert_eq!(phone.account_status().unwrap().state, "signed_in");
        let status = phone.account_check().unwrap();
        assert_eq!(
            (status.state.as_str(), status.login.as_str()),
            ("disconnected", "alex")
        );
        // Without access, the check asks nobody and says the same.
        assert_eq!(phone.account_check().unwrap().state, "disconnected");
    }

    #[test]
    fn the_check_without_the_server_keeps_the_access() {
        let dir = Dir::new("check-off");
        let server = server(&dir.sub("a"));
        let phone = open(&dir.sub("phone"));
        phone.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        phone
            .account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        drop(server);
        assert_eq!(phone.account_check().unwrap().state, "signed_in");
        // And without any account, too.
        let empty = open(&dir.sub("empty"));
        assert_eq!(empty.account_check().unwrap().state, "no_account");
    }

    pub(crate) fn fix(i: i64) -> crate::FixInput {
        crate::FixInput {
            lat: 47.572 + i as f64 * 0.0002,
            lon: 11.543 + i as f64 * 0.0002,
            ele: Some(800.0 + i as f64),
            time_ms: 1_700_000_000_000 + i * 4000,
            h_accuracy_m: Some(5.0),
            speed_mps: Some(1.4),
            course_deg: Some(45.0),
        }
    }

    #[test]
    fn opening_after_a_crash_while_recording_offers_the_recording() {
        let dir = Dir::new("crash");
        let server = server(&dir.sub("a"));
        let data = dir.sub("app");
        let app = open(&data);
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        app.start_recording("hike".into()).unwrap();
        for i in 0..20 {
            app.handle_fix(fix(i));
        }
        // The app goes away without stopping the recording.
        drop(app);

        let app = open(&data);
        assert_eq!(app.account_status().unwrap().state, "signed_in");
        assert_eq!(app.recording_status().phase, "idle");
        assert!(app.interrupted_recording().unwrap().is_some());
        assert_eq!(app.continue_interrupted().unwrap().phase, "recording");
    }

    #[test]
    fn opening_with_a_disconnected_account_works() {
        let dir = Dir::new("gone");
        let server = server(&dir.sub("a"));
        let data = dir.sub("app");
        let app = open(&data);
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        app.start_recording("hike".into()).unwrap();
        for i in 0..20 {
            app.handle_fix(fix(i));
        }
        app.stop_recording().unwrap();
        app.account_sign_out(true).unwrap();
        drop(app);

        let app = open(&data);
        let status = app.account_status().unwrap();
        assert_eq!(
            (status.state.as_str(), status.login.as_str()),
            ("disconnected", "alex")
        );
        // The entries are still there and the app records as before.
        assert_eq!(app.list_tracks().unwrap().len(), 1);
        app.start_recording("hike".into()).unwrap();
    }

    #[test]
    fn sign_out_without_keeping_empties_the_phone() {
        let dir = Dir::new("empty");
        let server = server(&dir.sub("a"));
        let data = dir.sub("app");
        let app = open(&data);
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(&server, "alex");
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
        app.start_recording("hike".into()).unwrap();
        for i in 0..20 {
            app.handle_fix(fix(i));
        }
        app.stop_recording().unwrap().unwrap();
        assert_eq!(app.list_tracks().unwrap().len(), 1);
        assert_eq!(app.account_unsynced().unwrap().tours, 1);

        app.account_sign_out(false).unwrap();
        // The account and its tours are gone; the server forgot the phone.
        assert_eq!(app.account_status().unwrap().state, "no_account");
        assert!(app.list_tracks().unwrap().is_empty());
        assert_eq!(app.sync_status().unwrap().phase, "off");
        assert!(
            server.log_lines().iter().any(|l| l.contains("DELETE")),
            "{:?}",
            server.log_lines()
        );
        // And so after opening again.
        drop(app);
        let app = open(&data);
        assert_eq!(app.account_status().unwrap().state, "no_account");
        assert!(app.list_tracks().unwrap().is_empty());
    }

    #[test]
    fn errors_carry_the_codes_of_base_and_their_numbers() {
        use core_app::{AppError, OwnedCounts, SyncError};
        let claim = CoreError::from(AppError::ClaimNeeded(OwnedCounts {
            tours: 3,
            routes: 2,
            flights: 1,
            gear: 5,
            modules: 4,
        }));
        assert_eq!(claim.code(), "claim_needed");
        assert!(matches!(
            claim,
            CoreError::ClaimNeeded {
                tours: 3,
                routes: 2,
                flights: 1,
                gear: 5,
                modules: 4,
                ..
            }
        ));
        let wait = CoreError::from(AppError::Sync(SyncError::TooManyAttempts {
            retry_after_s: 30,
        }));
        assert_eq!(wait.code(), "too_many_attempts");
        assert!(matches!(
            wait,
            CoreError::TooManyAttempts {
                retry_after_s: 30,
                ..
            }
        ));
        for (error, expected) in [
            (AppError::NoServerAddress, "no_server_address"),
            (AppError::AccountGone, "account_gone"),
            (AppError::AccountDisabled, "account_disabled"),
            (AppError::WrongPassword, "wrong_password"),
            (AppError::NoLocalPassword, "no_local_password"),
            (AppError::NotSignedIn, "not_signed_in"),
            (AppError::OtherAccountOnDevice, "other_account_on_device"),
            (AppError::RecordingActive, "recording_active"),
            (AppError::Sync(SyncError::Unreachable), "unreachable"),
            (AppError::Sync(SyncError::InvalidCode), "invalid_code"),
            (AppError::Sync(SyncError::ExpiredCode), "expired_code"),
            (AppError::Sync(SyncError::WeakPassword), "weak_password"),
            (AppError::Sync(SyncError::NotAServer), "not_a_server"),
            (AppError::Sync(SyncError::AccountsOff), "accounts_off"),
            (AppError::Sync(SyncError::BadAddress), "bad_address"),
            (AppError::NotFetchedYet, "not_fetched_yet"),
        ] {
            assert_eq!(CoreError::from(error).code(), expected);
        }
    }
}
