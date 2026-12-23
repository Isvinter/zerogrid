//! The messages of a voice call between a device and the server, the time
//! limits both sides keep, and what the two devices tell each other. The
//! server passes the latter on without reading it.

use std::fmt;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use uuid::Uuid;

/// A call rings this long at most.
pub const RING: Duration = Duration::from_secs(45);
/// A running call ends when one of the two was not heard of for this long. On
/// a new connection a device counts as heard of from the first message on that
/// names the call.
pub const SILENT: Duration = Duration::from_secs(30);
/// The ringing ends when the caller was not heard of for this long.
pub const CALLER_LOST: Duration = Duration::from_secs(10);
/// How often a device sends [`ToServer::Ping`] without a call.
pub const PING_EVERY: Duration = Duration::from_secs(10);
/// How often it does from `Start` or `Incoming` until the call ends, so that
/// a delayed ping does not look like a lost caller, and a device soon notices
/// that its connection is dead.
pub const PING_IN_CALL: Duration = Duration::from_secs(3);
/// A connected device that does not report ringing within this time is woken
/// through Apple as well.
pub const WAKE_AFTER: Duration = Duration::from_millis(1500);
/// Bytes of one message at most.
pub const MAX_MESSAGE: usize = 64 << 10;

/// From a device to the server. The caller's device makes up the id `call`.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToServer {
    /// Calls the user `to`.
    Start {
        call: Uuid,
        to: Uuid,
    },
    /// This device rings now.
    Ringing {
        call: Uuid,
    },
    Accept {
        call: Uuid,
    },
    Decline {
        call: Uuid,
    },
    /// Sound flows for the first time.
    Connected {
        call: Uuid,
    },
    Hangup {
        call: Uuid,
    },
    /// Goes on with a call after a new connection.
    Resume {
        call: Uuid,
    },
    /// A [`CallSignal`] for the other device.
    Signal {
        call: Uuid,
        payload: Value,
    },
    Ping,
}

impl ToServer {
    /// The call the message is about.
    pub fn call(&self) -> Option<Uuid> {
        match self {
            ToServer::Start { call, .. }
            | ToServer::Ringing { call }
            | ToServer::Accept { call }
            | ToServer::Decline { call }
            | ToServer::Connected { call }
            | ToServer::Hangup { call }
            | ToServer::Resume { call }
            | ToServer::Signal { call, .. } => Some(*call),
            ToServer::Ping => None,
        }
    }
}

/// From the server to a device.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ToDevice {
    /// Always the first message of a connection, with the call that rings at
    /// this account.
    Welcome {
        ringing: Option<Incoming>,
    },
    Incoming(Incoming),
    /// The first device of the one called rings.
    Ringing {
        call: Uuid,
    },
    /// The two are in the call `call`. It takes the place of the own call
    /// `replaces` when both called each other. It may come more than once: a
    /// device that comes back before sound flows gets it again, in case it
    /// missed it.
    Accepted {
        call: Uuid,
        replaces: Option<Uuid>,
    },
    /// The answer to [`ToServer::Resume`]: the call still exists.
    Resumed {
        call: Uuid,
    },
    Signal {
        call: Uuid,
        payload: Value,
    },
    Ended {
        call: Uuid,
        reason: EndReason,
    },
    Pong,
}

/// A call that rings, as the one called hears of it.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incoming {
    pub call: Uuid,
    /// The user who calls.
    pub from: Uuid,
    /// The display name of `from`.
    pub name: String,
}

/// Why a call is over, as one device is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndReason {
    Hangup,
    Declined,
    NoAnswer,
    Busy,
    /// The caller gave up while it rang.
    Cancelled,
    /// Another device of the same account accepted or declined.
    Elsewhere,
    /// The user cannot be called.
    Unavailable,
    Failed,
    /// The server does not know the call.
    Unknown,
}

/// What the two devices of a call tell each other, the payload of `Signal`.
/// Only devices read it. `round` counts the restarts of the connection.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum CallSignal {
    Offer {
        sdp: String,
        round: u32,
    },
    Answer {
        sdp: String,
        round: u32,
    },
    Candidate {
        sdp: String,
        mid: Option<String>,
        index: i32,
    },
    /// The one called asks the caller for a restart.
    AskRestart,
}

/// Access to the relay that carries the sound, for a limited time.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnAccess {
    /// `turn:` addresses.
    pub urls: Vec<String>,
    /// Holds the end of the access and a random number, no account.
    pub username: String,
    pub credential: String,
    /// How many seconds it can be used from now on.
    pub ttl_s: u32,
}

const HIDDEN: &str = "<redacted>";

/// Prints a message that carries only the id of its call.
fn only_call(f: &mut fmt::Formatter<'_>, name: &str, call: &Uuid) -> fmt::Result {
    f.debug_struct(name).field("call", call).finish()
}

/// Prints a message with a payload, which stays out of logs.
fn signal(f: &mut fmt::Formatter<'_>, call: &Uuid) -> fmt::Result {
    f.debug_struct("Signal")
        .field("call", call)
        .field("payload", &HIDDEN)
        .finish()
}

// Who calls whom, and how the devices reach each other, never gets to a log.

impl fmt::Debug for ToServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToServer::Start { call, to: _ } => f
                .debug_struct("Start")
                .field("call", call)
                .field("to", &HIDDEN)
                .finish(),
            ToServer::Ringing { call } => only_call(f, "Ringing", call),
            ToServer::Accept { call } => only_call(f, "Accept", call),
            ToServer::Decline { call } => only_call(f, "Decline", call),
            ToServer::Connected { call } => only_call(f, "Connected", call),
            ToServer::Hangup { call } => only_call(f, "Hangup", call),
            ToServer::Resume { call } => only_call(f, "Resume", call),
            ToServer::Signal { call, payload: _ } => signal(f, call),
            ToServer::Ping => f.write_str("Ping"),
        }
    }
}

impl fmt::Debug for ToDevice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToDevice::Welcome { ringing } => {
                f.debug_struct("Welcome").field("ringing", ringing).finish()
            }
            ToDevice::Incoming(incoming) => incoming.fmt(f),
            ToDevice::Ringing { call } => only_call(f, "Ringing", call),
            ToDevice::Accepted { call, replaces } => f
                .debug_struct("Accepted")
                .field("call", call)
                .field("replaces", replaces)
                .finish(),
            ToDevice::Resumed { call } => only_call(f, "Resumed", call),
            ToDevice::Signal { call, payload: _ } => signal(f, call),
            ToDevice::Ended { call, reason } => f
                .debug_struct("Ended")
                .field("call", call)
                .field("reason", reason)
                .finish(),
            ToDevice::Pong => f.write_str("Pong"),
        }
    }
}

impl fmt::Debug for TurnAccess {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TurnAccess")
            .field("urls", &self.urls)
            .field("username", &self.username)
            .field("credential", &HIDDEN)
            .field("ttl_s", &self.ttl_s)
            .finish()
    }
}

impl fmt::Debug for Incoming {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Incoming")
            .field("call", &self.call)
            .field("from", &HIDDEN)
            .field("name", &HIDDEN)
            .finish()
    }
}

impl fmt::Debug for CallSignal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (name, round) = match self {
            CallSignal::Offer { sdp: _, round } => ("Offer", Some(round)),
            CallSignal::Answer { sdp: _, round } => ("Answer", Some(round)),
            CallSignal::Candidate { .. } => ("Candidate", None),
            CallSignal::AskRestart => return f.write_str("AskRestart"),
        };
        let mut out = f.debug_struct(name);
        if let Some(round) = round {
            out.field("round", round);
        }
        out.field("sdp", &HIDDEN).finish()
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use std::fmt::Debug;

    use serde::de::DeserializeOwned;
    use serde_json::json;

    use super::*;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    /// `value` travels as `json` and comes back the same.
    fn travels<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: T, json: Value) {
        assert_eq!(serde_json::to_value(&value).unwrap(), json);
        let text = serde_json::to_string(&value).unwrap();
        assert_eq!(serde_json::from_str::<T>(&text).unwrap(), value);
    }

    #[test]
    fn messages_round_trip() {
        let call = id(1);
        let c = call.to_string();
        let payload = json!({"type": "any", "n": [1, -2, 0.1, null], "call": "x"});
        for (message, word) in [
            (ToServer::Ringing { call }, "ringing"),
            (ToServer::Accept { call }, "accept"),
            (ToServer::Decline { call }, "decline"),
            (ToServer::Connected { call }, "connected"),
            (ToServer::Hangup { call }, "hangup"),
            (ToServer::Resume { call }, "resume"),
        ] {
            travels(message, json!({"type": word, "call": c}));
        }
        travels(
            ToServer::Start { call, to: id(2) },
            json!({"type": "start", "call": c, "to": id(2).to_string()}),
        );
        travels(
            ToServer::Signal {
                call,
                payload: payload.clone(),
            },
            json!({"type": "signal", "call": c, "payload": payload}),
        );
        travels(ToServer::Ping, json!({"type": "ping"}));

        let incoming = Incoming {
            call,
            from: id(2),
            name: "Kim".into(),
        };
        let from = id(2).to_string();
        travels(
            ToDevice::Welcome {
                ringing: Some(incoming.clone()),
            },
            json!({"type": "welcome", "ringing": {"call": c, "from": from, "name": "Kim"}}),
        );
        travels(
            ToDevice::Welcome { ringing: None },
            json!({"type": "welcome", "ringing": null}),
        );
        travels(
            ToDevice::Incoming(incoming),
            json!({"type": "incoming", "call": c, "from": from, "name": "Kim"}),
        );
        travels(
            ToDevice::Ringing { call },
            json!({"type": "ringing", "call": c}),
        );
        travels(
            ToDevice::Accepted {
                call,
                replaces: Some(id(3)),
            },
            json!({"type": "accepted", "call": c, "replaces": id(3).to_string()}),
        );
        travels(
            ToDevice::Resumed { call },
            json!({"type": "resumed", "call": c}),
        );
        travels(
            ToDevice::Signal {
                call,
                payload: payload.clone(),
            },
            json!({"type": "signal", "call": c, "payload": payload}),
        );
        for (reason, word) in [
            (EndReason::Hangup, "hangup"),
            (EndReason::Declined, "declined"),
            (EndReason::NoAnswer, "no_answer"),
            (EndReason::Busy, "busy"),
            (EndReason::Cancelled, "cancelled"),
            (EndReason::Elsewhere, "elsewhere"),
            (EndReason::Unavailable, "unavailable"),
            (EndReason::Failed, "failed"),
            (EndReason::Unknown, "unknown"),
        ] {
            travels(
                ToDevice::Ended { call, reason },
                json!({"type": "ended", "call": c, "reason": word}),
            );
        }
        travels(ToDevice::Pong, json!({"type": "pong"}));

        travels(
            CallSignal::Offer {
                sdp: "v=0".into(),
                round: 1,
            },
            json!({"type": "offer", "sdp": "v=0", "round": 1}),
        );
        travels(
            CallSignal::Answer {
                sdp: "v=0".into(),
                round: 0,
            },
            json!({"type": "answer", "sdp": "v=0", "round": 0}),
        );
        travels(
            CallSignal::Candidate {
                sdp: "candidate".into(),
                mid: Some("0".into()),
                index: 0,
            },
            json!({"type": "candidate", "sdp": "candidate", "mid": "0", "index": 0}),
        );
        travels(CallSignal::AskRestart, json!({"type": "ask_restart"}));
    }

    #[test]
    fn debug_shows_no_credential() {
        let access = TurnAccess {
            urls: vec!["turn:192.0.2.1:3478".into()],
            username: "1797895880:0123456789abcdef".into(),
            credential: "SECRET".into(),
            ttl_s: 7200,
        };
        let out = format!("{access:?}");
        assert!(!out.contains("SECRET"), "{out}");
        assert!(
            out.contains("1797895880:") && out.contains("<redacted>"),
            "{out}"
        );
        travels(
            access,
            json!({
                "urls": ["turn:192.0.2.1:3478"], "username": "1797895880:0123456789abcdef",
                "credential": "SECRET", "ttl_s": 7200,
            }),
        );
    }

    #[test]
    fn debug_shows_no_sdp() {
        let call = id(1);
        let (sdp, payload) = ("SECRET-SDP".to_string(), json!({"sdp": "SECRET-SDP"}));
        let incoming = Incoming {
            call,
            from: id(0xabcdef),
            name: "SECRET-NAME".into(),
        };
        let outputs = [
            format!(
                "{:?}",
                ToServer::Start {
                    call,
                    to: id(0xabcdef)
                }
            ),
            format!(
                "{:?}",
                ToServer::Signal {
                    call,
                    payload: payload.clone()
                }
            ),
            format!("{:?}", ToDevice::Signal { call, payload }),
            format!("{incoming:?}"),
            format!(
                "{:?}",
                ToDevice::Welcome {
                    ringing: Some(incoming.clone())
                }
            ),
            format!("{:?}", ToDevice::Incoming(incoming)),
            format!(
                "{:?}",
                CallSignal::Offer {
                    sdp: sdp.clone(),
                    round: 1
                }
            ),
            format!(
                "{:?}",
                CallSignal::Answer {
                    sdp: sdp.clone(),
                    round: 1
                }
            ),
            format!(
                "{:?}",
                CallSignal::Candidate {
                    sdp,
                    mid: Some("SECRET-MID".into()),
                    index: 0
                }
            ),
        ];
        for out in outputs {
            assert!(!out.contains("SECRET") && !out.contains("abcdef"), "{out}");
            assert!(out.contains("<redacted>"), "{out}");
        }
    }
}
