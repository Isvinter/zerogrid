//! The account client against the real test server.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use core_sync::client::AccountClient;
use core_sync::error::SyncError;
use core_sync::wire::{
    AppKind, ChangePassword, Login, NewDevice, RedeemDeviceCode, RedeemInvite, Session,
};
use tempfile::TempDir;
use zerogrid_server::Config;
use zerogrid_server::accounts::Accounts;
use zerogrid_server::testing::{self, RunningServer};

const PASSWORD: &str = "correct horse";

struct Server {
    running: RunningServer,
    _dir: TempDir,
}

impl Server {
    fn start(accounts: bool) -> Server {
        let dir = tempfile::tempdir().unwrap();
        let config = Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.path().join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: accounts.then(|| dir.path().join("data")),
            public_url: None,
            apple: None,
            calls: None,
        };
        Server {
            running: testing::spawn(config).unwrap(),
            _dir: dir,
        }
    }

    fn client(&self) -> AccountClient {
        AccountClient::new(&self.running.url).unwrap()
    }

    fn accounts(&self) -> Arc<Accounts> {
        self.running.accounts().unwrap()
    }

    /// A user with `PASSWORD`, and the session of its first device.
    fn user(&self, login: &str) -> Session {
        let code = self.accounts().add_user(login, login, now_ms()).unwrap();
        self.client()
            .redeem_invite(&RedeemInvite {
                code,
                password: PASSWORD.into(),
                device: device("first"),
            })
            .unwrap()
    }
}

fn now_ms() -> i64 {
    i64::try_from(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis(),
    )
    .unwrap()
}

fn device(name: &str) -> NewDevice {
    NewDevice {
        name: name.into(),
        app: AppKind::Base,
    }
}

fn login(name: &str, password: &str) -> Login {
    Login {
        login: name.into(),
        password: password.into(),
        device: device("other"),
    }
}

#[test]
fn round_trip() {
    let server = Server::start(true);
    let client = server.client();
    let status = client.status().unwrap();
    assert!(status.accounts);
    assert_eq!(status.api, 1);

    let first = server.user("alex");
    assert_eq!(first.user.login, "alex");
    let me = client.me(&first.token).unwrap();
    assert_eq!(me.user.id, first.user.id);
    assert!(me.device.current);

    // A second device through a device code.
    let code = client.device_code(&first.token).unwrap();
    assert!(code.expires_in_s > 0);
    let second_client = server.client();
    let second = second_client
        .redeem_device_code(&RedeemDeviceCode {
            code: code.code.clone(),
            device: device("second"),
        })
        .unwrap();
    assert_eq!(second.user.id, first.user.id);
    let devices = client.devices(&first.token).unwrap();
    assert_eq!(devices.len(), 2);
    // The code is used up; the server reports that like an expired one.
    assert_eq!(
        second_client
            .redeem_device_code(&RedeemDeviceCode {
                code: code.code,
                device: device("third"),
            })
            .unwrap_err(),
        SyncError::ExpiredCode
    );

    // Password.
    client.check_password(&first.token, PASSWORD).unwrap();
    assert_eq!(
        client
            .check_password(&first.token, "not it at all")
            .unwrap_err(),
        SyncError::WrongCredentials
    );
    client
        .change_password(
            &first.token,
            &ChangePassword {
                old: PASSWORD.into(),
                new: "another horse".into(),
            },
        )
        .unwrap();
    client.login(&login("alex", "another horse")).unwrap();

    // Removing a device ends its token.
    client
        .remove_device(&first.token, second.device.id)
        .unwrap();
    assert_eq!(client.me(&second.token).unwrap_err(), SyncError::SignedOut);
    assert_eq!(
        client
            .remove_device(&first.token, second.device.id)
            .unwrap_err(),
        SyncError::NotFound
    );
    client.me(&first.token).unwrap();
}

#[test]
fn each_error_maps() {
    let server = Server::start(true);
    let client = server.client();
    server.user("alex");

    assert_eq!(
        client.login(&login("alex", "wrong password")).unwrap_err(),
        SyncError::WrongCredentials
    );

    // Unknown code.
    let unknown = RedeemInvite {
        code: "ABCDEFGH2345".into(),
        password: PASSWORD.into(),
        device: device("d"),
    };
    assert_eq!(
        client.redeem_invite(&unknown).unwrap_err(),
        SyncError::InvalidCode
    );

    // Expired code: issued eight days ago.
    let old = now_ms() - 8 * 24 * 3600 * 1000;
    let expired = server.accounts().add_user("kim", "Kim", old).unwrap();
    assert_eq!(
        client
            .redeem_invite(&RedeemInvite {
                code: expired,
                password: PASSWORD.into(),
                device: device("d"),
            })
            .unwrap_err(),
        SyncError::ExpiredCode
    );

    // Weak password.
    let fresh = server.accounts().add_user("sam", "Sam", now_ms()).unwrap();
    assert_eq!(
        client
            .redeem_invite(&RedeemInvite {
                code: fresh,
                password: "short".into(),
                device: device("d"),
            })
            .unwrap_err(),
        SyncError::WeakPassword
    );

    // Disabled user: login, me and redeeming a code.
    let session = server.user("lou");
    let code = client.device_code(&session.token).unwrap();
    server.accounts().set_disabled("lou", true).unwrap();
    assert_eq!(
        client.login(&login("lou", PASSWORD)).unwrap_err(),
        SyncError::Disabled
    );
    assert_eq!(client.me(&session.token).unwrap_err(), SyncError::Disabled);
    assert_eq!(
        client
            .redeem_device_code(&RedeemDeviceCode {
                code: code.code,
                device: device("d"),
            })
            .unwrap_err(),
        SyncError::Disabled
    );

    // The sixth wrong guess is held back.
    let mut last = None;
    for _ in 0..6 {
        last = Some(client.login(&login("alex", "wrong password")).unwrap_err());
    }
    match last {
        Some(SyncError::TooManyAttempts { retry_after_s }) => assert!(retry_after_s > 0),
        other => panic!("{other:?}"),
    }
}

#[test]
fn server_without_accounts() {
    let server = Server::start(false);
    let client = server.client();
    assert!(!client.status().unwrap().accounts);
    assert_eq!(
        client.login(&login("alex", PASSWORD)).unwrap_err(),
        SyncError::AccountsOff
    );
    assert_eq!(client.me("token").unwrap_err(), SyncError::AccountsOff);
}

#[test]
fn closed_port_is_unreachable() {
    let client = AccountClient::new("127.0.0.1:1").unwrap();
    assert_eq!(client.status().unwrap_err(), SyncError::Unreachable);
}

/// A server that answers every request with `reply`.
fn canned(reply: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { return };
            let mut buf = [0u8; 4096];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(reply.as_bytes());
        }
    });
    addr.to_string()
}

#[test]
fn other_web_server_is_not_a_server() {
    let html = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 13\r\nConnection: close\r\n\r\n<html></html>";
    let client = AccountClient::new(&canned(html)).unwrap();
    assert_eq!(client.status().unwrap_err(), SyncError::NotAServer);
    assert_eq!(
        client.login(&login("alex", PASSWORD)).unwrap_err(),
        SyncError::NotAServer
    );
    assert_eq!(
        client.remove_device("t", uuid::Uuid::nil()).unwrap_err(),
        SyncError::NotAServer
    );
}

#[test]
fn redirect_is_not_followed() {
    let redirect = "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";
    let client = AccountClient::new(&canned(redirect)).unwrap();
    assert_eq!(client.status().unwrap_err(), SyncError::NotAServer);
}

#[test]
fn other_api_version_is_unsupported() {
    let body = r#"{"api":2,"server":"9","free_bytes":0}"#;
    let reply: &'static str = Box::leak(
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .into_boxed_str(),
    );
    let client = AccountClient::new(&canned(reply)).unwrap();
    assert_eq!(client.status().unwrap_err(), SyncError::Unsupported);
}

#[test]
fn address_is_normalised() {
    let client = AccountClient::new("127.0.0.1:8770").unwrap();
    assert_eq!(client.address(), "http://127.0.0.1:8770/");
    let client = AccountClient::new("HTTP://Example.org").unwrap();
    assert_eq!(client.address(), "http://example.org/");
}

#[test]
fn bad_address() {
    for input in ["", "   ", "http://", "http://user@host:1"] {
        assert!(
            matches!(AccountClient::new(input), Err(SyncError::BadAddress)),
            "{input}"
        );
    }
}

#[test]
fn errors_and_clients_do_not_show_secrets() {
    let client = AccountClient::new("127.0.0.1:1").unwrap();
    let error = client.login(&login("alex", "SECRET-PASSWORD")).unwrap_err();
    assert!(!format!("{error:?} {error}").contains("SECRET"));
    let shown = format!("{client:?}");
    assert!(!shown.contains("SECRET"), "{shown}");
}
