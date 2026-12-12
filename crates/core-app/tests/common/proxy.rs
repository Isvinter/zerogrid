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
