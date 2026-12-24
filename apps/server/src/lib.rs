//! The ZeroGrid map package server.

pub mod access;
pub mod accounts;
mod call_file;
mod call_hub;
mod calls;
pub mod chats;
pub mod config;
pub mod db;
mod deliveries;
pub mod files;
mod http;
mod http_accounts;
mod http_calls;
mod http_live;
mod http_sync;
mod http_wake;
pub mod items;
pub mod library;
mod limiter;
mod live;
pub mod ops;
mod turn;
mod waiters;
mod wake;

pub use config::{Config, ConfigError, KeyError, new_key};
pub use http::serve;

/// A server on its own thread, for tests of this and other crates.
#[doc(hidden)]
pub mod testing {
    use std::io;
    use std::net::SocketAddr;
    use std::sync::{Arc, Mutex, PoisonError};
    use std::thread::JoinHandle;
    use std::time::Duration;

    use tokio::sync::oneshot;

    use crate::accounts::Accounts;
    use crate::call_hub::{CallHub, Limits};
    use crate::config::Config;
    use crate::files::Files;
    use crate::http::{self, App, Log, Stores};
    use crate::items::Items;
    use crate::library::Library;
    use crate::waiters::Waiters;
    use crate::wake::{self, Wakes};

    pub use crate::http::Timeouts;
    pub use fake_apple::{ApnsRequest, FakeAnswer, FakeApple};

    mod fake_apple;

    /// Stops the server when dropped.
    pub struct RunningServer {
        /// `http://127.0.0.1:<port>/`
        pub url: String,
        library: Arc<Library>,
        stores: Option<Stores>,
        wakes: Option<Arc<Wakes>>,
        waiters: Waiters,
        calls: Option<Arc<CallHub>>,
        log: Arc<Mutex<Vec<String>>>,
        stop: Option<oneshot::Sender<()>>,
        thread: Option<JoinHandle<io::Result<()>>>,
    }

    /// Opens the library of `config` and serves it on a free port of the
    /// address in `config.listen`, with its own Tokio runtime. Request lines
    /// and problems of waking and calls are kept in memory instead of printed.
    /// With `config.apple`, wake-ups go to its `hosts`, such as a `FakeApple`.
    pub fn spawn(config: Config) -> io::Result<RunningServer> {
        spawn_with(config, Timeouts::default())
    }

    /// `spawn` with other timeouts, for tests of them.
    pub fn spawn_with(config: Config, timeouts: Timeouts) -> io::Result<RunningServer> {
        spawn_on(config, timeouts, 0)
    }

    /// `spawn` on `port` of the address in `config.listen`, such as the port
    /// of a server stopped before, for tests of a server that comes back.
    pub fn spawn_at_port(config: Config, port: u16) -> io::Result<RunningServer> {
        spawn_on(config, Timeouts::default(), port)
    }

    fn spawn_on(config: Config, timeouts: Timeouts, port: u16) -> io::Result<RunningServer> {
        let library = Arc::new(http::open_library(&config)?);
        let stores = http::open_data(&config)?;
        let apns = wake::open(&config)?;
        let turn = http::open_turn(&config)?;
        let listener = std::net::TcpListener::bind(SocketAddr::new(config.listen.ip(), port))?;
        listener.set_nonblocking(true)?;
        let url = format!("http://{}/", listener.local_addr()?);
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let (stop, stopped) = oneshot::channel::<()>();
        let log = Arc::new(Mutex::new(Vec::new()));
        let app = App::new(
            library.clone(),
            stores.clone(),
            apns,
            turn,
            http::key_hash(&config.upload_key),
            Log::Memory(log.clone()),
        );
        let wakes = app.wakes.clone();
        let waiters = app.waiters.clone();
        let calls = app.calls.clone();
        let thread = std::thread::Builder::new()
            .name("zerogrid-server".into())
            .spawn(move || {
                runtime.block_on(async move {
                    let listener = tokio::net::TcpListener::from_std(listener)?;
                    let shutdown = async move {
                        let _ = stopped.await;
                    };
                    http::run(app, timeouts, listener, shutdown).await
                })
            })?;
        Ok(RunningServer {
            url,
            library,
            stores,
            wakes,
            waiters,
            calls,
            log,
            stop: Some(stop),
            thread: Some(thread),
        })
    }

    impl RunningServer {
        pub fn library(&self) -> Arc<Library> {
            self.library.clone()
        }

        /// The account database, if `config.data` was set.
        pub fn accounts(&self) -> Option<Arc<Accounts>> {
            self.stores.as_ref().map(|s| s.accounts.clone())
        }

        /// The synchronised items, if `config.data` was set.
        pub fn items(&self) -> Option<Arc<Items>> {
            self.stores.as_ref().map(|s| s.items.clone())
        }

        /// The files of users, if `config.data` was set.
        pub fn files(&self) -> Option<Arc<Files>> {
            self.stores.as_ref().map(|s| s.files.clone())
        }

        /// The request lines and problems of waking and calls logged so far.
        pub fn log_lines(&self) -> Vec<String> {
            self.log
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone()
        }

        /// For how many accounts a request is held open now, until something
        /// new arrives for them.
        pub fn accounts_waiting(&self) -> usize {
            self.waiters.accounts()
        }

        /// How many WebSockets for calls are open now.
        pub fn call_sockets(&self) -> usize {
            self.calls.as_ref().map_or(0, |calls| calls.sockets())
        }

        /// Stops the server and waits until it is gone.
        pub fn stop(self) {}
    }

    /// The pauses before the second, third and fourth try of a wake-up,
    /// instead of 5 s, 30 s and 4 min.
    pub fn set_wake_retries(server: &RunningServer, pauses: [Duration; 3]) {
        if let Some(wakes) = &server.wakes {
            wakes.set_retries(pauses);
        }
    }

    /// How often devices and accounts in calls are checked, instead of 10 s,
    /// and how long a socket may be silent, instead of 30 s.
    pub fn set_call_limits(server: &RunningServer, check_every: Duration, silence: Duration) {
        if let Some(calls) = &server.calls {
            calls.set_limits(Limits {
                check_every,
                silence,
            });
        }
    }

    impl Drop for RunningServer {
        fn drop(&mut self) {
            if let Some(stop) = self.stop.take() {
                let _ = stop.send(());
            }
            if let Some(thread) = self.thread.take() {
                let _ = thread.join();
            }
        }
    }
}
