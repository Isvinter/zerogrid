//! Closing the window. The page may hold a close request to save first, but
//! only for a limited time: the limit runs here, without the page, so that a
//! page that hangs or has crashed cannot keep the window open.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tauri::{Emitter, Manager, State, Window, WindowEvent};

/// Sent to the page with the number of the request, to be answered with `close_answer`.
const REQUEST_EVENT: &str = "app:close-request";
/// How long the page may take to answer: longer than it waits for its saves
/// (`CLOSE_WAIT_MS` in main.ts).
const ANSWER_LIMIT: Duration = Duration::from_secs(5);

/// What a close request leads to.
#[derive(Debug, PartialEq)]
enum OnRequest {
    /// No page answers yet: close as usual.
    Close,
    /// Keep the window for now, ask the page and start the limit of this request.
    Ask(u32),
    /// Keep the window for now: an earlier request is unanswered and its limit runs.
    Wait,
}

/// Decides about close requests. At most one is pending, and as long as one is,
/// its limit runs. Further clicks neither restart nor extend it.
#[derive(Debug, Default)]
struct Requests {
    /// Whether the page listens for requests.
    ready: bool,
    last: u32,
    pending: Option<u32>,
}

impl Requests {
    fn requested(&mut self) -> OnRequest {
        if !self.ready {
            return OnRequest::Close;
        }
        if self.pending.is_some() {
            return OnRequest::Wait;
        }
        self.last = self.last.wrapping_add(1);
        self.pending = Some(self.last);
        OnRequest::Ask(self.last)
    }

    /// The page answered `request`. Returns whether to close the window now. An
    /// answer to anything but the pending request changes nothing.
    fn answered(&mut self, request: u32, keep: bool) -> bool {
        self.settle(request) && !keep
    }

    /// The limit of `request` is over. Returns whether to close the window:
    /// only if that request is still unanswered.
    fn expired(&mut self, request: u32) -> bool {
        self.settle(request)
    }

    /// Ends `request` if it is the pending one; returns whether it was.
    fn settle(&mut self, request: u32) -> bool {
        let pending = self.pending == Some(request);
        if pending {
            self.pending = None;
        }
        pending
    }
}

#[derive(Default)]
pub struct Closing(Mutex<Requests>);

impl Closing {
    fn requests(&self) -> MutexGuard<'_, Requests> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Closes the window for good. It takes the usual way out: the last window gone
/// leads to `RunEvent::ExitRequested`, where main.rs stops what still runs.
fn destroy(window: &Window) {
    if let Err(e) = window.destroy() {
        eprintln!("error: cannot close the window: {e}");
    }
}

/// Holds a close request back until the page answers or the limit is over.
pub fn on_window_event(window: &Window, event: &WindowEvent) {
    let WindowEvent::CloseRequested { api, .. } = event else {
        return;
    };
    let Some(closing) = window.try_state::<Closing>() else {
        return;
    };
    let decision = closing.requests().requested();
    match decision {
        OnRequest::Close => {}
        OnRequest::Wait => api.prevent_close(),
        OnRequest::Ask(request) => {
            // Without its limit the request must not be held back.
            if let Err(e) = start_limit(window.clone(), request) {
                eprintln!("error: cannot start the close limit: {e}");
                return;
            }
            api.prevent_close();
            if let Err(e) = window.emit(REQUEST_EVENT, request) {
                eprintln!("error: cannot emit {REQUEST_EVENT}: {e}");
            }
        }
    }
}

fn start_limit(window: Window, request: u32) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("close-limit".to_owned())
        .spawn(move || {
            std::thread::sleep(ANSWER_LIMIT);
            let expired = window
                .try_state::<Closing>()
                .is_some_and(|closing| closing.requests().expired(request));
            if expired {
                eprintln!("error: the page did not answer the close request, closing the window");
                destroy(&window);
            }
        })
        .map(drop)
}

/// The page listens for close requests from now on.
#[tauri::command]
pub fn close_watched(closing: State<'_, Closing>) {
    closing.requests().ready = true;
}

/// The page's answer to a request: `keep` leaves the window open. Not async, so
/// that it does not wait behind other commands that hang.
#[tauri::command]
pub fn close_answer(window: Window, closing: State<'_, Closing>, request: u32, keep: bool) {
    let close = closing.requests().answered(request, keep);
    if close {
        destroy(&window);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Requests {
        Requests {
            ready: true,
            ..Requests::default()
        }
    }

    fn ask(requests: &mut Requests) -> u32 {
        match requests.requested() {
            OnRequest::Ask(id) => id,
            other => panic!("expected a new request, got {other:?}"),
        }
    }

    #[test]
    fn closes_at_once_before_the_page_listens() {
        let mut requests = Requests::default();
        assert_eq!(requests.requested(), OnRequest::Close);
        assert_eq!(requests.pending, None);
    }

    #[test]
    fn healthy_page_closes_the_window_once() {
        let mut requests = ready();
        let id = ask(&mut requests);
        assert!(requests.answered(id, false));
        assert!(!requests.answered(id, false));
        assert!(!requests.expired(id));
    }

    #[test]
    fn page_that_never_answers_runs_into_the_limit() {
        let mut requests = ready();
        let id = ask(&mut requests);
        assert!(requests.expired(id));
        assert!(!requests.expired(id));
    }

    #[test]
    fn old_limit_does_not_close_a_window_the_page_kept() {
        let mut requests = ready();
        let id = ask(&mut requests);
        assert!(!requests.answered(id, true));
        assert!(!requests.expired(id));
    }

    #[test]
    fn more_clicks_neither_ask_again_nor_extend_the_limit() {
        let mut requests = ready();
        let id = ask(&mut requests);
        assert_eq!(requests.requested(), OnRequest::Wait);
        assert_eq!(requests.requested(), OnRequest::Wait);
        // The limit of the first click still holds.
        assert!(requests.expired(id));
    }

    #[test]
    fn clicks_while_pending_do_not_close_a_window_the_page_then_kept() {
        let mut requests = ready();
        let id = ask(&mut requests);
        assert_eq!(requests.requested(), OnRequest::Wait);
        assert!(!requests.answered(id, true));
        assert!(!requests.expired(id));
    }

    #[test]
    fn click_after_the_page_kept_the_window_has_a_limit_of_its_own() {
        let mut requests = ready();
        let first = ask(&mut requests);
        requests.answered(first, true);
        let second = ask(&mut requests);
        assert_ne!(first, second);
        // The limit of the first one ends meanwhile.
        assert!(!requests.expired(first));
        // The page hangs now.
        assert!(requests.expired(second));
    }

    #[test]
    fn late_answer_to_an_older_request_changes_nothing() {
        for keep in [true, false] {
            let mut requests = ready();
            let first = ask(&mut requests);
            // The limit ended, but the window could not be closed.
            assert!(requests.expired(first));
            let second = ask(&mut requests);
            assert!(!requests.answered(first, keep));
            // Neither closed by it nor left without a limit.
            assert!(requests.expired(second));
        }
    }

    #[test]
    fn repeated_old_answer_does_not_close_after_a_newer_keep() {
        let mut requests = ready();
        let first = ask(&mut requests);
        requests.answered(first, true);
        let second = ask(&mut requests);
        assert!(!requests.answered(second, true));
        assert!(!requests.answered(first, false));
        assert!(!requests.expired(first));
        assert!(!requests.expired(second));
    }

    #[test]
    fn unknown_requests_change_nothing() {
        let mut requests = ready();
        assert!(!requests.answered(7, false));
        assert!(!requests.expired(0));
        let id = ask(&mut requests);
        assert!(!requests.answered(id + 1, true));
        assert!(requests.expired(id));
    }
}
