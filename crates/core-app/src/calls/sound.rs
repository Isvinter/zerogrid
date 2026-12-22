//! The sound of a call: what the machine knows of the app's WebRTC
//! connection, and how offers, answers, candidates and the access to the
//! relay get to where they belong.

use std::time::Instant;

use core_sync::call::{CallSignal, ToServer, TurnAccess};
use core_sync::error::SyncError;

use super::machine::{Call, CallPhase, MediaEvent, MediaOrder, Order, Step};

/// Candidates that wait for the description of the other device, at most.
const MAX_HELD: usize = 256;
/// The pause after a failed try to get the access doubles this often.
const MAX_DOUBLED: u32 = 3;

/// How far the newest offer of this device is.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum OfferState {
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

pub(super) struct Candidate {
    pub(super) sdp: String,
    pub(super) mid: Option<String>,
    pub(super) index: i32,
}

impl From<Candidate> for MediaOrder {
    fn from(Candidate { sdp, mid, index }: Candidate) -> MediaOrder {
        MediaOrder::AddCandidate { sdp, mid, index }
    }
}

/// The WebRTC connection of a call.
pub(super) struct Sound {
    pub(super) access: Option<TurnAccess>,
    /// When `access` came.
    pub(super) access_since: Instant,
    /// The access was asked for and has not come yet.
    pub(super) fetching: bool,
    /// How often in a row asking for it failed.
    pub(super) failed: u32,
    /// When to ask for it again; only while something waits for it.
    pub(super) fetch_at: Option<Instant>,
    /// `Open` went to the app.
    pub(super) open: bool,
    /// Counts the restarts; the caller's device leads.
    pub(super) round: u32,
    pub(super) offer: OfferState,
    /// The newest offer of the other device, until the app gets it.
    pub(super) offered: Option<String>,
    /// The round of the offer the app makes an answer to.
    pub(super) answering: Option<u32>,
    /// The app has the description of the other device for `round`.
    pub(super) described: bool,
    /// Candidates that wait for that.
    pub(super) held: Vec<Candidate>,
    /// It flows, as far as the app knows.
    pub(super) flows: bool,
    /// It has flowed.
    pub(super) flowed: bool,
    /// A restart was asked for and has not got through yet.
    pub(super) unsettled: bool,
    /// The restart waits for a new access.
    pub(super) restart_waits: bool,
    /// When to restart unless it flows again by itself.
    pub(super) restart_at: Option<Instant>,
}

impl Sound {
    pub(super) fn new(now: Instant) -> Sound {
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

    pub(super) fn fetch(&mut self, step: &mut Step) {
        self.fetch_at = None;
        if !self.fetching {
            self.fetching = true;
            step.orders.push(Order::FetchAccess);
        }
    }

    /// The access did not come: asks again after a while if need be.
    pub(super) fn fetch_failed(&mut self, step: &Step) {
        self.fetching = false;
        let pause = step.timing.access_retry * (1 << self.failed.min(MAX_DOUBLED));
        self.failed = self.failed.saturating_add(1);
        self.fetch_at = Some(step.now + pause);
        self.fetch_only_if_needed();
    }

    /// Asks no more if nothing waits for the access: neither the beginning
    /// nor a restart by one of the two devices.
    pub(super) fn fetch_only_if_needed(&mut self) {
        if self.open && !self.restart_waits && self.offered.is_none() {
            self.fetch_at = None;
        }
    }

    /// The access, unless it is missing or too old for a restart.
    pub(super) fn fresh_access(&self, step: &Step) -> Option<TurnAccess> {
        let age = step.now.saturating_duration_since(self.access_since);
        let access = self.access.as_ref();
        access.filter(|_| age <= step.timing.access_age).cloned()
    }

    /// The description that `held` waits for is out of date.
    pub(super) fn forget_description(&mut self) {
        self.described = false;
        self.held.clear();
    }

    /// The app has got the description of the other device.
    pub(super) fn describe(&mut self, step: &mut Step) {
        self.described = true;
        self.unsettled = false;
        for candidate in self.held.drain(..) {
            step.media(candidate.into());
        }
    }

    pub(super) fn candidate(&mut self, candidate: Candidate, step: &mut Step) {
        if self.described {
            step.media(candidate.into());
        } else if self.held.len() < MAX_HELD {
            self.held.push(candidate);
        }
    }

    /// Hands the newest offer of the other device to the app once the app can
    /// take it.
    pub(super) fn pass_offer(&mut self, step: &mut Step) {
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

impl Call {
    /// Opens the WebRTC connection once the call is accepted and the access
    /// is there.
    pub(super) fn open(&mut self, step: &mut Step) {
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
    pub(super) fn restart(&mut self, step: &mut Step) {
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

    pub(super) fn access(&mut self, access: Result<TurnAccess, SyncError>, step: &mut Step) {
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
    pub(super) fn signal(&mut self, signal: CallSignal, step: &mut Step) {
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
    pub(super) fn media(&mut self, event: MediaEvent, step: &mut Step) {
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
    pub(super) fn tell(&self, signal: &CallSignal, step: &mut Step) {
        if !self.forgotten {
            step.signal(self.id, signal);
        }
    }

    pub(super) fn connected(&mut self, step: &mut Step) {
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

    pub(super) fn broke_off(&mut self, step: &mut Step) {
        self.sound.flows = false;
        if self.phase == CallPhase::Talking {
            self.wait_for_sound(CallPhase::Reconnecting, step);
        }
    }
}
