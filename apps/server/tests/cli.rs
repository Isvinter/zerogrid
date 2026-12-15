//! The built `zerogrid-server` program: user commands, lock file, warnings.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use core_sync::wire::{AppKind, NewDevice, RedeemInvite};
use ring::rand::SystemRandom;
use ring::signature::{ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;
use uuid::Uuid;
use zerogrid_server::accounts::{Accounts, Caller};
use zerogrid_server::db::Db;
use zerogrid_server::files::Files;

const BIN: &str = env!("CARGO_BIN_EXE_zerogrid-server");

struct Setup {
    dir: TempDir,
    config: PathBuf,
}

impl Setup {
    fn new(listen: &str, with_data: bool, public_url: Option<&str>) -> Setup {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().display();
        let mut text = format!(
            "library = \"{root}/lib\"\nupload_key = \"{}\"\nlisten = \"{listen}\"\n",
            zerogrid_server::new_key().unwrap()
        );
        if with_data {
            text.push_str(&format!("data = \"{root}/data\"\n"));
        }
        if let Some(url) = public_url {
            text.push_str(&format!("public_url = \"{url}\"\n"));
        }
        let config = dir.path().join("server.toml");
        std::fs::write(&config, text).unwrap();
        Setup { dir, config }
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(BIN)
            .arg("--config")
            .arg(&self.config)
            .args(args)
            .output()
            .unwrap()
    }
}

fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// A server process; killed when dropped.
struct Served {
    child: Child,
    /// stderr up to and including the "listening on" line.
    log: String,
    addr: String,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[allow(clippy::zombie_processes)] // `Served` kills and waits in `drop`.
fn serve(config: &Path) -> Served {
    let mut child = Command::new(BIN)
        .arg("--config")
        .arg(config)
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut lines = BufReader::new(child.stderr.take().unwrap()).lines();
    let mut log = String::new();
    while let Some(Ok(line)) = lines.next() {
        log.push_str(&line);
        log.push('\n');
        if let Some(addr) = line.split("listening on ").nth(1) {
            let addr = addr.trim().to_string();
            // Keep draining so the server never blocks on a full pipe.
            std::thread::spawn(move || lines.for_each(drop));
            return Served { child, log, addr };
        }
    }
    let _ = child.kill();
    panic!("server did not start: {log}");
}

#[test]
fn add_prints_code_and_link() {
    let setup = Setup::new("127.0.0.1:0", true, None);
    let output = setup.run(&["user", "add", "alex", "--display", "Alex"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 3, "{text}");
    let code = lines[0].as_bytes();
    assert_eq!(code.len(), 14);
    for (i, b) in code.iter().enumerate() {
        if i == 4 || i == 9 {
            assert_eq!(*b, b'-');
        } else {
            assert!(
                b.is_ascii_uppercase() || (b'2'..=b'9').contains(b),
                "{text}"
            );
        }
    }
    assert!(lines[1].starts_with("zerogrid://invite?v=1&"), "{text}");
    assert!(!lines[1].contains("server="), "{text}");
    assert_eq!(lines[2], "valid for 7 days");

    // `invite` for the same user prints the same shape.
    let again = setup.run(&["user", "invite", "alex"]);
    assert_eq!(again.status.code(), Some(0));
    assert_eq!(stdout(&again).lines().count(), 3);

    let public = Setup::new("127.0.0.1:0", true, Some("http://10.8.0.1:8770"));
    let output = public.run(&["user", "add", "kim"]);
    assert_eq!(output.status.code(), Some(0));
    assert!(stdout(&output).lines().nth(1).unwrap().contains("server="));
}

#[test]
fn code_from_cli_works_over_http_while_serving() {
    let setup = Setup::new("127.0.0.1:0", true, None);
    let served = serve(&setup.config);
    let output = setup.run(&["user", "add", "alex", "--display", "Alex"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let code = stdout(&output).lines().next().unwrap().to_string();

    let body = json!({
        "code": code,
        "password": "correct horse",
        "device": {"name": "Laptop", "app": "base"},
    });
    let mut reply = ureq::post(format!("http://{}/api/v1/invites/redeem", served.addr))
        .header("content-type", "application/json")
        .send(body.to_string())
        .unwrap();
    let session: Value = serde_json::from_str(&reply.body_mut().read_to_string().unwrap()).unwrap();
    assert_eq!(session["user"]["login"], json!("alex"));
}

#[test]
fn second_server_on_same_library_exits_2() {
    let setup = Setup::new("127.0.0.1:0", false, None);
    let _first = serve(&setup.config);
    let second = setup.run(&[]);
    assert_eq!(second.status.code(), Some(2));
    assert!(
        stderr(&second).contains("another zerogrid-server already serves this library"),
        "{}",
        stderr(&second)
    );
}

#[test]
fn user_commands_without_data_exit_2() {
    let setup = Setup::new("127.0.0.1:0", false, None);
    for args in [
        vec!["user", "add", "alex"],
        vec!["user", "invite", "alex"],
        vec!["user", "list"],
        vec!["user", "disable", "alex"],
        vec!["user", "enable", "alex"],
    ] {
        let output = setup.run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr(&output).contains("data"), "{}", stderr(&output));
        assert!(stdout(&output).is_empty());
    }
}

#[test]
fn user_errors_exit_2_with_a_sentence() {
    let setup = Setup::new("127.0.0.1:0", true, None);
    assert_eq!(setup.run(&["user", "add", "alex"]).status.code(), Some(0));
    for (args, text) in [
        (vec!["user", "add", "alex"], "already taken"),
        (vec!["user", "add", "A B"], "invalid login"),
        (vec!["user", "invite", "nobody"], "unknown user"),
        (vec!["user", "disable", "nobody"], "unknown user"),
    ] {
        let output = setup.run(&args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(stderr(&output).contains(text), "{}", stderr(&output));
    }
}

/// Starts the server and waits up to 10 s for it to give up.
fn start_and_fail(config: &Path) -> Output {
    let mut child = Command::new(BIN)
        .arg("--config")
        .arg(config)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while child.try_wait().unwrap().is_none() {
        if std::time::Instant::now() > until {
            let _ = child.kill();
            let output = child.wait_with_output().unwrap();
            panic!("the server kept running: {}", stderr(&output));
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    child.wait_with_output().unwrap()
}

#[test]
fn the_apple_key_is_loaded_at_the_start_only() {
    let setup = Setup::new("127.0.0.1:0", true, None);
    let key_file = setup.dir.path().join("AuthKey_TEST.p8");
    let mut text = std::fs::read_to_string(&setup.config).unwrap();
    text.push_str(&format!(
        "[apple]\nkey_file = \"{}\"\nkey_id = \"KEYID12345\"\nteam_id = \"TEAMID6789\"\n\
         topic = \"de.zeibig.zerogrid.trail\"\n",
        key_file.display()
    ));
    std::fs::write(&setup.config, text).unwrap();

    // Without the key the service does not start, but user commands work.
    let output = start_and_fail(&setup.config);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("AuthKey_TEST.p8"),
        "{}",
        stderr(&output)
    );
    let output = setup.run(&["user", "add", "alex"]);
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));

    // A key that is none stops the start just as well.
    std::fs::write(&key_file, "SECRETSECRETSECRETSECRET").unwrap();
    let output = start_and_fail(&setup.config);
    assert_eq!(output.status.code(), Some(1), "{}", stderr(&output));
    assert!(!stderr(&output).contains("SECRET"), "{}", stderr(&output));

    let pkcs8 =
        EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
            .unwrap();
    let pem = format!(
        "-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n",
        STANDARD.encode(pkcs8.as_ref())
    );
    std::fs::write(&key_file, pem).unwrap();
    let served = serve(&setup.config);
    assert!(!served.log.contains("AuthKey"), "{}", served.log);
}

#[test]
fn public_listen_warns() {
    let setup = Setup::new("0.0.0.0:0", false, None);
    let served = serve(&setup.config);
    assert!(
        served.log.contains(
            "warning: 0.0.0.0:0 is not a private address; this server does not encrypt \
             and must not be reachable from the internet"
        ),
        "{}",
        served.log
    );
}

#[test]
fn private_listen_is_quiet() {
    let setup = Setup::new("127.0.0.1:0", false, None);
    let served = serve(&setup.config);
    assert!(!served.log.contains("warning"), "{}", served.log);
}

#[test]
fn list_shows_devices_and_state() {
    let setup = Setup::new("127.0.0.1:0", true, None);
    let code = |login: &str, display: &str| {
        let output = setup.run(&["user", "add", login, "--display", display]);
        assert_eq!(output.status.code(), Some(0));
        stdout(&output).lines().next().unwrap().replace('-', "")
    };
    let alex = code("alex", "Alex");
    code("kim", "Kim Example");
    let accounts = Accounts::open(&setup.data()).unwrap();
    accounts
        .redeem_invite(
            &RedeemInvite {
                code: alex,
                password: "correct horse".into(),
                device: NewDevice {
                    name: "Laptop".into(),
                    app: AppKind::Base,
                },
            },
            now_ms(),
        )
        .unwrap();
    drop(accounts);
    assert_eq!(
        setup.run(&["user", "disable", "kim"]).status.code(),
        Some(0)
    );
    let output = setup.run(&["user", "list"]);
    assert_eq!(
        stdout(&output),
        "alex\tAlex\t1\t0 B\t\nkim\tKim Example\t0\t0 B\tdisabled, no password\n"
    );
    assert_eq!(setup.run(&["user", "enable", "kim"]).status.code(), Some(0));
    let output = setup.run(&["user", "list"]);
    assert!(stdout(&output).contains("kim\tKim Example\t0\t0 B\tno password\n"));
}

#[test]
fn list_shows_used_space() {
    let setup = Setup::new("127.0.0.1:0", true, None);
    for login in ["alex", "kim"] {
        assert_eq!(setup.run(&["user", "add", login]).status.code(), Some(0));
    }
    {
        let db = Db::open(&setup.data()).unwrap();
        let accounts = Accounts::new(db.clone());
        let files = Files::new(db, &setup.data());
        let user = accounts
            .users()
            .unwrap()
            .into_iter()
            .find(|row| row.user.login == "alex")
            .unwrap()
            .user;
        let alex = Caller {
            user,
            device: Uuid::now_v7(),
        };
        for len in [1_200_000usize, 34_567] {
            let content: Vec<u8> = (0..len).map(|i| (i % 251) as u8).collect();
            let sha: [u8; 32] = Sha256::digest(&content).into();
            files.begin(&alex, sha, len as u64, now_ms()).unwrap();
            let (part, _) = files.append_target(&alex, sha, 0).unwrap();
            std::fs::write(part, &content).unwrap();
            files.commit(&alex, sha, now_ms()).unwrap();
        }
    }
    let output = setup.run(&["user", "list"]);
    assert_eq!(output.status.code(), Some(0));
    assert_eq!(
        stdout(&output),
        "alex\talex\t0\t1.2 MB\tno password\nkim\tkim\t0\t0 B\tno password\n"
    );
}

fn now_ms() -> i64 {
    let since = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    i64::try_from(since.as_millis()).unwrap()
}
