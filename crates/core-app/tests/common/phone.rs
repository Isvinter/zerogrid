//! A device that only knows the protocol. Also used by the tests of
//! `core-share`, so it must not need anything else of these tests.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core_app::wire::{
    self, Hello, HelloReply, PAIR_TARGET, PairCode, PairRequest, Secret, sha256, to_hex,
};
use core_app::{Receiver, Reply, SignedHead};
use serde_json::{Value, json};
use uuid::Uuid;

pub const MINUTE: i64 = 60_000;
pub const ADDRESS: &str = "http://192.0.2.1:8080/";

pub fn unsigned(reply: &Reply) -> (u16, Value) {
    assert_eq!(reply.mac, None);
    (reply.status, serde_json::from_slice(&reply.body).unwrap())
}

#[derive(Clone)]
pub struct Phone {
    pub code: PairCode,
    pub installation: Uuid,
}

pub struct Session {
    pub id: Uuid,
    pub key: Secret,
    pub counter: u64,
}

impl Phone {
    /// A new installation that scanned `code`.
    pub fn new(code: PairCode) -> Phone {
        Phone {
            code,
            installation: Uuid::now_v7(),
        }
    }

    pub fn hello(&self) -> Hello {
        Hello {
            version: 1,
            device_id: self.code.device_id,
            installation_id: self.installation,
            client_nonce: sha256(Uuid::now_v7().as_bytes()),
        }
    }

    /// The session, if `reply` proves that the paired Base sent it.
    pub fn check(&self, hello: &Hello, reply: &HelloReply) -> Option<Session> {
        if reply.base_id != self.code.base_id {
            return None;
        }
        let parts: [&[u8]; 6] = [
            reply.base_id.as_bytes(),
            hello.device_id.as_bytes(),
            hello.installation_id.as_bytes(),
            reply.session_id.as_bytes(),
            &hello.client_nonce,
            &reply.server_nonce,
        ];
        wire::verify(&self.code.key, "zg1 base", &parts, &reply.proof).then(|| Session {
            id: reply.session_id,
            key: wire::mac(&self.code.key, "zg1 session", &parts).into(),
            counter: 0,
        })
    }

    pub fn connect(&self, base: &Receiver, now_ms: i64) -> Result<Session, Reply> {
        let hello = self.hello();
        let reply = base.hello(&serde_json::to_vec(&hello).unwrap(), now_ms);
        if reply.status != 200 {
            return Err(reply);
        }
        assert_eq!(reply.mac, None);
        let reply = serde_json::from_slice(&reply.body).unwrap();
        Ok(self.check(&hello, &reply).expect("Base proves itself"))
    }

    /// The unsigned refusal of a `hello`.
    pub fn refused(&self, base: &Receiver, now_ms: i64) -> (u16, Value) {
        match self.connect(base, now_ms) {
            Ok(_) => panic!("hello was accepted"),
            Err(reply) => unsigned(&reply),
        }
    }
}

impl Session {
    /// The head of the next request.
    pub fn head(&mut self, method: &str, target: &str, body: &[u8]) -> SignedHead {
        self.head_of_length(method, target, body, body.len() as u64)
    }

    pub fn head_of_length(
        &mut self,
        method: &str,
        target: &str,
        body: &[u8],
        length: u64,
    ) -> SignedHead {
        self.counter += 1;
        let digest = sha256(body);
        let parts: [&[u8]; 5] = [
            method.as_bytes(),
            target.as_bytes(),
            &self.counter.to_be_bytes(),
            &length.to_be_bytes(),
            &digest,
        ];
        SignedHead {
            method: method.into(),
            target: target.into(),
            session: self.id.to_string(),
            counter: self.counter.to_string(),
            digest: to_hex(&digest),
            mac: to_hex(&wire::mac(&self.key, "zg1 request", &parts)),
            content_length: length,
        }
    }

    /// Whether `reply` is signed as the answer to request number `counter`.
    pub fn verifies(&self, reply: &Reply, counter: u64) -> bool {
        let tag = reply.mac.as_deref().and_then(wire::parse_hex);
        tag.is_some_and(|tag| {
            let parts: [&[u8]; 3] = [
                &counter.to_be_bytes(),
                &reply.status.to_be_bytes(),
                &sha256(&reply.body),
            ];
            wire::verify(&self.key, "zg1 response", &parts, &tag)
        })
    }

    /// Reads a signed answer to the last request.
    pub fn signed(&self, reply: &Reply) -> (u16, Value) {
        assert!(self.verifies(reply, self.counter), "{reply:?}");
        (reply.status, serde_json::from_slice(&reply.body).unwrap())
    }

    pub fn send(&mut self, base: &Receiver, target: &str, body: &[u8], now_ms: i64) -> Reply {
        self.request(base, "POST", target, body, now_ms)
    }

    pub fn request(
        &mut self,
        base: &Receiver,
        method: &str,
        target: &str,
        body: &[u8],
        now_ms: i64,
    ) -> Reply {
        let head = self.head(method, target, body);
        match base.authorize(&head, now_ms) {
            Ok(request) => base.answer(request, body, now_ms),
            Err(reply) => reply,
        }
    }

    pub fn pair_as(&mut self, base: &Receiver, name: &str, now_ms: i64) -> Reply {
        let body = serde_json::to_vec(&PairRequest { name: name.into() }).unwrap();
        self.send(base, PAIR_TARGET, &body, now_ms)
    }

    /// Pairs and reads the signed answer.
    pub fn pair(&mut self, base: &Receiver, now_ms: i64) -> (u16, Value) {
        let reply = self.pair_as(base, "iPhone von T", now_ms);
        self.signed(&reply)
    }

    /// Whether the session still works, shown by an unknown path.
    pub fn works(&mut self, base: &Receiver, now_ms: i64) -> bool {
        let reply = self.send(base, "/transfer/v1/nothing", b"", now_ms);
        match reply.mac {
            Some(_) => {
                assert_eq!(self.signed(&reply), (404, json!({"code": "not_found"})));
                true
            }
            None => {
                assert_eq!(unsigned(&reply), (401, json!({})));
                false
            }
        }
    }
}

pub fn error(status: u16, code: &str) -> (u16, Value) {
    (status, json!({ "code": code }))
}
