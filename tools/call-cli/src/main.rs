//! Developer CLI: calls between accounts of a server, without sound. It uses
//! the calls of `core-app` as an app does; in place of WebRTC there is a
//! stand-in that answers the core at once, so what it "says" is no real
//! offer and an app cannot talk to it.
//!
//! It signs in as a device of its own, `call-cli`, with a folder of its own.
//! Each change of the call is one line with the time and the phase.

use std::io::{IsTerminal, Write};
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, Weak};
use std::thread::sleep;
use std::time::{Duration, Instant};

use clap::{Args, Parser, Subcommand};
use core_app::{
    App, AppError, AppKind, AppListener, AttachmentView, CallEnd, CallObserver, CallPhase,
    CallView, MediaEvent, MediaOrder, SignIn,
};
use core_sync::chat::call_line_id;
use core_sync::content::CallOutcome;
use rustix::termios::{LocalModes, OptionalActions, tcgetattr, tcsetattr};
use thiserror::Error;
use time::{OffsetDateTime, UtcOffset};
use uuid::Uuid;

/// Not the name the apps use, so that their folder is never taken for one of
/// this tool.
const DATABASE: &str = "call-cli.sqlite";
const DEVICE: &str = "call-cli";
/// How long the contacts or the line of a call may take to arrive.
const SYNC_WAIT: Duration = Duration::from_secs(30);

#[derive(Parser)]
#[command(version, about = "Voice calls between accounts, without sound")]
struct Cli {
    /// Folder of this tool for one account (created by `login`)
    #[arg(long)]
    data: PathBuf,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Sign in; asks for the password
    Login {
        /// Address of the server, `host:port`
        address: String,
        login: String,
    },
    /// Call a contact
    Call {
        /// Display name of the contact
        name: String,
        /// Hang up this long after the call was answered
        #[arg(long, value_name = "N", default_value_t = 10)]
        seconds: u64,
    },
    /// Wait for one call and stay in it until the other side hangs up
    Wait {
        #[command(flatten)]
        how: How,
        /// Give up if nobody calls for this long
        #[arg(long, value_name = "N", default_value_t = 120)]
        seconds: u64,
    },
    /// Sign out and remove the account from the folder
    Logout,
}

#[derive(Args)]
#[group(multiple = false)]
struct How {
    /// Accept the call
    #[arg(long)]
    accept: bool,
    /// Decline the call
    #[arg(long)]
    decline: bool,
    /// Let it ring (default)
    #[arg(long)]
    ignore: bool,
}

#[derive(Debug, Error)]
enum CliError {
    #[error("{path}: {source}")]
    Folder {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("{0} holds something else; give an empty or a new folder")]
    NotOurs(PathBuf),
    #[error("nobody is signed in in {0}; `login` first")]
    NoLogin(PathBuf),
    #[error("cannot read the password: {0}")]
    Password(std::io::Error),
    #[error("no password given")]
    NoPassword,
    #[error(transparent)]
    App(#[from] AppError),
    #[error("the server does not connect calls")]
    NoCalls,
    #[error("no contact is called {0}")]
    NoContact(String),
    #[error("several contacts are called {0}")]
    Ambiguous(String),
    #[error("nobody called")]
    NobodyCalled,
    #[error("the call did not come about")]
    NoCall,
    #[error("the line of the call did not arrive")]
    NoLine,
    #[error("the server was not reached and still knows this device; run `logout` again later")]
    StillKnown,
}

struct Listener;

impl AppListener for Listener {
    fn on_position(&self, _: &core_location::Fix) {}
    fn on_recording(&self, _: &core_app::RecordingStatus) {}
    fn on_source_status(&self, _: &core_location::SourceStatus) {}
    fn on_error(&self, message: &str) {
        eprintln!("error: {message}");
    }
}

/// Passes the changes of a call on and stands in for the sound.
struct Phone {
    app: OnceLock<Weak<App>>,
    views: Mutex<Sender<CallView>>,
}

impl CallObserver for Phone {
    fn on_call(&self, view: CallView) {
        let views = self.views.lock().unwrap_or_else(PoisonError::into_inner);
        // Nobody listens any more once the tool is about to end.
        let _ = views.send(view);
    }

    fn on_call_media(&self, call: Uuid, order: MediaOrder) {
        let Some(app) = self.app.get().and_then(Weak::upgrade) else {
            return;
        };
        let sdp = "no sound".to_owned();
        let events = match order {
            MediaOrder::Open { offer: true, .. } | MediaOrder::Restart { .. } => {
                vec![MediaEvent::Offer { sdp }]
            }
            MediaOrder::SetOffer { .. } => vec![MediaEvent::Answer { sdp }, MediaEvent::Connected],
            MediaOrder::SetAnswer { .. } => vec![MediaEvent::Connected],
            _ => return,
        };
        for event in events {
            app.call_media(call, event);
        }
    }

    fn on_nothing_rings(&self) {}
}

/// Prints lines with the time of this machine.
struct Clock(UtcOffset);

impl Clock {
    fn say(&self, line: &str) {
        let now = OffsetDateTime::now_utc().to_offset(self.0);
        let (h, m, s) = (now.hour(), now.minute(), now.second());
        println!("{h:02}:{m:02}:{s:02} {line}");
    }
}

fn main() -> ExitCode {
    // Only possible while there is a single thread.
    let clock = Clock(UtcOffset::current_local_offset().unwrap_or(UtcOffset::UTC));
    match run(Cli::parse(), &clock) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn run(cli: Cli, clock: &Clock) -> Result<(), CliError> {
    let data = cli.data;
    match cli.command {
        Command::Login { address, login } => {
            prepare(&data)?;
            let password = read_password()?;
            let app = open(&data)?;
            app.set_account_server(&address)?;
            app.sign_in(SignIn::Password { login, password }, DEVICE, false)?;
            clock.say("signed in");
        }
        Command::Call { name, seconds } => {
            let app = open(&data)?;
            let views = listen(&app)?;
            let peer = contact(&app, &name)?;
            app.call_start(peer)?;
            let talk = Duration::from_secs(seconds);
            let last = follow(&app, clock, &views, None, Some(talk), |_| {})?;
            finish(&app, clock, &last)?;
        }
        Command::Wait { how, seconds } => {
            let app = open(&data)?;
            let views = listen(&app)?;
            app.call_listen(true);
            clock.say("waiting");
            let patience = Instant::now() + Duration::from_secs(seconds);
            let last = follow(&app, clock, &views, Some(patience), None, |call| {
                if how.accept {
                    app.call_answer(call);
                } else if how.decline {
                    app.call_decline(call);
                }
            })?;
            finish(&app, clock, &last)?;
        }
        Command::Logout => {
            let app = open(&data)?;
            match app.remove_account_from_device() {
                // Signed out before, perhaps without reaching the server.
                Ok(()) | Err(AppError::NotSignedIn) => {}
                Err(e) => return Err(e.into()),
            }
            if !app.finish_sign_outs()? {
                return Err(CliError::StillKnown);
            }
            clock.say("signed out");
        }
    }
    Ok(())
}

/// Makes the folder, readable only for its owner as it holds the access.
/// Refuses one with other things in it: `logout` deletes there.
fn prepare(data: &Path) -> Result<(), CliError> {
    let failed = |source| CliError::Folder {
        path: data.to_owned(),
        source,
    };
    if data.join(DATABASE).exists() {
        return Ok(());
    }
    let mut folder = std::fs::DirBuilder::new();
    folder.recursive(true).mode(0o700);
    folder.create(data).map_err(failed)?;
    match std::fs::read_dir(data).map_err(failed)?.next() {
        None => Ok(()),
        Some(_) => Err(CliError::NotOurs(data.to_owned())),
    }
}

fn open(data: &Path) -> Result<Arc<App>, CliError> {
    let database = data.join(DATABASE);
    // `prepare` made the folder for a login; the file comes with the app.
    if !database.exists() && std::fs::read_dir(data).map_or(true, |mut dir| dir.next().is_some()) {
        return Err(CliError::NoLogin(data.to_owned()));
    }
    let app = App::open(&database, Arc::new(Listener))?;
    // As a phone it synchronises only when told to.
    app.set_app_kind(AppKind::Trail);
    app.sync_set_unmetered(false);
    app.resume_account()?;
    Ok(Arc::new(app))
}

/// One line from the input. On a terminal it asks and does not show it.
fn read_password() -> Result<String, CliError> {
    let input = std::io::stdin();
    let mut line = String::new();
    if input.is_terminal() {
        eprint!("Password: ");
        let _ = std::io::stderr().flush();
        let shown = tcgetattr(&input).map_err(|e| CliError::Password(e.into()))?;
        let mut hidden = shown.clone();
        hidden.local_modes.remove(LocalModes::ECHO);
        tcsetattr(&input, OptionalActions::Flush, &hidden)
            .map_err(|e| CliError::Password(e.into()))?;
        let read = input.read_line(&mut line);
        let _ = tcsetattr(&input, OptionalActions::Now, &shown);
        eprintln!();
        read
    } else {
        input.read_line(&mut line)
    }
    .map_err(CliError::Password)?;
    let password = line.trim_end_matches(['\r', '\n']);
    match password.is_empty() {
        true => Err(CliError::NoPassword),
        false => Ok(password.to_owned()),
    }
}

/// The changes of calls from now on, at a server that connects them.
fn listen(app: &Arc<App>) -> Result<Receiver<CallView>, CliError> {
    if !app.calls_available()? {
        return Err(CliError::NoCalls);
    }
    let (sender, views) = channel();
    let phone = Phone {
        app: OnceLock::from(Arc::downgrade(app)),
        views: Mutex::new(sender),
    };
    app.set_call_observer(Arc::new(phone));
    Ok(views)
}

/// The contact called `name`; capital letters do not matter.
fn contact(app: &App, name: &str) -> Result<Uuid, CliError> {
    let wanted = name.trim().to_lowercase();
    let known = || -> Result<Vec<Uuid>, AppError> {
        let contacts = app.contacts()?.into_iter();
        let fits = contacts.filter(|c| c.listed && c.name.to_lowercase() == wanted);
        Ok(fits.map(|c| c.id).collect())
    };
    if known()?.is_empty() {
        let before = app.sync_status()?.last_ok_ms;
        synchronise(app, || {
            Ok(!known()?.is_empty() || app.sync_status()?.last_ok_ms != before)
        })?;
    }
    match known()?[..] {
        [] => Err(CliError::NoContact(name.to_owned())),
        [one] => Ok(one),
        _ => Err(CliError::Ambiguous(name.to_owned())),
    }
}

/// Synchronises until `done`, at most [`SYNC_WAIT`]; returns whether it is.
fn synchronise(app: &App, done: impl Fn() -> Result<bool, AppError>) -> Result<bool, AppError> {
    let began = Instant::now();
    app.sync_resume();
    let arrived = loop {
        if done()? {
            break true;
        }
        if began.elapsed() > SYNC_WAIT {
            break false;
        }
        app.sync_now();
        sleep(Duration::from_millis(500));
    };
    app.sync_pause();
    Ok(arrived)
}

/// Prints the changes of one call until it is over and returns its last
/// state. Nobody may call until `patience`; the call is ended `talk` after it
/// was answered. `rings` is told once of a call that comes in.
fn follow(
    app: &App,
    clock: &Clock,
    views: &Receiver<CallView>,
    patience: Option<Instant>,
    talk: Option<Duration>,
    rings: impl Fn(Uuid),
) -> Result<CallView, CliError> {
    let mut until = patience;
    let mut last: Option<CallView> = None;
    loop {
        let next = match until {
            Some(at) => views.recv_timeout(at.saturating_duration_since(Instant::now())),
            None => views.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let view = match (next, &last) {
            (Ok(view), _) => view,
            (Err(RecvTimeoutError::Timeout), Some(running)) => {
                app.call_hangup(running.call);
                until = None;
                continue;
            }
            (Err(_), None) => return Err(CliError::NobodyCalled),
            (Err(RecvTimeoutError::Disconnected), Some(_)) => return Err(CliError::NoCall),
        };
        let phase = view.phase;
        if last.as_ref().map(|view| view.phase) != Some(phase) {
            clock.say(&phase_line(&view));
            match phase {
                CallPhase::Incoming => {
                    until = None;
                    rings(view.call);
                }
                CallPhase::Talking if until.is_none() => {
                    until = talk.map(|talk| Instant::now() + talk);
                }
                CallPhase::Over(_) => return Ok(view),
                _ => {}
            }
        }
        last = Some(view);
    }
}

fn phase_line(view: &CallView) -> String {
    match view.phase {
        CallPhase::Calling => "calling".into(),
        CallPhase::Ringing => "ringing".into(),
        CallPhase::Incoming => format!("incoming: {}", view.name),
        CallPhase::Connecting => "connecting".into(),
        CallPhase::Talking => "talking".into(),
        CallPhase::Reconnecting => "reconnecting".into(),
        CallPhase::Over(end) => format!("over: {}", end_name(end)),
    }
}

fn end_name(end: CallEnd) -> &'static str {
    match end {
        CallEnd::Hangup => "hangup",
        CallEnd::Declined => "declined",
        CallEnd::NoAnswer => "no answer",
        CallEnd::Busy => "busy",
        CallEnd::Cancelled => "cancelled",
        CallEnd::Elsewhere => "answered or declined on another device",
        CallEnd::Unavailable => "unavailable",
        CallEnd::NoServer => "no server",
        CallEnd::Failed => "failed",
        CallEnd::SignedOut => "signed out",
    }
}

/// Waits for the line the call left in the conversation and prints it. This
/// also gives the server the time to hear that the call is over.
fn finish(app: &App, clock: &Clock, last: &CallView) -> Result<(), CliError> {
    match last.phase {
        CallPhase::Over(CallEnd::NoServer | CallEnd::Unavailable | CallEnd::SignedOut) => {
            return Err(CliError::NoCall);
        }
        // It goes on elsewhere, and its line comes when it is over there.
        CallPhase::Over(CallEnd::Elsewhere) => return Ok(()),
        _ => {}
    }
    let id = call_line_id(last.call);
    let line = || -> Result<Option<String>, AppError> {
        let messages = app.chat_messages(last.peer)?.into_iter();
        Ok(messages
            .filter(|message| message.id == id)
            .find_map(|message| match message.attachment {
                Some(AttachmentView::Call {
                    outcome,
                    duration_s,
                }) => Some(line_text(outcome, duration_s)),
                _ => None,
            }))
    };
    synchronise(app, || Ok(line()?.is_some()))?;
    clock.say(&line()?.ok_or(CliError::NoLine)?);
    Ok(())
}

fn line_text(outcome: CallOutcome, duration_s: Option<u32>) -> String {
    let outcome = match outcome {
        CallOutcome::Answered => "answered",
        CallOutcome::NoAnswer => "no answer",
        CallOutcome::Declined => "declined",
        CallOutcome::Busy => "busy",
        CallOutcome::Cancelled => "cancelled",
        CallOutcome::Failed => "failed",
    };
    match duration_s {
        Some(s) => format!("line: {outcome}, {s} s"),
        None => format!("line: {outcome}"),
    }
}
