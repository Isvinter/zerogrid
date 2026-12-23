#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Output, Stdio};
use std::sync::Arc;
use std::thread::sleep;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_app::{App, AppKind, AppListener, SignIn};
use tempfile::TempDir;
use zerogrid_server::Config;
use zerogrid_server::config::Calls;
use zerogrid_server::testing::{RunningServer, spawn};

const PASSWORD: &str = "geheim-und-lang";

struct Listener;

impl AppListener for Listener {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &core_app::RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, _: &str) {}
}

/// Starts the tool with `input` typed into it.
fn start(data: &Path, args: &[&str], input: &str) -> Child {
    let mut child = Command::new(env!("CARGO_BIN_EXE_call-cli"))
        .arg("--data")
        .arg(data)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A tool that refuses its arguments may be gone before it reads.
    let _ = child.stdin.take().unwrap().write_all(input.as_bytes());
    child
}

fn run(data: &Path, args: &[&str], input: &str) -> Output {
    start(data, args, input).wait_with_output().unwrap()
}

/// What a run that went well printed, without the time before each line.
fn lines(output: &Output) -> Vec<String> {
    let shown = String::from_utf8(output.stdout.clone()).unwrap();
    let errors = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{shown}{errors}");
    let line = |line: &str| {
        let (time, rest) = line.split_once(' ').unwrap();
        assert_eq!(time.split(':').count(), 3, "{line}");
        rest.to_owned()
    };
    shown.lines().map(line).collect()
}

/// A server for calls with the accounts of Anna and Ben, and a folder for
/// the tool of each of them, signed in there.
struct World {
    server: RunningServer,
    dir: TempDir,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let secret = dir.path().join("turn-secret");
        std::fs::write(&secret, "0123456789abcdef0123456789abcdef\n").unwrap();
        let server = spawn(Config {
            listen: "127.0.0.1:0".parse().unwrap(),
            library: dir.path().join("library"),
            upload_key: zerogrid_server::new_key().unwrap(),
            keep_old_hours: 24,
            min_free_mb: 0,
            data: Some(dir.path().join("data")),
            public_url: None,
            apple: None,
            calls: Some(Calls {
                turn_url: "turn:192.0.2.1:3478?transport=udp".into(),
                turn_secret_file: secret,
            }),
        })
        .unwrap();
        let world = World { server, dir };
        world.account("anna", "Anna");
        world.account("ben", "Ben");
        for login in ["anna", "ben"] {
            let url = &world.server.url;
            let typed = format!("{PASSWORD}\n");
            let output = run(&world.data(login), &["login", url, login], &typed);
            lines(&output);
        }
        world
    }

    /// Makes the account and gives it its password, as an app would.
    fn account(&self, login: &str, display: &str) {
        let accounts = self.server.accounts().unwrap();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        let now = now.as_millis().try_into().unwrap();
        let code = accounts.add_user(login, display, now).unwrap();
        let app = App::open(
            &self.dir.path().join(format!("{login}.sqlite")),
            Arc::new(Listener),
        )
        .unwrap();
        app.set_app_kind(AppKind::Trail);
        app.set_account_server(&self.server.url).unwrap();
        let password = PASSWORD.into();
        let invite = SignIn::Invite { code, password };
        app.sign_in(invite, "phone", true).unwrap();
    }

    fn data(&self, login: &str) -> PathBuf {
        self.dir.path().join(format!("tool-{login}"))
    }

    /// Starts Ben's tool and waits until it can be called.
    fn ben_waits(&self, how: &str) -> Child {
        let ben = start(&self.data("ben"), &["wait", how, "--seconds", "20"], "");
        let began = Instant::now();
        while self.server.call_sockets() == 0 {
            assert!(began.elapsed() < Duration::from_secs(20), "no connection");
            sleep(Duration::from_millis(10));
        }
        ben
    }
}

#[test]
fn two_tools_call_each_other() {
    let world = World::new();
    let ben = world.ben_waits("--accept");
    // The name as somebody would type it.
    let anna = run(&world.data("anna"), &["call", "ben", "--seconds", "2"], "");
    let anna = lines(&anna);
    let ben = lines(&ben.wait_with_output().unwrap());

    let line = anna.last().unwrap();
    assert!(line.starts_with("line: answered, "), "{anna:?}");
    assert_eq!(ben.last().unwrap(), line);
    let shown = |lines: &[String], wanted: &[&str]| {
        let mut rest = lines.iter();
        for phase in wanted {
            assert!(rest.any(|line| line == phase), "{phase}: {lines:?}");
        }
    };
    shown(&anna, &["calling", "ringing", "talking", "over: hangup"]);
    shown(&ben, &["incoming: Anna", "talking", "over: hangup"]);

    // Signing out leaves the phones and takes the tools away.
    for login in ["anna", "ben"] {
        assert_eq!(
            lines(&run(&world.data(login), &["logout"], "")),
            ["signed out"]
        );
    }
    let refused = run(&world.data("anna"), &["call", "Ben"], "");
    assert_eq!(refused.status.code(), Some(1));
}

#[test]
fn a_declined_call_leaves_its_line() {
    let world = World::new();
    let ben = world.ben_waits("--decline");
    let anna = lines(&run(&world.data("anna"), &["call", "Ben"], ""));
    let ben = lines(&ben.wait_with_output().unwrap());
    assert!(anna.contains(&"over: declined".into()), "{anna:?}");
    for lines in [anna, ben] {
        assert_eq!(lines.last().unwrap(), "line: declined");
    }

    let nobody = run(&world.data("ben"), &["wait", "--seconds", "1"], "");
    assert_eq!(nobody.status.code(), Some(1));
    let stranger = run(&world.data("anna"), &["call", "Carl"], "");
    assert_eq!(stranger.status.code(), Some(1));
}

#[test]
fn a_password_is_never_an_argument() {
    let dir = tempfile::tempdir().unwrap();
    let data = dir.path().join("tool");
    for args in [
        &["login", "192.0.2.1:8770", "anna", PASSWORD][..],
        &["login", "192.0.2.1:8770", "anna", "--password", PASSWORD],
    ] {
        assert_eq!(run(&data, args, "").status.code(), Some(2), "{args:?}");
    }
    // It is asked for, and without one nobody is asked anything.
    let without = run(&data, &["login", "192.0.2.1:8770", "anna"], "\n");
    assert_eq!(without.status.code(), Some(1));
    let told = String::from_utf8(without.stderr).unwrap();
    assert!(told.contains("no password"), "{told}");
}

#[test]
fn a_folder_of_something_else_is_left_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("outdoor.sqlite"), "").unwrap();
    for args in [&["login", "192.0.2.1:8770", "anna"][..], &["logout"]] {
        let output = run(dir.path(), args, "x\n");
        assert_eq!(output.status.code(), Some(1), "{args:?}");
    }
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
}
