//! A download whose connection goes silent must fail instead of hanging.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant};

use core_maps::{DefaultFetcher, Fetcher};

/// Serves one request: the head for `total` bytes, then `pieces` of ten bytes
/// each, `pause` apart, and after that silence with the connection held open.
fn server(total: usize, pieces: usize, pause: Duration) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut head = [0u8; 2048];
        let _ = stream.read(&mut head);
        let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Length: {total}\r\nConnection: close\r\n\r\n"
        );
        for _ in 0..pieces {
            thread::sleep(pause);
            if stream.write_all(&[7u8; 10]).is_err() || stream.flush().is_err() {
                return;
            }
        }
        if pieces * 10 < total {
            // Hold the connection open without sending anything more.
            thread::sleep(Duration::from_secs(20));
        }
    });
    format!("http://{address}/file")
}

#[test]
fn a_silent_connection_fails_after_the_idle_time() {
    let location = server(1000, 1, Duration::ZERO);
    let fetcher = DefaultFetcher::new().with_idle_timeout(Duration::from_millis(300));
    let mut fetched = fetcher.open(&location, 0).unwrap();

    let started = Instant::now();
    let mut all = Vec::new();
    let error = fetched.body.read_to_end(&mut all).unwrap_err();

    assert_eq!(all.len(), 10, "the bytes that did arrive are delivered");
    assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "took {:?}",
        started.elapsed()
    );
}

#[test]
fn a_slow_but_steady_download_is_not_cut_off() {
    // 8 pieces, 100 ms apart: longer in total than the idle time of 300 ms.
    let location = server(80, 8, Duration::from_millis(100));
    let fetcher = DefaultFetcher::new().with_idle_timeout(Duration::from_millis(300));
    let mut fetched = fetcher.open(&location, 0).unwrap();

    let mut all = Vec::new();
    fetched.body.read_to_end(&mut all).unwrap();

    assert_eq!(all, vec![7u8; 80]);
}
