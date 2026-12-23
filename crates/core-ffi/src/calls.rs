//! Voice calls for the apps, over `core_app`'s module `calls`: the same
//! states, orders and events with ids as text and reasons as a word. The
//! sound is the app's WebRTC, which does what `CallListener::on_call_media`
//! says and answers with `call_media`.

use std::fmt;
use std::sync::Arc;

use core_app::{CallEnd, CallObserver, CallPhase, CallView, MediaEvent, MediaOrder, TurnAccess};
use uuid::Uuid;

use crate::messages::contact_id;
use crate::{CoreApp, CoreError};

const HIDDEN: &str = "<redacted>";

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CallPhaseInfo {
    /// The own call, before a device of the other one rings.
    Calling,
    /// The own call rings at the other one.
    Ringing,
    /// Somebody calls.
    Incoming,
    /// Answered, no sound yet.
    Connecting,
    Talking,
    /// The sound broke off and is being brought back.
    Reconnecting,
    /// `hangup`, `declined`, `no_answer`, `busy`, `cancelled` (the caller
    /// gave up), `elsewhere` (another device of the account accepted or
    /// declined), `unavailable` (the user cannot be called), `no_server` (the
    /// server did not take the call), `failed` or `signed_out`.
    Over {
        reason: String,
    },
}

/// A call as the app shows it.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallInfo {
    /// The id every method about this call takes. When both called each
    /// other, the call of the other one takes the place of the own: the id
    /// changes and `outgoing` becomes false, without `Over` for the old id,
    /// which the methods go on to take.
    pub call: String,
    /// The user at the other end, and the name.
    pub peer: String,
    pub name: String,
    pub outgoing: bool,
    pub phase: CallPhaseInfo,
    /// Milliseconds since the call was accepted; `None` before.
    pub talking_ms: Option<u64>,
}

/// Access to the relay that carries the sound, for WebRTC's `iceServers`.
#[derive(Clone, PartialEq, Eq, uniffi::Record)]
pub struct CallAccess {
    pub urls: Vec<String>,
    pub username: String,
    pub credential: String,
}

/// From the app's WebRTC. There is none for an offer or an answer that WebRTC
/// cannot make: the app sends nothing then, and the call ends after 20 s
/// without sound as `failed`.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CallMediaEvent {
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
    /// Sound flows (again).
    Connected,
    Disconnected,
    Failed,
}

/// To the app's WebRTC, to be done one after the other.
#[derive(Clone, PartialEq, Eq, uniffi::Enum)]
pub enum CallMediaOrder {
    /// Opens the connection; with `offer` this device makes the offers.
    Open {
        access: CallAccess,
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
        access: CallAccess,
    },
    /// Uses this access from now on and does nothing else: no offer.
    Renew {
        access: CallAccess,
    },
    Close,
}

/// Hears of calls. Every method is called on a background thread, in the
/// order in which things happen, with no lock held: it may call any method of
/// `CoreApp`, but should return soon, as nothing is said to the server
/// meanwhile.
#[uniffi::export(with_foreign)]
pub trait CallListener: Send + Sync {
    /// The call began or changed; `Over` is the last of each. After
    /// `call_woken` an `Incoming` that was told already may come again with
    /// the same id: do not report that call to CallKit a second time.
    fn on_call(&self, call: CallInfo);
    /// Something to do for the WebRTC of `call`.
    fn on_call_media(&self, call: String, order: CallMediaOrder);
    /// The wake-up (`call_woken`) was for no call that still rings.
    fn on_nothing_rings(&self);
}

// By hand: who calls whom, and how the devices reach each other, may not
// show up in a log.

impl fmt::Debug for CallInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallInfo")
            .field("call", &self.call)
            .field("peer", &HIDDEN)
            .field("name", &HIDDEN)
            .field("outgoing", &self.outgoing)
            .field("phase", &self.phase)
            .field("talking_ms", &self.talking_ms)
            .finish()
    }
}

impl fmt::Debug for CallAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallAccess")
            .field("urls", &self.urls)
            .field("username", &self.username)
            .field("credential", &HIDDEN)
            .finish()
    }
}

impl fmt::Debug for CallMediaEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The one of the core hides the same.
        MediaEvent::from(self.clone()).fmt(f)
    }
}

impl fmt::Debug for CallMediaOrder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, access) = match self {
            CallMediaOrder::Open { access, .. } => ("Open", access),
            CallMediaOrder::Restart { access } => ("Restart", access),
            CallMediaOrder::Renew { access } => ("Renew", access),
            CallMediaOrder::SetOffer { .. } => return f.write_str("SetOffer"),
            CallMediaOrder::SetAnswer { .. } => return f.write_str("SetAnswer"),
            CallMediaOrder::AddCandidate { .. } => return f.write_str("AddCandidate"),
            CallMediaOrder::Close => return f.write_str("Close"),
        };
        f.debug_struct(name).field("access", access).finish()
    }
}

/// Why a call is over, as a word.
fn end_name(end: CallEnd) -> &'static str {
    match end {
        CallEnd::Hangup => "hangup",
        CallEnd::Declined => "declined",
        CallEnd::NoAnswer => "no_answer",
        CallEnd::Busy => "busy",
        CallEnd::Cancelled => "cancelled",
        CallEnd::Elsewhere => "elsewhere",
        CallEnd::Unavailable => "unavailable",
        CallEnd::NoServer => "no_server",
        CallEnd::Failed => "failed",
        CallEnd::SignedOut => "signed_out",
    }
}

impl From<CallPhase> for CallPhaseInfo {
    fn from(phase: CallPhase) -> Self {
        match phase {
            CallPhase::Calling => CallPhaseInfo::Calling,
            CallPhase::Ringing => CallPhaseInfo::Ringing,
            CallPhase::Incoming => CallPhaseInfo::Incoming,
            CallPhase::Connecting => CallPhaseInfo::Connecting,
            CallPhase::Talking => CallPhaseInfo::Talking,
            CallPhase::Reconnecting => CallPhaseInfo::Reconnecting,
            CallPhase::Over(end) => CallPhaseInfo::Over {
                reason: end_name(end).into(),
            },
        }
    }
}

impl From<CallView> for CallInfo {
    fn from(view: CallView) -> Self {
        let millis = |lasts: std::time::Duration| u64::try_from(lasts.as_millis());
        CallInfo {
            call: view.call.to_string(),
            peer: view.peer.to_string(),
            name: view.name,
            outgoing: view.outgoing,
            phase: view.phase.into(),
            talking_ms: view.talking_for.map(|t| millis(t).unwrap_or(u64::MAX)),
        }
    }
}

impl From<TurnAccess> for CallAccess {
    fn from(access: TurnAccess) -> Self {
        CallAccess {
            urls: access.urls,
            username: access.username,
            credential: access.credential,
        }
    }
}

impl From<CallMediaEvent> for MediaEvent {
    fn from(event: CallMediaEvent) -> Self {
        match event {
            CallMediaEvent::Offer { sdp } => MediaEvent::Offer { sdp },
            CallMediaEvent::Answer { sdp } => MediaEvent::Answer { sdp },
            CallMediaEvent::Candidate { sdp, mid, index } => {
                MediaEvent::Candidate { sdp, mid, index }
            }
            CallMediaEvent::Connected => MediaEvent::Connected,
            CallMediaEvent::Disconnected => MediaEvent::Disconnected,
            CallMediaEvent::Failed => MediaEvent::Failed,
        }
    }
}

impl From<MediaOrder> for CallMediaOrder {
    fn from(order: MediaOrder) -> Self {
        match order {
            MediaOrder::Open { access, offer } => CallMediaOrder::Open {
                access: access.into(),
                offer,
            },
            MediaOrder::SetOffer { sdp } => CallMediaOrder::SetOffer { sdp },
            MediaOrder::SetAnswer { sdp } => CallMediaOrder::SetAnswer { sdp },
            MediaOrder::AddCandidate { sdp, mid, index } => {
                CallMediaOrder::AddCandidate { sdp, mid, index }
            }
            MediaOrder::Restart { access } => CallMediaOrder::Restart {
                access: access.into(),
            },
            MediaOrder::Renew { access } => CallMediaOrder::Renew {
                access: access.into(),
            },
            MediaOrder::Close => CallMediaOrder::Close,
        }
    }
}

/// Hands the news of the core to the app.
struct Observer(Arc<dyn CallListener>);

impl CallObserver for Observer {
    fn on_call(&self, view: CallView) {
        self.0.on_call(view.into());
    }
    fn on_call_media(&self, call: Uuid, order: MediaOrder) {
        self.0.on_call_media(call.to_string(), order.into());
    }
    fn on_nothing_rings(&self) {
        self.0.on_nothing_rings();
    }
}

/// What is not a call id belongs to no call: nothing happens.
fn with_id(call: &str, then: impl FnOnce(Uuid)) {
    if let Ok(call) = Uuid::parse_str(call) {
        then(call);
    }
}

#[uniffi::export]
impl CoreApp {
    /// Who hears of calls from now on, in place of an earlier one. Set it
    /// right after `open`, before `call_listen` and `call_woken`.
    pub fn set_call_listener(&self, listener: Arc<dyn CallListener>) {
        self.app.set_call_observer(Arc::new(Observer(listener)));
    }

    /// Whether the server of the account connects calls, asked right now;
    /// `not_signed_in` without an access. Call it off the main thread.
    pub fn calls_available(&self) -> Result<bool, CoreError> {
        Ok(self.app.calls_available()?)
    }

    /// What was found out about that last, without asking the server. Call it
    /// off the main thread.
    pub fn calls_known(&self) -> Result<bool, CoreError> {
        Ok(self.app.calls_known()?)
    }

    /// Calls the contact `to` and returns the id of the call. The rest comes
    /// by the listener, also `no_server` if the server cannot be reached. May
    /// ask the server first, so call it off the main thread. Nothing has
    /// begun on an error: `call_running` while there is a call,
    /// `calls_unsupported` if the server connects none, `no_such_contact`,
    /// `not_signed_in`, or why the server did not answer.
    pub fn call_start(&self, to: String) -> Result<String, CoreError> {
        let call = self.app.call_start(contact_id(&to)?)?;
        Ok(call.to_string())
    }

    /// Accepts the call that rings. This and all the following up to
    /// `call_status` wait for nothing and may be called on the main thread;
    /// nothing happens if `call` is not the call that rings or runs.
    pub fn call_answer(&self, call: String) {
        with_id(&call, |call| self.app.call_answer(call));
    }

    /// Declines the call that rings, for all devices of the account.
    pub fn call_decline(&self, call: String) {
        with_id(&call, |call| self.app.call_decline(call));
    }

    /// Ends the call here at once, and at the server as soon as that can be
    /// reached. One that still rings here is declined.
    pub fn call_hangup(&self, call: String) {
        with_id(&call, |call| self.app.call_hangup(call));
    }

    /// Whether the app is in front, and so hears of calls by itself.
    /// Otherwise there is a connection only for a call or a wake-up.
    pub fn call_listen(&self, on: bool) {
        self.app.call_listen(on);
    }

    /// Apple woke the app for a call: the listener hears of it, or within 8 s
    /// `on_nothing_rings`, at once if nobody is signed in. If that call rings
    /// here already, `on_call` tells it once more. Apple may deliver a second
    /// push for the same call: call this for each.
    pub fn call_woken(&self) {
        self.app.call_woken();
    }

    /// The phone has another network, or one again.
    pub fn call_network_changed(&self) {
        self.app.call_network_changed();
    }

    /// Something from the app's WebRTC for `call`.
    pub fn call_media(&self, call: String, event: CallMediaEvent) {
        with_id(&call, |call| self.app.call_media(call, event.into()));
    }

    /// The call that rings or runs.
    pub fn call_status(&self) -> Option<CallInfo> {
        self.app.call_status().map(CallInfo::from)
    }

    /// Has the server wake this phone for calls with PushKit's `token`,
    /// replacing an earlier registration. `topic` is the app id without
    /// `.voip`; `wrong_topic` if the server wakes another app,
    /// `not_signed_in` without an access. Signing out takes it back. Call it
    /// off the main thread.
    pub fn call_push_register(
        &self,
        token: String,
        sandbox: bool,
        topic: String,
    ) -> Result<(), CoreError> {
        Ok(self.app.call_push_register(token, sandbox, topic)?)
    }

    /// Has the server stop waking this phone for calls; fine without an
    /// access. Call it off the main thread.
    pub fn call_push_unregister(&self) -> Result<(), CoreError> {
        Ok(self.app.call_push_unregister()?)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex, OnceLock, Weak};
    use std::time::Duration;

    use core_app::testing::{CallTiming, set_call_timing};
    use core_app::{AppError, CallEnd, MediaOrder, TurnAccess};

    use super::{CallInfo, CallListener, CallMediaEvent, CallMediaOrder, CallPhaseInfo, end_name};
    use crate::account::tests::{Dir, open};
    use crate::messages::tests::{pair, wait_until};
    use crate::{CoreApp, CoreError};

    /// Notes what it hears; its sound answers at once.
    #[derive(Default)]
    struct Phone {
        app: OnceLock<Weak<CoreApp>>,
        calls: Mutex<Vec<CallInfo>>,
        orders: Mutex<Vec<CallMediaOrder>>,
        nothing: Mutex<usize>,
    }

    impl Phone {
        fn of(app: &Arc<CoreApp>) -> Arc<Phone> {
            let phone = Arc::new(Phone::default());
            phone.app.set(Arc::downgrade(app)).unwrap();
            app.set_call_listener(phone.clone());
            app.call_listen(true);
            phone
        }

        fn last(&self) -> Option<CallInfo> {
            self.calls.lock().unwrap().last().cloned()
        }

        fn wait_for(&self, phase: &CallPhaseInfo) -> CallInfo {
            wait_until(&format!("{phase:?}"), || {
                self.last().is_some_and(|call| call.phase == *phase)
            });
            self.last().unwrap()
        }
    }

    impl CallListener for Phone {
        fn on_call(&self, call: CallInfo) {
            self.calls.lock().unwrap().push(call);
        }

        fn on_call_media(&self, call: String, order: CallMediaOrder) {
            let sdp = "v=0".to_owned();
            let events = match &order {
                CallMediaOrder::Open { offer: true, .. } => vec![
                    CallMediaEvent::Offer { sdp },
                    CallMediaEvent::Candidate {
                        sdp: "candidate:1".into(),
                        mid: Some("0".into()),
                        index: 7,
                    },
                ],
                CallMediaOrder::SetOffer { .. } => {
                    vec![CallMediaEvent::Answer { sdp }, CallMediaEvent::Connected]
                }
                CallMediaOrder::SetAnswer { .. } => vec![CallMediaEvent::Connected],
                _ => Vec::new(),
            };
            self.orders.lock().unwrap().push(order);
            let app = self.app.get().and_then(Weak::upgrade).unwrap();
            for event in events {
                app.call_media(call.clone(), event);
            }
        }

        fn on_nothing_rings(&self) {
            *self.nothing.lock().unwrap() += 1;
        }
    }

    fn over(reason: &str) -> CallPhaseInfo {
        let reason = reason.into();
        CallPhaseInfo::Over { reason }
    }

    #[test]
    fn a_call_crosses_the_boundary() {
        let p = pair("calls-cross");
        let (alex, kim) = (Phone::of(&p.alex), Phone::of(&p.kim));
        assert!(p.alex.calls_available().unwrap());
        assert!(p.alex.calls_known().unwrap());
        assert_eq!(p.alex.call_status(), None);
        wait_until("both connections", || p.server.call_sockets() == 2);

        let call = p.alex.call_start(p.kim_id.clone()).unwrap();
        let rings = kim.wait_for(&CallPhaseInfo::Incoming);
        assert_eq!((&rings.call, &rings.peer), (&call, &p.alex_id));
        assert_eq!((rings.name.as_str(), rings.outgoing), ("Alex", false));
        assert_eq!(rings.talking_ms, None);
        // What is no id changes nothing.
        p.kim.call_decline("kim".into());
        p.kim.call_answer(call.clone());
        let talks = alex.wait_for(&CallPhaseInfo::Talking);
        assert_eq!((&talks.peer, talks.outgoing), (&p.kim_id, true));
        assert!(talks.talking_ms.is_some());
        kim.wait_for(&CallPhaseInfo::Talking);
        assert_eq!(p.kim.call_status().unwrap().call, call);

        let again = p.alex.call_start(p.kim_id.clone()).unwrap_err();
        assert_eq!(again.code(), "call_running");
        let candidate = CallMediaOrder::AddCandidate {
            sdp: "candidate:1".into(),
            mid: Some("0".into()),
            index: 7,
        };
        wait_until("the candidate", || {
            kim.orders.lock().unwrap().contains(&candidate)
        });
        let CallMediaOrder::Open { access, offer } = alex.orders.lock().unwrap()[0].clone() else {
            panic!("not opened first");
        };
        assert!(offer);
        assert_eq!(access.urls, ["turn:192.0.2.1:3478"]);
        assert!(!access.username.is_empty() && !access.credential.is_empty());

        p.kim.call_hangup(call);
        alex.wait_for(&over("hangup"));
        kim.wait_for(&over("hangup"));
        assert_eq!(
            alex.orders.lock().unwrap().last(),
            Some(&CallMediaOrder::Close)
        );
        assert_eq!(p.alex.call_status(), None);
        // In the background: no connection, and a wake-up for nothing.
        p.kim.call_listen(false);
        wait_until("one connection", || p.server.call_sockets() == 1);
        p.kim.call_woken();
        wait_until("nothing rings", || *kim.nothing.lock().unwrap() == 1);
        p.kim.call_network_changed();

        let timing = CallTiming {
            ring: Duration::from_millis(300),
            ..CallTiming::default()
        };
        set_call_timing(&p.alex.app, timing);
        p.alex.call_start(p.kim_id.clone()).unwrap();
        alex.wait_for(&over("no_answer"));
    }

    #[test]
    fn call_words_are_fixed() {
        let words = [
            (CallEnd::Hangup, "hangup"),
            (CallEnd::Declined, "declined"),
            (CallEnd::NoAnswer, "no_answer"),
            (CallEnd::Busy, "busy"),
            (CallEnd::Cancelled, "cancelled"),
            (CallEnd::Elsewhere, "elsewhere"),
            (CallEnd::Unavailable, "unavailable"),
            (CallEnd::NoServer, "no_server"),
            (CallEnd::Failed, "failed"),
            (CallEnd::SignedOut, "signed_out"),
        ];
        for (end, word) in words {
            assert_eq!(end_name(end), word);
        }
        let code = |error: AppError| CoreError::from(error).code().to_owned();
        assert_eq!(code(AppError::CallsUnsupported), "calls_unsupported");
        assert_eq!(code(AppError::CallRunning), "call_running");

        let dir = Dir::new("calls-errors");
        let app = open(&dir.sub("app"));
        let code = |to: &str| app.call_start(to.into()).unwrap_err().code().to_owned();
        assert_eq!(code("kim"), "contact_id");
        assert_eq!(code(&uuid::Uuid::now_v7().to_string()), "not_signed_in");
        assert_eq!(app.calls_available().unwrap_err().code(), "not_signed_in");
        assert!(!app.calls_known().unwrap());
        let topic = "de.zeibig.zerogrid.trail".to_owned();
        let refused = app.call_push_register("ab".repeat(32), true, topic);
        assert_eq!(refused.unwrap_err().code(), "not_signed_in");
        app.call_push_unregister().unwrap();
    }

    #[test]
    fn a_call_shows_nobody_in_a_log() {
        let secret = || "SECRET".to_owned();
        let access = || TurnAccess {
            urls: Vec::new(),
            username: String::new(),
            credential: secret(),
            ttl_s: 1,
        };
        let info = CallInfo {
            call: "c".into(),
            peer: secret(),
            name: secret(),
            outgoing: true,
            phase: CallPhaseInfo::Calling,
            talking_ms: None,
        };
        let (mid, index) = (Some(secret()), 0);
        let sdp = secret();
        let candidate = CallMediaEvent::Candidate { sdp, mid, index };
        let order = |order: MediaOrder| format!("{:?}", CallMediaOrder::from(order));
        let texts = [
            format!("{info:?}"),
            format!("{candidate:?}"),
            format!("{:?}", CallMediaEvent::Offer { sdp: secret() }),
            order(MediaOrder::SetOffer { sdp: secret() }),
            order(MediaOrder::Renew { access: access() }),
            order(MediaOrder::Open {
                access: access(),
                offer: true,
            }),
        ];
        for text in texts {
            assert!(!text.contains("SECRET"), "{text}");
        }
    }
}
