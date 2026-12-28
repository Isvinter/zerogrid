//! A small HTTP server for tests and self-tests, with fixed answers. It only
//! listens on this computer.

use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

pub struct Request {
    pub path: String,
    pub body: Value,
}

pub struct Reply {
    pub status: u16,
    pub location: Option<String>,
    pub body: String,
}

impl From<Value> for Reply {
    fn from(body: Value) -> Reply {
        Reply {
            status: 200,
            location: None,
            body: body.to_string(),
        }
    }
}

pub fn status(status: u16) -> Reply {
    Reply {
        status,
        ..Reply::from(json!({"error": "secret words"}))
    }
}

pub struct Server {
    at: SocketAddr,
    seen: Arc<Mutex<Vec<Request>>>,
    over: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Server {
    #[cfg(test)]
    pub fn start(answer: impl Fn(&Request) -> Reply + Send + 'static) -> Server {
        Server::try_start(answer).unwrap()
    }

    /// An error if it cannot listen.
    pub fn try_start(answer: impl Fn(&Request) -> Reply + Send + 'static) -> io::Result<Server> {
        let listener = TcpListener::bind("127.0.0.1:0")?;
        let at = listener.local_addr()?;
        let seen = Arc::new(Mutex::new(Vec::new()));
        let over = Arc::new(AtomicBool::new(false));
        let (kept, end) = (seen.clone(), over.clone());
        let thread = std::thread::spawn(move || {
            for stream in listener.incoming() {
                if end.load(Ordering::SeqCst) {
                    break;
                }
                // One that asks for nothing proper gets no answer.
                let Ok((stream, request)) = stream.and_then(|s| read(&s).map(|r| (s, r))) else {
                    continue;
                };
                let reply = answer(&request);
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.push(request);
                drop(kept);
                send(stream, &reply);
            }
        });
        Ok(Server {
            at,
            seen,
            over,
            thread: Some(thread),
        })
    }

    /// An Ollama whose only model is shown as `show`; `answer` answers the rest.
    #[cfg(test)]
    pub fn ollama(show: Value, answer: impl Fn(&Request) -> Reply + Send + 'static) -> Server {
        Server::start(move |request| match request.path.as_str() {
            "/api/show" => show.clone().into(),
            _ => answer(request),
        })
    }

    pub fn address(&self) -> String {
        format!("http://{}", self.at)
    }

    pub fn requests(&self) -> usize {
        self.seen().len()
    }

    /// The bodies sent to `path`, in order.
    pub fn sent(&self, path: &str) -> Vec<Value> {
        let seen = self.seen();
        let of_path = seen.iter().filter(|r| r.path == path);
        of_path.map(|r| r.body.clone()).collect()
    }

    fn seen(&self) -> MutexGuard<'_, Vec<Request>> {
        self.seen.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// An address nobody listens at. The port stays taken by a connection of its
/// own, so that no other test gets it.
#[cfg(test)]
pub(crate) struct Nobody {
    stream: TcpStream,
    _other_end: TcpListener,
}

#[cfg(test)]
impl Nobody {
    pub fn new() -> Nobody {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        Nobody {
            stream: TcpStream::connect(listener.local_addr().unwrap()).unwrap(),
            _other_end: listener,
        }
    }

    pub fn address(&self) -> String {
        format!("http://{}", self.stream.local_addr().unwrap())
    }
}

/// Afterwards nobody listens at the address.
impl Drop for Server {
    fn drop(&mut self) {
        self.over.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.at);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn read(stream: &TcpStream) -> io::Result<Request> {
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let path = line.split(' ').nth(1).unwrap_or_default().to_string();
    let mut length = 0;
    loop {
        line.clear();
        reader.read_line(&mut line)?;
        let header = line.trim().to_ascii_lowercase();
        if header.is_empty() {
            break;
        }
        if let Some(value) = header.strip_prefix("content-length:") {
            length = value.trim().parse().map_err(io::Error::other)?;
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body)?;
    Ok(Request {
        path,
        body: serde_json::from_slice(&body).unwrap_or_default(),
    })
}

/// The client may have hung up, so errors do not matter.
fn send(mut stream: TcpStream, reply: &Reply) {
    let location = match &reply.location {
        Some(to) => format!("Location: {to}\r\n"),
        None => String::new(),
    };
    let head = format!(
        "HTTP/1.1 {} X\r\n{location}Content-Length: {}\r\nConnection: close\r\n\r\n",
        reply.status,
        reply.body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(reply.body.as_bytes());
}

/// The JPEG sent along with a question, if there is one.
pub fn picture_in(body: &Value) -> Option<Vec<u8>> {
    let parts = body["messages"][0]["content"].as_array()?;
    let mut urls = parts.iter().filter_map(|p| p["image_url"]["url"].as_str());
    let encoded = urls.next()?.strip_prefix("data:image/jpeg;base64,")?;
    STANDARD.decode(encoded).ok()
}

/// What `/api/show` says of an ordinary model that sees.
pub fn sees() -> Value {
    json!({
        "capabilities": ["completion", "vision", "tools", "thinking"],
        "thinking": {"values": [false, true], "default": true},
    })
}

#[cfg(test)]
pub fn always_thinks() -> Value {
    json!({
        "capabilities": ["completion", "vision", "thinking"],
        "thinking": {"values": ["low", "medium", "high", "xhigh"], "default": "xhigh"},
    })
}

/// A finished answer of `/v1/chat/completions`.
pub fn says(content: &str) -> Value {
    json!({"choices": [{"message": {"content": content}, "finish_reason": "stop"}]})
}
