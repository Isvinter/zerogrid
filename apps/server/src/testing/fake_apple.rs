//! A stand-in for Apple's push service: HTTP/2 without TLS on 127.0.0.1,
//! which keeps every request and answers as told.

use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::sync::{Arc, Mutex, PoisonError};
use std::task::{Context, Poll};
use std::thread::JoinHandle;

use http_body_util::{BodyExt, Either, Full};
use hyper::body::{Bytes, Frame, Incoming};
use hyper::server::conn::http2;
use hyper::{Request, Response};
use hyper_util::rt::{TokioExecutor, TokioIo};
use tokio::sync::oneshot;

/// One request as it reached the stand-in.
#[derive(Clone, Debug)]
pub struct ApnsRequest {
    pub path: String,
    /// Lower-case names, in the order received.
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl ApnsRequest {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    /// The device token at the end of `/3/device/<token>`.
    pub fn token(&self) -> &str {
        self.path.strip_prefix("/3/device/").unwrap_or("")
    }
}

/// How the stand-in answers.
#[derive(Clone, Debug)]
pub enum FakeAnswer {
    /// A status without a body, as Apple sends 200.
    Status(u16),
    /// A status with `{"reason": …}`, as Apple sends errors.
    Reason(u16, String),
    /// No answer at all; the stream stays open.
    Hang,
    /// A status whose body breaks off after its first bytes.
    BrokenBody(u16),
    /// The other answer, after a pause.
    Slow(std::time::Duration, Box<FakeAnswer>),
}

struct State {
    requests: Vec<ApnsRequest>,
    answer: FakeAnswer,
    by_token: HashMap<String, FakeAnswer>,
}

/// Stops the stand-in when dropped.
pub struct FakeApple {
    /// `http://127.0.0.1:<port>`, for `ApnsHosts`.
    pub url: String,
    state: Arc<Mutex<State>>,
    stop: Option<oneshot::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl FakeApple {
    /// Answers 200 to everything until told otherwise.
    pub fn start() -> io::Result<FakeApple> {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        listener.set_nonblocking(true)?;
        let url = format!("http://{}", listener.local_addr()?);
        let state = Arc::new(Mutex::new(State {
            requests: Vec::new(),
            answer: FakeAnswer::Status(200),
            by_token: HashMap::new(),
        }));
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()?;
        let (stop, stopped) = oneshot::channel::<()>();
        let shared = state.clone();
        let thread = std::thread::Builder::new()
            .name("fake-apple".into())
            .spawn(move || {
                // Dropping the runtime afterwards also ends hanging answers.
                runtime.block_on(accept(listener, shared, stopped));
            })?;
        Ok(FakeApple {
            url,
            state,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    /// The answer to every device without one of its own.
    pub fn answer(&self, answer: FakeAnswer) {
        self.lock().answer = answer;
    }

    /// The answer to one device token.
    pub fn answer_for(&self, token: &str, answer: FakeAnswer) {
        self.lock().by_token.insert(token.to_string(), answer);
    }

    /// The requests received so far, also those never answered.
    pub fn requests(&self) -> Vec<ApnsRequest> {
        self.lock().requests.clone()
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for FakeApple {
    fn drop(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

async fn accept(
    listener: std::net::TcpListener,
    state: Arc<Mutex<State>>,
    mut stopped: oneshot::Receiver<()>,
) {
    let Ok(listener) = tokio::net::TcpListener::from_std(listener) else {
        return;
    };
    loop {
        let stream = tokio::select! {
            _ = &mut stopped => return,
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => stream,
                Err(_) => continue,
            },
        };
        let state = state.clone();
        let service = hyper::service::service_fn(move |request| answer(request, state.clone()));
        tokio::spawn(async move {
            let _ = http2::Builder::new(TokioExecutor::new())
                .serve_connection(TokioIo::new(stream), service)
                .await;
        });
    }
}

/// A body that sends a piece of JSON and fails a moment later, which resets
/// the stream after the status has arrived.
struct Broken {
    sent: bool,
    pause: Pin<Box<tokio::time::Sleep>>,
}

impl hyper::body::Body for Broken {
    type Data = Bytes;
    type Error = io::Error;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Bytes>, io::Error>>> {
        if self.sent {
            return match self.pause.as_mut().poll(cx) {
                Poll::Ready(()) => Poll::Ready(Some(Err(io::Error::other("broken off")))),
                Poll::Pending => Poll::Pending,
            };
        }
        self.sent = true;
        Poll::Ready(Some(Ok(Frame::data(Bytes::from_static(b"{\"rea")))))
    }
}

type Body = Either<Full<Bytes>, Broken>;

async fn answer(
    request: Request<Incoming>,
    state: Arc<Mutex<State>>,
) -> Result<Response<Body>, Infallible> {
    let (head, body) = request.into_parts();
    let body = body
        .collect()
        .await
        .map(|b| b.to_bytes().to_vec())
        .unwrap_or_default();
    let request = ApnsRequest {
        path: head.uri.path().to_string(),
        headers: head
            .headers
            .iter()
            .map(|(n, v)| {
                let value = String::from_utf8_lossy(v.as_bytes()).into_owned();
                (n.as_str().to_string(), value)
            })
            .collect(),
        body,
    };
    let answer = {
        let mut state = state.lock().unwrap_or_else(PoisonError::into_inner);
        let answer = state
            .by_token
            .get(request.token())
            .unwrap_or(&state.answer)
            .clone();
        state.requests.push(request);
        answer
    };
    let mut answer = answer;
    while let FakeAnswer::Slow(pause, then) = answer {
        tokio::time::sleep(pause).await;
        answer = *then;
    }
    let full = |body: Vec<u8>| Either::Left(Full::new(Bytes::from(body)));
    let (status, body) = match answer {
        FakeAnswer::Status(status) => (status, full(Vec::new())),
        FakeAnswer::Reason(status, reason) => (
            status,
            full(
                serde_json::json!({ "reason": reason })
                    .to_string()
                    .into_bytes(),
            ),
        ),
        FakeAnswer::Hang | FakeAnswer::Slow(..) => std::future::pending().await,
        FakeAnswer::BrokenBody(status) => (
            status,
            Either::Right(Broken {
                sent: false,
                pause: Box::pin(tokio::time::sleep(std::time::Duration::from_millis(200))),
            }),
        ),
    };
    let mut response = Response::new(body);
    *response.status_mut() =
        hyper::StatusCode::from_u16(status).unwrap_or(hyper::StatusCode::INTERNAL_SERVER_ERROR);
    Ok(response)
}
