//! Voice calls: what the app does, sees and hears of them. WebRTC itself is
//! in the app; the core tells it what to do ([`MediaOrder`]) and is told what
//! came of it ([`MediaEvent`]).
//!
//! What happens in a call is decided in `machine.rs`, which knows neither the
//! network nor a clock; its part for the sound is in `sound.rs`. When there
//! is a connection to the server, and what is to be done in which order, is
//! in `state.rs`; the connection itself in `line.rs`, and what the server can
//! do in `server.rs`.
//!
//! There is a connection only while somebody is signed in and the app is in
//! front ([`App::call_listen`]) or a call or a wake-up needs it. A call is
//! never stored: it ends with the program, the account and its access. Its
//! line in the conversation comes with the synchronisation.
//!
//! # The threads
//!
//! What the app does is taken in at once on its own thread, by the machine
//! behind `Gate::state`, and only leaves jobs. The thread `calls` does them
//! one after the other, in the order in which they came up: it writes to the
//! server and tells the observer. Each connection has a thread that makes it
//! and then reads. The access to the relay is fetched on a short thread of its
//! own, so that it holds up nothing.
//!
//! # Locks
//!
//! `Gate::state` is taken last: it may be taken while `Shared::inner` is
//! held, never the other way round, and only for a moment, so that the app
//! may call from its main thread. No lock is held across a request, a write to
//! the server or while the observer is called, and no thread holds the app
//! across any of them, so closing does not wait.

mod line;
mod machine;
mod server;
mod sound;
mod state;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::Ordering;
use std::sync::mpsc;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use core_storage::Scope;
use core_sync::call_socket::CallWriter;
use core_sync::error::SyncError;
use uuid::Uuid;

use machine::Event;
pub use machine::{CallEnd, CallPhase, CallTiming, CallView, MediaEvent, MediaOrder};
use state::{Failure, Job, News, Next, State};

use crate::app::Shared;
use crate::messages::{owner, recipient};
use crate::{App, AppError, TransferError};

/// How long signing out waits until the server was told that the call ends.
const GOODBYE: Duration = Duration::from_secs(1);

/// Hears what becomes of calls, in the order in which it happens, on a thread
/// of the core with no lock held. It may call back into [`App`], but should
/// return soon: until then nothing more is said to the server.
pub trait CallObserver: Send + Sync {
    /// The call changed; its last state is [`CallPhase::Over`].
    fn on_call(&self, view: CallView);
    /// Something to do for the WebRTC of `call`.
    fn on_call_media(&self, call: Uuid, order: MediaOrder);
    /// The wake-up ([`App::call_woken`]) was for no call that still rings.
    fn on_nothing_rings(&self);
}

/// The state and the news of its changes; the threads hold it and nothing
/// else of the app while they wait.
struct Gate {
    state: Mutex<State<CallWriter>>,
    changed: Condvar,
}

impl Gate {
    fn state(&self) -> MutexGuard<'_, State<CallWriter>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Changes the state and lets the thread look at it.
    fn change<T>(&self, change: impl FnOnce(&mut State<CallWriter>, Instant) -> T) -> T {
        let changed = {
            let mut state = self.state();
            // Under the lock, so that time never goes back for the machine.
            change(&mut state, Instant::now())
        };
        self.changed.notify_all();
        changed
    }

    /// Waits until something is to be done; `None` once closed.
    fn next_job(&self) -> Option<Job<CallWriter>> {
        let mut state = self.state();
        loop {
            let now = Instant::now();
            state = match state.next(now) {
                Next::Do(job) => return Some(job),
                Next::Over => return None,
                Next::Wait(Some(at)) => {
                    let left = at.saturating_duration_since(now);
                    let waited = self.changed.wait_timeout(state, left);
                    waited.unwrap_or_else(PoisonError::into_inner).0
                }
                Next::Wait(None) => {
                    let waited = self.changed.wait(state);
                    waited.unwrap_or_else(PoisonError::into_inner)
                }
            };
        }
    }
}

/// The calls of one app.
pub(crate) struct Calls {
    shared: Weak<Shared>,
    gate: Arc<Gate>,
}

/// While it lives there is no connection for calls: the device is being
/// signed out.
pub(crate) struct Hold<'a>(&'a Calls);

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        self.0.change(|state, _| state.release());
    }
}

impl Calls {
    pub(crate) fn new(shared: Weak<Shared>) -> Calls {
        Calls {
            shared,
            gate: Arc::new(Gate {
                state: Mutex::new(State::new(Instant::now())),
                changed: Condvar::new(),
            }),
        }
    }

    /// As [`Gate::change`]; starts the thread if it has something to do.
    fn change<T>(&self, change: impl FnOnce(&mut State<CallWriter>, Instant) -> T) -> T {
        let changed = self.gate.change(change);
        if self.gate.state().is_busy() {
            self.start_thread();
        }
        changed
    }

    /// Whether the thread runs; starts it if need be.
    fn start_thread(&self) -> bool {
        let mut state = self.gate.state();
        if !state.thread && !state.closed {
            let (shared, gate) = (self.shared.clone(), Arc::clone(&self.gate));
            let spawned = thread::Builder::new()
                .name("calls".to_owned())
                .spawn(move || run(&shared, &gate));
            state.thread = spawned.is_ok();
        }
        state.thread && !state.closed
    }

    /// The scope changes to `scope`: the call of another account ends. As
    /// everything here, this may be called with `Shared::inner` held.
    pub(crate) fn scope_changed(&self, scope: Scope) {
        let owner = match scope {
            Scope::Owner(user) => Some(user),
            Scope::Unowned | Scope::Nobody => None,
        };
        self.change(|state, now| state.scope_changed(owner, now));
    }

    /// The access of `user` is gone: its call ends.
    pub(crate) fn access_gone(&self, user: Uuid) {
        self.change(|state, now| state.access_gone(user, now));
    }

    /// The device is about to give up its access: ends the call and waits at
    /// most [`GOODBYE`] until the server was told. Call with no lock held.
    pub(crate) fn end_before_sign_out(&self) -> Hold<'_> {
        let (reached, waits) = mpsc::channel();
        if self.change(|state, now| state.hold(reached, now)) {
            let _ = waits.recv_timeout(GOODBYE);
        }
        Hold(self)
    }

    /// Ends the threads without waiting for them.
    pub(crate) fn close(&self) {
        drop(self.gate.change(State::close));
    }

    pub(crate) fn set_timing(&self, timing: CallTiming) {
        self.change(|state, _| state.set_timing(timing));
    }
}

/// The loop of the thread `calls`. It holds the app only for moments.
fn run(shared: &Weak<Shared>, gate: &Arc<Gate>) {
    // With its number; dropping it closes the connection.
    let mut writer = None;
    while let Some(job) = gate.next_job() {
        // A panic, such as one of the observer, costs only this job.
        let _ = catch_unwind(AssertUnwindSafe(|| {
            perform(shared, gate, &mut writer, job);
        }));
    }
}

fn perform(
    shared: &Weak<Shared>,
    gate: &Arc<Gate>,
    writer: &mut Option<(u64, CallWriter)>,
    job: Job<CallWriter>,
) {
    match job {
        Job::Connect(number) => {
            let (shared, line) = (shared.clone(), Arc::clone(gate));
            let connects = thread::Builder::new()
                .name("call line".to_owned())
                .spawn(move || line::run(&shared, &line, number));
            if connects.is_err() {
                gate.change(|state, now| state.failed(number, Failure::Broken, now));
            }
        }
        Job::Take(number, half) => *writer = Some((number, half)),
        Job::Send(number, message) => {
            let Some((_, half)) = writer.as_mut().filter(|(held, _)| *held == number) else {
                return;
            };
            match half.send(&message) {
                // One signal that is too long is left out.
                Ok(()) | Err(SyncError::TooLarge) => {}
                Err(_) => {
                    // What is queued for it is dropped: each further write
                    // would block again, and the observer with it.
                    *writer = None;
                    gate.change(|state, now| state.failed(number, Failure::Broken, now));
                }
            }
        }
        Job::Close(number) => {
            writer.take_if(|(held, _)| *held == number);
        }
        Job::FetchAccess(call) => {
            let (shared, line) = (shared.clone(), Arc::clone(gate));
            let fetches = thread::Builder::new()
                .name("call access".to_owned())
                .spawn(move || line::fetch_access(&shared, &line, call));
            if fetches.is_err() {
                let failed = Err(SyncError::Unreachable);
                gate.change(|state, now| state.access(call, failed, now));
            }
        }
        Job::Tell(news) => {
            let observer = gate.state().observer.clone();
            if let Some(observer) = observer {
                match news {
                    News::Call(view) => observer.on_call(view),
                    News::Media(call, order) => observer.on_call_media(call, order),
                    News::NothingRings => observer.on_nothing_rings(),
                }
            }
        }
        Job::Reached(reached) => {
            let _ = reached.send(());
        }
    }
}

/// None of these waits for the network, except [`App::call_start`],
/// [`App::calls_available`] and those of the registration.
impl App {
    /// Who hears of calls from now on, in place of an earlier one.
    pub fn set_call_observer(&self, observer: Arc<dyn CallObserver>) {
        let earlier = {
            let mut state = self.shared.calls.gate.state();
            match state.closed {
                true => None,
                false => state.observer.replace(observer),
            }
        };
        // What it holds may call back in here.
        drop(earlier);
    }

    /// Calls the contact `to` and returns the id of the call; everything else
    /// comes by the observer, also that the server cannot be reached. Asks
    /// the server first if it is not known yet to connect calls, so not on
    /// the main thread. Nothing has begun on an error:
    /// [`AppError::NotSignedIn`] without an access,
    /// [`AppError::NoSuchContact`] for one the server does not list,
    /// [`AppError::CallRunning`] while a call rings or runs,
    /// [`AppError::CallsUnsupported`] for a server that cannot do it, or what
    /// kept the server from answering.
    pub fn call_start(&self, to: Uuid) -> Result<Uuid, AppError> {
        let scope = {
            let inner = self.shared.inner();
            recipient(&inner.storage, to)?;
            self.shared.scope_changes.load(Ordering::SeqCst)
        };
        if self.call_status().is_some() {
            return Err(AppError::CallRunning);
        }
        if !self.calls_known()? && !self.calls_available()? {
            return Err(AppError::CallsUnsupported);
        }
        if !self.shared.calls.start_thread() {
            return Err(TransferError::Internal.into());
        }
        let inner = self.shared.inner();
        // Signed out or changed while the server was asked.
        if owner(&inner.storage).is_none()
            || self.shared.scope_changes.load(Ordering::SeqCst) != scope
        {
            return Err(AppError::NotSignedIn);
        }
        let contacts = inner.storage.contacts()?;
        let contact = contacts.into_iter().find(|contact| contact.id == to);
        let name = contact.ok_or(AppError::NoSuchContact)?.display;
        let call = Uuid::now_v7();
        let calls = &self.shared.calls;
        match calls.change(|state, now| state.start(call, to, name, now)) {
            true => Ok(call),
            false => Err(AppError::CallRunning),
        }
    }

    /// Accepts the call that rings. As with the following ones, nothing
    /// happens if `call` is not the call that rings or runs.
    pub fn call_answer(&self, call: Uuid) {
        self.decide(Event::Answer(call));
    }

    /// Declines the call that rings, for all devices of the account.
    pub fn call_decline(&self, call: Uuid) {
        self.decide(Event::Decline(call));
    }

    /// Ends the call: here at once, at the server as soon as it can be
    /// reached. One that still rings here is declined.
    pub fn call_hangup(&self, call: Uuid) {
        self.decide(Event::Hangup(call));
    }

    fn decide(&self, event: Event) {
        let calls = &self.shared.calls;
        calls.change(|state, now| state.decide(event, now));
    }

    /// Whether the app is in front, and so rings by itself when somebody
    /// calls. Otherwise only a call or a wake-up keeps a connection.
    pub fn call_listen(&self, on: bool) {
        let calls = &self.shared.calls;
        calls.change(|state, now| state.listen(on, now));
    }

    /// Apple woke the app for a call. The observer hears of the call, or
    /// within 8 s that none rings; at once if nobody is signed in. A call
    /// that rings here already is told once more.
    pub fn call_woken(&self) {
        self.shared.calls.change(State::woken);
    }

    /// The device has another network, or one again.
    pub fn call_network_changed(&self) {
        self.shared.calls.change(State::network_changed);
    }

    /// Something from the app's WebRTC for `call`; see [`MediaEvent`] for
    /// what an order is answered with.
    pub fn call_media(&self, call: Uuid, event: MediaEvent) {
        let calls = &self.shared.calls;
        calls.change(|state, now| state.media(call, event, now));
    }

    /// The call that rings or runs.
    pub fn call_status(&self) -> Option<CallView> {
        self.shared.calls.gate.state().view(Instant::now())
    }
}
