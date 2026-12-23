//! A wire between an app and the test server that can be cut at a push, or
//! is slow with files.

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// What becomes of a push, the request that sends entries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wire {
    Whole,
    /// The server never sees the request.
    RequestLost,
    /// The server does what was asked, but its answer gets lost.
    AnswerLost,
}

type OnPush = Arc<Mutex<dyn FnMut(usize) -> Wire + Send>>;

/// Passes everything on to the server at `target` (`http://…`) and returns
/// its own address. `on_push` is asked before each push is passed on, with
/// how many there were before. Runs until the test program ends.
pub fn wire(target: &str, on_push: impl FnMut(usize) -> Wire + Send + 'static) -> String {
    wire_with(target, on_push, Duration::ZERO)
}

/// Like [`wire`], never cut; the content of each file takes `each`.
#[allow(dead_code)]
pub fn slow_files(target: &str, each: Duration) -> String {
    wire_with(target, |_| Wire::Whole, each)
}

fn wire_with(
    target: &str,
    on_push: impl FnMut(usize) -> Wire + Send + 'static,
    each: Duration,
) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let target = target
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_owned();
    let on_push: OnPush = Arc::new(Mutex::new(on_push));
    let pushes = Arc::new(Mutex::new(0));
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            let Ok(server) = TcpStream::connect(&target) else {
                continue;
            };
            let cut = Arc::new(Mutex::new(false));
            let (from, to) = (server.try_clone().unwrap(), client.try_clone().unwrap());
            let cut_answers = Arc::clone(&cut);
            std::thread::spawn(move || answers(from, to, &cut_answers));
            let (on_push, pushes) = (Arc::clone(&on_push), Arc::clone(&pushes));
            std::thread::spawn(move || requests(client, server, &on_push, &pushes, &cut, each));
        }
    });
    address
}

fn close(a: &TcpStream, b: &TcpStream) {
    let _ = a.shutdown(Shutdown::Both);
    let _ = b.shutdown(Shutdown::Both);
}

fn requests(
    mut client: TcpStream,
    mut server: TcpStream,
    on_push: &OnPush,
    pushes: &Mutex<usize>,
    cut: &Mutex<bool>,
    each: Duration,
) {
    let mut buffer = vec![0; 1 << 16];
    while let Ok(n @ 1..) = client.read(&mut buffer) {
        let content = [&b"PUT /api/v1/files/"[..], b"GET /api/v1/files/"];
        if content.iter().any(|start| buffer[..n].starts_with(start)) {
            std::thread::sleep(each);
        }
        if buffer[..n].starts_with(b"POST /api/v1/sync/items") {
            let before = {
                let mut pushes = pushes.lock().unwrap();
                *pushes += 1;
                *pushes - 1
            };
            let what = (on_push.lock().unwrap())(before);
            match what {
                Wire::Whole => {}
                Wire::RequestLost => break,
                Wire::AnswerLost => *cut.lock().unwrap() = true,
            }
        }
        if server.write_all(&buffer[..n]).is_err() {
            break;
        }
    }
    close(&client, &server);
}

fn answers(mut server: TcpStream, mut client: TcpStream, cut: &Mutex<bool>) {
    let mut buffer = vec![0; 1 << 16];
    while let Ok(n @ 1..) = server.read(&mut buffer) {
        if *cut.lock().unwrap() || client.write_all(&buffer[..n]).is_err() {
            break;
        }
    }
    close(&client, &server);
}

/// A wire that can be cut and mended, or hold back what either side says.
/// Runs until the test program ends.
pub struct Cable {
    /// `http://…`, to be used in place of the server's.
    pub address: String,
    state: Arc<Mutex<CableState>>,
}

#[derive(Default)]
struct CableState {
    cut: bool,
    holds: bool,
    /// Takes nothing more from the app.
    stalls: bool,
    /// Bytes of the server held back so far.
    held: usize,
    open: Vec<TcpStream>,
}

impl Cable {
    pub fn to(target: &str) -> Cable {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let target = target
            .trim_start_matches("http://")
            .trim_end_matches('/')
            .to_owned();
        let state = Arc::new(Mutex::new(CableState::default()));
        let cable = Arc::clone(&state);
        std::thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let mut now = cable.lock().unwrap();
                if now.cut {
                    continue;
                }
                let Ok(server) = TcpStream::connect(&target) else {
                    continue;
                };
                for stream in [&client, &server] {
                    stream.set_nodelay(true).unwrap();
                    now.open.push(stream.try_clone().unwrap());
                }
                drop(now);
                let (from, to) = (server.try_clone().unwrap(), client.try_clone().unwrap());
                let (cable, stalling) = (Arc::clone(&cable), Arc::clone(&cable));
                std::thread::spawn(move || pass(from, to, &cable, true));
                std::thread::spawn(move || pass(client, server, &stalling, false));
            }
        });
        Cable { address, state }
    }

    /// Ends all connections and lets none begin; what is held back is lost.
    pub fn cut(&self) {
        let mut state = self.state.lock().unwrap();
        state.cut = true;
        state.holds = false;
        for stream in state.open.drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    pub fn mend(&self) {
        self.state.lock().unwrap().cut = false;
    }

    /// Holds back what the server says from now on, or lets go of it.
    pub fn hold(&self, on: bool) {
        let mut state = self.state.lock().unwrap();
        state.holds = on;
        state.held = 0;
    }

    /// Takes nothing more from the app, whose writes block once the buffers
    /// of the system are full.
    pub fn stall(&self) {
        self.state.lock().unwrap().stalls = true;
    }

    /// How many bytes were held back since `hold(true)`.
    pub fn held(&self) -> usize {
        self.state.lock().unwrap().held
    }
}

fn pass(mut from: TcpStream, mut to: TcpStream, cable: &Mutex<CableState>, answers: bool) {
    let mut buffer = vec![0; 1 << 16];
    while let Ok(n @ 1..) = from.read(&mut buffer) {
        let mut counted = false;
        loop {
            let mut state = cable.lock().unwrap();
            let waits = if answers { state.holds } else { state.stalls };
            if !waits || state.cut {
                break;
            }
            if answers && !counted {
                state.held += n;
                counted = true;
            }
            drop(state);
            std::thread::sleep(Duration::from_millis(5));
        }
        if to.write_all(&buffer[..n]).is_err() {
            break;
        }
    }
    close(&from, &to);
}
