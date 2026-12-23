//! The connection through which a device calls and is called: a WebSocket
//! over plain TCP in two halves, one that only reads and one that only
//! writes, so that each can block on a thread of its own.
//!
//! Both are a WebSocket of their own over the same TCP stream. That works
//! because nothing the reading one meets needs an answer: the server sends no
//! WebSocket pings, and after its close frame the connection is of no use any
//! more. What tungstenite would write as an answer all the same is dropped
//! ([`Half::silent`]), so it never gets between the bytes of the other half.

use std::io::{self, ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use tungstenite::client::IntoClientRequest;
use tungstenite::http::HeaderValue;
use tungstenite::protocol::{Role, WebSocketConfig};
use tungstenite::{Error, HandshakeError, Message, WebSocket};

use crate::call::{MAX_MESSAGE, ToDevice, ToServer};
use crate::error::SyncError;
use crate::text::normalize_address;

/// A connection that brings nothing for this long is dead: the server
/// answers every ping of the device. During a call the app does not wait that
/// long and cuts the connection itself.
const READ_LIMIT: Duration = Duration::from_secs(25);
/// A whole message must be taken over by the system within this time.
const WRITE_LIMIT: Duration = Duration::from_secs(5);
const READ_BUFFER: usize = 4 << 10;
/// What the server writes around a signal of the other device comes on top
/// of [`MAX_MESSAGE`].
const MAX_INCOMING: usize = MAX_MESSAGE + (4 << 10);

/// One half of the connection.
struct Half {
    stream: Arc<TcpStream>,
    /// When connecting, or writing the message, must be done.
    until: Option<Instant>,
    /// Drops what is written.
    silent: bool,
}

impl Half {
    /// What the next step may take; `None` leaves the limit as it is.
    fn left(&self) -> io::Result<Option<Duration>> {
        let left = |until| time_left(until).ok_or(ErrorKind::TimedOut.into());
        self.until.map(left).transpose()
    }
}

impl Read for Half {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        loop {
            if let Some(left) = self.left()? {
                self.stream.set_read_timeout(Some(left))?;
            }
            match (&*self.stream).read(buffer) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                read => return read,
            }
        }
    }
}

impl Write for Half {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.silent {
            return Ok(bytes.len());
        }
        loop {
            // Only this one: the other half has the same socket. A write that
            // times out in the middle counts as done in part and goes on.
            if let Some(left) = self.left()? {
                self.stream.set_write_timeout(Some(left))?;
            }
            match (&*self.stream).write(bytes) {
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                written => return written,
            }
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// The half that reads.
pub struct CallReader {
    socket: WebSocket<Half>,
}

impl CallReader {
    /// Waits for the next message. Any error means that the connection is
    /// over: `Unreachable` when it was closed, by [`CallWriter::close`] too,
    /// or brought nothing for 25 s. Messages of a kind this version does not
    /// know are passed over.
    pub fn read(&mut self) -> Result<ToDevice, SyncError> {
        loop {
            match self.socket.read() {
                Ok(Message::Text(text)) => match serde_json::from_str(&text) {
                    Ok(message) => return Ok(message),
                    Err(e) if e.is_data() => {}
                    Err(_) => return Err(SyncError::NotAServer),
                },
                Ok(Message::Ping(_) | Message::Pong(_)) => {}
                Ok(Message::Binary(_) | Message::Frame(_)) | Err(Error::Capacity(_)) => {
                    return Err(SyncError::NotAServer);
                }
                Ok(Message::Close(_)) | Err(_) => return Err(SyncError::Unreachable),
            }
        }
    }
}

/// The half that writes. Dropping it closes the connection.
pub struct CallWriter {
    socket: WebSocket<Half>,
}

impl CallWriter {
    /// Hands a message to the system; that does not mean that it arrives.
    /// `TooLarge` for one the server would close the connection for: it was
    /// not sent, and the connection goes on. After any other error it is of
    /// no use any more.
    pub fn send(&mut self, message: &ToServer) -> Result<(), SyncError> {
        // Plain structs cannot fail to serialise.
        let text = serde_json::to_string(message).map_err(|_| SyncError::TooLarge)?;
        if text.len() > MAX_MESSAGE {
            return Err(SyncError::TooLarge);
        }
        self.socket.get_mut().until = Some(Instant::now() + WRITE_LIMIT);
        let sent = self.socket.send(Message::text(text));
        sent.map_err(|_| SyncError::Unreachable)
    }

    /// Closes the connection for both halves, which wakes a waiting reader.
    /// What was sent before still goes out.
    pub fn close(&self) {
        self.cutter().cut();
    }

    /// To close the connection from another thread, also while this one
    /// writes.
    pub fn cutter(&self) -> CallCutter {
        CallCutter(Arc::clone(&self.socket.get_ref().stream))
    }
}

/// Closes a connection from outside; does nothing by itself when dropped.
pub struct CallCutter(Arc<TcpStream>);

impl CallCutter {
    /// As [`CallWriter::close`]; a write that waits fails at once. Does not
    /// block.
    pub fn cut(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

impl Drop for CallWriter {
    fn drop(&mut self) {
        self.close();
    }
}

/// Connects to the server at `address` with the access `token`, within
/// `limit`. `Unsupported` for an `https` address, `NotFound` for a server
/// without calls, `SignedOut` if it does not know the device any more.
pub fn connect(
    address: &str,
    token: &str,
    limit: Duration,
) -> Result<(CallReader, CallWriter), SyncError> {
    let until = Instant::now() + limit;
    let address = normalize_address(address).ok_or(SyncError::BadAddress)?;
    let host = address
        .strip_prefix("http://")
        .ok_or(SyncError::Unsupported)?
        .trim_end_matches('/');
    let mut request = format!("ws://{host}/api/v1/calls/socket")
        .into_client_request()
        .map_err(|_| SyncError::BadAddress)?;
    let mut bearer = HeaderValue::from_str(&format!("Bearer {token}"))
        // The server has never handed out such a one.
        .map_err(|_| SyncError::SignedOut)?;
    bearer.set_sensitive(true);
    request.headers_mut().insert("Authorization", bearer);

    let stream = open(host, until)?;
    let config = WebSocketConfig::default()
        .read_buffer_size(READ_BUFFER)
        .max_message_size(Some(MAX_INCOMING))
        .max_frame_size(Some(MAX_INCOMING));
    let half = Half {
        stream: Arc::new(stream),
        until: Some(until),
        silent: false,
    };
    // The socket of the handshake reads: it may hold the first messages.
    let (mut reading, _) = tungstenite::client::client_with_config(request, half, Some(config))
        .map_err(|e| match e {
            HandshakeError::Failure(error) => refusal(&error),
            HandshakeError::Interrupted(_) => SyncError::Unreachable,
        })?;
    let half = reading.get_mut();
    half.until = None;
    half.silent = true;
    let stream = Arc::clone(&half.stream);
    stream
        .set_read_timeout(Some(READ_LIMIT))
        .map_err(|_| SyncError::Unreachable)?;
    let writing = Half {
        stream,
        until: None,
        silent: false,
    };
    let writer = CallWriter {
        socket: WebSocket::from_raw_socket(writing, Role::Client, Some(config)),
    };
    Ok((CallReader { socket: reading }, writer))
}

/// Why the server did not take the connection.
fn refusal(error: &Error) -> SyncError {
    match error {
        Error::Io(_) => SyncError::Unreachable,
        // The body may not be complete, so only the status counts.
        Error::Http(response) => match response.status().as_u16() {
            401 => SyncError::SignedOut,
            403 => SyncError::Disabled,
            404 => SyncError::NotFound,
            status => SyncError::Server(status),
        },
        _ => SyncError::NotAServer,
    }
}

fn time_left(until: Instant) -> Option<Duration> {
    let left = until.saturating_duration_since(Instant::now());
    (!left.is_zero()).then_some(left)
}

/// The first of the addresses of `host` that answers.
fn open(host: &str, until: Instant) -> Result<TcpStream, SyncError> {
    let addresses = resolve(host, until)?;
    let count = addresses.len();
    for (index, address) in addresses.into_iter().enumerate() {
        let left = time_left(until).ok_or(SyncError::Unreachable)?;
        // One that does not answer leaves time for those after it.
        let share = left / u32::try_from(count - index).unwrap_or(1);
        if share.is_zero() {
            break;
        }
        if let Ok(stream) = TcpStream::connect_timeout(&address, share) {
            // Every message is small and somebody waits for it.
            stream
                .set_nodelay(true)
                .map_err(|_| SyncError::Unreachable)?;
            return Ok(stream);
        }
    }
    Err(SyncError::Unreachable)
}

/// The addresses of `host` (`name`, `name:port`, `[v6]:port`). The system
/// may take long to look a name up, so that happens on a thread of its own,
/// which ends by itself when nobody waits for it any more.
fn resolve(host: &str, until: Instant) -> Result<Vec<SocketAddr>, SyncError> {
    let after_v6 = host.rsplit(']').next().unwrap_or(host);
    let target = match after_v6.contains(':') {
        true => host.to_owned(),
        false => format!("{host}:80"),
    };
    if let Ok(address) = target.parse() {
        return Ok(vec![address]);
    }
    let (found, waits) = mpsc::channel();
    thread::Builder::new()
        .name("call name".to_owned())
        .spawn(move || {
            let addresses = target.to_socket_addrs().map(Iterator::collect);
            let _ = found.send(addresses);
        })
        .map_err(|_| SyncError::Unreachable)?;
    let left = time_left(until).ok_or(SyncError::Unreachable)?;
    match waits.recv_timeout(left) {
        Ok(Ok(addresses)) => Ok(addresses),
        Ok(Err(_)) | Err(_) => Err(SyncError::Unreachable),
    }
}
