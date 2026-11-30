//! The HTTP side of receiving tours: checks the head of a request, limits how
//! many requests may send a body and for how long, and passes the rest on to
//! the [`Receiver`]. A request that is refused never has its body read.

use std::io::{self, Write};
use std::net::TcpStream;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use core_app::wire::{
    COUNTER_HEADER, DIGEST_HEADER, HELLO_TARGET, MAC_HEADER, MAX_CHUNK, MAX_HELLO, SESSION_HEADER,
};
use core_app::{Receiver, Reply, SignedHead};

use crate::server::{CHUNK, Request, read_until, respond_empty, write_head};

/// Requests that may send a body at the same time. The other workers stay free
/// for maps and routes.
const BODY_PLACES: usize = 2;
/// Overall time limit of a request with its body, from accepting the
/// connection: enough for a piece of 4 MiB at 35 KiB/s. The body of `hello`
/// has less: nothing has authenticated it yet, so it gets no more time than a
/// head (see `body_deadline`).
pub(crate) const REQUEST_TIMEOUT: Duration = Duration::from_secs(120);

/// The free space, in bytes, that users without special rights can use on the
/// disk `path` is on.
pub fn free_space(path: &Path) -> io::Result<u64> {
    let disk = rustix::fs::statvfs(path)?;
    disk.f_bavail
        .checked_mul(disk.f_frsize)
        .ok_or_else(|| io::Error::other("the free space cannot be counted"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

pub(crate) struct Transfer {
    receiver: Arc<Receiver>,
    /// Like [`REQUEST_TIMEOUT`].
    total: Duration,
    /// Places taken, at most [`BODY_PLACES`].
    places: Mutex<usize>,
}

/// The right to send a body, given back when dropped, also by a panic.
struct Place<'a>(&'a Mutex<usize>);

impl<'a> Place<'a> {
    /// Takes a place, unless the body is empty and none is needed. Fails if
    /// none is free.
    fn take_for(length: u64, places: &'a Mutex<usize>) -> Result<Option<Place<'a>>, ()> {
        if length == 0 {
            return Ok(None);
        }
        let mut taken = places.lock().unwrap_or_else(PoisonError::into_inner);
        if *taken >= BODY_PLACES {
            return Err(());
        }
        *taken += 1;
        Ok(Some(Place(places)))
    }
}

impl Drop for Place<'_> {
    fn drop(&mut self) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) -= 1;
    }
}

impl Transfer {
    pub(crate) fn new(receiver: Arc<Receiver>, total: Duration) -> Transfer {
        Transfer {
            receiver,
            total,
            places: Mutex::default(),
        }
    }

    /// Whether `request` is for the receiver. Without a paired device and a
    /// valid pairing code none is.
    pub(crate) fn takes(&self, request: &Request) -> bool {
        request.target.starts_with("/transfer/") && self.receiver.active(now_ms())
    }

    pub(crate) fn end_sessions(&self) {
        self.receiver.end_sessions();
    }

    /// Answers a request that this [takes](Transfer::takes). Reading its body
    /// ends when `stop` is set. `head_limit` is the time limit for a head, from
    /// `accepted`; it also holds for the body of `hello`, which nothing has
    /// authenticated yet.
    pub(crate) fn answer(
        &self,
        stream: &mut TcpStream,
        request: Request,
        accepted: Instant,
        head_limit: Duration,
        stop: &AtomicBool,
    ) -> io::Result<()> {
        let hello = request.method == "POST" && request.target == HELLO_TARGET;
        let max = if hello { MAX_HELLO } else { MAX_CHUNK };
        let head = match Head::read(&request) {
            Ok(head) if head.length > max => return respond_empty(stream, 413, &[]),
            Ok(head) => head,
            Err(status) => return respond_empty(stream, status, &[]),
        };
        // Before the signature is checked, which uses up the counter: the
        // request can be sent again as it is.
        let place = Place::take_for(head.length, &self.places);
        let Ok(_place) = place else {
            return respond_empty(stream, 503, &[("Retry-After", "1".into())]);
        };
        let body = Body {
            rest: request.rest,
            length: head.length,
            expects_continue: head.expects_continue,
            deadline: body_deadline(hello, accepted, head_limit, self.total),
            stop,
        };
        let reply = if hello {
            self.receiver.hello(&body.read(stream)?, now_ms())
        } else {
            let signed = SignedHead {
                method: request.method,
                target: request.target,
                session: head.session,
                counter: head.counter,
                digest: head.digest,
                mac: head.mac,
                content_length: head.length,
            };
            match self.receiver.authorize(&signed, now_ms()) {
                Ok(authorized) => {
                    let body = body.read(stream)?;
                    self.receiver.answer(authorized, &body, now_ms())
                }
                Err(refused) => refused,
            }
        };
        respond(stream, reply)
    }
}

/// When a body must have arrived. Nothing has authenticated `hello` yet, so
/// its body gets no more time than the head did, as two of them that trickle
/// in would hold both places for the whole request time.
fn body_deadline(hello: bool, accepted: Instant, head: Duration, total: Duration) -> Instant {
    accepted + if hello { head } else { total }
}

fn respond(stream: &mut TcpStream, reply: Reply) -> io::Result<()> {
    let mut headers = vec![("Content-Type", "application/json".to_string())];
    headers.extend(reply.mac.map(|mac| (MAC_HEADER, mac)));
    write_head(stream, reply.status, &headers, reply.body.len() as u64)?;
    stream.write_all(&reply.body)
}

/// A body that has not been read yet.
struct Body<'a> {
    /// What came with the head.
    rest: Vec<u8>,
    length: u64,
    expects_continue: bool,
    deadline: Instant,
    stop: &'a AtomicBool,
}

impl Body<'_> {
    /// Reads exactly the announced length, which was checked before. Asks the
    /// client for it first, if it waits for that.
    fn read(self, stream: &mut TcpStream) -> io::Result<Vec<u8>> {
        let length = usize::try_from(self.length).map_err(io::Error::other)?;
        let mut body = self.rest;
        body.truncate(length);
        if self.expects_continue && body.len() < length {
            stream.write_all(b"HTTP/1.1 100 Continue\r\n\r\n")?;
        }
        body.reserve_exact(length - body.len());
        let mut buf = vec![0; CHUNK.min(length)];
        while body.len() < length {
            let max = buf.len().min(length - body.len());
            let n = read_until(stream, &mut buf[..max], self.deadline)?;
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            body.extend_from_slice(&buf[..n]);
            if self.stop.load(Ordering::SeqCst) {
                return Err(io::Error::other("the share was stopped"));
            }
        }
        Ok(body)
    }
}

/// What the headers of a request say; signatures that are missing are empty.
struct Head {
    length: u64,
    expects_continue: bool,
    session: String,
    counter: String,
    digest: String,
    mac: String,
}

impl Head {
    /// Refuses, with the status, whatever could be understood in two ways.
    fn read(request: &Request) -> Result<Head, u16> {
        let fields = request
            .lines
            .iter()
            .map(|line| parse_field(line))
            .collect::<Option<Vec<_>>>()
            .ok_or(400u16)?;
        // The only value of a header, which must not be there twice.
        let single = |name: &str| {
            let mut values = fields
                .iter()
                .filter(|(field, _)| field.eq_ignore_ascii_case(name))
                .map(|(_, value)| *value);
            match (values.next(), values.next()) {
                (value, None) => Ok(value),
                _ => Err(400u16),
            }
        };
        let text = |name| Ok::<_, u16>(single(name)?.unwrap_or_default().to_string());
        let has = |name: &str| fields.iter().any(|(f, _)| f.eq_ignore_ascii_case(name));

        if has("Transfer-Encoding") {
            return Err(411);
        }
        let takes_body = matches!(request.method.as_str(), "POST" | "PUT");
        let length = match single("Content-Length")? {
            Some(digits) => parse_length(digits).ok_or(400u16)?,
            None if takes_body => return Err(411),
            None => 0,
        };
        if length > 0 && !takes_body {
            return Err(400);
        }
        Ok(Head {
            length,
            expects_continue: fields.iter().any(|(field, value)| {
                field.eq_ignore_ascii_case("Expect") && value.eq_ignore_ascii_case("100-continue")
            }),
            session: text(SESSION_HEADER)?,
            counter: text(COUNTER_HEADER)?,
            digest: text(DIGEST_HEADER)?,
            mac: text(MAC_HEADER)?,
        })
    }
}

/// Splits the line of a header into its name and its value.
fn parse_field(line: &str) -> Option<(&str, &str)> {
    let (name, value) = line.split_once(':')?;
    let in_name = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
    let in_value = |b: u8| b == b'\t' || !b.is_ascii_control();
    (!name.is_empty() && name.bytes().all(in_name) && value.bytes().all(in_value))
        .then(|| (name, value.trim_matches([' ', '\t'])))
}

/// Only digits; `parse` alone would also accept a sign.
fn parse_length(digits: &str) -> Option<u64> {
    digits
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| digits.parse().ok())?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hello_gets_the_head_deadline() {
        let accepted = Instant::now();
        let (head, total) = (Duration::from_secs(15), REQUEST_TIMEOUT);
        assert_eq!(body_deadline(true, accepted, head, total), accepted + head);
        assert_eq!(
            body_deadline(false, accepted, head, total),
            accepted + total
        );
    }
}
