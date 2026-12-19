//! Sharing the installed regions and the saved routes in the home network:
//! the read-only server of `core-share`, switched on and off from the page.

use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use core_app::{App, SharedRoute, SharedRouteInfo};
use core_maps::Catalog;
use core_share::{
    LocalAddress, ShareContent, ShareOptions, ShareServer, firewall_hint, local_addresses, qr_svg,
    share_url,
};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager};
use uuid::Uuid;

use crate::error::{CommandError, CommandResult};
use crate::transfer::Transfer;

/// Set to run the share self-test on start and exit (see docs/ENTWICKELN.md).
const SELFTEST_SHARE_ENV: &str = "OUTDOOR_SELFTEST_SHARE";
/// `OUTDOOR_SELFTEST_CONNECTIONS=1`: go through "Einstellungen → Verbindungen".
const SELFTEST_CONNECTIONS_ENV: &str = "OUTDOOR_SELFTEST_CONNECTIONS";

/// Hands out what the core of the app has; the core lives in the Tauri state.
struct Content(AppHandle);

impl ShareContent for Content {
    fn catalog(&self) -> Catalog {
        ShareContent::catalog(&*self.0.state::<App>())
    }

    fn region_file(&self, id: &str, name: &str) -> Option<(PathBuf, u64)> {
        ShareContent::region_file(&*self.0.state::<App>(), id, name)
    }

    fn routes(&self) -> Result<Vec<SharedRouteInfo>, String> {
        ShareContent::routes(&*self.0.state::<App>())
    }

    fn route(&self, id: Uuid) -> Option<SharedRoute> {
        ShareContent::route(&*self.0.state::<App>(), id)
    }
}

/// The running server and the address shown for it.
struct Running {
    server: ShareServer,
    selected: Option<Ipv4Addr>,
}

/// Everything the share lock guards.
#[derive(Default)]
struct State {
    running: Option<Running>,
    /// Whether the user, or the end of Base, started or stopped the share. The
    /// start with Base then gives way, so that an explicit "off" stays.
    touched: bool,
    /// Whether the start with Base was begun; it is, at most once.
    autostarted: bool,
    /// Why the start with Base failed, until the user starts or stops.
    autostart_error: Option<CommandError>,
}

impl State {
    /// A start or stop by the user: the start with Base must not undo it.
    fn explicit(&mut self) {
        self.touched = true;
        self.autostart_error = None;
    }

    /// Whether the start with Base may start the share now. Yes once, and
    /// only if nobody has started or stopped it meanwhile.
    fn begin_autostart(&mut self) -> bool {
        if self.autostarted || self.touched {
            return false;
        }
        self.autostarted = true;
        self.running.is_none()
    }
}

#[derive(Default)]
pub struct Share {
    state: Mutex<State>,
}

impl Share {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// The address URL, QR code and pairing are for: the selected one while the
/// interface still exists, otherwise the first.
fn shown(addresses: &[LocalAddress], selected: Option<Ipv4Addr>) -> Option<&LocalAddress> {
    addresses
        .iter()
        .find(|a| Some(a.ip) == selected)
        .or_else(|| addresses.first())
}

#[derive(Serialize)]
pub struct ShareStatus {
    running: bool,
    port: u16,
    addresses: Vec<LocalAddress>,
    /// The address the URL, QR code and firewall hint are for.
    selected: Option<String>,
    url: Option<String>,
    qr_svg: Option<String>,
    firewall_hint: Option<String>,
    /// Whether the share starts with Base.
    autostart: bool,
    /// Whether devices can be paired: the receiver was made.
    pairing: bool,
    /// Why not, if that is known.
    transfer_error: Option<CommandError>,
    /// Why the start with Base failed.
    autostart_error: Option<CommandError>,
}

fn status(port: u16, state: &State, autostart: bool, transfer: &Transfer) -> ShareStatus {
    let running = state.running.as_ref();
    let addresses = local_addresses();
    let shown = running.and_then(|running| shown(&addresses, running.selected));
    let url = shown.map(|a| share_url(a.ip, port));
    ShareStatus {
        running: running.is_some(),
        port,
        selected: shown.map(|a| a.ip.to_string()),
        qr_svg: url.as_deref().map(qr_svg),
        firewall_hint: shown.map(|a| firewall_hint(a, port)),
        url,
        addresses,
        autostart,
        pairing: transfer.receiver_now().is_some(),
        transfer_error: transfer.failure(),
        autostart_error: state.autostart_error.clone(),
    }
}

fn current(handle: &AppHandle) -> CommandResult<ShareStatus> {
    let app = handle.state::<App>();
    let transfer = handle.state::<Transfer>();
    // Waits for the receiver if it is not made yet, before the lock.
    let _ = transfer.receiver();
    let autostart = app.share_autostart()?;
    let share = handle.state::<Share>();
    let state = share.state();
    let port = match state.running.as_ref() {
        Some(running) => running.server.local_addr().port(),
        None => app.share_port()?,
    };
    Ok(status(port, &state, autostart, &transfer))
}

/// Runs `f` with the URL shown for the running share, while the share cannot
/// be stopped or change its address.
pub fn with_shown_url<T>(
    handle: &AppHandle,
    f: impl FnOnce(&str) -> CommandResult<T>,
) -> CommandResult<T> {
    let share = handle.state::<Share>();
    let state = share.state();
    let running = state.running.as_ref().ok_or_else(CommandError::share_off)?;
    let addresses = local_addresses();
    let shown = shown(&addresses, running.selected).ok_or_else(CommandError::no_address)?;
    f(&share_url(shown.ip, running.server.local_addr().port()))
}

/// Starts the server on `port`. Without a receiver it only shares read-only.
fn start_server(
    handle: &AppHandle,
    port: u16,
    receiver: Option<Arc<core_app::Receiver>>,
) -> CommandResult<ShareServer> {
    let addr = SocketAddr::from((Ipv4Addr::UNSPECIFIED, port));
    let content = Arc::new(Content(handle.clone()));
    let options = ShareOptions::default();
    match receiver {
        Some(receiver) => ShareServer::start_with_transfer(addr, content, receiver, options),
        None => ShareServer::start(addr, content, options),
    }
    .map_err(|e| CommandError::share(port, &e))
}

/// What the switch and the start with Base both do, with the lock held: starts
/// the share (storing a changed port), or, while it runs, only picks the
/// address shown, and then the code of the old one is no good any more.
fn switch_on(
    handle: &AppHandle,
    state: &mut State,
    port: u16,
    selected: Option<Ipv4Addr>,
) -> CommandResult<()> {
    let transfer = handle.state::<Transfer>();
    match state.running.as_mut() {
        Some(running) => {
            let addresses = local_addresses();
            let before = shown(&addresses, running.selected).map(|a| a.ip);
            running.selected = selected;
            if shown(&addresses, selected).map(|a| a.ip) != before {
                transfer.close_code();
            }
        }
        None => {
            let app = handle.state::<App>();
            if app.share_port()? != port {
                app.set_share_port(port)?;
            }
            let server = start_server(handle, port, transfer.receiver_now())?;
            state.running = Some(Running { server, selected });
        }
    }
    Ok(())
}

pub(crate) async fn blocking<T, F>(handle: AppHandle, operation: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&AppHandle) -> CommandResult<T> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(move || operation(&handle))
        .await
        .map_err(|e| CommandError::task(&e))?
}

#[tauri::command]
pub async fn share_status(handle: AppHandle) -> CommandResult<ShareStatus> {
    blocking(handle, current).await
}

/// Starts the share on `0.0.0.0:<port>` (stores a changed port), or, while
/// it runs, only shows it for the address `ip`.
#[tauri::command]
pub async fn share_start(
    handle: AppHandle,
    port: u16,
    ip: Option<String>,
) -> CommandResult<ShareStatus> {
    blocking(handle, move |handle| {
        let selected = match ip {
            Some(ip) => Some(
                ip.parse::<Ipv4Addr>()
                    .map_err(|e| CommandError::new("share", format!("{ip}: {e}")))?,
            ),
            None => None,
        };
        // Waits for the receiver if it is not made yet, before the lock.
        let _ = handle.state::<Transfer>().receiver();
        let share = handle.state::<Share>();
        let mut state = share.state();
        state.explicit();
        switch_on(handle, &mut state, port, selected)?;
        let port = state
            .running
            .as_ref()
            .map_or(port, |running| running.server.local_addr().port());
        let autostart = handle.state::<App>().share_autostart()?;
        Ok(status(port, &state, autostart, &handle.state::<Transfer>()))
    })
    .await
}

/// Stops the share; running downloads end at once.
#[tauri::command]
pub async fn share_stop(handle: AppHandle) -> CommandResult<()> {
    blocking(handle, |handle| {
        stop(handle);
        Ok(())
    })
    .await
}

/// Stops the share if it runs; also when the app closes. Then nothing that
/// was used to reach Base is valid any more.
pub fn stop(handle: &AppHandle) {
    let Some(share) = handle.try_state::<Share>() else {
        return;
    };
    // Take it out first, so that stopping does not hold the lock. From then
    // on no code can be made.
    let running = {
        let mut state = share.state();
        state.explicit();
        state.running.take()
    };
    let transfer = handle.try_state::<Transfer>();
    shut_down(
        || {
            if let Some(running) = running {
                running.server.stop();
            }
        },
        || {
            if let Some(transfer) = &transfer {
                transfer.end_access();
            }
        },
    );
}

/// First the server, so that nothing new arrives, then what a device could
/// still use: its sessions and the code. Waits for no import.
fn shut_down(stop_server: impl FnOnce(), end_access: impl FnOnce()) {
    stop_server();
    end_access();
}

/// Starts the share with Base if it is set so, in the background after the
/// window is built. Once, and never against what the user did meanwhile.
pub fn autostart(handle: &AppHandle) {
    let result = (|| -> CommandResult<()> {
        let app = handle.state::<App>();
        if !app.share_autostart()? {
            return Ok(());
        }
        let port = app.share_port()?;
        let share = handle.state::<Share>();
        let mut state = share.state();
        if !state.begin_autostart() {
            return Ok(());
        }
        switch_on(handle, &mut state, port, None)
    })();
    if let Err(e) = result {
        eprintln!("error: sharing could not start with Base: {}", e.message);
        let share = handle.state::<Share>();
        let mut state = share.state();
        if !state.touched {
            state.autostart_error = Some(e);
        }
    }
    // Tells the page, whether it is loaded already or not.
    if let Err(e) = handle.emit("share:changed", ()) {
        eprintln!("error: cannot emit share:changed: {e}");
    }
}

/// Whether sharing starts with Base; saving it neither starts nor stops it.
#[tauri::command]
pub async fn share_set_autostart(handle: AppHandle, on: bool) -> CommandResult<()> {
    blocking(handle, move |handle| {
        Ok(handle.state::<App>().set_share_autostart(on)?)
    })
    .await
}

#[tauri::command]
pub fn selftest_share() -> bool {
    std::env::var_os(SELFTEST_SHARE_ENV).is_some()
}

#[tauri::command]
pub fn selftest_connections() -> bool {
    std::env::var_os(SELFTEST_CONNECTIONS_ENV).is_some()
}

/// Reads `url` as text, for the self-test only.
#[tauri::command]
pub async fn selftest_fetch(url: String) -> CommandResult<String> {
    let fail = |message: String| CommandError::new("unknown", message);
    // The publish self-test reads the catalog of the server, which a page cannot.
    if !selftest_share() && crate::commands::selftest_publish().is_none() {
        return Err(fail(format!("{SELFTEST_SHARE_ENV} is not set")));
    }
    tauri::async_runtime::spawn_blocking(move || {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        agent
            .get(&url)
            .call()
            .map_err(|e| fail(format!("{url}: {e}")))?
            .body_mut()
            .read_to_string()
            .map_err(|e| fail(format!("{url}: {e}")))
    })
    .await
    .map_err(|e| CommandError::task(&e))?
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn address(ip: [u8; 4]) -> LocalAddress {
        LocalAddress {
            ip: Ipv4Addr::from(ip),
            interface: "eth0".to_owned(),
            prefix: 24,
            default_route: false,
        }
    }

    #[test]
    fn the_shown_address_is_the_selected_one_or_the_first() {
        let all = [address([192, 0, 2, 1]), address([192, 0, 2, 2])];
        let ip = |selected| shown(&all, selected).map(|a| a.ip);
        assert_eq!(ip(None), Some(all[0].ip));
        assert_eq!(ip(Some(all[1].ip)), Some(all[1].ip));
        // An interface that is gone: the first one is shown.
        assert_eq!(ip(Some(Ipv4Addr::new(192, 0, 2, 9))), Some(all[0].ip));
        assert_eq!(shown(&[], None), None);
    }

    #[test]
    fn the_start_with_base_runs_once_and_gives_way_to_the_user() {
        let mut fresh = State::default();
        assert!(fresh.begin_autostart());
        assert!(!fresh.begin_autostart());

        // "Off" before the late start stays off, also if nothing ran.
        let mut stopped = State::default();
        stopped.explicit();
        assert!(!stopped.begin_autostart());

        // An explicit start or stop also forgets an earlier failure.
        let mut failed = State {
            autostart_error: Some(CommandError::share_off()),
            ..State::default()
        };
        failed.explicit();
        assert!(failed.autostart_error.is_none());
    }

    #[test]
    fn the_server_stops_before_its_access_ends() {
        let log = RefCell::new(Vec::new());
        shut_down(
            || log.borrow_mut().push("server"),
            || log.borrow_mut().push("access"),
        );
        assert_eq!(*log.borrow(), ["server", "access"]);
    }
}
