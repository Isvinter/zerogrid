//! What happens in a call, as a bare state machine: no network, no thread and
//! no clock. Time comes in as `Instant` with every [`Event`], and what is to
//! be done goes out as [`Order`]s, in the order in which it is to be done.
//!
//! The server decides who rings and when a call is over. This is the device's
//! end of it: it says again after a new connection what may have been lost
//! with the old one, and it steers the WebRTC connection of the app.
//!
//! # What may get lost
//!
//! A message handed to a connection that breaks is gone without notice, so
//! nothing counts as told until the server answers:
//!
//! - `Start` and the message that ends a call are each followed by `Resume`,
//!   as the server answers that one always, with the id of the call.
//! - `Accept` is answered by itself.
//! - Signals are not said again. Once the call is resumed, the sound is
//!   connected anew if it does not flow.

use std::fmt;
use std::time::{Duration, Instant};

use core_sync::call::{CallSignal, EndReason, Incoming, ToDevice, ToServer, TurnAccess};
use core_sync::error::SyncError;
use uuid::Uuid;

/// Calls that are over and must not ring again, at most.
const REMEMBERED: usize = 16;
/// Candidates that wait for the description of the other device, at most.
const MAX_HELD: usize = 256;
/// The pause after a failed try to get the access doubles this often.
const MAX_DOUBLED: u32 = 3;
const HIDDEN: &str = "<redacted>";

/// How long the machine waits for what; other values only in tests.
#[doc(hidden)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CallTiming {
    /// For the server to take a new call.
    pub server: Duration,
    /// For somebody to answer. The server ends the ringing earlier.
    pub ring: Duration,
    /// For sound, at the beginning and after it broke off.
    pub sound: Duration,
    /// For sound that broke off to come back without a restart.
    pub pause: Duration,
    /// For the call that a wake-up announced.
    pub woken: Duration,
    /// An access to the relay older than this is renewed before a restart.
    pub access_age: Duration,
    /// Until the access is asked for again after a failure; doubled with
    /// every further one, up to eight times as long.
    pub access_retry: Duration,
    /// For a connection to tell the server that a call is over. After that
    /// time without a word it ends the call by itself.
    pub goodbye: Duration,
}

impl Default for CallTiming {
    fn default() -> CallTiming {
        CallTiming {
            server: Duration::from_secs(10),
            ring: Duration::from_secs(50),
            sound: Duration::from_secs(20),
            pause: Duration::from_secs(3),
            woken: Duration::from_secs(8),
            access_age: Duration::from_secs(60 * 60),
            access_retry: Duration::from_secs(1),
            goodbye: core_sync::call::SILENT,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallPhase {
    /// The own call, before a device of the other one rings.
    Calling,
    /// The own call rings at the other one.
    Ringing,
    /// Somebody calls.
    Incoming,
    /// Answered, no sound yet.
    Connecting,
    Talking,
    /// The sound broke off.
    Reconnecting,
    Over(CallEnd),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallEnd {
    Hangup,
    Declined,
    NoAnswer,
    Busy,
    /// The caller gave up while it rang, or the server lost the call.
    Cancelled,
    /// Another device of the account accepted or declined.
    Elsewhere,
    /// The user cannot be called.
    Unavailable,
    /// The server did not take the call.
    NoServer,
    Failed,
    SignedOut,
}

impl From<EndReason> for CallEnd {
    fn from(reason: EndReason) -> CallEnd {
        match reason {
            EndReason::Hangup => CallEnd::Hangup,
            EndReason::Declined => CallEnd::Declined,
            EndReason::NoAnswer => CallEnd::NoAnswer,
            EndReason::Busy => CallEnd::Busy,
            EndReason::Cancelled | EndReason::Unknown => CallEnd::Cancelled,
            EndReason::Elsewhere => CallEnd::Elsewhere,
            EndReason::Unavailable => CallEnd::Unavailable,
            EndReason::Failed => CallEnd::Failed,
        }
    }
}

/// A call as the app shows it.
#[derive(Clone, PartialEq, Eq)]
pub struct CallView {
    /// When both called each other, the call of the other one takes the place
    /// of the own: the id changes and `outgoing` becomes false, without an
    /// `Over` for the old id.
    pub call: Uuid,
    pub peer: Uuid,
    /// The display name of `peer`.
    pub name: String,
    pub outgoing: bool,
    pub phase: CallPhase,
    /// since the call was accepted
    pub talking_for: Option<Duration>,
}

/// From the app's WebRTC.
#[derive(Clone, PartialEq, Eq)]
pub enum MediaEvent {
    /// The one answer to `Open` with `offer` and to `Restart`, before the
    /// candidates that belong to it.
    Offer {
        sdp: String,
    },
    /// The one answer to `SetOffer`, before the candidates that belong to it.
    Answer {
        sdp: String,
    },
    Candidate {
        sdp: String,
        mid: Option<String>,
        index: i32,
    },
    Connected,
    Disconnected,
    Failed,
}

/// To the app's WebRTC, to be done one after the other.
#[derive(Clone, PartialEq, Eq)]
pub enum MediaOrder {
    /// Opens the connection; with `offer` this device makes the offers.
    Open {
        access: TurnAccess,
        offer: bool,
    },
    SetOffer {
        sdp: String,
    },
    SetAnswer {
        sdp: String,
    },
    AddCandidate {
        sdp: String,
        mid: Option<String>,
        index: i32,
    },
    /// Makes a new offer that restarts ICE, with this access.
    Restart {
        access: TurnAccess,
    },
    /// Uses this access from now on and does nothing else. Only for the
    /// device that makes no offers: a `SetOffer` that restarts ICE follows.
    Renew {
        access: TurnAccess,
    },
    Close,
}

pub(crate) enum Event {
    Start {
        call: Uuid,
        peer: Uuid,
        name: String,
    },
    Answer(Uuid),
    Decline(Uuid),
    Hangup(Uuid),
    /// Apple woke the app for a call.
    Woken,
    NetworkChanged,
    /// A new connection to the server, before its first message.
    SocketUp,
    SocketDown,
    Server(ToDevice),
    /// The one answer to [`Order::FetchAccess`].
    Access(Result<TurnAccess, SyncError>),
    /// From the WebRTC of the call that runs.
    Media(MediaEvent),
    SignedOut,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Order {
    Send(ToServer),
    FetchAccess,
    Media(MediaOrder),
    Show(CallView),
    /// No call belongs to the wake-up.
    NothingRings,
    /// Drop the connection to the server and make a new one. The machine
    /// takes it for closed until the next [`Event::SocketUp`].
    Reconnect,
}

// Who calls whom, and how the devices reach each other, never gets to a log.

impl fmt::Debug for CallView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallView")
            .field("call", &self.call)
            .field("peer", &HIDDEN)
            .field("name", &HIDDEN)
            .field("outgoing", &self.outgoing)
            .field("phase", &self.phase)
            .field("talking_for", &self.talking_for)
            .finish()
    }
}

/// Prints something that carries SDP or a candidate, without it.
fn with_sdp(f: &mut fmt::Formatter<'_>, name: &str) -> fmt::Result {
    f.debug_struct(name).field("sdp", &HIDDEN).finish()
}

impl fmt::Debug for MediaEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaEvent::Offer { .. } => with_sdp(f, "Offer"),
            MediaEvent::Answer { .. } => with_sdp(f, "Answer"),
            MediaEvent::Candidate { .. } => with_sdp(f, "Candidate"),
            MediaEvent::Connected => f.write_str("Connected"),
            MediaEvent::Disconnected => f.write_str("Disconnected"),
            MediaEvent::Failed => f.write_str("Failed"),
        }
    }
}

impl fmt::Debug for MediaOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaOrder::Open { access, offer } => f
                .debug_struct("Open")
                .field("access", access)
                .field("offer", offer)
                .finish(),
            MediaOrder::SetOffer { .. } => with_sdp(f, "SetOffer"),
            MediaOrder::SetAnswer { .. } => with_sdp(f, "SetAnswer"),
            MediaOrder::AddCandidate { .. } => with_sdp(f, "AddCandidate"),
            MediaOrder::Restart { access } => {
                f.debug_struct("Restart").field("access", access).finish()
            }
            MediaOrder::Renew { access } => {
                f.debug_struct("Renew").field("access", access).finish()
            }
            MediaOrder::Close => f.write_str("Close"),
        }
    }
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Event::Start { call, .. } => f
                .debug_struct("Start")
                .field("call", call)
                .field("peer", &HIDDEN)
                .field("name", &HIDDEN)
                .finish(),
            Event::Answer(call) => f.debug_tuple("Answer").field(call).finish(),
            Event::Decline(call) => f.debug_tuple("Decline").field(call).finish(),
            Event::Hangup(call) => f.debug_tuple("Hangup").field(call).finish(),
            Event::Woken => f.write_str("Woken"),
            Event::NetworkChanged => f.write_str("NetworkChanged"),
            Event::SocketUp => f.write_str("SocketUp"),
            Event::SocketDown => f.write_str("SocketDown"),
            Event::Server(message) => f.debug_tuple("Server").field(message).finish(),
            Event::Access(access) => f.debug_tuple("Access").field(access).finish(),
            Event::Media(event) => f.debug_tuple("Media").field(event).finish(),
            Event::SignedOut => f.write_str("SignedOut"),
        }
    }
}

/// One step of the machine: what it knows and what it orders.
struct Step {
    now: Instant,
    /// There is a connection to the server.
    up: bool,
    timing: CallTiming,
    orders: Vec<Order>,
}

impl Step {
    /// Hands a message to the connection; without one it is dropped.
    fn send(&mut self, message: ToServer) {
        if self.up {
            self.orders.push(Order::Send(message));
        }
    }

    fn signal(&mut self, call: Uuid, signal: &CallSignal) {
        if let Ok(payload) = serde_json::to_value(signal) {
            self.send(ToServer::Signal { call, payload });
        }
    }

    fn media(&mut self, order: MediaOrder) {
        self.orders.push(Order::Media(order));
    }
}

/// How far the newest offer of this device is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum OfferState {
    /// None was asked for.
    Idle,
    /// The app makes it. No other one is asked for meanwhile: an offer that
    /// comes from the app does not say which order it belongs to.
    Making,
    /// Sent over the connection that still stands.
    Sent,
    /// Dropped, or sent over a connection that is gone. The answer may come
    /// nevertheless.
    Lost,
    Answered,
}

struct Candidate {
    sdp: String,
    mid: Option<String>,
    index: i32,
}

impl From<Candidate> for MediaOrder {
    fn from(Candidate { sdp, mid, index }: Candidate) -> MediaOrder {
        MediaOrder::AddCandidate { sdp, mid, index }
    }
}

/// The WebRTC connection of a call.
struct Sound {
    access: Option<TurnAccess>,
    /// When `access` came.
    access_since: Instant,
    /// The access was asked for and has not come yet.
    fetching: bool,
    /// How often in a row asking for it failed.
    failed: u32,
    /// When to ask for it again; only while something waits for it.
    fetch_at: Option<Instant>,
    /// `Open` went to the app.
    open: bool,
    /// Counts the restarts; the caller's device leads.
    round: u32,
    offer: OfferState,
    /// The newest offer of the other device, until the app gets it.
    offered: Option<String>,
    /// The round of the offer the app makes an answer to.
    answering: Option<u32>,
    /// The app has the description of the other device for `round`.
    described: bool,
    /// Candidates that wait for that.
    held: Vec<Candidate>,
    /// It flows, as far as the app knows.
    flows: bool,
    /// It has flowed.
    flowed: bool,
    /// A restart was asked for and has not got through yet.
    unsettled: bool,
    /// The restart waits for a new access.
    restart_waits: bool,
    /// When to restart unless it flows again by itself.
    restart_at: Option<Instant>,
}

impl Sound {
    fn new(now: Instant) -> Sound {
        Sound {
            access: None,
            access_since: now,
            fetching: false,
            failed: 0,
            fetch_at: None,
            open: false,
            round: 0,
            offer: OfferState::Idle,
            offered: None,
            answering: None,
            described: false,
            held: Vec::new(),
            flows: false,
            flowed: false,
            unsettled: false,
            restart_waits: false,
            restart_at: None,
        }
    }

    fn fetch(&mut self, step: &mut Step) {
        self.fetch_at = None;
        if !self.fetching {
            self.fetching = true;
            step.orders.push(Order::FetchAccess);
        }
    }

    /// The access did not come: asks again after a while if need be.
    fn fetch_failed(&mut self, step: &Step) {
        self.fetching = false;
        let pause = step.timing.access_retry * (1 << self.failed.min(MAX_DOUBLED));
        self.failed = self.failed.saturating_add(1);
        self.fetch_at = Some(step.now + pause);
        self.fetch_only_if_needed();
    }

    /// Asks no more if nothing waits for the access: neither the beginning
    /// nor a restart by one of the two devices.
    fn fetch_only_if_needed(&mut self) {
        if self.open && !self.restart_waits && self.offered.is_none() {
            self.fetch_at = None;
        }
    }

    /// The access, unless it is missing or too old for a restart.
    fn fresh_access(&self, step: &Step) -> Option<TurnAccess> {
        let age = step.now.saturating_duration_since(self.access_since);
        let access = self.access.as_ref();
        access.filter(|_| age <= step.timing.access_age).cloned()
    }

    /// The description that `held` waits for is out of date.
    fn forget_description(&mut self) {
        self.described = false;
        self.held.clear();
    }

    /// The app has got the description of the other device.
    fn describe(&mut self, step: &mut Step) {
        self.described = true;
        self.unsettled = false;
        for candidate in self.held.drain(..) {
            step.media(candidate.into());
        }
    }

    fn candidate(&mut self, candidate: Candidate, step: &mut Step) {
        if self.described {
            step.media(candidate.into());
        } else if self.held.len() < MAX_HELD {
            self.held.push(candidate);
        }
    }

    /// Hands the newest offer of the other device to the app once the app can
    /// take it.
    fn pass_offer(&mut self, step: &mut Step) {
        if !self.open || self.answering.is_some() || self.offered.is_none() {
            return;
        }
        if self.fresh_access(step).is_none() {
            return self.fetch(step);
        }
        if let Some(sdp) = self.offered.take() {
            self.answering = Some(self.round);
            step.media(MediaOrder::SetOffer { sdp });
            self.describe(step);
        }
    }
}

/// The call that rings or runs.
struct Call {
    id: Uuid,
    /// The own call that this one took the place of. The app may still speak
    /// of the call by this id.
    replaces: Option<Uuid>,
    peer: Uuid,
    name: String,
    /// This device calls, and so makes the offers.
    outgoing: bool,
    phase: CallPhase,
    /// When the call ends by itself, and how.
    due: Option<(Instant, CallEnd)>,
    /// The server may know that this device has a part in the call.
    known: bool,
    /// `Accept` was handed to a connection.
    accept_sent: bool,
    /// When the server said that the call was accepted.
    accepted: Option<Instant>,
    /// Signals may have been lost with the last connection; seen to when the
    /// server has resumed the call.
    interrupted: bool,
    /// The server does not know the call any more, but the sound flows.
    forgotten: bool,
    sound: Sound,
}

impl Call {
    fn outgoing(id: Uuid, peer: Uuid, name: String, step: &Step) -> Call {
        Call {
            id,
            replaces: None,
            peer,
            name,
            outgoing: true,
            phase: CallPhase::Calling,
            due: Some((step.now + step.timing.server, CallEnd::NoServer)),
            known: false,
            accept_sent: false,
            accepted: None,
            interrupted: false,
            forgotten: false,
            sound: Sound::new(step.now),
        }
    }

    fn incoming(Incoming { call, from, name }: Incoming, step: &Step) -> Call {
        Call {
            outgoing: false,
            phase: CallPhase::Incoming,
            due: Some((step.now + step.timing.ring, CallEnd::NoAnswer)),
            known: true,
            ..Call::outgoing(call, from, name, step)
        }
    }

    fn is_named(&self, id: Uuid) -> bool {
        self.id == id || self.replaces == Some(id)
    }

    fn show(&self, step: &mut Step) {
        let since = |at| step.now.saturating_duration_since(at);
        let view = CallView {
            call: self.id,
            peer: self.peer,
            name: self.name.clone(),
            outgoing: self.outgoing,
            phase: self.phase,
            talking_for: self.accepted.map(since),
        };
        step.orders.push(Order::Show(view));
    }

    /// Goes to a phase that waits for sound.
    fn wait_for_sound(&mut self, phase: CallPhase, step: &mut Step) {
        self.phase = phase;
        self.due = Some((step.now + step.timing.sound, CallEnd::Failed));
        self.show(step);
    }

    fn start(&mut self, step: &mut Step) {
        self.known |= step.up;
        let (call, to) = (self.id, self.peer);
        step.send(ToServer::Start { call, to });
        // The server is silent until a device rings; this makes it answer.
        step.send(ToServer::Resume { call });
    }

    fn accept(&mut self, step: &mut Step) {
        self.accept_sent |= step.up;
        step.send(ToServer::Accept { call: self.id });
    }

    /// Says over a new connection what the server may not have heard.
    fn speak_again(&mut self, step: &mut Step) {
        if self.forgotten {
            return;
        }
        if self.sound.offer == OfferState::Sent {
            self.sound.offer = OfferState::Lost;
        }
        if self.sound.fetch_at.is_some() {
            self.sound.fetch(step);
        }
        let call = self.id;
        if self.phase == CallPhase::Calling {
            self.interrupted = self.known;
            self.start(step);
        } else if self.phase == CallPhase::Connecting && self.accepted.is_none() {
            self.interrupted = self.accept_sent;
            self.accept(step);
            if self.interrupted {
                step.send(ToServer::Resume { call });
            }
        } else {
            self.interrupted = true;
            step.send(ToServer::Resume { call });
            if self.sound.flowed {
                step.send(ToServer::Connected { call });
            }
        }
    }

    /// The server has the own call.
    fn taken(&mut self, step: &Step) {
        if matches!(self.due, Some((_, CallEnd::NoServer))) {
            self.due = Some((step.now + step.timing.ring, CallEnd::NoAnswer));
        }
    }

    fn accepted(&mut self, id: Uuid, step: &mut Step) {
        if self.accepted.is_some() || self.phase == CallPhase::Incoming {
            return;
        }
        self.accepted = Some(step.now);
        if self.id != id {
            self.replaces = Some(self.id);
            self.id = id;
            self.outgoing = false;
        }
        if self.phase != CallPhase::Connecting {
            self.wait_for_sound(CallPhase::Connecting, step);
        }
        self.open(step);
    }

    fn resumed(&mut self, step: &mut Step) {
        self.taken(step);
        if !std::mem::take(&mut self.interrupted) || self.accepted.is_none() {
            return;
        }
        let quiet = !self.sound.flows || self.sound.unsettled;
        // An offer that went out since the connection stands is not lost.
        if quiet && self.sound.offer != OfferState::Sent {
            self.restart(step);
        }
    }

    /// Opens the WebRTC connection once the call is accepted and the access
    /// is there.
    fn open(&mut self, step: &mut Step) {
        let sound = &mut self.sound;
        if sound.open || self.accepted.is_none() {
            return;
        }
        let Some(access) = sound.access.clone() else {
            return sound.fetch(step);
        };
        sound.open = true;
        let offer = self.outgoing;
        step.media(MediaOrder::Open { access, offer });
        if offer {
            sound.offer = OfferState::Making;
        } else {
            sound.pass_offer(step);
        }
    }

    /// Restarts ICE, or asks the caller's device to.
    fn restart(&mut self, step: &mut Step) {
        let sound = &mut self.sound;
        sound.restart_at = None;
        // Before `Open` the first offer is still to come.
        if self.forgotten || self.accepted.is_none() || (self.outgoing && !sound.open) {
            return;
        }
        sound.unsettled = true;
        if !self.outgoing {
            return step.signal(self.id, &CallSignal::AskRestart);
        }
        if sound.offer == OfferState::Making {
            return;
        }
        let Some(access) = sound.fresh_access(step) else {
            sound.restart_waits = true;
            return sound.fetch(step);
        };
        sound.restart_waits = false;
        sound.round += 1;
        sound.offer = OfferState::Making;
        sound.forget_description();
        step.media(MediaOrder::Restart { access });
    }

    fn access(&mut self, access: Result<TurnAccess, SyncError>, step: &mut Step) {
        let sound = &mut self.sound;
        let Ok(access) = access else {
            return sound.fetch_failed(step);
        };
        sound.fetching = false;
        sound.failed = 0;
        sound.fetch_at = None;
        sound.access = Some(access.clone());
        sound.access_since = step.now;
        if !sound.open {
            self.open(step);
        } else if !self.outgoing {
            step.media(MediaOrder::Renew { access });
            sound.pass_offer(step);
        } else if sound.restart_waits {
            self.restart(step);
        }
    }

    /// A signal of the other device.
    fn signal(&mut self, signal: CallSignal, step: &mut Step) {
        if self.accepted.is_none() {
            return;
        }
        let sound = &mut self.sound;
        match signal {
            CallSignal::Offer { sdp, round } if !self.outgoing => {
                // The first one has the round 0, every other a higher one.
                let first = !sound.described && sound.offered.is_none();
                if first || round > sound.round {
                    sound.round = round;
                    sound.offered = Some(sdp);
                    sound.forget_description();
                    sound.pass_offer(step);
                }
            }
            CallSignal::Answer { sdp, round } if self.outgoing => {
                let waits = matches!(sound.offer, OfferState::Sent | OfferState::Lost);
                if waits && round == sound.round {
                    sound.offer = OfferState::Answered;
                    step.media(MediaOrder::SetAnswer { sdp });
                    sound.describe(step);
                }
            }
            CallSignal::Candidate { sdp, mid, index } => {
                sound.candidate(Candidate { sdp, mid, index }, step);
            }
            CallSignal::AskRestart if self.outgoing => self.restart(step),
            CallSignal::Offer { .. } | CallSignal::Answer { .. } | CallSignal::AskRestart => {}
        }
    }

    /// Something from the app's WebRTC.
    fn media(&mut self, event: MediaEvent, step: &mut Step) {
        if !self.sound.open {
            return;
        }
        match event {
            MediaEvent::Offer { sdp } => {
                if self.sound.offer == OfferState::Making {
                    self.sound.offer = match step.up {
                        true => OfferState::Sent,
                        false => OfferState::Lost,
                    };
                    let round = self.sound.round;
                    self.tell(&CallSignal::Offer { sdp, round }, step);
                }
            }
            MediaEvent::Answer { sdp } => {
                if let Some(round) = self.sound.answering.take() {
                    // A newer offer waits: nobody needs this answer any more.
                    if round == self.sound.round {
                        self.tell(&CallSignal::Answer { sdp, round }, step);
                    }
                    self.sound.pass_offer(step);
                }
            }
            MediaEvent::Candidate { sdp, mid, index } => {
                self.tell(&CallSignal::Candidate { sdp, mid, index }, step);
            }
            MediaEvent::Connected => self.connected(step),
            MediaEvent::Disconnected => {
                self.broke_off(step);
                if !self.forgotten {
                    let at = step.now + step.timing.pause;
                    self.sound.restart_at.get_or_insert(at);
                }
            }
            MediaEvent::Failed => {
                self.broke_off(step);
                self.restart(step);
            }
        }
    }

    /// Sends a signal to the other device.
    fn tell(&self, signal: &CallSignal, step: &mut Step) {
        if !self.forgotten {
            step.signal(self.id, signal);
        }
    }

    fn connected(&mut self, step: &mut Step) {
        let sound = &mut self.sound;
        sound.flows = true;
        sound.unsettled = false;
        sound.restart_waits = false;
        sound.restart_at = None;
        sound.fetch_only_if_needed();
        if !sound.flowed {
            sound.flowed = true;
            step.send(ToServer::Connected { call: self.id });
        }
        if self.phase != CallPhase::Talking {
            self.phase = CallPhase::Talking;
            self.due = None;
            self.show(step);
        }
    }

    fn broke_off(&mut self, step: &mut Step) {
        self.sound.flows = false;
        if self.phase == CallPhase::Talking {
            self.wait_for_sound(CallPhase::Reconnecting, step);
        }
    }

    fn next_due(&self) -> Option<Instant> {
        let end = self.due.map(|(at, _)| at);
        let sound = [self.sound.restart_at, self.sound.fetch_at];
        end.into_iter().chain(sound.into_iter().flatten()).min()
    }
}

/// A call that ended here, until the server has confirmed it.
struct Goodbye {
    call: Uuid,
    /// It still rang here.
    decline: bool,
    /// Sound has flowed, which the server may not have heard.
    flowed: bool,
    /// When to give up.
    until: Instant,
}

impl Goodbye {
    fn say(&self, step: &mut Step) {
        let call = self.call;
        if self.flowed {
            step.send(ToServer::Connected { call });
        }
        step.send(match self.decline {
            true => ToServer::Decline { call },
            false => ToServer::Hangup { call },
        });
        // The answer is `Ended`, whatever the server knows of the call.
        step.send(ToServer::Resume { call });
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Link {
    #[default]
    Down,
    /// The first message has not come yet.
    Up,
    Welcomed,
}

/// The calls of this device, one at most.
#[derive(Default)]
pub(crate) struct Machine {
    timing: CallTiming,
    link: Link,
    call: Option<Call>,
    goodbyes: Vec<Goodbye>,
    /// Calls that are over, the oldest first. The server may still say that
    /// they ring.
    over: Vec<Uuid>,
    /// Until when a wake-up waits for its call.
    woken: Option<Instant>,
}

impl Machine {
    pub fn new(timing: CallTiming) -> Machine {
        Machine {
            timing,
            ..Machine::default()
        }
    }

    pub fn handle(&mut self, event: Event, now: Instant) -> Vec<Order> {
        let mut step = self.step(now);
        match event {
            Event::Start { call, peer, name } => {
                if self.call.is_none() {
                    let mut call = Call::outgoing(call, peer, name, &step);
                    call.start(&mut step);
                    self.begin(call, &mut step);
                }
            }
            Event::Answer(id) => {
                if let Some(call) = self.named(id)
                    && call.phase == CallPhase::Incoming
                {
                    call.accept(&mut step);
                    call.wait_for_sound(CallPhase::Connecting, &mut step);
                }
            }
            Event::Decline(id) | Event::Hangup(id) => {
                if let Some(call) = self.named(id) {
                    let end = match call.phase {
                        CallPhase::Incoming => CallEnd::Declined,
                        _ => CallEnd::Hangup,
                    };
                    self.end_here(end, &mut step);
                }
            }
            Event::Woken => self.wake(&mut step),
            Event::NetworkChanged => {
                self.reconnect(&mut step);
                if let Some(call) = &mut self.call {
                    call.restart(&mut step);
                }
            }
            Event::SocketUp => {
                self.link = Link::Up;
                step.up = true;
                for goodbye in &self.goodbyes {
                    goodbye.say(&mut step);
                }
                if let Some(call) = &mut self.call {
                    call.speak_again(&mut step);
                }
            }
            Event::SocketDown => self.link = Link::Down,
            // Left over from a connection that was given up.
            Event::Server(_) if self.link == Link::Down => {}
            Event::Server(message) => self.server(message, &mut step),
            Event::Access(access) => {
                if let Some(call) = &mut self.call {
                    call.access(access, &mut step);
                }
            }
            Event::Media(event) => {
                if let Some(call) = &mut self.call {
                    call.media(event, &mut step);
                }
            }
            Event::SignedOut => {
                match self.phase() {
                    // It goes on ringing at the other devices of the account.
                    Some(CallPhase::Incoming) => self.end(CallEnd::SignedOut, &mut step),
                    _ => self.end_here(CallEnd::SignedOut, &mut step),
                }
                // The next connection may be that of another account.
                self.goodbyes.clear();
                self.nothing_rings(&mut step);
            }
        }
        step.orders
    }

    /// What is due by `now`.
    pub fn tick(&mut self, now: Instant) -> Vec<Order> {
        let mut step = self.step(now);
        self.goodbyes.retain(|goodbye| now < goodbye.until);
        if self.woken.is_some_and(|until| now >= until) {
            self.nothing_rings(&mut step);
        }
        let due = self.call.as_ref().and_then(|call| call.due);
        if let Some((_, end)) = due.filter(|(at, _)| now >= *at) {
            let rang_here = self.phase() == Some(CallPhase::Incoming);
            match rang_here {
                // Nobody declined; the server knows best when it is over.
                true => self.end(end, &mut step),
                false => self.end_here(end, &mut step),
            }
        }
        if let Some(call) = &mut self.call {
            if call.sound.restart_at.is_some_and(|at| now >= at) {
                call.restart(&mut step);
            }
            if call.sound.fetch_at.is_some_and(|at| now >= at) {
                call.sound.fetch(&mut step);
            }
        }
        step.orders
    }

    /// When `tick` has something to do next.
    pub fn next_due(&self) -> Option<Instant> {
        let call = self.call.as_ref().and_then(Call::next_due);
        let goodbyes = self.goodbyes.iter().map(|goodbye| goodbye.until);
        goodbyes.chain(call).chain(self.woken).min()
    }

    /// A call runs that the server knows, or a wake-up still waits for one,
    /// or the server has not confirmed yet that a call is over.
    pub fn needs_socket(&self) -> bool {
        self.call.as_ref().is_some_and(|call| !call.forgotten)
            || self.woken.is_some()
            || !self.goodbyes.is_empty()
    }

    fn step(&self, now: Instant) -> Step {
        Step {
            now,
            up: self.link != Link::Down,
            timing: self.timing,
            orders: Vec::new(),
        }
    }

    fn phase(&self) -> Option<CallPhase> {
        self.call.as_ref().map(|call| call.phase)
    }

    fn rings_here(&self, id: Uuid) -> bool {
        let call = self.call.as_ref();
        call.is_some_and(|call| call.id == id && call.phase == CallPhase::Incoming)
    }

    fn named(&mut self, id: Uuid) -> Option<&mut Call> {
        self.call.as_mut().filter(|call| call.is_named(id))
    }

    fn begin(&mut self, mut call: Call, step: &mut Step) {
        call.sound.fetch(step);
        call.show(step);
        self.call = Some(call);
    }

    fn reconnect(&mut self, step: &mut Step) {
        self.link = Link::Down;
        step.up = false;
        step.orders.push(Order::Reconnect);
    }

    fn wake(&mut self, step: &mut Step) {
        self.woken = Some(step.now + step.timing.woken);
        match &self.call {
            // The app may not know that this is the call it was woken for.
            Some(call) if call.phase == CallPhase::Incoming => {
                self.woken = None;
                call.show(step);
            }
            Some(_) => self.nothing_rings(step),
            // The server wakes a device that does not ring, so this
            // connection is dead or the call is over. A new one tells.
            None if self.link == Link::Welcomed => self.reconnect(step),
            None => {}
        }
    }

    /// Tells the app, if it was woken, that there is no call.
    fn nothing_rings(&mut self, step: &mut Step) {
        if self.woken.take().is_some() {
            step.orders.push(Order::NothingRings);
        }
    }

    fn server(&mut self, message: ToDevice, step: &mut Step) {
        match message {
            ToDevice::Welcome { ringing } => {
                self.link = Link::Welcomed;
                if let Some(incoming) = ringing {
                    self.rings(incoming, step);
                }
                self.nothing_rings(step);
            }
            ToDevice::Incoming(incoming) => self.rings(incoming, step),
            ToDevice::Ringing { call: id } => {
                if let Some(call) = self.named(id)
                    && call.phase == CallPhase::Calling
                {
                    call.taken(step);
                    call.phase = CallPhase::Ringing;
                    call.show(step);
                }
            }
            // The call took the place of an own one that was hung up here
            // before the server had joined the two: it is over as well.
            ToDevice::Accepted {
                call: id,
                replaces: Some(own),
            } if self.over.contains(&own) && self.rings_here(id) => {
                self.end(CallEnd::Hangup, step);
            }
            ToDevice::Accepted { call: id, replaces } => {
                if let Some(call) = &mut self.call
                    && (call.id == id || replaces == Some(call.id))
                {
                    call.accepted(id, step);
                }
            }
            ToDevice::Resumed { call: id } => {
                if let Some(call) = self.named(id) {
                    call.resumed(step);
                }
            }
            ToDevice::Signal { call: id, payload } => {
                if let Some(call) = self.named(id)
                    && let Ok(signal) = serde_json::from_value(payload)
                {
                    call.signal(signal, step);
                }
            }
            ToDevice::Ended { call: id, reason } => self.ended(id, reason, step),
            ToDevice::Pong => {}
        }
    }

    fn rings(&mut self, incoming: Incoming, step: &mut Step) {
        let id = incoming.call;
        if self.over.contains(&id) {
            return;
        }
        match &self.call {
            // The server may have missed it the first time.
            Some(call) if call.id == id && call.phase == CallPhase::Incoming => {
                step.send(ToServer::Ringing { call: id });
            }
            Some(_) => {}
            None => {
                self.woken = None;
                step.send(ToServer::Ringing { call: id });
                let call = Call::incoming(incoming, step);
                self.begin(call, step);
            }
        }
    }

    /// The server says that a call is over.
    fn ended(&mut self, id: Uuid, reason: EndReason, step: &mut Step) {
        self.goodbyes.retain(|goodbye| goodbye.call != id);
        let Some(call) = self.named(id) else {
            return;
        };
        let talks = matches!(call.phase, CallPhase::Talking | CallPhase::Reconnecting);
        if reason == EndReason::Unknown && talks {
            // The server has started anew. The sound does not need it.
            call.forgotten = true;
            call.sound.restart_at = None;
            call.sound.restart_waits = false;
            call.sound.offered = None;
            call.sound.fetch_only_if_needed();
        } else {
            self.end(reason.into(), step);
        }
    }

    /// Ends the call by a decision of this device, which the server has to
    /// hear of.
    fn end_here(&mut self, end: CallEnd, step: &mut Step) {
        if let Some(call) = self.call.as_ref().filter(|c| c.known && !c.forgotten) {
            let goodbye = Goodbye {
                call: call.id,
                decline: call.phase == CallPhase::Incoming,
                flowed: call.sound.flowed,
                until: step.now + step.timing.goodbye,
            };
            goodbye.say(step);
            self.goodbyes.push(goodbye);
        }
        self.end(end, step);
    }

    /// Every call ends here, and only once.
    fn end(&mut self, end: CallEnd, step: &mut Step) {
        let Some(mut call) = self.call.take() else {
            return;
        };
        if call.sound.open {
            step.media(MediaOrder::Close);
        }
        call.phase = CallPhase::Over(end);
        call.show(step);
        self.over.push(call.id);
        self.over.extend(call.replaces);
        let surplus = self.over.len().saturating_sub(REMEMBERED);
        self.over.drain(..surplus);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::collections::VecDeque;

    use super::*;

    const CALL: Uuid = Uuid::from_u128(1);
    const OTHER: Uuid = Uuid::from_u128(2);
    const ANNA: Uuid = Uuid::from_u128(10);
    const BEN: Uuid = Uuid::from_u128(11);

    fn secs(s: u64) -> Duration {
        Duration::from_secs(s)
    }

    /// The access number `n`.
    fn access(n: usize) -> TurnAccess {
        TurnAccess {
            urls: vec!["turn:192.0.2.1:3478".into()],
            username: n.to_string(),
            credential: "SECRET".into(),
            ttl_s: 7200,
        }
    }

    fn incoming(call: Uuid) -> Incoming {
        Incoming {
            call,
            from: ANNA,
            name: "Anna".into(),
        }
    }

    fn welcome(ringing: Option<Incoming>) -> Event {
        Event::Server(ToDevice::Welcome { ringing })
    }

    fn accepted(call: Uuid) -> Event {
        let replaces = None;
        Event::Server(ToDevice::Accepted { call, replaces })
    }

    fn ended(call: Uuid, reason: EndReason) -> Event {
        Event::Server(ToDevice::Ended { call, reason })
    }

    fn resumed(call: Uuid) -> Event {
        Event::Server(ToDevice::Resumed { call })
    }

    fn signal(signal: &CallSignal) -> Event {
        Event::Server(ToDevice::Signal {
            call: CALL,
            payload: serde_json::to_value(signal).unwrap(),
        })
    }

    fn candidate(sdp: &str) -> CallSignal {
        CallSignal::Candidate {
            sdp: sdp.into(),
            mid: None,
            index: 0,
        }
    }

    fn phases(orders: &[Order]) -> Vec<CallPhase> {
        let phase = |order: &Order| match order {
            Order::Show(view) => Some(view.phase),
            _ => None,
        };
        orders.iter().filter_map(phase).collect()
    }

    fn sent<'a>(orders: &'a [Order]) -> Vec<&'a ToServer> {
        let message = |order: &'a Order| match order {
            Order::Send(message) => Some(message),
            _ => None,
        };
        orders.iter().filter_map(message).collect()
    }

    fn media<'a>(orders: &'a [Order]) -> Vec<&'a MediaOrder> {
        let media = |order: &'a Order| match order {
            Order::Media(media) => Some(media),
            _ => None,
        };
        orders.iter().filter_map(media).collect()
    }

    fn signals(orders: &[Order]) -> Vec<CallSignal> {
        let signal = |message: &ToServer| match message {
            ToServer::Signal { payload, .. } => serde_json::from_value(payload.clone()).ok(),
            _ => None,
        };
        sent(orders).into_iter().filter_map(signal).collect()
    }

    fn restarts(orders: &[Order]) -> usize {
        let restart = |order: &&MediaOrder| matches!(order, MediaOrder::Restart { .. });
        media(orders).into_iter().filter(restart).count()
    }

    fn count(orders: &[Order], wanted: &Order) -> usize {
        orders.iter().filter(|order| *order == wanted).count()
    }

    /// A device whose app makes descriptions at once and whose access to the
    /// relay comes at once, unless told otherwise.
    struct Phone {
        machine: Machine,
        /// The access does not come.
        no_access: bool,
        /// The app makes no descriptions.
        no_sdp: bool,
        fetched: usize,
        made: usize,
    }

    impl Phone {
        /// Connected, and nobody calls.
        fn new(now: Instant) -> Phone {
            let mut phone = Phone::offline();
            assert!(phone.up(None, now).is_empty());
            phone
        }

        fn offline() -> Phone {
            Phone {
                machine: Machine::default(),
                no_access: false,
                no_sdp: false,
                fetched: 0,
                made: 0,
            }
        }

        fn up(&mut self, ringing: Option<Incoming>, now: Instant) -> Vec<Order> {
            let mut orders = self.on(Event::SocketUp, now);
            orders.extend(self.on(welcome(ringing), now));
            orders
        }

        /// Every order that comes of `event`.
        fn on(&mut self, event: Event, now: Instant) -> Vec<Order> {
            let orders = self.machine.handle(event, now);
            self.react(orders, now)
        }

        fn tick(&mut self, now: Instant) -> Vec<Order> {
            let orders = self.machine.tick(now);
            assert!(self.machine.next_due().is_none_or(|due| due > now));
            self.react(orders, now)
        }

        fn react(&mut self, orders: Vec<Order>, now: Instant) -> Vec<Order> {
            let mut all = Vec::new();
            let mut open = VecDeque::from(orders);
            while let Some(order) = open.pop_front() {
                let sdp = format!("sdp {}", self.made);
                let answer = match &order {
                    Order::FetchAccess if !self.no_access => {
                        self.fetched += 1;
                        Some(Event::Access(Ok(access(self.fetched))))
                    }
                    Order::Media(
                        MediaOrder::Open { offer: true, .. } | MediaOrder::Restart { .. },
                    ) if !self.no_sdp => Some(Event::Media(MediaEvent::Offer { sdp })),
                    Order::Media(MediaOrder::SetOffer { .. }) if !self.no_sdp => {
                        Some(Event::Media(MediaEvent::Answer { sdp }))
                    }
                    _ => None,
                };
                all.push(order);
                if let Some(answer) = answer {
                    self.made += 1;
                    open.extend(self.machine.handle(answer, now));
                }
            }
            all
        }

        fn phase(&self) -> Option<CallPhase> {
            self.machine.phase()
        }
    }

    /// Anna calls Ben. What the server says is written out in the tests, in
    /// the order of `CallState`; the signals are passed on.
    struct Pair {
        anna: Phone,
        ben: Phone,
        now: Instant,
    }

    impl Pair {
        fn new() -> Pair {
            let now = Instant::now();
            Pair {
                anna: Phone::new(now),
                ben: Phone::new(now),
                now,
            }
        }

        fn ringing() -> Pair {
            let mut pair = Pair::new();
            let now = pair.now;
            pair.anna.on(start(CALL), now);
            pair.anna.on(resumed(CALL), now);
            let incoming = Event::Server(ToDevice::Incoming(incoming(CALL)));
            pair.ben.on(incoming, now);
            pair.anna
                .on(Event::Server(ToDevice::Ringing { call: CALL }), now);
            pair
        }

        fn connecting() -> Pair {
            let mut pair = Pair::ringing();
            pair.ben.on(Event::Answer(CALL), pair.now);
            pair.anna(accepted(CALL));
            pair.ben(accepted(CALL));
            pair
        }

        fn talking() -> Pair {
            let mut pair = Pair::ringing();
            let now = pair.now;
            pair.ben.on(Event::Answer(CALL), now);
            // Ben first, so that he does not miss the offer.
            pair.ben(accepted(CALL));
            pair.anna(accepted(CALL));
            pair.anna.on(Event::Media(MediaEvent::Connected), now);
            pair.ben.on(Event::Media(MediaEvent::Connected), now);
            assert_eq!(pair.anna.phase(), Some(CallPhase::Talking));
            assert_eq!(pair.ben.phase(), Some(CallPhase::Talking));
            pair
        }

        /// Something happens at Anna's; returns what she and Ben are ordered.
        fn anna(&mut self, event: Event) -> (Vec<Order>, Vec<Order>) {
            let orders = self.anna.on(event, self.now);
            self.pass(orders, true)
        }

        /// The same for Ben, his orders second.
        fn ben(&mut self, event: Event) -> (Vec<Order>, Vec<Order>) {
            let orders = self.ben.on(event, self.now);
            self.pass(orders, false)
        }

        fn tick(&mut self) -> (Vec<Order>, Vec<Order>) {
            let orders = self.anna.tick(self.now);
            let (mut anna, mut ben) = self.pass(orders, true);
            let orders = self.ben.tick(self.now);
            let (more_anna, more_ben) = self.pass(orders, false);
            anna.extend(more_anna);
            ben.extend(more_ben);
            (anna, ben)
        }

        fn pass(&mut self, orders: Vec<Order>, from_anna: bool) -> (Vec<Order>, Vec<Order>) {
            let (mut anna, mut ben) = (Vec::new(), Vec::new());
            let mut open = VecDeque::from([(from_anna, orders)]);
            while let Some((from_anna, orders)) = open.pop_front() {
                let (to, log) = match from_anna {
                    true => (&mut self.ben, &mut anna),
                    false => (&mut self.anna, &mut ben),
                };
                for order in &orders {
                    if let Order::Send(ToServer::Signal { call, payload }) = order {
                        let (call, payload) = (*call, payload.clone());
                        let signal = Event::Server(ToDevice::Signal { call, payload });
                        open.push_back((!from_anna, to.on(signal, self.now)));
                    }
                }
                log.extend(orders);
            }
            (anna, ben)
        }
    }

    fn start(call: Uuid) -> Event {
        Event::Start {
            call,
            peer: BEN,
            name: "Ben".into(),
        }
    }

    const HANGUP: ToServer = ToServer::Hangup { call: CALL };
    const RESUME: ToServer = ToServer::Resume { call: CALL };
    const CONNECTED: ToServer = ToServer::Connected { call: CALL };
    const BEGIN: ToServer = ToServer::Start {
        call: CALL,
        to: BEN,
    };

    #[test]
    fn calling_and_talking() {
        let now = Instant::now();
        let mut anna = Phone::new(now);
        assert!(!anna.machine.needs_socket());
        let orders = anna.on(start(CALL), now);
        assert_eq!(sent(&orders), [&BEGIN, &RESUME]);
        assert_eq!(count(&orders, &Order::FetchAccess), 1);
        assert_eq!(phases(&orders), [CallPhase::Calling]);
        assert!(anna.machine.needs_socket());
        // A second call changes nothing, nor does another id.
        assert!(anna.on(start(OTHER), now).is_empty());
        assert!(anna.on(Event::Hangup(OTHER), now).is_empty());

        let ringing = || Event::Server(ToDevice::Ringing { call: CALL });
        assert_eq!(phases(&anna.on(ringing(), now)), [CallPhase::Ringing]);
        assert!(anna.on(ringing(), now).is_empty());

        let orders = anna.on(accepted(CALL), now);
        assert_eq!(phases(&orders), [CallPhase::Connecting]);
        let open = MediaOrder::Open {
            access: access(1),
            offer: true,
        };
        assert_eq!(media(&orders), [&open]);
        let offer = CallSignal::Offer {
            sdp: "sdp 1".into(),
            round: 0,
        };
        assert_eq!(signals(&orders), [offer]);
        assert!(anna.on(accepted(CALL), now).is_empty());

        let answer = CallSignal::Answer {
            sdp: "theirs".into(),
            round: 0,
        };
        let orders = anna.on(signal(&answer), now);
        let set = MediaOrder::SetAnswer {
            sdp: "theirs".into(),
        };
        assert_eq!(media(&orders), [&set]);
        assert!(anna.on(signal(&answer), now).is_empty());

        let orders = anna.on(Event::Media(MediaEvent::Connected), now + secs(2));
        assert_eq!(sent(&orders), [&CONNECTED]);
        let Some(Order::Show(view)) = orders.last() else {
            panic!("{orders:?}");
        };
        let talking = CallView {
            call: CALL,
            peer: BEN,
            name: "Ben".into(),
            outgoing: true,
            phase: CallPhase::Talking,
            talking_for: Some(secs(2)),
        };
        assert_eq!(*view, talking);
        assert_eq!(anna.machine.next_due(), None);

        let orders = anna.on(ended(CALL, EndReason::Hangup), now + secs(5));
        assert_eq!(media(&orders), [&MediaOrder::Close]);
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Hangup)]);
        assert!(sent(&orders).is_empty());
        assert!(
            anna.on(ended(CALL, EndReason::Hangup), now + secs(5))
                .is_empty()
        );
        assert!(!anna.machine.needs_socket());
    }

    #[test]
    fn being_called_and_answering() {
        let now = Instant::now();
        let mut ben = Phone::new(now);
        let ring = || Event::Server(ToDevice::Incoming(incoming(CALL)));
        let ringing = ToServer::Ringing { call: CALL };
        let orders = ben.on(ring(), now);
        assert_eq!(orders[0], Order::Send(ringing));
        assert_eq!(count(&orders, &Order::FetchAccess), 1);
        assert_eq!(phases(&orders), [CallPhase::Incoming]);
        // Somebody else calls: the server says that this one is busy.
        let other = Event::Server(ToDevice::Incoming(incoming(OTHER)));
        assert!(ben.on(other, now).is_empty());
        assert!(ben.on(Event::Answer(OTHER), now).is_empty());
        assert!(ben.on(Event::Decline(OTHER), now).is_empty());

        let orders = ben.on(Event::Answer(CALL), now);
        assert_eq!(sent(&orders), [&ToServer::Accept { call: CALL }]);
        assert_eq!(phases(&orders), [CallPhase::Connecting]);
        assert!(media(&orders).is_empty());
        let open = MediaOrder::Open {
            access: access(1),
            offer: false,
        };
        assert_eq!(media(&ben.on(accepted(CALL), now)), [&open]);
        assert!(ben.on(accepted(CALL), now).is_empty());

        let offer = CallSignal::Offer {
            sdp: "theirs".into(),
            round: 0,
        };
        let orders = ben.on(signal(&offer), now);
        let set = MediaOrder::SetOffer {
            sdp: "theirs".into(),
        };
        assert_eq!(media(&orders), [&set]);
        let answer = CallSignal::Answer {
            sdp: "sdp 1".into(),
            round: 0,
        };
        assert_eq!(signals(&orders), [answer]);
        let orders = ben.on(Event::Media(MediaEvent::Connected), now);
        assert_eq!(phases(&orders), [CallPhase::Talking]);
    }

    #[test]
    fn a_ringing_call_is_declined() {
        let now = Instant::now();
        // The app may also hang up a call that rings.
        for event in [Event::Decline(CALL), Event::Hangup(CALL)] {
            let mut ben = Phone::offline();
            let orders = ben.up(Some(incoming(CALL)), now);
            assert_eq!(
                sent(&orders),
                [&ToServer::Ringing { call: CALL }],
                "{orders:?}"
            );
            let orders = ben.on(event, now);
            assert_eq!(sent(&orders), [&ToServer::Decline { call: CALL }, &RESUME]);
            assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Declined)]);
            assert!(media(&orders).is_empty());
            // The server has not heard it when the next connection stands.
            ben.on(Event::SocketDown, now);
            let orders = ben.up(Some(incoming(CALL)), now);
            assert_eq!(sent(&orders), [&ToServer::Decline { call: CALL }, &RESUME]);
            assert!(phases(&orders).is_empty());
            ben.on(ended(CALL, EndReason::Declined), now);
            assert!(!ben.machine.needs_socket());
        }
    }

    #[test]
    fn answering_before_the_access_is_there() {
        let mut pair = Pair::new();
        let now = pair.now;
        pair.ben.no_access = true;
        pair.anna.on(start(CALL), now);
        let ring = Event::Server(ToDevice::Incoming(incoming(CALL)));
        pair.ben.on(ring, now);
        pair.ben.on(Event::Answer(CALL), now);
        let (_, ben) = pair.ben(accepted(CALL));
        assert!(media(&ben).is_empty());
        let (_, ben) = pair.anna(accepted(CALL));
        assert!(media(&ben).is_empty());
        assert!(pair.ben(signal(&candidate("c"))).1.is_empty());

        // A failure is made up for a moment later.
        let failed = Event::Access(Err(SyncError::Unreachable));
        assert!(pair.ben.on(failed, now).is_empty());
        assert!(pair.ben.tick(now).is_empty());
        assert_eq!(pair.ben.tick(now + secs(1)), [Order::FetchAccess]);
        let (anna, ben) = pair.ben(Event::Access(Ok(access(1))));
        let open = MediaOrder::Open {
            access: access(1),
            offer: false,
        };
        let set = MediaOrder::SetOffer {
            sdp: "sdp 1".into(),
        };
        let add = MediaOrder::from(Candidate {
            sdp: "c".into(),
            mid: None,
            index: 0,
        });
        assert_eq!(media(&ben), [&open, &set, &add]);
        assert!(matches!(media(&anna)[..], [MediaOrder::SetAnswer { .. }]));
    }

    #[test]
    fn candidates_wait_for_the_description() {
        let now = Instant::now();
        let mut anna = Phone::new(now);
        anna.on(start(CALL), now);
        anna.on(accepted(CALL), now);
        assert!(anna.on(signal(&candidate("one")), now).is_empty());
        assert!(anna.on(signal(&candidate("two")), now).is_empty());
        let answer = |round| {
            let sdp = "theirs".into();
            signal(&CallSignal::Answer { sdp, round })
        };
        let names = |orders: &[Order]| {
            let name = |order: &&MediaOrder| match order {
                MediaOrder::SetAnswer { .. } => "answer".to_string(),
                MediaOrder::AddCandidate { sdp, .. } => sdp.clone(),
                other => panic!("{other:?}"),
            };
            media(orders).iter().map(name).collect::<Vec<_>>()
        };
        let orders = anna.on(answer(0), now);
        assert_eq!(names(&orders), ["answer", "one", "two"]);
        assert_eq!(names(&anna.on(signal(&candidate("three")), now)), ["three"]);
        // After a restart they wait again.
        anna.on(Event::Media(MediaEvent::Failed), now);
        assert!(anna.on(signal(&candidate("four")), now).is_empty());
        assert_eq!(names(&anna.on(answer(1), now)), ["answer", "four"]);
        // The own ones go out as they come.
        let own = MediaEvent::Candidate {
            sdp: "own".into(),
            mid: None,
            index: 0,
        };
        let orders = anna.on(Event::Media(own), now);
        assert_eq!(signals(&orders), [candidate("own")]);
    }

    #[test]
    fn a_network_change_restarts_the_sound() {
        let mut pair = Pair::talking();
        let (anna, _) = pair.anna(Event::NetworkChanged);
        assert_eq!(anna[0], Order::Reconnect);
        assert_eq!(restarts(&anna), 1);
        // There is no connection the offer could go over.
        assert!(sent(&anna).is_empty());
        // What is left of the old connection does not count.
        let old = pair.anna.on(ended(CALL, EndReason::Failed), pair.now);
        assert!(old.is_empty());

        let up = pair.anna.up(None, pair.now);
        assert_eq!(sent(&up), [&RESUME, &CONNECTED]);
        let (anna, ben) = pair.anna(resumed(CALL));
        assert_eq!(restarts(&anna), 1);
        assert!(matches!(
            signals(&anna)[..],
            [CallSignal::Offer { round: 2, .. }]
        ));
        assert!(matches!(
            signals(&ben)[..],
            [CallSignal::Answer { round: 2, .. }]
        ));
        assert!(matches!(
            media(&anna)[..],
            [_, MediaOrder::SetAnswer { .. }]
        ));
        // It got through: another connection changes nothing.
        pair.anna.on(Event::SocketDown, pair.now);
        pair.anna.up(None, pair.now);
        assert!(pair.anna.on(resumed(CALL), pair.now).is_empty());

        // Without a call only the connection is new.
        let mut idle = Phone::new(pair.now);
        assert_eq!(idle.on(Event::NetworkChanged, pair.now), [Order::Reconnect]);
    }

    #[test]
    fn an_offer_on_its_way_is_not_asked_for_twice() {
        let mut pair = Pair::talking();
        pair.anna.no_sdp = true;
        let (anna, _) = pair.anna(Event::NetworkChanged);
        assert_eq!(restarts(&anna), 1);
        pair.anna.up(None, pair.now);
        // The app still makes the offer, which then goes out.
        let offer = Event::Media(MediaEvent::Offer { sdp: "new".into() });
        let (anna, _) = pair.anna(offer);
        assert!(matches!(
            signals(&anna)[..],
            [CallSignal::Offer { round: 1, .. }]
        ));
        assert_eq!(restarts(&pair.anna(resumed(CALL)).0), 0);
    }

    #[test]
    fn broken_sound_is_restarted_after_three_seconds() {
        let mut pair = Pair::talking();
        let (anna, _) = pair.anna(Event::Media(MediaEvent::Disconnected));
        assert_eq!(phases(&anna), [CallPhase::Reconnecting]);
        assert_eq!(restarts(&anna), 0);
        pair.now += secs(2);
        assert!(pair.tick().0.is_empty());
        pair.now += secs(1);
        assert_eq!(restarts(&pair.tick().0), 1);
        let (anna, _) = pair.anna(Event::Media(MediaEvent::Connected));
        assert_eq!(phases(&anna), [CallPhase::Talking]);
        assert!(sent(&anna).is_empty());
        // Back by itself in time: no restart.
        pair.anna(Event::Media(MediaEvent::Disconnected));
        pair.anna(Event::Media(MediaEvent::Connected));
        assert_eq!(pair.anna.machine.next_due(), None);
    }

    #[test]
    fn the_callee_asks_for_the_restart() {
        let mut pair = Pair::talking();
        let (anna, ben) = pair.ben(Event::Media(MediaEvent::Failed));
        assert_eq!(phases(&ben), [CallPhase::Reconnecting]);
        assert_eq!(signals(&ben)[0], CallSignal::AskRestart);
        assert_eq!(restarts(&ben), 0);
        assert_eq!(restarts(&anna), 1);
        assert!(matches!(
            signals(&ben)[1],
            CallSignal::Answer { round: 1, .. }
        ));

        // His network changes: he asks when the call is resumed.
        pair.ben(Event::Media(MediaEvent::Connected));
        let (_, ben) = pair.ben(Event::NetworkChanged);
        assert_eq!(ben, [Order::Reconnect]);
        pair.ben.up(None, pair.now);
        let (anna, _) = pair.ben(resumed(CALL));
        assert_eq!(restarts(&anna), 1);
    }

    #[test]
    fn an_old_answer_is_dropped() {
        let mut pair = Pair::talking();
        pair.ben.no_sdp = true;
        pair.anna(Event::Media(MediaEvent::Failed));
        let (_, ben) = pair.anna(Event::Media(MediaEvent::Failed));
        // The app of Ben still makes the first answer.
        assert!(ben.is_empty());
        let old = CallSignal::Answer {
            sdp: "old".into(),
            round: 1,
        };
        assert!(pair.anna(signal(&old)).0.is_empty());
        // That answer comes too late to be sent, and the next offer follows.
        let made = |sdp: &str| Event::Media(MediaEvent::Answer { sdp: sdp.into() });
        let (_, ben) = pair.ben(made("first"));
        assert!(signals(&ben).is_empty());
        assert!(matches!(media(&ben)[..], [MediaOrder::SetOffer { .. }]));
        let (anna, _) = pair.ben(made("second"));
        let set = MediaOrder::SetAnswer {
            sdp: "second".into(),
        };
        assert_eq!(media(&anna), [&set]);
    }

    #[test]
    fn twenty_seconds_without_sound_end_it() {
        let mut pair = Pair::talking();
        pair.anna(Event::Media(MediaEvent::Disconnected));
        pair.now += secs(19);
        pair.anna.tick(pair.now);
        assert_eq!(pair.anna.phase(), Some(CallPhase::Reconnecting));
        // Another sign of the same does not make it longer.
        pair.anna(Event::Media(MediaEvent::Failed));
        pair.now += secs(1);
        let orders = pair.anna.tick(pair.now);
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Failed)]);
        assert!(sent(&orders).contains(&&HANGUP));

        // The same if sound never comes.
        let mut pair = Pair::connecting();
        assert!(pair.anna.tick(pair.now + secs(19)).is_empty());
        let orders = pair.anna.tick(pair.now + secs(20));
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Failed)]);
    }

    #[test]
    fn old_access_is_renewed() {
        let mut pair = Pair::talking();
        let began = pair.now;
        pair.now = began + secs(59 * 60);
        let (anna, ben) = pair.anna(Event::Media(MediaEvent::Failed));
        assert_eq!(count(&anna, &Order::FetchAccess), 0);
        assert_eq!(count(&ben, &Order::FetchAccess), 0);
        assert_eq!(restarts(&anna), 1);

        pair.now = began + secs(61 * 60);
        pair.anna.no_access = true;
        let (anna, _) = pair.anna(Event::Media(MediaEvent::Failed));
        assert_eq!(count(&anna, &Order::FetchAccess), 1);
        assert_eq!(restarts(&anna), 0);
        let (anna, ben) = pair.anna(Event::Access(Ok(access(2))));
        let restart = MediaOrder::Restart { access: access(2) };
        assert_eq!(media(&anna)[0], &restart);
        // The other one gathers anew as well.
        assert_eq!(count(&ben, &Order::FetchAccess), 1);
        assert!(matches!(
            media(&ben)[..],
            [MediaOrder::Renew { .. }, MediaOrder::SetOffer { .. }]
        ));
    }

    #[test]
    fn a_failed_access_is_asked_for_only_while_needed() {
        let failed = || Event::Access(Err(SyncError::Unreachable));
        let mut anna = Phone::offline();
        anna.no_access = true;
        let mut now = Instant::now();
        anna.up(None, now);
        anna.on(start(CALL), now);
        anna.on(resumed(CALL), now);
        // While it rings, with growing pauses.
        for pause in [1, 2, 4, 8, 8] {
            assert!(anna.on(failed(), now).is_empty());
            assert_eq!(anna.machine.next_due(), Some(now + secs(pause)));
            now += secs(pause);
            assert_eq!(anna.tick(now), [Order::FetchAccess]);
        }
        // At once when it is needed now, or when the network is back.
        anna.on(failed(), now);
        let orders = anna.on(accepted(CALL), now);
        assert_eq!(count(&orders, &Order::FetchAccess), 1);
        anna.on(failed(), now);
        anna.on(Event::SocketDown, now);
        let orders = anna.on(Event::SocketUp, now);
        assert_eq!(count(&orders, &Order::FetchAccess), 1);

        // A restart waits for it, and the sound comes back without one.
        let mut pair = Pair::talking();
        let now = pair.now + secs(61 * 60);
        pair.anna.no_access = true;
        pair.anna.on(Event::Media(MediaEvent::Failed), now);
        pair.anna.on(failed(), now);
        assert_eq!(pair.anna.machine.next_due(), Some(now + secs(1)));
        pair.anna.on(Event::Media(MediaEvent::Connected), now);
        assert_eq!(pair.anna.machine.next_due(), None);

        // The server forgets the call while it is asked for.
        pair.anna.on(Event::Media(MediaEvent::Failed), now);
        pair.anna.on(ended(CALL, EndReason::Unknown), now);
        pair.anna.on(failed(), now);
        assert_eq!(pair.anna.machine.next_due(), Some(now + secs(20)));
    }

    #[test]
    fn elsewhere_stops_the_ringing() {
        for answered in [false, true] {
            let mut pair = Pair::ringing();
            if answered {
                pair.ben.on(Event::Answer(CALL), pair.now);
            }
            let orders = pair.ben.on(ended(CALL, EndReason::Elsewhere), pair.now);
            assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Elsewhere)]);
            assert_eq!(orders.len(), 1, "{orders:?}");
            assert!(!pair.ben.machine.needs_socket());
        }
    }

    #[test]
    fn calling_each_other_swaps_the_roles() {
        let now = Instant::now();
        let mut anna = Phone::new(now);
        anna.on(start(CALL), now);
        // Ben's call rings here, but the own one takes it.
        let ring = Event::Server(ToDevice::Incoming(Incoming {
            call: OTHER,
            from: BEN,
            name: "Ben".into(),
        }));
        assert!(anna.on(ring, now).is_empty());
        let swap = || {
            Event::Server(ToDevice::Accepted {
                call: OTHER,
                replaces: Some(CALL),
            })
        };
        let orders = anna.on(swap(), now);
        let Some(Order::Show(view)) = orders.first() else {
            panic!("{orders:?}");
        };
        assert_eq!((view.call, view.outgoing), (OTHER, false));
        assert_eq!(view.phase, CallPhase::Connecting);
        assert!(matches!(
            media(&orders)[..],
            [MediaOrder::Open { offer: false, .. }]
        ));
        // The answer to the `Resume` that followed `Start`.
        assert!(anna.on(swap(), now).is_empty());
        assert!(anna.on(resumed(OTHER), now).is_empty());
        // The app may still use its own id.
        let orders = anna.on(Event::Hangup(CALL), now);
        assert_eq!(sent(&orders)[0], &ToServer::Hangup { call: OTHER });
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Hangup)]);
    }

    #[test]
    fn a_call_joined_with_one_hung_up_stops_ringing() {
        let now = Instant::now();
        let mut anna = Phone::new(now);
        // Ben's call is on its way while the own one begins and ends. The
        // server has joined the two before it heard of the end.
        anna.on(start(OTHER), now);
        anna.on(Event::Hangup(OTHER), now);
        let ring = Event::Server(ToDevice::Incoming(incoming(CALL)));
        assert_eq!(phases(&anna.on(ring, now)), [CallPhase::Incoming]);
        let joined = |replaces| {
            Event::Server(ToDevice::Accepted {
                call: CALL,
                replaces,
            })
        };
        assert!(anna.on(joined(None), now).is_empty());
        let orders = anna.on(joined(Some(OTHER)), now);
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Hangup)]);
        assert_eq!(orders.len(), 1, "{orders:?}");
        // The end of the own one is still to be confirmed.
        assert!(anna.machine.needs_socket());
        assert!(anna.on(ended(OTHER, EndReason::Hangup), now).is_empty());
        assert!(!anna.machine.needs_socket());
    }

    #[test]
    fn woken_for_nothing() {
        let now = Instant::now();
        let mut ben = Phone::offline();
        assert!(ben.on(Event::Woken, now).is_empty());
        assert!(ben.machine.needs_socket());
        assert_eq!(ben.up(None, now), [Order::NothingRings]);
        assert!(!ben.machine.needs_socket());
        // The old connection may be dead: only a new one tells.
        assert_eq!(ben.on(Event::Woken, now), [Order::Reconnect]);
        assert_eq!(ben.up(None, now), [Order::NothingRings]);

        // For a call that rings.
        assert_eq!(ben.on(Event::Woken, now), [Order::Reconnect]);
        let orders = ben.up(Some(incoming(CALL)), now);
        assert_eq!(phases(&orders), [CallPhase::Incoming]);
        assert_eq!(count(&orders, &Order::NothingRings), 0);
        assert_eq!(
            phases(&ben.on(Event::Woken, now)),
            [CallPhase::Incoming],
            "a second wake-up"
        );
        ben.on(Event::Answer(CALL), now);
        assert_eq!(ben.on(Event::Woken, now), [Order::NothingRings]);
    }

    #[test]
    fn woken_without_a_server() {
        let now = Instant::now();
        let mut ben = Phone::offline();
        ben.on(Event::Woken, now);
        assert_eq!(ben.machine.next_due(), Some(now + secs(8)));
        assert!(ben.tick(now + secs(7)).is_empty());
        assert_eq!(ben.tick(now + secs(8)), [Order::NothingRings]);
        assert!(!ben.machine.needs_socket());
        assert_eq!(ben.machine.next_due(), None);
    }

    #[test]
    fn a_forgotten_call_goes_on() {
        let mut pair = Pair::talking();
        let now = pair.now;
        pair.anna.on(Event::SocketDown, now);
        pair.anna.up(None, now);
        assert!(
            pair.anna
                .on(ended(CALL, EndReason::Unknown), now)
                .is_empty()
        );
        assert_eq!(pair.anna.phase(), Some(CallPhase::Talking));
        assert!(!pair.anna.machine.needs_socket());
        assert_eq!(pair.anna.on(Event::NetworkChanged, now), [Order::Reconnect]);
        assert!(pair.anna.up(None, now).is_empty());
        let orders = pair.anna.on(Event::Media(MediaEvent::Disconnected), now);
        assert_eq!(phases(&orders), [CallPhase::Reconnecting]);
        assert!(pair.anna.tick(now + secs(19)).is_empty());
        let orders = pair.anna.tick(now + secs(20));
        assert_eq!(media(&orders), [&MediaOrder::Close]);
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Failed)]);
        assert!(sent(&orders).is_empty());

        // Without sound there is nothing to go on with.
        for mut phone in [Pair::ringing().anna, Pair::connecting().ben] {
            let orders = phone.on(ended(CALL, EndReason::Unknown), now);
            assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Cancelled)]);
        }
    }

    #[test]
    fn hanging_up_offline_ends_it_here() {
        let mut pair = Pair::talking();
        let now = pair.now;
        pair.anna.on(Event::SocketDown, now);
        let orders = pair.anna.on(Event::Hangup(CALL), now);
        assert_eq!(media(&orders), [&MediaOrder::Close]);
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::Hangup)]);
        assert!(sent(&orders).is_empty());
        assert!(pair.anna.machine.needs_socket());

        // The server hears of it, before a new call.
        pair.anna.on(start(OTHER), now);
        let orders = pair.anna.on(Event::SocketUp, now);
        assert_eq!(sent(&orders)[..3], [&CONNECTED, &HANGUP, &RESUME]);
        assert!(matches!(sent(&orders)[3], ToServer::Start { .. }));
        // Until it has confirmed it.
        pair.anna.on(Event::SocketDown, now);
        assert!(sent(&pair.anna.on(Event::SocketUp, now)).contains(&&HANGUP));
        pair.anna.on(ended(CALL, EndReason::Hangup), now);
        pair.anna.on(Event::SocketDown, now);
        assert!(!sent(&pair.anna.on(Event::SocketUp, now)).contains(&&HANGUP));
        assert_eq!(pair.anna.phase(), Some(CallPhase::Calling));

        // It is not tried for ever.
        pair.ben.on(Event::SocketDown, now);
        pair.ben.on(Event::Hangup(CALL), now);
        assert!(pair.ben.tick(now + secs(29)).is_empty());
        assert!(pair.ben.machine.needs_socket());
        assert!(pair.ben.tick(now + secs(30)).is_empty());
        assert!(!pair.ben.machine.needs_socket());

        // The server never heard of this one.
        let mut phone = Phone::offline();
        phone.on(start(CALL), now);
        phone.on(Event::Hangup(CALL), now);
        assert!(!phone.machine.needs_socket());
    }

    #[test]
    fn what_was_lost_is_said_again() {
        let now = Instant::now();
        // The start.
        let mut anna = Phone::offline();
        assert!(sent(&anna.on(start(CALL), now)).is_empty());
        for _ in 0..2 {
            assert_eq!(sent(&anna.up(None, now)), [&BEGIN, &RESUME]);
            anna.on(Event::SocketDown, now);
        }
        // The answer to it, and with it the offer of the other one.
        anna.on(Event::SocketUp, now);
        let swap = Event::Server(ToDevice::Accepted {
            call: OTHER,
            replaces: Some(CALL),
        });
        anna.on(swap, now);
        let orders = anna.on(resumed(OTHER), now);
        assert_eq!(signals(&orders), [CallSignal::AskRestart]);

        // The acceptance.
        let mut pair = Pair::ringing();
        pair.ben.on(Event::SocketDown, now);
        let accept = ToServer::Accept { call: CALL };
        assert!(sent(&pair.ben.on(Event::Answer(CALL), now)).is_empty());
        assert_eq!(sent(&pair.ben.up(Some(incoming(CALL)), now)), [&accept]);
        pair.ben.on(Event::SocketDown, now);
        assert_eq!(sent(&pair.ben.up(None, now)), [&accept, &RESUME]);
        pair.ben.on(accepted(CALL), now);
        let orders = pair.ben.on(resumed(CALL), now);
        assert_eq!(signals(&orders), [CallSignal::AskRestart]);

        // That it was accepted: nothing was lost but that.
        let mut pair = Pair::ringing();
        pair.anna.on(Event::SocketDown, now);
        assert_eq!(sent(&pair.anna.up(None, now)), [&RESUME]);
        assert!(pair.anna.on(resumed(CALL), now).is_empty());
        let orders = pair.anna.on(accepted(CALL), now);
        assert_eq!(signals(&orders).len(), 1);

        // The first offer.
        let mut pair = Pair::connecting();
        pair.anna.on(Event::SocketDown, now);
        pair.anna.up(None, now);
        assert_eq!(restarts(&pair.anna.on(resumed(CALL), now)), 1);
        assert!(pair.anna.on(accepted(CALL), now).is_empty());
    }

    #[test]
    fn nobody_answers() {
        let now = Instant::now();
        let no_server = CallPhase::Over(CallEnd::NoServer);
        let no_answer = CallPhase::Over(CallEnd::NoAnswer);
        for mut anna in [Phone::new(now), Phone::offline()] {
            anna.on(start(CALL), now);
            assert!(anna.tick(now + secs(9)).is_empty());
            assert_eq!(phases(&anna.tick(now + secs(10))), [no_server]);
        }
        // The server has it, though no device rings yet.
        let mut anna = Phone::new(now);
        anna.on(start(CALL), now);
        assert!(anna.on(resumed(CALL), now + secs(1)).is_empty());
        assert!(anna.tick(now + secs(50)).is_empty());
        assert_eq!(phases(&anna.tick(now + secs(51))), [no_answer]);

        let mut ben = Pair::ringing().ben;
        assert!(ben.tick(now + secs(49)).is_empty());
        let orders = ben.tick(now + secs(51));
        assert_eq!(phases(&orders), [no_answer]);
        assert!(sent(&orders).is_empty(), "nobody declined");
    }

    #[test]
    fn signing_out_ends_it() {
        let mut pair = Pair::talking();
        let orders = pair.anna.on(Event::SignedOut, pair.now);
        assert!(sent(&orders).contains(&&HANGUP));
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::SignedOut)]);
        // The next connection is that of another account.
        assert!(!pair.anna.machine.needs_socket());
        pair.anna.on(Event::SocketDown, pair.now);
        assert!(pair.anna.up(None, pair.now).is_empty());

        // A call that only rings here goes on at the other devices.
        let mut ringing = Pair::ringing().ben;
        let orders = ringing.on(Event::SignedOut, pair.now);
        assert_eq!(phases(&orders), [CallPhase::Over(CallEnd::SignedOut)]);
        assert!(sent(&orders).is_empty(), "{orders:?}");
        assert!(!ringing.machine.needs_socket());

        let mut ben = Phone::offline();
        assert!(ben.on(Event::SignedOut, pair.now).is_empty());
        ben.on(Event::Woken, pair.now);
        assert_eq!(ben.on(Event::SignedOut, pair.now), [Order::NothingRings]);
    }

    #[test]
    fn close_comes_once() {
        let reasons = [
            (EndReason::Hangup, CallEnd::Hangup),
            (EndReason::Declined, CallEnd::Declined),
            (EndReason::NoAnswer, CallEnd::NoAnswer),
            (EndReason::Busy, CallEnd::Busy),
            (EndReason::Cancelled, CallEnd::Cancelled),
            (EndReason::Elsewhere, CallEnd::Elsewhere),
            (EndReason::Unavailable, CallEnd::Unavailable),
            (EndReason::Failed, CallEnd::Failed),
            (EndReason::Unknown, CallEnd::Cancelled),
        ];
        type Way = Box<dyn Fn(&mut Phone, Instant) -> Vec<Order>>;
        let mut ways: Vec<(Way, CallEnd)> = Vec::new();
        for (reason, end) in reasons {
            let way = move |phone: &mut Phone, now| phone.on(ended(CALL, reason), now);
            ways.push((Box::new(way), end));
        }
        ways.push((
            Box::new(|phone, now| phone.on(Event::Hangup(CALL), now)),
            CallEnd::Hangup,
        ));
        ways.push((
            Box::new(|phone, now| phone.on(Event::Decline(CALL), now)),
            CallEnd::Hangup,
        ));
        ways.push((
            Box::new(|phone, now| phone.on(Event::SignedOut, now)),
            CallEnd::SignedOut,
        ));
        ways.push((
            Box::new(|phone, now| phone.tick(now + secs(20))),
            CallEnd::Failed,
        ));
        for (way, end) in &ways {
            for opened in [true, false] {
                let mut pair = match opened {
                    true => Pair::connecting(),
                    false => Pair::ringing(),
                };
                let now = pair.now;
                if !opened {
                    // Accepted, but the access never came.
                    pair.anna.machine.call.as_mut().unwrap().sound.access = None;
                    pair.anna.no_access = true;
                    pair.anna.on(accepted(CALL), now);
                }
                let mut orders = way(&mut pair.anna, now);
                // Whatever still comes changes nothing.
                orders.extend(pair.anna.on(Event::Hangup(CALL), now));
                orders.extend(pair.anna.on(ended(CALL, EndReason::Unknown), now));
                orders.extend(pair.anna.on(Event::Media(MediaEvent::Failed), now));
                orders.extend(pair.anna.on(Event::Access(Ok(access(9))), now));
                orders.extend(pair.anna.on(accepted(CALL), now));
                orders.extend(pair.anna.tick(now + secs(60 * 60)));
                let close = Order::Media(MediaOrder::Close);
                assert_eq!(count(&orders, &close), usize::from(opened), "{end:?}");
                assert_eq!(phases(&orders), [CallPhase::Over(*end)]);
                assert_eq!(pair.anna.phase(), None);
                assert_eq!(pair.anna.machine.next_due(), None);
            }
        }
    }

    #[test]
    fn other_times_can_be_set() {
        let now = Instant::now();
        let timing = CallTiming {
            woken: secs(1),
            ..CallTiming::default()
        };
        let mut machine = Machine::new(timing);
        machine.handle(Event::Woken, now);
        assert_eq!(machine.next_due(), Some(now + secs(1)));
    }

    #[test]
    fn debug_shows_no_sdp_and_no_name() {
        let sdp = || "SECRET-SDP".to_string();
        let start = Event::Start {
            call: CALL,
            peer: Uuid::from_u128(0xabcdef),
            name: "SECRET-NAME".into(),
        };
        let mut machine = Machine::default();
        let shown = machine.handle(
            Event::Start {
                call: CALL,
                peer: Uuid::from_u128(0xabcdef),
                name: "SECRET-NAME".into(),
            },
            Instant::now(),
        );
        let (mid, index) = (Some("SECRET-MID".to_string()), 0);
        let candidate = MediaEvent::Candidate {
            sdp: sdp(),
            mid: mid.clone(),
            index,
        };
        let add = MediaOrder::AddCandidate {
            sdp: sdp(),
            mid,
            index,
        };
        let open = MediaOrder::Open {
            access: access(1),
            offer: true,
        };
        let outputs = [
            format!("{start:?}"),
            format!("{shown:?}"),
            format!("{:?}", Event::Access(Ok(access(1)))),
            format!("{:?}", Event::Media(MediaEvent::Offer { sdp: sdp() })),
            format!("{:?}", MediaEvent::Answer { sdp: sdp() }),
            format!("{candidate:?}"),
            format!("{:?}", MediaOrder::SetOffer { sdp: sdp() }),
            format!("{:?}", MediaOrder::SetAnswer { sdp: sdp() }),
            format!("{add:?}"),
            format!("{open:?}"),
            format!("{:?}", MediaOrder::Restart { access: access(1) }),
            format!("{:?}", MediaOrder::Renew { access: access(1) }),
        ];
        for out in outputs {
            assert!(!out.contains("SECRET") && !out.contains("abcdef"), "{out}");
            assert!(out.contains("<redacted>"), "{out}");
        }
    }
}
