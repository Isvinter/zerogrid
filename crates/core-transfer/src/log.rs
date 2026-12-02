//! Why talking to Base failed, for a log of the app.
//!
//! The user only ever gets the code of an error. The reason behind it (a
//! refused connection, a timeout, an answer that Base did not sign) is lost
//! there, so an app that wants it sets a sink here once. Without one nothing is
//! kept. Lines name the method, the address and the target of a request and
//! what went wrong, never a key, a signature or a body.

use std::sync::{PoisonError, RwLock};

/// Gets one line at a time, from any thread.
pub type Sink = Box<dyn Fn(&str) + Send + Sync>;

static SINK: RwLock<Option<Sink>> = RwLock::new(None);

/// Sets where the lines go from now on; `None` drops them. The sink must not
/// call this.
pub fn set_sink(sink: Option<Sink>) {
    *SINK.write().unwrap_or_else(PoisonError::into_inner) = sink;
}

/// Hands a line to the sink. It is only made if there is one.
pub(crate) fn note(line: impl FnOnce() -> String) {
    let sink = SINK.read().unwrap_or_else(PoisonError::into_inner);
    if let Some(sink) = sink.as_ref() {
        sink(&line());
    }
}
