//! Users, invites and devices in the SQLite database, without HTTP.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::accounts::{
    Accounts, AccountsError, Caller, DEVICE_CODE_VALID_MS, INVITE_VALID_MS,
};

use core_sync::wire::{
    AppKind, ChangePassword, Login, NewDevice, RedeemDeviceCode, RedeemInvite, Session,
};

const T: i64 = 1_800_000_000_000;
const PASSWORD: &str = "correct horse";

fn device(name: &str) -> NewDevice {
    NewDevice {
        name: name.into(),
        app: AppKind::Base,
    }
}

fn redeem(code: &str, password: &str) -> RedeemInvite {
    RedeemInvite {
        code: code.into(),
        password: password.into(),
        device: device("Laptop"),
    }
}

fn login(name: &str, password: &str) -> Login {
    Login {
        login: name.into(),
        password: password.into(),
        device: device("Phone"),
    }
}

fn open() -> (TempDir, Accounts) {
    let dir = tempfile::tempdir().unwrap();
    let accounts = Accounts::open(&dir.path().join("data")).unwrap();
    (dir, accounts)
}

/// A user with a password and one device.
fn user(accounts: &Accounts, name: &str) -> Session {
    let code = accounts.add_user(name, name, T).unwrap();
    accounts.redeem_invite(&redeem(&code, PASSWORD), T).unwrap()
}

fn caller(accounts: &Accounts, session: &Session) -> Caller {
    accounts.authenticate(&session.token, T).unwrap()
}

#[test]
fn devices_alive_leaves_out_the_gone_and_the_disabled() {
    let (_dir, accounts) = open();
    let (alex, kim) = (user(&accounts, "alex"), user(&accounts, "kim"));
    let phone = accounts.login(&login("alex", PASSWORD), T).unwrap();
    let all = [kim.device.id, phone.device.id, Uuid::nil(), alex.device.id];
    let alive = |expected: &[Uuid]| {
        assert_eq!(accounts.devices_alive(&all).unwrap(), expected);
    };
    alive(&[kim.device.id, phone.device.id, alex.device.id]);
    accounts
        .remove_device(&caller(&accounts, &alex), phone.device.id)
        .unwrap();
    alive(&[kim.device.id, alex.device.id]);
    accounts.set_disabled("kim", true).unwrap();
    alive(&[alex.device.id]);
    accounts.set_disabled("kim", false).unwrap();
    alive(&[kim.device.id, alex.device.id]);
}

#[test]
fn invite_then_login() {
    let (_dir, accounts) = open();
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    let session = accounts.redeem_invite(&redeem(&code, PASSWORD), T).unwrap();
    assert_eq!(session.user.login, "alex");
    assert_eq!(session.token.len(), 64);
    let caller = accounts.authenticate(&session.token, T).unwrap();
    assert_eq!(caller.user, session.user);
    assert_eq!(caller.device, session.device.id);

    let second = accounts.login(&login("alex", PASSWORD), T).unwrap();
    assert_ne!(second.device.id, session.device.id);
    assert_ne!(second.token, session.token);
    let devices = accounts.devices(&caller).unwrap();
    assert_eq!(devices.len(), 2);
    assert_eq!(devices.iter().filter(|d| d.current).count(), 1);
    assert!(
        devices
            .iter()
            .any(|d| d.current && d.id == session.device.id)
    );
    assert_eq!(accounts.me(&caller).unwrap().device.id, session.device.id);
}

#[test]
fn code_is_single_use_and_survives_a_failed_try() {
    let (_dir, accounts) = open();
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    assert!(matches!(
        accounts.redeem_invite(&redeem(&code, "kurz"), T),
        Err(AccountsError::WeakPassword)
    ));
    let mut bad_name = redeem(&code, PASSWORD);
    bad_name.device.name = "  ".into();
    assert!(matches!(
        accounts.redeem_invite(&bad_name, T),
        Err(AccountsError::InvalidName)
    ));
    accounts.redeem_invite(&redeem(&code, PASSWORD), T).unwrap();
    assert!(matches!(
        accounts.redeem_invite(&redeem(&code, PASSWORD), T),
        Err(AccountsError::ExpiredCode)
    ));
}

#[test]
fn unknown_code_is_invalid() {
    let (_dir, accounts) = open();
    assert!(matches!(
        accounts.redeem_invite(&redeem("ABCD-EFGH-2345", PASSWORD), T),
        Err(AccountsError::InvalidCode)
    ));
    assert!(matches!(
        accounts.redeem_invite(&redeem("nonsense", PASSWORD), T),
        Err(AccountsError::InvalidCode)
    ));
}

#[test]
fn code_expires_after_seven_days() {
    let (_dir, accounts) = open();
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    assert!(matches!(
        accounts.redeem_invite(&redeem(&code, PASSWORD), T + INVITE_VALID_MS),
        Err(AccountsError::ExpiredCode)
    ));
    accounts
        .redeem_invite(&redeem(&code, PASSWORD), T + INVITE_VALID_MS - 1)
        .unwrap();
}

#[test]
fn code_from_the_future_does_not_count_yet() {
    let (_dir, accounts) = open();
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    let early = accounts.redeem_invite(&redeem(&code, PASSWORD), T - 3_600_000);
    assert!(matches!(
        early,
        Err(AccountsError::InvalidCode | AccountsError::ExpiredCode)
    ));
    accounts
        .redeem_invite(&redeem(&code, PASSWORD), T + 1)
        .unwrap();
}

#[test]
fn typed_sloppily() {
    let (_dir, accounts) = open();
    let code = accounts.add_user(" ALEX ", "Alex", T).unwrap();
    let lower = code.to_lowercase();
    let typed = format!("{}-{}-{}", &lower[..4], &lower[4..8], &lower[8..]);
    let session = accounts
        .redeem_invite(&redeem(&format!(" {typed} "), PASSWORD), T)
        .unwrap();
    assert_eq!(session.user.login, "alex");
    accounts.login(&login(" ALEX ", PASSWORD), T).unwrap();
}

#[test]
fn unicode_password() {
    let (_dir, accounts) = open();
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    accounts
        .redeem_invite(&redeem(&code, "pa\u{0308}ssword1"), T)
        .unwrap();
    accounts
        .login(&login("alex", "p\u{00e4}ssword1"), T)
        .unwrap();
}

#[test]
fn wrong_password_and_unknown_user_look_the_same() {
    let (_dir, accounts) = open();
    user(&accounts, "alex");
    accounts.add_user("kim", "Kim", T).unwrap(); // no password yet
    assert!(matches!(
        accounts.login(&login("alex", "wrong password"), T),
        Err(AccountsError::WrongCredentials)
    ));
    assert!(matches!(
        accounts.login(&login("nobody", PASSWORD), T),
        Err(AccountsError::WrongCredentials)
    ));
    assert!(matches!(
        accounts.login(&login("kim", PASSWORD), T),
        Err(AccountsError::WrongCredentials)
    ));
}

#[test]
fn users_are_apart() {
    let (_dir, accounts) = open();
    let alex = user(&accounts, "alex");
    let kim = user(&accounts, "kim");
    let (alex_caller, kim_caller) = (caller(&accounts, &alex), caller(&accounts, &kim));
    assert!(matches!(
        accounts.remove_device(&alex_caller, kim.device.id),
        Err(AccountsError::UnknownDevice)
    ));
    assert!(matches!(
        accounts.remove_device(&alex_caller, Uuid::now_v7()),
        Err(AccountsError::UnknownDevice)
    ));
    accounts.authenticate(&kim.token, T).unwrap();
    let seen = accounts.devices(&alex_caller).unwrap();
    assert!(seen.iter().all(|d| d.id != kim.device.id));
    assert_eq!(accounts.devices(&kim_caller).unwrap().len(), 1);
}

#[test]
fn removed_device_is_out() {
    let (_dir, accounts) = open();
    let first = user(&accounts, "alex");
    let second = accounts.login(&login("alex", PASSWORD), T).unwrap();
    let caller = caller(&accounts, &first);
    accounts.remove_device(&caller, second.device.id).unwrap();
    assert!(matches!(
        accounts.authenticate(&second.token, T),
        Err(AccountsError::Unauthorized)
    ));
    accounts.authenticate(&first.token, T).unwrap();
    assert!(matches!(
        accounts.authenticate("0123", T),
        Err(AccountsError::Unauthorized)
    ));
}

#[test]
fn disabled_user_is_out_and_back() {
    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    accounts.set_disabled("alex", true).unwrap();
    assert!(matches!(
        accounts.authenticate(&session.token, T),
        Err(AccountsError::Disabled)
    ));
    assert!(matches!(
        accounts.login(&login("alex", PASSWORD), T),
        Err(AccountsError::Disabled)
    ));
    assert!(accounts.users().unwrap()[0].disabled);
    accounts.set_disabled("alex", false).unwrap();
    let caller = accounts.authenticate(&session.token, T).unwrap();
    accounts.login(&login("alex", PASSWORD), T).unwrap();
    assert_eq!(accounts.devices(&caller).unwrap().len(), 2);
    assert!(matches!(
        accounts.set_disabled("nobody", true),
        Err(AccountsError::UnknownUser)
    ));
}

#[test]
fn new_invite_resets_the_password_and_keeps_devices() {
    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    let first = accounts.invite("alex", T + 10).unwrap();
    let second = accounts.invite("alex", T + 20).unwrap();
    assert!(matches!(
        accounts.redeem_invite(&redeem(&first, "another pass"), T + 30),
        Err(AccountsError::ExpiredCode)
    ));
    let renewed = accounts
        .redeem_invite(&redeem(&second, "another pass"), T + 30)
        .unwrap();
    assert_eq!(renewed.user.id, session.user.id);
    assert!(matches!(
        accounts.login(&login("alex", PASSWORD), T + 40),
        Err(AccountsError::WrongCredentials)
    ));
    accounts
        .login(&login("alex", "another pass"), T + 40)
        .unwrap();
    accounts.authenticate(&session.token, T + 40).unwrap();
    assert!(matches!(
        accounts.invite("nobody", T),
        Err(AccountsError::UnknownUser)
    ));
}

#[test]
fn device_code_lasts_ten_minutes_and_one_device() {
    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    let caller = caller(&accounts, &session);
    let issued = accounts.device_code(&caller, T).unwrap();
    assert_eq!(issued.expires_in_s, 600);
    let request = |code: &str| RedeemDeviceCode {
        code: code.into(),
        device: device("Tablet"),
    };
    let added = accounts
        .redeem_device_code(&request(&issued.code), T + DEVICE_CODE_VALID_MS - 1)
        .unwrap();
    assert_eq!(added.user.login, "alex");
    assert_ne!(added.device.id, session.device.id);
    assert!(matches!(
        accounts.redeem_device_code(&request(&issued.code), T + 1),
        Err(AccountsError::ExpiredCode)
    ));
    let late = accounts.device_code(&caller, T).unwrap();
    assert!(matches!(
        accounts.redeem_device_code(&request(&late.code), T + DEVICE_CODE_VALID_MS),
        Err(AccountsError::ExpiredCode)
    ));
    assert!(matches!(
        accounts.redeem_device_code(&request("ABCDEFGH2345"), T),
        Err(AccountsError::InvalidCode)
    ));
    // An invite code is not a device code.
    let invite = accounts.invite("alex", T).unwrap();
    assert!(matches!(
        accounts.redeem_device_code(&request(&invite), T),
        Err(AccountsError::InvalidCode)
    ));
    assert_eq!(accounts.devices(&caller).unwrap().len(), 2);
}

#[test]
fn password_change_needs_the_old_one() {
    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    let caller = caller(&accounts, &session);
    let change = |old: &str, new: &str| ChangePassword {
        old: old.into(),
        new: new.into(),
    };
    assert!(matches!(
        accounts.change_password(&caller, &change("wrong one", "brand new pass")),
        Err(AccountsError::WrongCredentials)
    ));
    assert!(matches!(
        accounts.change_password(&caller, &change(PASSWORD, "short")),
        Err(AccountsError::WeakPassword)
    ));
    accounts.check_password(&caller, PASSWORD).unwrap();
    assert!(matches!(
        accounts.check_password(&caller, "wrong one"),
        Err(AccountsError::WrongCredentials)
    ));
    accounts
        .change_password(&caller, &change(PASSWORD, "brand new pass"))
        .unwrap();
    accounts.login(&login("alex", "brand new pass"), T).unwrap();
    assert!(matches!(
        accounts.login(&login("alex", PASSWORD), T),
        Err(AccountsError::WrongCredentials)
    ));
}

#[test]
fn login_taken() {
    let (_dir, accounts) = open();
    accounts.add_user("alex", "Alex", T).unwrap();
    assert!(matches!(
        accounts.add_user("ALEX", "Other", T),
        Err(AccountsError::LoginTaken)
    ));
    assert!(matches!(
        accounts.add_user("a", "Alex", T),
        Err(AccountsError::InvalidLogin)
    ));
    assert!(matches!(
        accounts.add_user("kim", " ", T),
        Err(AccountsError::InvalidName)
    ));
}

#[test]
fn users_list_counts_devices_and_passwords() {
    let (_dir, accounts) = open();
    user(&accounts, "alex");
    accounts.add_user("kim", "Kim", T).unwrap();
    let rows = accounts.users().unwrap();
    assert_eq!(rows.len(), 2);
    let alex = rows.iter().find(|r| r.user.login == "alex").unwrap();
    let kim = rows.iter().find(|r| r.user.login == "kim").unwrap();
    assert_eq!(
        (alex.devices, alex.password_set, alex.disabled),
        (1, true, false)
    );
    assert_eq!((kim.devices, kim.password_set), (0, false));
}

#[test]
fn last_seen_is_written_at_most_once_a_minute() {
    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    let caller = caller(&accounts, &session);
    let seen = |accounts: &Accounts| accounts.devices(&caller).unwrap()[0].last_seen_ms;
    assert_eq!(seen(&accounts), T);
    accounts.authenticate(&session.token, T + 59_000).unwrap();
    assert_eq!(seen(&accounts), T);
    accounts.authenticate(&session.token, T + 60_000).unwrap();
    assert_eq!(seen(&accounts), T + 60_000);
}

#[test]
fn reopen_keeps_everything() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let token = {
        let accounts = Accounts::open(&data).unwrap();
        user(&accounts, "alex").token
    };
    let accounts = Accounts::open(&data).unwrap();
    accounts.authenticate(&token, T).unwrap();
    accounts.login(&login("alex", PASSWORD), T).unwrap();
}

#[test]
fn database_holds_no_secret() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("data");
    let accounts = Accounts::open(&data).unwrap();
    let password = "sehr geheimes Passwort";
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    let session = accounts.redeem_invite(&redeem(&code, password), T).unwrap();
    let second = accounts.login(&login("alex", password), T).unwrap();
    let caller = accounts.authenticate(&session.token, T).unwrap();
    let device_code = accounts.device_code(&caller, T).unwrap().code;
    let secrets = [password, &code, &session.token, &second.token, &device_code];
    let mut found_files = 0;
    for entry in std::fs::read_dir(&data).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !name.starts_with("zerogrid.sqlite") {
            continue;
        }
        found_files += 1;
        let bytes = std::fs::read(&path).unwrap();
        for secret in secrets {
            assert!(
                !bytes.windows(secret.len()).any(|w| w == secret.as_bytes()),
                "a secret is in {name}"
            );
        }
    }
    assert!(found_files >= 1);
}

#[test]
fn errors_and_rows_do_not_print_secrets() {
    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    let shown = format!("{:?}", accounts.authenticate("deadbeef", T));
    assert!(!shown.contains("deadbeef"));
    assert!(!format!("{:?}", accounts.users().unwrap()).contains(&session.token));
}

#[test]
fn authenticate_does_not_wait_for_a_login() {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    let (_dir, accounts) = open();
    let session = user(&accounts, "alex");
    let started = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            started.store(true, Ordering::SeqCst);
            for _ in 0..8 {
                let result = accounts.login(&login("alex", "wrong password"), T);
                assert!(matches!(result, Err(AccountsError::WrongCredentials)));
            }
            done.store(true, Ordering::SeqCst);
        });
        while !started.load(Ordering::SeqCst) {
            std::thread::yield_now();
        }
        let mut during_login = 0;
        for _ in 0..50 {
            let busy = !done.load(Ordering::SeqCst);
            let begin = Instant::now();
            accounts.authenticate(&session.token, T).unwrap();
            let took = begin.elapsed();
            assert!(took < Duration::from_millis(50), "took {took:?}");
            if busy {
                during_login += 1;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(during_login > 0, "no authenticate ran during a login");
    });
}

#[test]
fn two_redeems_of_one_code_give_one_session() {
    use std::sync::Barrier;

    let (_dir, accounts) = open();
    let code = accounts.add_user("alex", "Alex", T).unwrap();
    let barrier = Barrier::new(2);
    let results: Vec<Result<Session, AccountsError>> = std::thread::scope(|scope| {
        let threads: Vec<_> = (0..2)
            .map(|_| {
                scope.spawn(|| {
                    barrier.wait();
                    accounts.redeem_invite(&redeem(&code, PASSWORD), T)
                })
            })
            .collect();
        threads.into_iter().map(|t| t.join().unwrap()).collect()
    });
    assert_eq!(results.iter().filter(|r| r.is_ok()).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| matches!(r, Err(AccountsError::ExpiredCode)))
            .count(),
        1
    );
    assert_eq!(accounts.users().unwrap()[0].devices, 1);
}
