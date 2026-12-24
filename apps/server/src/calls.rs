//! Who rings and when a call ends: the voice calls of all users, held in
//! memory; only over a restart of the server do those that run go into a file
//! (see [`SavedCall`]). This is the bare set of rules, without a clock and without a
//! connection. Time comes in as `Instant`, and what is to be done goes out as
//! [`Effect`]s, in the order in which it is to be done.
//!
//! A device may send anything at any time. What it says about a call it has
//! no part in changes nothing and tells it nothing.
//!
//! What a device says also shows that it is alive, which keeps its call. On a
//! new connection that begins with the first message that names the call: an
//! app that was closed and opened again pings, but knows nothing of it.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use core_sync::call::{
    CALLER_LOST, EndReason, Incoming, RING, SILENT, ToDevice, ToServer, WAKE_AFTER,
};
use core_sync::content::CallOutcome;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::chats::CallLine;

/// A call that is over is known this long, to tell a late device why.
const KNOWN_AFTER: Duration = Duration::from_secs(60);
/// Calls of one caller that are over and still known, at most.
const REMEMBERED: usize = 16;

/// A device with the account it is signed in to.
pub(crate) struct Member {
    pub user: Uuid,
    /// The display name of the user.
    pub name: String,
    pub device: Uuid,
}

/// What the server is to do.
#[cfg_attr(test, derive(Debug, PartialEq))]
pub(crate) enum Effect {
    Send {
        device: Uuid,
        message: ToDevice,
    },
    /// Ring the devices of `user` through Apple, except those in `not`.
    Wake {
        call: Uuid,
        user: Uuid,
        not: Vec<Uuid>,
    },
    /// Write the line of a call that is over.
    Line(CallLine),
}

/// A call that rings or runs.
struct Call {
    id: Uuid,
    caller: Uuid,
    /// The display name of the caller.
    name: String,
    caller_device: Uuid,
    callee: Uuid,
    began: Instant,
    began_at_ms: i64,
    /// The last message of the caller's device; see [`Connected::knows_call`].
    caller_heard: Instant,
    stage: Stage,
}

enum Stage {
    Ringing {
        /// The devices that were told by `Incoming` when the call began and
        /// were therefore left out of the first wake-up.
        told: Vec<Uuid>,
        /// The devices that said they ring.
        rings: Vec<Uuid>,
        /// When to look for devices that were told and do not ring.
        wake_again: Option<Instant>,
    },
    Active(Active),
}

struct Active {
    /// The device that accepted.
    device: Uuid,
    /// The call this device had begun itself when both called each other. It
    /// may speak of the call by this id until it knows better.
    replaces: Option<Uuid>,
    accepted: Instant,
    /// The last message of `device`; see [`Connected::knows_call`].
    heard: Instant,
    /// Sound has flowed.
    sound: bool,
}

impl Active {
    /// How a call ends that was accepted and lasted until `until`.
    fn outcome(&self, until: Instant) -> (CallOutcome, Option<u32>) {
        if !self.sound {
            return (CallOutcome::Failed, None);
        }
        let span = until.saturating_duration_since(self.accepted).as_secs();
        let seconds = u32::try_from(span).unwrap_or(u32::MAX);
        (CallOutcome::Answered, Some(seconds))
    }
}

/// The part a device has in a call that rings or runs.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    /// The device that calls.
    Caller,
    /// A device of the one called, while it rings.
    Invited,
    /// The device that accepted.
    Accepter,
}

impl Call {
    fn role(&self, user: Uuid, device: Uuid) -> Option<Role> {
        if device == self.caller_device {
            return Some(Role::Caller);
        }
        match &self.stage {
            Stage::Ringing { .. } => (user == self.callee).then_some(Role::Invited),
            Stage::Active(active) => (device == active.device).then_some(Role::Accepter),
        }
    }

    fn incoming(&self) -> Incoming {
        Incoming {
            call: self.id,
            from: self.caller,
            name: self.name.clone(),
        }
    }

    /// Whether `device` has begun this call as `id`, or a call that this one
    /// took the place of.
    fn is_own(&self, id: Uuid, device: Uuid) -> bool {
        match &self.stage {
            Stage::Active(a) if a.device == device => a.replaces == Some(id),
            _ => self.caller_device == device && self.id == id,
        }
    }

    /// Whether `device` means this call by `id`.
    fn is_named(&self, id: Uuid, device: Uuid) -> bool {
        self.id == id || self.is_own(id, device)
    }

    /// `Accepted` as `device` gets it.
    fn accepted(&self, device: Uuid) -> ToDevice {
        let replaces = match &self.stage {
            Stage::Active(active) if active.device == device => active.replaces,
            _ => None,
        };
        ToDevice::Accepted {
            call: self.id,
            replaces,
        }
    }

    /// When the call ends by itself, and the reason.
    fn runs_out(&self) -> (Instant, EndReason) {
        match &self.stage {
            Stage::Ringing { .. } => {
                let unanswered = self.began + RING;
                let lost = self.caller_heard + CALLER_LOST;
                if lost < unanswered {
                    (lost, EndReason::Cancelled)
                } else {
                    (unanswered, EndReason::NoAnswer)
                }
            }
            Stage::Active(active) => {
                let heard = active.heard.min(self.caller_heard);
                (heard + SILENT, EndReason::Failed)
            }
        }
    }

    fn next_due(&self) -> Instant {
        let (end, _) = self.runs_out();
        match self.stage {
            Stage::Ringing {
                wake_again: Some(wake),
                ..
            } => wake.min(end),
            _ => end,
        }
    }

    /// The second wake-up, if its time has come and it is needed.
    fn wake_again(&mut self, now: Instant) -> Option<Effect> {
        let Stage::Ringing {
            told,
            rings,
            wake_again,
        } = &mut self.stage
        else {
            return None;
        };
        wake_again.take_if(|due| now >= *due)?;
        let silent = told.iter().any(|device| !rings.contains(device));
        silent.then(|| Effect::Wake {
            call: self.id,
            user: self.callee,
            not: rings.clone(),
        })
    }
}

/// What stays known of a call that is over.
struct Over {
    id: Uuid,
    caller: Uuid,
    caller_device: Uuid,
    callee: Uuid,
    /// The device of the one called that accepted or declined.
    by: Option<Uuid>,
    /// See [`Active::replaces`].
    replaces: Option<Uuid>,
    reason: EndReason,
    since: Instant,
}

impl Over {
    /// See [`Call::is_own`].
    fn is_own(&self, id: Uuid, device: Uuid) -> bool {
        (self.caller_device == device && self.id == id)
            || (self.by == Some(device) && self.replaces == Some(id))
    }

    fn is_named(&self, id: Uuid, device: Uuid) -> bool {
        self.id == id || self.is_own(id, device)
    }

    /// Why the call is over, for a device that had a part in it.
    fn reason_for(&self, user: Uuid, device: Uuid) -> Option<EndReason> {
        if device == self.caller_device {
            Some(self.reason)
        } else if user != self.callee {
            None
        } else if self.by.is_some_and(|by| by != device) {
            Some(EndReason::Elsewhere)
        } else {
            Some(self.reason)
        }
    }
}

/// What a `Start` asks for.
struct NewCall {
    id: Uuid,
    to: Uuid,
    /// Why `to` cannot be called, if so.
    refused: Option<EndReason>,
}

/// How a call ends.
struct End {
    reason: EndReason,
    outcome: CallOutcome,
    duration_s: Option<u32>,
    /// The device that ended it and needs not be told.
    actor: Option<Uuid>,
}

/// A connected device.
struct Connected {
    user: Uuid,
    /// It has spoken of its call over this connection.
    knows_call: bool,
}

/// A call that runs, as it outlives a restart of the server. Times are of the
/// clock on the wall, as an `Instant` means nothing to the next process.
#[derive(Serialize, Deserialize)]
#[cfg_attr(test, derive(Clone, Debug, PartialEq))]
pub(crate) struct SavedCall {
    id: Uuid,
    caller: Uuid,
    name: String,
    caller_device: Uuid,
    callee: Uuid,
    began_at_ms: i64,
    /// See [`Active::device`].
    device: Uuid,
    replaces: Option<Uuid>,
    accepted_at_ms: i64,
    sound: bool,
}

/// All calls and the devices that are connected.
#[derive(Default)]
pub(crate) struct CallState {
    /// Ordered, so that the order of the effects is fixed.
    devices: BTreeMap<Uuid, Connected>,
    /// Each account has a part in one of them at most.
    calls: Vec<Call>,
    /// The oldest first.
    over: VecDeque<Over>,
}

impl CallState {
    /// A device has connected, perhaps in place of an older connection.
    pub fn connected(&mut self, who: &Member, now: Instant) -> Vec<Effect> {
        // Nothing may reach the new connection before its `Welcome`.
        self.devices.remove(&who.device);
        let mut effects = self.expire(now);
        let connected = Connected {
            user: who.user,
            knows_call: false,
        };
        self.devices.insert(who.device, connected);
        let ringing = self
            .calls
            .iter()
            .find(|c| c.callee == who.user && matches!(c.stage, Stage::Ringing { .. }))
            .map(Call::incoming);
        self.send(&mut effects, who.device, ToDevice::Welcome { ringing });
        effects
    }

    /// The connection of a device is gone. That ends nothing yet: only the
    /// time since its last message counts.
    pub fn disconnected(&mut self, device: Uuid, now: Instant) -> Vec<Effect> {
        self.devices.remove(&device);
        self.expire(now)
    }

    /// Takes a message of a connected device; one that is not connected (any
    /// more) is not heard. `refused` says why the user of a `Start` cannot be
    /// called, if so; only a call that is really new ends because of it.
    pub fn handle(
        &mut self,
        who: &Member,
        message: ToServer,
        refused: Option<EndReason>,
        now: Instant,
        now_ms: i64,
    ) -> Vec<Effect> {
        // What is due comes first, so a message that is too late saves nothing.
        let mut effects = self.expire(now);
        if !self.devices.contains_key(&who.device) {
            return effects;
        }
        let named = message.call();
        match message {
            ToServer::Start { call, to } => {
                let new = NewCall {
                    id: call,
                    to,
                    refused,
                };
                self.start(&mut effects, who, new, now, now_ms);
            }
            ToServer::Ringing { call } => self.rings(&mut effects, who, call),
            ToServer::Accept { call } => self.accept(&mut effects, who, call, now),
            ToServer::Decline { call } | ToServer::Hangup { call } => {
                if let Some((index, role)) = self.part(who, call) {
                    self.leave(&mut effects, index, role, who.device, now);
                }
            }
            ToServer::Connected { call } => {
                if let Some((index, _)) = self.part(who, call)
                    && let Stage::Active(active) = &mut self.calls[index].stage
                {
                    active.sound = true;
                }
            }
            ToServer::Resume { call } => self.resume(&mut effects, who, call),
            ToServer::Signal { call, payload } => {
                if let Some((index, role)) = self.part(who, call) {
                    let call = &self.calls[index];
                    if let Stage::Active(active) = &call.stage {
                        let other = if role == Role::Caller {
                            active.device
                        } else {
                            call.caller_device
                        };
                        let call = call.id;
                        self.send(&mut effects, other, ToDevice::Signal { call, payload });
                    }
                }
            }
            ToServer::Ping => self.send(&mut effects, who.device, ToDevice::Pong),
        }
        // Only now, as a call may have come about by this very message.
        if named.is_some_and(|call| self.part(who, call).is_some())
            && let Some(connected) = self.devices.get_mut(&who.device)
        {
            connected.knows_call = true;
        }
        self.heard(who.device, now);
        effects
    }

    /// The calls that run, for the server that comes after this one. What only
    /// rings is not among them.
    pub fn saved(&self, now: Instant, now_ms: i64) -> Vec<SavedCall> {
        let saved = |call: &Call| {
            let Stage::Active(active) = &call.stage else {
                return None;
            };
            let talked = now.saturating_duration_since(active.accepted).as_millis();
            Some(SavedCall {
                id: call.id,
                caller: call.caller,
                name: call.name.clone(),
                caller_device: call.caller_device,
                callee: call.callee,
                began_at_ms: call.began_at_ms,
                device: active.device,
                replaces: active.replaces,
                accepted_at_ms: now_ms.saturating_sub(i64::try_from(talked).unwrap_or(i64::MAX)),
                sound: active.sound,
            })
        };
        self.calls.iter().filter_map(saved).collect()
    }

    /// Goes on with the calls of the server before this one. Both devices have
    /// the usual time of silence to come back. Only before any device connects.
    pub fn restore(&mut self, calls: Vec<SavedCall>, now: Instant, now_ms: i64) {
        for saved in calls {
            let talked = u64::try_from(now_ms.saturating_sub(saved.accepted_at_ms)).unwrap_or(0);
            // A machine that has just started may not reach that far back.
            let accepted = now
                .checked_sub(Duration::from_millis(talked))
                .unwrap_or(now);
            self.calls.push(Call {
                id: saved.id,
                caller: saved.caller,
                name: saved.name,
                caller_device: saved.caller_device,
                callee: saved.callee,
                began: accepted,
                began_at_ms: saved.began_at_ms,
                caller_heard: now,
                stage: Stage::Active(Active {
                    device: saved.device,
                    replaces: saved.replaces,
                    accepted,
                    heard: now,
                    sound: saved.sound,
                }),
            });
        }
    }

    /// What is due by `now`.
    pub fn tick(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = self.expire(now);
        effects.extend(self.calls.iter_mut().filter_map(|c| c.wake_again(now)));
        effects
    }

    /// Ends the calls whose time is over and forgets the old ones. Unlike
    /// `tick` it wakes nobody: a message that comes at the same moment may
    /// make that needless.
    fn expire(&mut self, now: Instant) -> Vec<Effect> {
        let mut effects = Vec::new();
        let mut index = 0;
        while let Some(call) = self.calls.get(index) {
            let (due, reason) = call.runs_out();
            if now < due {
                index += 1;
                continue;
            }
            let (outcome, duration_s) = match &call.stage {
                Stage::Active(active) => active.outcome(active.heard.min(call.caller_heard)),
                Stage::Ringing { .. } if reason == EndReason::NoAnswer => {
                    (CallOutcome::NoAnswer, None)
                }
                Stage::Ringing { .. } => (CallOutcome::Cancelled, None),
            };
            let end = End {
                reason,
                outcome,
                duration_s,
                actor: None,
            };
            self.end(&mut effects, index, end, now);
        }
        self.over.retain(|over| now < over.since + KNOWN_AFTER);
        effects
    }

    /// When `tick` has something to do next.
    pub fn next_due(&self) -> Option<Instant> {
        let forget = self.over.front().map(|over| over.since + KNOWN_AFTER);
        self.calls.iter().map(Call::next_due).chain(forget).min()
    }

    /// A device was signed out or its account disabled.
    pub fn device_gone(&mut self, device: Uuid, now: Instant) -> Vec<Effect> {
        self.devices.remove(&device);
        let mut effects = self.expire(now);
        for call in &mut self.calls {
            if let Stage::Ringing { told, rings, .. } = &mut call.stage {
                told.retain(|d| *d != device);
                rings.retain(|d| *d != device);
            }
        }
        // A call that only rings at the device goes on without it.
        if let Some((index, role)) = self.party(device) {
            self.leave(&mut effects, index, role, device, now);
        }
        effects
    }

    /// The accounts that have a part in a call.
    pub fn accounts(&self) -> Vec<Uuid> {
        self.calls
            .iter()
            .flat_map(|c| [c.caller, c.callee])
            .collect()
    }

    /// An account was disabled or removed. That ends its call, also one that
    /// only rings at it, whether a device of it is connected or not.
    pub fn account_gone(&mut self, user: Uuid, now: Instant) -> Vec<Effect> {
        let mut effects = self.expire(now);
        let Some(index) = self.call_of(user) else {
            return effects;
        };
        let call = &self.calls[index];
        let party = match &call.stage {
            _ if call.caller == user => Some((Role::Caller, call.caller_device)),
            Stage::Active(active) => Some((Role::Accepter, active.device)),
            Stage::Ringing { .. } => None,
        };
        if let Some((role, device)) = party {
            self.leave(&mut effects, index, role, device, now);
        } else {
            // Nobody has declined: the caller learns what a new call would.
            let end = End {
                reason: EndReason::Unavailable,
                outcome: CallOutcome::NoAnswer,
                duration_s: None,
                actor: None,
            };
            self.end(&mut effects, index, end, now);
        }
        effects
    }

    pub fn is_ringing(&self, call: Uuid) -> bool {
        self.calls
            .iter()
            .any(|c| c.id == call && matches!(c.stage, Stage::Ringing { .. }))
    }

    /// Sends to a device if it is connected.
    fn send(&self, effects: &mut Vec<Effect>, device: Uuid, message: ToDevice) {
        if self.devices.contains_key(&device) {
            effects.push(Effect::Send { device, message });
        }
    }

    fn send_ended(&self, effects: &mut Vec<Effect>, device: Uuid, call: Uuid, reason: EndReason) {
        self.send(effects, device, ToDevice::Ended { call, reason });
    }

    /// The connected devices of `user`.
    fn devices_of(&self, user: Uuid) -> Vec<Uuid> {
        self.devices
            .iter()
            .filter(|(_, connected)| connected.user == user)
            .map(|(device, _)| *device)
            .collect()
    }

    /// The call `id` that rings or runs and the part `who` has in it.
    fn part(&self, who: &Member, id: Uuid) -> Option<(usize, Role)> {
        self.calls.iter().enumerate().find_map(|(index, call)| {
            let role = call.role(who.user, who.device)?;
            call.is_named(id, who.device).then_some((index, role))
        })
    }

    /// The call `device` is one of the two parties of; one that only rings at
    /// it is not meant.
    fn party(&self, device: Uuid) -> Option<(usize, Role)> {
        self.calls
            .iter()
            .enumerate()
            .find_map(|(index, call)| match &call.stage {
                _ if call.caller_device == device => Some((index, Role::Caller)),
                Stage::Active(a) if a.device == device => Some((index, Role::Accepter)),
                _ => None,
            })
    }

    /// The call that rings at `user`, was begun by it or runs with it.
    fn call_of(&self, user: Uuid) -> Option<usize> {
        self.calls
            .iter()
            .position(|c| c.caller == user || c.callee == user)
    }

    /// Why `who` is not in the call `id`. `Unknown` if it never had a part in
    /// it, whether the call exists or not.
    fn why_not(&self, who: &Member, id: Uuid) -> EndReason {
        let taken = |c: &Call| c.id == id && c.callee == who.user;
        if self.calls.iter().any(taken) {
            return EndReason::Elsewhere;
        }
        self.over
            .iter()
            .find(|over| over.is_named(id, who.device))
            .and_then(|over| over.reason_for(who.user, who.device))
            .unwrap_or(EndReason::Unknown)
    }

    /// Notes that `device` is alive, if it knows of its call.
    fn heard(&mut self, device: Uuid, now: Instant) {
        if !self.devices.get(&device).is_some_and(|d| d.knows_call) {
            return;
        }
        for call in &mut self.calls {
            if call.caller_device == device {
                call.caller_heard = now;
            }
            if let Stage::Active(active) = &mut call.stage
                && active.device == device
            {
                active.heard = now;
            }
        }
    }

    fn start(
        &mut self,
        effects: &mut Vec<Effect>,
        who: &Member,
        NewCall { id, to, refused }: NewCall,
        now: Instant,
        now_ms: i64,
    ) {
        // The device repeats itself, because it did not hear the answer.
        if let Some(index) = self.calls.iter().position(|c| c.is_own(id, who.device)) {
            return self.send_progress(effects, index, who.device);
        }
        if let Some(over) = self.over.iter().find(|o| o.is_own(id, who.device)) {
            return self.send_ended(effects, who.device, id, over.reason);
        }
        if self.is_taken(id) {
            return self.send_ended(effects, who.device, id, EndReason::Failed);
        }
        if let Some((index, role)) = self.party(who.device) {
            // It hung up without a connection, or it would not call anew.
            self.leave(effects, index, role, who.device, now);
        }
        if to == who.user {
            return self.send_ended(effects, who.device, id, EndReason::Unavailable);
        }
        if let Some(index) = self.call_of(who.user) {
            let call = &self.calls[index];
            if call.caller == to && matches!(call.stage, Stage::Ringing { .. }) {
                // Both call each other: this is the answer to the first call.
                return self.connect(effects, index, who.device, Some(id), now);
            }
            // One call for each account. This one has reached nobody, so it
            // is not `Busy`, which would leave a missed call at the other.
            return self.send_ended(effects, who.device, id, EndReason::Failed);
        }
        if let Some(reason) = refused {
            return self.send_ended(effects, who.device, id, reason);
        }
        if self.call_of(to).is_some() {
            self.send_ended(effects, who.device, id, EndReason::Busy);
            effects.push(Effect::Line(CallLine {
                call: id,
                caller: who.user,
                callee: to,
                outcome: CallOutcome::Busy,
                duration_s: None,
                began_at_ms: now_ms,
            }));
            return self.remember(Over {
                id,
                caller: who.user,
                caller_device: who.device,
                callee: to,
                by: None,
                replaces: None,
                reason: EndReason::Busy,
                since: now,
            });
        }
        let told = self.devices_of(to);
        let call = Call {
            id,
            caller: who.user,
            name: who.name.clone(),
            caller_device: who.device,
            callee: to,
            began: now,
            began_at_ms: now_ms,
            caller_heard: now,
            stage: Stage::Ringing {
                told: told.clone(),
                rings: Vec::new(),
                wake_again: (!told.is_empty()).then(|| now + WAKE_AFTER),
            },
        };
        for device in &told {
            self.send(effects, *device, ToDevice::Incoming(call.incoming()));
        }
        effects.push(Effect::Wake {
            call: id,
            user: to,
            not: told,
        });
        self.calls.push(call);
    }

    /// Whether a call carries the id `id`, or did a moment ago.
    fn is_taken(&self, id: Uuid) -> bool {
        self.calls.iter().any(|c| c.id == id) || self.over.iter().any(|o| o.id == id)
    }

    /// Tells a device that may have missed it how far its call is.
    fn send_progress(&self, effects: &mut Vec<Effect>, index: usize, device: Uuid) {
        let call = &self.calls[index];
        match &call.stage {
            Stage::Active(_) => self.send(effects, device, call.accepted(device)),
            Stage::Ringing { rings, .. } => {
                if device == call.caller_device && !rings.is_empty() {
                    self.send(effects, device, ToDevice::Ringing { call: call.id });
                }
            }
        }
    }

    fn rings(&mut self, effects: &mut Vec<Effect>, who: &Member, id: Uuid) {
        let Some((index, Role::Invited)) = self.part(who, id) else {
            return;
        };
        let call = &mut self.calls[index];
        let Stage::Ringing { rings, .. } = &mut call.stage else {
            return;
        };
        if rings.contains(&who.device) {
            return;
        }
        rings.push(who.device);
        if rings.len() == 1 {
            let caller = call.caller_device;
            self.send(effects, caller, ToDevice::Ringing { call: id });
        }
    }

    fn accept(&mut self, effects: &mut Vec<Effect>, who: &Member, id: Uuid, now: Instant) {
        match self.part(who, id) {
            Some((index, Role::Invited)) => self.connect(effects, index, who.device, None, now),
            Some((index, Role::Accepter)) => {
                self.send_progress(effects, index, who.device);
            }
            // Nobody accepts their own call.
            Some((_, Role::Caller)) => {}
            None => {
                let reason = self.why_not(who, id);
                self.send_ended(effects, who.device, id, reason);
            }
        }
    }

    /// `device` accepts the call at `index` that rings at it, perhaps by its
    /// own call `replaces`.
    fn connect(
        &mut self,
        effects: &mut Vec<Effect>,
        index: usize,
        device: Uuid,
        replaces: Option<Uuid>,
        now: Instant,
    ) {
        let call = &mut self.calls[index];
        call.stage = Stage::Active(Active {
            device,
            replaces,
            accepted: now,
            heard: now,
            sound: false,
        });
        let call = &self.calls[index];
        self.send(
            effects,
            call.caller_device,
            call.accepted(call.caller_device),
        );
        self.send(effects, device, call.accepted(device));
        for other in self.devices_of(call.callee) {
            if other != device {
                self.send_ended(effects, other, call.id, EndReason::Elsewhere);
            }
        }
    }

    fn resume(&mut self, effects: &mut Vec<Effect>, who: &Member, id: Uuid) {
        let Some((index, _)) = self.part(who, id) else {
            let reason = self.why_not(who, id);
            return self.send_ended(effects, who.device, id, reason);
        };
        let call = &self.calls[index];
        let resumed = ToDevice::Resumed { call: call.id };
        if call.id != id {
            // The device has not heard yet which call took the place of its
            // own; without that it could not make sense of `Resumed`.
            self.send(effects, who.device, call.accepted(who.device));
            return self.send(effects, who.device, resumed);
        }
        self.send(effects, who.device, resumed);
        // With sound, both know that the call was accepted.
        if !matches!(&call.stage, Stage::Active(active) if active.sound) {
            self.send_progress(effects, index, who.device);
        }
    }

    /// `device`, which has the part `role` in the call at `index`, ends it.
    fn leave(
        &mut self,
        effects: &mut Vec<Effect>,
        index: usize,
        role: Role,
        device: Uuid,
        now: Instant,
    ) {
        let (reason, (outcome, duration_s)) = match (&self.calls[index].stage, role) {
            (Stage::Active(active), _) => (EndReason::Hangup, active.outcome(now)),
            (Stage::Ringing { .. }, Role::Caller) => {
                (EndReason::Cancelled, (CallOutcome::Cancelled, None))
            }
            (Stage::Ringing { .. }, _) => (EndReason::Declined, (CallOutcome::Declined, None)),
        };
        let end = End {
            reason,
            outcome,
            duration_s,
            actor: Some(device),
        };
        self.end(effects, index, end, now);
    }

    /// Takes the call at `index` away, tells everyone in it and writes its
    /// line. Every call that rang ends here, and only once.
    fn end(&mut self, effects: &mut Vec<Effect>, index: usize, end: End, now: Instant) {
        let call = self.calls.remove(index);
        let (told, by, replaces) = match &call.stage {
            Stage::Active(active) => (vec![active.device], Some(active.device), active.replaces),
            Stage::Ringing { .. } => {
                let declined = end.actor.filter(|_| end.reason == EndReason::Declined);
                (self.devices_of(call.callee), declined, None)
            }
        };
        let over = Over {
            id: call.id,
            caller: call.caller,
            caller_device: call.caller_device,
            callee: call.callee,
            by,
            replaces,
            reason: end.reason,
            since: now,
        };
        if end.actor != Some(call.caller_device) {
            self.send_ended(effects, call.caller_device, call.id, end.reason);
        }
        for device in told {
            if end.actor != Some(device)
                && let Some(reason) = over.reason_for(call.callee, device)
            {
                self.send_ended(effects, device, call.id, reason);
            }
        }
        effects.push(Effect::Line(CallLine {
            call: call.id,
            caller: call.caller,
            callee: call.callee,
            outcome: end.outcome,
            duration_s: end.duration_s,
            began_at_ms: call.began_at_ms,
        }));
        self.remember(over);
    }

    fn remember(&mut self, over: Over) {
        let caller = over.caller;
        if self.over.iter().filter(|o| o.caller == caller).count() >= REMEMBERED
            && let Some(oldest) = self.over.iter().position(|o| o.caller == caller)
        {
            self.over.remove(oldest);
        }
        self.over.push_back(over);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use serde_json::json;

    use super::*;

    const BEGAN: i64 = 1_000_000;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    /// Device `n` of account `user`: 11 and 12 belong to account 1.
    fn member(device: u128) -> Member {
        let user = device / 10;
        Member {
            user: id(user),
            name: format!("U{user}"),
            device: id(device),
        }
    }

    const fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn send(device: u128, message: ToDevice) -> Effect {
        Effect::Send {
            device: id(device),
            message,
        }
    }

    fn ended(device: u128, call: u128, reason: EndReason) -> Effect {
        send(
            device,
            ToDevice::Ended {
                call: id(call),
                reason,
            },
        )
    }

    fn accepted(device: u128, call: u128, replaces: Option<u128>) -> Effect {
        send(
            device,
            ToDevice::Accepted {
                call: id(call),
                replaces: replaces.map(id),
            },
        )
    }

    fn incoming(call: u128, from: u128) -> Incoming {
        Incoming {
            call: id(call),
            from: id(from),
            name: format!("U{from}"),
        }
    }

    fn wake(call: u128, user: u128, not: &[u128]) -> Effect {
        Effect::Wake {
            call: id(call),
            user: id(user),
            not: not.iter().copied().map(id).collect(),
        }
    }

    /// The line of a call of account 1 to account 2.
    fn line(call: u128, outcome: CallOutcome, duration_s: Option<u32>) -> Effect {
        Effect::Line(CallLine {
            call: id(call),
            caller: id(1),
            callee: id(2),
            outcome,
            duration_s,
            began_at_ms: BEGAN,
        })
    }

    /// The state with the time since its start, so tests speak in spans.
    struct Rig {
        state: CallState,
        zero: Instant,
    }

    impl Rig {
        fn with(devices: &[u128]) -> Rig {
            let mut rig = Rig {
                state: CallState::default(),
                zero: Instant::now(),
            };
            for device in devices {
                let welcome = rig.connect(*device, s(0));
                assert_eq!(
                    welcome,
                    [send(*device, ToDevice::Welcome { ringing: None })]
                );
            }
            rig
        }

        fn connect(&mut self, device: u128, at: Duration) -> Vec<Effect> {
            self.state.connected(&member(device), self.zero + at)
        }

        fn disconnect(&mut self, device: u128, at: Duration) -> Vec<Effect> {
            self.state.disconnected(id(device), self.zero + at)
        }

        fn say(&mut self, device: u128, message: ToServer, at: Duration) -> Vec<Effect> {
            self.state
                .handle(&member(device), message, None, self.zero + at, BEGAN)
        }

        /// A start to someone who cannot be called because of `reason`.
        fn refused(&mut self, call: u128, to: u128, reason: EndReason, at: u64) -> Vec<Effect> {
            let message = ToServer::Start {
                call: id(call),
                to: id(to),
            };
            let now = self.zero + s(at);
            self.state
                .handle(&member(11), message, Some(reason), now, BEGAN)
        }

        fn start(&mut self, device: u128, call: u128, to: u128, at: Duration) -> Vec<Effect> {
            let message = ToServer::Start {
                call: id(call),
                to: id(to),
            };
            self.say(device, message, at)
        }

        fn accept(&mut self, device: u128, call: u128, at: Duration) -> Vec<Effect> {
            self.say(device, ToServer::Accept { call: id(call) }, at)
        }

        fn tick(&mut self, at: Duration) -> Vec<Effect> {
            let effects = self.state.tick(self.zero + at);
            let next = self.state.next_due();
            assert!(next.is_none_or(|due| due > self.zero + at), "ticks forever");
            effects
        }

        /// Pings of `devices` at `at`.
        fn ping(&mut self, devices: &[u128], at: Duration) {
            for device in devices {
                let pong = self.say(*device, ToServer::Ping, at);
                assert_eq!(pong, [send(*device, ToDevice::Pong)]);
            }
        }

        fn due(&self) -> Option<Duration> {
            self.state.next_due().map(|due| due - self.zero)
        }

        /// 11 calls account 2 as call 7, device 21 rings and accepts at 5 s,
        /// and the sound flows.
        fn talking(devices: &[u128]) -> Rig {
            let mut rig = Rig::with(devices);
            rig.start(11, 7, 2, s(0));
            rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
            rig.accept(21, 7, s(5));
            assert_eq!(rig.say(11, ToServer::Connected { call: id(7) }, s(5)), []);
            rig
        }
    }

    /// The outcomes of the lines among `effects`.
    fn lines(effects: &[Effect]) -> Vec<CallOutcome> {
        let outcome = |e: &Effect| match e {
            Effect::Line(line) => Some(line.outcome),
            _ => None,
        };
        effects.iter().filter_map(outcome).collect()
    }

    fn every_message(call: u128) -> Vec<ToServer> {
        let call = id(call);
        vec![
            ToServer::Ringing { call },
            ToServer::Accept { call },
            ToServer::Decline { call },
            ToServer::Connected { call },
            ToServer::Hangup { call },
            ToServer::Resume { call },
            ToServer::Signal {
                call,
                payload: json!(1),
            },
            ToServer::Start { call, to: id(1) },
            ToServer::Start { call, to: id(2) },
        ]
    }

    #[test]
    fn it_rings_and_is_answered() {
        let mut rig = Rig::with(&[11, 21]);
        assert_eq!(
            rig.start(11, 7, 2, s(0)),
            [
                send(21, ToDevice::Incoming(incoming(7, 1))),
                wake(7, 2, &[21]),
            ]
        );
        assert!(rig.state.is_ringing(id(7)));
        assert_eq!(
            rig.say(21, ToServer::Ringing { call: id(7) }, s(1)),
            [send(11, ToDevice::Ringing { call: id(7) })]
        );
        // Told once is enough.
        assert_eq!(rig.say(21, ToServer::Ringing { call: id(7) }, s(1)), []);
        assert_eq!(
            rig.accept(21, 7, s(5)),
            [accepted(11, 7, None), accepted(21, 7, None)]
        );
        assert!(!rig.state.is_ringing(id(7)));
        assert_eq!(rig.say(21, ToServer::Connected { call: id(7) }, s(6)), []);
        rig.ping(&[11, 21], s(25));
        assert_eq!(rig.tick(s(50)), []);
        assert_eq!(
            rig.say(11, ToServer::Hangup { call: id(7) }, s(54)),
            [
                ended(21, 7, EndReason::Hangup),
                line(7, CallOutcome::Answered, Some(49)),
            ]
        );
        // Both are free again.
        assert_eq!(rig.start(21, 8, 1, s(55)).len(), 2);
    }

    #[test]
    fn everyone_rings_the_first_wins() {
        let mut rig = Rig::with(&[11, 12, 21, 22, 23, 31]);
        assert_eq!(
            rig.start(11, 7, 2, s(0)),
            [
                send(21, ToDevice::Incoming(incoming(7, 1))),
                send(22, ToDevice::Incoming(incoming(7, 1))),
                send(23, ToDevice::Incoming(incoming(7, 1))),
                wake(7, 2, &[21, 22, 23]),
            ]
        );
        assert_eq!(
            rig.accept(22, 7, s(3)),
            [
                accepted(11, 7, None),
                accepted(22, 7, None),
                ended(21, 7, EndReason::Elsewhere),
                ended(23, 7, EndReason::Elsewhere),
            ]
        );
        assert_eq!(
            rig.accept(21, 7, s(3)),
            [ended(21, 7, EndReason::Elsewhere)]
        );
        // Neither the losers nor the other devices of the caller end it.
        for device in [12, 21, 23] {
            for message in [
                ToServer::Decline { call: id(7) },
                ToServer::Hangup { call: id(7) },
            ] {
                assert_eq!(rig.say(device, message, s(4)), []);
            }
        }
        // Accepting again, because the answer got lost, is no second call.
        assert_eq!(rig.accept(22, 7, s(4)), [accepted(22, 7, None)]);
    }

    #[test]
    fn declining_ends_it_everywhere() {
        let mut rig = Rig::with(&[11, 21, 22]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(
            rig.say(21, ToServer::Decline { call: id(7) }, s(3)),
            [
                ended(11, 7, EndReason::Declined),
                ended(22, 7, EndReason::Elsewhere),
                line(7, CallOutcome::Declined, None),
            ]
        );
        assert!(!rig.state.is_ringing(id(7)));
        assert_eq!(
            rig.accept(22, 7, s(4)),
            [ended(22, 7, EndReason::Elsewhere)]
        );
        assert_eq!(rig.accept(21, 7, s(4)), [ended(21, 7, EndReason::Declined)]);
    }

    #[test]
    fn it_stops_after_45_seconds() {
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.say(21, ToServer::Ringing { call: id(7) }, s(0));
        for at in (4..=44).step_by(4) {
            assert_eq!(rig.tick(s(at)), []);
            rig.ping(&[11], s(at));
        }
        assert!(rig.state.is_ringing(id(7)));
        assert_eq!(rig.due(), Some(s(45)));
        assert_eq!(
            rig.tick(s(45)),
            [
                ended(11, 7, EndReason::NoAnswer),
                ended(21, 7, EndReason::NoAnswer),
                line(7, CallOutcome::NoAnswer, None),
            ]
        );
    }

    #[test]
    fn a_busy_account_is_not_disturbed() {
        let busy = |rig: &mut Rig, call: u128, to: u128| {
            let line = Effect::Line(CallLine {
                call: id(call),
                caller: id(3),
                callee: id(to),
                outcome: CallOutcome::Busy,
                duration_s: None,
                began_at_ms: BEGAN,
            });
            assert_eq!(
                rig.start(31, call, to, s(6)),
                [ended(31, call, EndReason::Busy), line]
            );
            // The same start again has its answer, but no second line.
            assert_eq!(
                rig.start(31, call, to, s(6)),
                [ended(31, call, EndReason::Busy)]
            );
        };
        let mut rig = Rig::talking(&[11, 21, 22, 31]);
        busy(&mut rig, 8, 1);
        busy(&mut rig, 9, 2);
        assert_eq!(
            rig.say(21, ToServer::Resume { call: id(7) }, s(7)),
            [send(21, ToDevice::Resumed { call: id(7) })]
        );

        let mut rig = Rig::with(&[11, 21, 31]);
        rig.start(11, 7, 2, s(0));
        busy(&mut rig, 8, 1);
        busy(&mut rig, 9, 2);
        assert!(rig.state.is_ringing(id(7)));
    }

    /// The device hung up without a connection and calls again: it has left
    /// its old call, whichever part it had in it.
    #[test]
    fn redialling_ends_the_old_call() {
        for (device, other, me, peer) in [(11, 21, 1, 2), (21, 11, 2, 1)] {
            let mut rig = Rig::talking(&[11, 21]);
            assert_eq!(
                rig.start(device, 8, peer, s(9)),
                [
                    ended(other, 7, EndReason::Hangup),
                    line(7, CallOutcome::Answered, Some(4)),
                    send(other, ToDevice::Incoming(incoming(8, me))),
                    wake(8, peer, &[other]),
                ]
            );
            assert!(rig.state.is_ringing(id(8)));
            // The same start again ends nothing.
            assert_eq!(rig.start(device, 8, peer, s(9)), []);
        }

        // While it still rings, and to someone else.
        let mut rig = Rig::with(&[11, 21, 31]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(
            rig.start(11, 8, 3, s(1)),
            [
                ended(21, 7, EndReason::Cancelled),
                line(7, CallOutcome::Cancelled, None),
                send(31, ToDevice::Incoming(incoming(8, 1))),
                wake(8, 3, &[31]),
            ]
        );
    }

    /// The device has left its old call also when the new one is refused.
    #[test]
    fn a_refused_start_ends_the_old_call_too() {
        for reason in [EndReason::Unavailable, EndReason::Failed] {
            let mut rig = Rig::talking(&[11, 21]);
            assert_eq!(
                rig.refused(8, 3, reason, 9),
                [
                    ended(21, 7, EndReason::Hangup),
                    line(7, CallOutcome::Answered, Some(4)),
                    ended(11, 8, reason),
                ]
            );
            assert!(rig.state.calls.is_empty());
        }
        // Calling oneself is refused by the rules themselves.
        let mut rig = Rig::talking(&[11, 21]);
        assert_eq!(
            rig.start(11, 8, 1, s(9)),
            [
                ended(21, 7, EndReason::Hangup),
                line(7, CallOutcome::Answered, Some(4)),
                ended(11, 8, EndReason::Unavailable),
            ]
        );
    }

    /// Only a new call is refused, not the repeated start of one that exists.
    #[test]
    fn a_repeated_start_is_not_refused() {
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(rig.refused(7, 2, EndReason::Failed, 1), []);
        assert!(rig.state.is_ringing(id(7)));
        rig.accept(21, 7, s(2));
        assert_eq!(
            rig.refused(7, 2, EndReason::Failed, 3),
            [accepted(11, 7, None)]
        );
        rig.say(21, ToServer::Hangup { call: id(7) }, s(4));
        assert_eq!(
            rig.refused(7, 2, EndReason::Unavailable, 5),
            [ended(11, 7, EndReason::Hangup)]
        );
        // Calling back whoever calls is an answer to the call that rings.
        rig.start(21, 8, 1, s(6));
        assert_eq!(
            rig.refused(9, 2, EndReason::Failed, 7),
            [accepted(21, 8, None), accepted(11, 8, Some(9))]
        );
    }

    /// A start with the id of another call leaves the own call alone.
    #[test]
    fn a_start_with_a_taken_id_ends_no_call() {
        let mut rig = Rig::talking(&[11, 21, 31]);
        rig.start(31, 9, 4, s(5));
        assert_eq!(rig.start(11, 9, 3, s(6)), [ended(11, 9, EndReason::Failed)]);
        assert_eq!(
            rig.say(11, ToServer::Resume { call: id(7) }, s(7)),
            [send(11, ToDevice::Resumed { call: id(7) })]
        );
    }

    /// A call from another device of an account that is in one never comes
    /// about: it did not reach anyone, so it leaves no line.
    #[test]
    fn an_account_calls_only_once() {
        let mut rig = Rig::talking(&[11, 12, 21, 22, 31]);
        for device in [12, 22] {
            assert_eq!(
                rig.start(device, 8, 3, s(6)),
                [ended(device, 8, EndReason::Failed)]
            );
        }
        assert_eq!(
            rig.say(11, ToServer::Resume { call: id(7) }, s(7)),
            [send(11, ToDevice::Resumed { call: id(7) })]
        );
        // Nor from a device at which another call rings.
        let mut rig = Rig::with(&[11, 21, 31]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(rig.start(21, 8, 3, s(1)), [ended(21, 8, EndReason::Failed)]);
        assert!(rig.state.is_ringing(id(7)));
        assert_eq!(
            rig.start(31, 9, 3, s(1)),
            [ended(31, 9, EndReason::Unavailable)]
        );
    }

    #[test]
    fn calling_each_other_connects() {
        let mut rig = Rig::with(&[11, 12, 21]);
        rig.start(21, 8, 1, s(0));
        assert_eq!(
            rig.start(11, 7, 2, s(1)),
            [
                accepted(21, 8, None),
                accepted(11, 8, Some(7)),
                ended(12, 8, EndReason::Elsewhere),
            ]
        );
        assert!(!rig.state.is_ringing(id(7)) && !rig.state.is_ringing(id(8)));
        // The answer got lost: the device still speaks of its own call.
        assert_eq!(rig.start(11, 7, 2, s(2)), [accepted(11, 8, Some(7))]);
        assert_eq!(
            rig.say(11, ToServer::Resume { call: id(7) }, s(2)),
            [
                accepted(11, 8, Some(7)),
                send(11, ToDevice::Resumed { call: id(8) }),
            ]
        );
        // Also once sound flows: it still does not know the id of the call.
        rig.say(21, ToServer::Connected { call: id(8) }, s(2));
        assert_eq!(
            rig.say(11, ToServer::Resume { call: id(7) }, s(2)),
            [
                accepted(11, 8, Some(7)),
                send(11, ToDevice::Resumed { call: id(8) }),
            ]
        );
        // Nobody else can speak of it.
        assert_eq!(rig.say(12, ToServer::Hangup { call: id(7) }, s(2)), []);
        let effects = rig.say(11, ToServer::Hangup { call: id(7) }, s(3));
        assert_eq!(effects.len(), 2);
        assert_eq!(effects[0], ended(21, 8, EndReason::Hangup));
        assert!(matches!(
            effects[1],
            Effect::Line(CallLine { call, caller, .. }) if call == id(8) && caller == id(2)
        ));
        assert_eq!(rig.start(11, 7, 2, s(4)), [ended(11, 7, EndReason::Hangup)]);
    }

    #[test]
    fn the_same_start_twice_is_one_call() {
        let mut rig = Rig::with(&[11, 12, 21, 31]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(rig.start(11, 7, 2, s(1)), []);
        rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
        assert_eq!(
            rig.start(11, 7, 2, s(2)),
            [send(11, ToDevice::Ringing { call: id(7) })]
        );
        // The id belongs to this call, whoever else uses it.
        assert_eq!(rig.start(12, 7, 2, s(2)), [ended(12, 7, EndReason::Failed)]);
        assert_eq!(rig.start(31, 7, 2, s(2)), [ended(31, 7, EndReason::Failed)]);
        rig.accept(21, 7, s(3));
        assert_eq!(rig.start(11, 7, 2, s(4)), [accepted(11, 7, None)]);
        rig.say(11, ToServer::Hangup { call: id(7) }, s(5));
        assert_eq!(rig.start(11, 7, 2, s(6)), [ended(11, 7, EndReason::Hangup)]);
        assert_eq!(rig.start(31, 7, 2, s(6)), [ended(31, 7, EndReason::Failed)]);
    }

    #[test]
    fn a_lost_caller_stops_the_ringing() {
        // Whether its connection closed or it only fell silent.
        for closed in [true, false] {
            let mut rig = Rig::with(&[11, 21]);
            rig.start(11, 7, 2, s(0));
            rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
            assert_eq!(rig.tick(s(4)), []);
            rig.ping(&[11], s(4));
            if closed {
                assert_eq!(rig.disconnect(11, s(5)), []);
            }
            assert_eq!(rig.due(), Some(s(14)));
            assert_eq!(rig.tick(s(13)), []);
            let mut expected = vec![
                ended(21, 7, EndReason::Cancelled),
                line(7, CallOutcome::Cancelled, None),
            ];
            if !closed {
                expected.insert(0, ended(11, 7, EndReason::Cancelled));
            }
            assert_eq!(rig.tick(s(14)), expected);
        }
        // Back in time, it goes on ringing.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
        rig.disconnect(11, s(1));
        rig.connect(11, s(9));
        assert_eq!(
            rig.say(11, ToServer::Resume { call: id(7) }, s(9)),
            [
                send(11, ToDevice::Resumed { call: id(7) }),
                send(11, ToDevice::Ringing { call: id(7) }),
            ]
        );
        assert_eq!(rig.tick(s(18)), []);
    }

    #[test]
    fn a_short_loss_is_survived() {
        for lost in [11, 21] {
            let mut rig = Rig::talking(&[11, 21]);
            assert_eq!(rig.disconnect(lost, s(6)), []);
            rig.ping(&[32 - lost], s(33));
            assert_eq!(rig.tick(s(34)), []);
            assert_eq!(
                rig.connect(lost, s(34)),
                [send(lost, ToDevice::Welcome { ringing: None })]
            );
            assert_eq!(
                rig.say(lost, ToServer::Resume { call: id(7) }, s(34)),
                [send(lost, ToDevice::Resumed { call: id(7) })]
            );
            assert_eq!(rig.tick(s(60)), []);
        }
    }

    /// The caller was away when the call was accepted.
    #[test]
    fn whoever_missed_the_accept_learns_it_on_return() {
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.disconnect(11, s(1));
        assert_eq!(rig.accept(21, 7, s(2)), [accepted(21, 7, None)]);
        rig.connect(11, s(8));
        assert_eq!(
            rig.say(11, ToServer::Resume { call: id(7) }, s(8)),
            [
                send(11, ToDevice::Resumed { call: id(7) }),
                accepted(11, 7, None),
            ]
        );
    }

    #[test]
    fn a_long_loss_ends_it() {
        for lost in [11, 21] {
            let mut rig = Rig::talking(&[11, 21]);
            rig.ping(&[11, 21], s(20));
            rig.disconnect(lost, s(21));
            rig.ping(&[32 - lost], s(40));
            assert_eq!(rig.due(), Some(s(50)));
            assert_eq!(rig.tick(s(49)), []);
            // Accepted at 5 s, last heard of at 20 s.
            assert_eq!(
                rig.tick(s(50)),
                [
                    ended(32 - lost, 7, EndReason::Failed),
                    line(7, CallOutcome::Answered, Some(15)),
                ]
            );
            rig.connect(lost, s(51));
            assert_eq!(
                rig.say(lost, ToServer::Resume { call: id(7) }, s(51)),
                [ended(lost, 7, EndReason::Failed)]
            );
        }
        // A message that comes too late saves nothing, though no tick ran.
        let mut rig = Rig::talking(&[11, 21]);
        rig.ping(&[21], s(30));
        let effects = rig.say(11, ToServer::Ping, s(36));
        assert!(effects.contains(&line(7, CallOutcome::Answered, Some(0))));
    }

    /// An app that starts anew knows nothing of the call its device is in:
    /// its pings do not keep the call.
    #[test]
    fn who_does_not_name_the_call_does_not_keep_it() {
        // Both apps were closed and opened again.
        let mut rig = Rig::talking(&[11, 21]);
        for device in [11, 21] {
            rig.disconnect(device, s(6));
            rig.connect(device, s(7));
        }
        for at in (8..=32).step_by(4) {
            rig.ping(&[11, 21], s(at));
            assert_eq!(rig.tick(s(at)), []);
        }
        // Speaking of another call is no better.
        rig.say(11, ToServer::Resume { call: id(9) }, s(33));
        assert_eq!(rig.due(), Some(s(35)));
        assert_eq!(
            rig.tick(s(35)),
            [
                ended(11, 7, EndReason::Failed),
                ended(21, 7, EndReason::Failed),
                line(7, CallOutcome::Answered, Some(0)),
            ]
        );
        assert!(rig.state.accounts().is_empty());

        // The caller's app, while it rings.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
        assert_eq!(rig.tick(s(2)), []);
        rig.ping(&[11], s(3));
        rig.disconnect(11, s(4));
        rig.connect(11, s(5));
        rig.ping(&[11], s(8));
        assert_eq!(rig.due(), Some(s(13)));
        assert_eq!(lines(&rig.tick(s(13))), [CallOutcome::Cancelled]);
    }

    /// A new connection counts from the message on that names the call.
    #[test]
    fn who_names_the_call_again_keeps_it() {
        for lost in [11, 21] {
            let mut rig = Rig::talking(&[11, 21]);
            rig.connect(lost, s(20));
            rig.ping(&[11, 21], s(21));
            assert_eq!(rig.due(), Some(s(35)));
            rig.say(lost, ToServer::Resume { call: id(7) }, s(22));
            rig.ping(&[32 - lost], s(40));
            assert_eq!(rig.due(), Some(s(52)));
            rig.ping(&[lost], s(41));
            assert_eq!(rig.due(), Some(s(70)));
        }
        // The caller while it rings, by its own id of the call.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
        assert_eq!(rig.tick(s(2)), []);
        rig.connect(11, s(5));
        rig.start(11, 7, 2, s(5));
        rig.ping(&[11], s(9));
        assert_eq!(rig.due(), Some(s(19)));
        // The one called needs to say nothing while it rings.
        rig.connect(21, s(9));
        for at in [13, 21, 29, 37, 44] {
            rig.ping(&[11], s(at));
            assert_eq!(rig.tick(s(at)), []);
        }
        assert!(rig.state.is_ringing(id(7)));
        rig.accept(21, 7, s(44));
        rig.ping(&[11, 21], s(50));
        assert_eq!(rig.due(), Some(s(80)));
    }

    /// Only the line is left, up to the last message of the first one lost.
    #[test]
    fn both_lost_at_once() {
        for (first, second) in [(11, 21), (21, 11)] {
            let mut rig = Rig::talking(&[11, 21]);
            rig.ping(&[first], s(20));
            rig.ping(&[second], s(24));
            for device in [11, 21] {
                assert_eq!(rig.disconnect(device, s(25)), []);
            }
            assert_eq!(rig.tick(s(49)), []);
            let expected = [line(7, CallOutcome::Answered, Some(15))];
            assert_eq!(rig.tick(s(50)), expected);
        }
    }

    #[test]
    fn without_sound_it_failed() {
        let mut rig = Rig::with(&[11, 21, 22]);
        rig.start(11, 7, 2, s(0));
        // Before the call is accepted, and from others, it says nothing.
        rig.say(21, ToServer::Connected { call: id(7) }, s(1));
        rig.accept(21, 7, s(2));
        rig.say(22, ToServer::Connected { call: id(7) }, s(3));
        assert_eq!(
            rig.say(21, ToServer::Hangup { call: id(7) }, s(9)),
            [
                ended(11, 7, EndReason::Hangup),
                line(7, CallOutcome::Failed, None),
            ]
        );
    }

    #[test]
    fn signals_reach_only_the_other_one() {
        let signal = |n: u32| ToServer::Signal {
            call: id(7),
            payload: json!({"n": n}),
        };
        let passed = |device: u128, n: u32| {
            let message = ToDevice::Signal {
                call: id(7),
                payload: json!({"n": n}),
            };
            [send(device, message)]
        };
        let mut rig = Rig::with(&[11, 12, 21, 22, 31]);
        rig.start(11, 7, 2, s(0));
        for device in [11, 12, 21, 22, 31] {
            assert_eq!(rig.say(device, signal(0), s(1)), []);
        }
        rig.accept(21, 7, s(2));
        assert_eq!(rig.say(11, signal(1), s(3)), passed(21, 1));
        assert_eq!(rig.say(21, signal(2), s(3)), passed(11, 2));
        for device in [12, 22, 31] {
            assert_eq!(rig.say(device, signal(3), s(3)), []);
        }
        rig.disconnect(21, s(4));
        assert_eq!(rig.say(11, signal(4), s(4)), []);
        // Nothing was kept for later.
        let welcome = rig.connect(21, s(5));
        assert_eq!(welcome, [send(21, ToDevice::Welcome { ringing: None })]);
    }

    /// Others cannot tell the call from one that does not exist, except that
    /// its id is taken, and change nothing about it.
    #[test]
    fn strangers_learn_and_change_nothing() {
        for accept in [false, true] {
            let mut rig = Rig::with(&[11, 12, 21, 31]);
            rig.start(11, 7, 2, s(0));
            if accept {
                rig.accept(21, 7, s(0));
            }
            let due = rig.due();
            for device in [12, 31] {
                for message in every_message(7) {
                    let taken = matches!(message, ToServer::Start { .. });
                    let mut about_nothing = rig.say(device, message, s(1));
                    if taken {
                        assert_eq!(about_nothing, [ended(device, 7, EndReason::Failed)]);
                        continue;
                    }
                    about_nothing.retain(|e| *e != ended(device, 7, EndReason::Unknown));
                    assert_eq!(about_nothing, []);
                }
            }
            assert_eq!(rig.due(), due);
            assert_eq!(rig.state.is_ringing(id(7)), !accept);
        }
    }

    #[test]
    fn a_device_that_connects_late_hears_it_ring() {
        let mut rig = Rig::with(&[11]);
        assert_eq!(rig.start(11, 7, 2, s(0)), [wake(7, 2, &[])]);
        assert_eq!(rig.due(), Some(s(10)));
        let ringing = Some(incoming(7, 1));
        assert_eq!(
            rig.connect(21, s(3)),
            [send(21, ToDevice::Welcome { ringing })]
        );
        for other in [12, 31] {
            let welcome = rig.connect(other, s(3));
            assert_eq!(welcome, [send(other, ToDevice::Welcome { ringing: None })]);
        }
        rig.accept(21, 7, s(4));
        let welcome = rig.connect(22, s(5));
        assert_eq!(welcome, [send(22, ToDevice::Welcome { ringing: None })]);
    }

    /// Even when the connection that is replaced has something due.
    #[test]
    fn the_welcome_comes_first() {
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(
            rig.connect(11, s(12)),
            [
                ended(21, 7, EndReason::Cancelled),
                line(7, CallOutcome::Cancelled, None),
                send(11, ToDevice::Welcome { ringing: None }),
            ]
        );
    }

    #[test]
    fn silent_devices_are_woken_after_a_moment() {
        let mut rig = Rig::with(&[11, 21, 22]);
        rig.start(11, 7, 2, s(0));
        rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
        assert_eq!(rig.due(), Some(WAKE_AFTER));
        assert_eq!(rig.tick(Duration::from_millis(1499)), []);
        assert_eq!(rig.tick(WAKE_AFTER), [wake(7, 2, &[21])]);
        assert_eq!(rig.tick(s(3)), []);

        // All of them ring.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.say(21, ToServer::Ringing { call: id(7) }, s(1));
        assert_eq!(rig.tick(s(2)), []);

        // It was left out at first and is gone since.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.disconnect(21, s(1));
        assert_eq!(rig.tick(s(2)), [wake(7, 2, &[])]);

        // Nobody is woken for a call that is over.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.say(11, ToServer::Hangup { call: id(7) }, s(1));
        assert_eq!(rig.tick(s(2)), []);
    }

    #[test]
    fn a_late_accept_learns_why() {
        let mut rig = Rig::with(&[11, 21, 31]);
        assert_eq!(rig.accept(21, 7, s(0)), [ended(21, 7, EndReason::Unknown)]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(
            rig.say(11, ToServer::Hangup { call: id(7) }, s(2)),
            [
                ended(21, 7, EndReason::Cancelled),
                line(7, CallOutcome::Cancelled, None),
            ]
        );
        assert_eq!(rig.accept(31, 7, s(3)), [ended(31, 7, EndReason::Unknown)]);
        assert_eq!(rig.due(), Some(s(62)));
        assert_eq!(rig.tick(s(61)), []);
        assert_eq!(
            rig.accept(21, 7, s(61)),
            [ended(21, 7, EndReason::Cancelled)]
        );
        assert_eq!(rig.tick(s(62)), []);
        assert_eq!(rig.due(), None);
        assert_eq!(rig.accept(21, 7, s(62)), [ended(21, 7, EndReason::Unknown)]);
    }

    #[test]
    fn a_removed_device_leaves_its_call() {
        let gone = |rig: &mut Rig, device: u128, at: u64| {
            rig.state.device_gone(id(device), rig.zero + s(at))
        };
        // One that only rings drops out.
        let mut rig = Rig::with(&[11, 21, 22]);
        rig.start(11, 7, 2, s(0));
        rig.say(22, ToServer::Ringing { call: id(7) }, s(1));
        assert_eq!(gone(&mut rig, 21, 1), []);
        assert!(rig.state.is_ringing(id(7)));
        // It is not woken either, and what it still says is not heard.
        assert_eq!(rig.tick(s(2)), []);
        assert_eq!(rig.accept(21, 7, s(2)), []);
        assert_eq!(rig.start(21, 8, 3, s(2)), []);
        assert_eq!(
            gone(&mut rig, 11, 3),
            [
                ended(22, 7, EndReason::Cancelled),
                line(7, CallOutcome::Cancelled, None),
            ]
        );
        for device in [11, 21] {
            let mut rig = Rig::talking(&[11, 21]);
            assert_eq!(
                gone(&mut rig, device, 9),
                [
                    ended(32 - device, 7, EndReason::Hangup),
                    line(7, CallOutcome::Answered, Some(4)),
                ]
            );
        }
        // Also when it is not connected at that moment.
        let mut rig = Rig::talking(&[11, 21]);
        rig.disconnect(11, s(6));
        assert_eq!(gone(&mut rig, 11, 9).len(), 2);
    }

    #[test]
    fn each_call_has_one_line() {
        type End = fn(&mut Rig) -> Vec<Effect>;
        let ringing: [(End, CallOutcome); 5] = [
            (
                |r| r.say(21, ToServer::Decline { call: id(7) }, s(6)),
                CallOutcome::Declined,
            ),
            (
                |r| r.say(11, ToServer::Hangup { call: id(7) }, s(6)),
                CallOutcome::Cancelled,
            ),
            (|r| r.tick(s(45)), CallOutcome::Cancelled),
            (
                |r| {
                    for at in [8, 16, 24, 32, 40] {
                        r.ping(&[11], s(at));
                    }
                    r.tick(s(45))
                },
                CallOutcome::NoAnswer,
            ),
            (
                |r| r.state.device_gone(id(11), r.zero + s(6)),
                CallOutcome::Cancelled,
            ),
        ];
        let active: [End; 4] = [
            |r| r.say(21, ToServer::Hangup { call: id(7) }, s(6)),
            |r| r.say(11, ToServer::Hangup { call: id(7) }, s(6)),
            |r| r.tick(s(45)),
            |r| r.state.device_gone(id(21), r.zero + s(6)),
        ];
        let mut cases: Vec<(Rig, End, CallOutcome)> = Vec::new();
        for (end, outcome) in ringing {
            let mut rig = Rig::with(&[11, 21, 22]);
            assert_eq!(lines(&rig.start(11, 7, 2, s(0))), []);
            cases.push((rig, end, outcome));
        }
        for end in active {
            cases.push((Rig::talking(&[11, 21, 22]), end, CallOutcome::Answered));
            let mut silent = Rig::with(&[11, 21, 22]);
            silent.start(11, 7, 2, s(0));
            assert_eq!(lines(&silent.accept(21, 7, s(1))), []);
            cases.push((silent, end, CallOutcome::Failed));
        }
        for (mut rig, end, outcome) in cases {
            assert_eq!(lines(&end(&mut rig)), [outcome]);
            for device in [11, 21, 22] {
                for message in every_message(7) {
                    // `Start` of someone else's id is refused, too.
                    assert_eq!(lines(&rig.say(device, message, s(46))), []);
                }
                let gone = rig.state.device_gone(id(device), rig.zero + s(47));
                assert_eq!(lines(&gone), []);
            }
            assert_eq!(lines(&rig.tick(s(200))), []);
            assert_eq!(rig.due(), None);
        }
        // One that never rang has none.
        let mut rig = Rig::with(&[11]);
        assert_eq!(lines(&rig.start(11, 7, 1, s(0))), []);
        assert_eq!(lines(&rig.tick(s(100))), []);
    }

    #[test]
    fn a_disabled_account_leaves_its_call() {
        let gone = |rig: &mut Rig, user: u128| rig.state.account_gone(id(user), rig.zero + s(6));
        // The one called, whose app is closed or whose devices only ring.
        for devices in [&[11][..], &[11, 21][..]] {
            let mut rig = Rig::with(devices);
            rig.start(11, 7, 2, s(0));
            assert_eq!(rig.state.accounts(), [id(1), id(2)]);
            let effects = gone(&mut rig, 2);
            assert_eq!(effects[0], ended(11, 7, EndReason::Unavailable));
            assert_eq!(lines(&effects).len(), 1);
            assert!(rig.state.accounts().is_empty());
            assert_eq!(gone(&mut rig, 2), []);
            assert_eq!(gone(&mut rig, 1), []);
        }
        // The caller, while it rings.
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.disconnect(11, s(1));
        assert_eq!(
            gone(&mut rig, 1),
            [
                ended(21, 7, EndReason::Cancelled),
                line(7, CallOutcome::Cancelled, None),
            ]
        );
        // Either of the two in a call, without a connection.
        for (user, device, other) in [(1, 11, 21), (2, 21, 11)] {
            let mut rig = Rig::talking(&[11, 21]);
            rig.disconnect(device, s(5));
            let effects = gone(&mut rig, user);
            assert_eq!(effects[0], ended(other, 7, EndReason::Hangup));
            assert_eq!(lines(&effects), [CallOutcome::Answered]);
        }
        // Someone else's account ends nothing.
        let mut rig = Rig::talking(&[11, 21]);
        assert_eq!(gone(&mut rig, 3), []);
    }

    #[test]
    fn the_line_shows_nobody_in_debug() {
        let shown = format!(
            "{:?}",
            CallLine {
                call: id(7),
                caller: id(0xabcdef),
                callee: id(0xfedcba),
                outcome: CallOutcome::Busy,
                duration_s: None,
                began_at_ms: BEGAN,
            }
        );
        assert!(
            shown.contains("Busy") && shown.contains("<redacted>"),
            "{shown}"
        );
        assert!(
            !shown.contains("abcdef") && !shown.contains("fedcba"),
            "{shown}"
        );
    }

    /// Calling and hanging up without a pause does not fill the memory.
    #[test]
    fn few_ended_calls_of_one_caller_are_kept() {
        let mut rig = Rig::with(&[11, 21, 31]);
        rig.start(31, 999, 4, s(0));
        rig.say(31, ToServer::Hangup { call: id(999) }, s(0));
        for call in 100..200 {
            rig.start(11, call, 2, s(1));
            rig.say(11, ToServer::Hangup { call: id(call) }, s(1));
        }
        assert_eq!(rig.state.over.len(), REMEMBERED + 1);
        assert_eq!(
            rig.accept(21, 199, s(2)),
            [ended(21, 199, EndReason::Cancelled)]
        );
        assert_eq!(
            rig.start(31, 999, 4, s(2)),
            [ended(31, 999, EndReason::Cancelled)]
        );
    }

    /// A new state with the calls of `rig`, `gap` after it was saved at `at`.
    fn restarted(rig: &Rig, at: Duration, gap: Duration) -> Rig {
        let wall = |t: Duration| BEGAN + i64::try_from(t.as_millis()).unwrap();
        let saved = rig.state.saved(rig.zero + at, wall(at));
        let text = serde_json::to_string(&saved).unwrap();
        let mut next = Rig::with(&[]);
        next.zero = rig.zero;
        let read = serde_json::from_str(&text).unwrap();
        next.state
            .restore(read, rig.zero + at + gap, wall(at + gap));
        next
    }

    #[test]
    fn a_talk_goes_on_after_a_restart() {
        let mut rig = restarted(&Rig::talking(&[11, 21]), s(60), s(3));
        for device in [11, 21] {
            rig.connect(device, s(64));
            let resumed = rig.say(device, ToServer::Resume { call: id(7) }, s(64));
            assert_eq!(resumed, [send(device, ToDevice::Resumed { call: id(7) })]);
        }
        // Signals reach the other one, so a change of the network can be mended.
        let payload = json!("offer");
        let signal = ToServer::Signal {
            call: id(7),
            payload: payload.clone(),
        };
        let heard = ToDevice::Signal {
            call: id(7),
            payload,
        };
        assert_eq!(rig.say(11, signal, s(65)), [send(21, heard)]);
        // Accepted at 5 s: the time of the restart counts, as the two talked on.
        assert_eq!(
            rig.say(21, ToServer::Hangup { call: id(7) }, s(85)),
            [
                ended(11, 7, EndReason::Hangup),
                line(7, CallOutcome::Answered, Some(80))
            ]
        );
    }

    #[test]
    fn who_does_not_come_back_after_a_restart_ends_the_talk() {
        let mut rig = restarted(&Rig::talking(&[11, 21]), s(60), s(3));
        assert_eq!(rig.due(), Some(s(63) + SILENT));
        rig.connect(11, s(64));
        rig.say(11, ToServer::Resume { call: id(7) }, s(64));
        let effects = rig.tick(s(63) + SILENT);
        assert_eq!(
            effects,
            [
                ended(11, 7, EndReason::Failed),
                line(7, CallOutcome::Answered, Some(58))
            ]
        );
    }

    #[test]
    fn a_call_that_took_the_place_of_an_own_one_keeps_both_names() {
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        rig.start(21, 8, 1, s(1));
        let mut rig = restarted(&rig, s(2), s(1));
        rig.connect(21, s(4));
        assert_eq!(
            rig.say(21, ToServer::Resume { call: id(8) }, s(4)),
            [
                accepted(21, 7, Some(8)),
                send(21, ToDevice::Resumed { call: id(7) })
            ]
        );
    }

    #[test]
    fn what_only_rings_does_not_outlive_a_restart() {
        let mut rig = Rig::with(&[11, 21]);
        rig.start(11, 7, 2, s(0));
        assert_eq!(rig.state.saved(rig.zero + s(1), BEGAN), []);
    }

    #[test]
    fn a_clock_set_back_does_not_harm() {
        let rig = Rig::talking(&[11, 21]);
        let saved = rig.state.saved(rig.zero + s(60), BEGAN);
        let mut next = Rig::with(&[]);
        next.state.restore(saved, next.zero, BEGAN - 1_000_000);
        next.connect(11, s(1));
        let effects = next.say(11, ToServer::Hangup { call: id(7) }, s(1));
        assert_eq!(effects, [line(7, CallOutcome::Answered, Some(1))]);
    }
}
