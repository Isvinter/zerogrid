//! Waking phones for a call. Like the wake-ups for messages, but with a queue
//! and places of its own, so that messages that hang at Apple hold up no
//! ringing, and only as long as the call rings.

use std::collections::HashSet;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::mpsc;
use uuid::Uuid;

use super::apns::Push;
use super::store::Purpose;
use super::{Lane, QUEUE, Shared, wake_one};

/// The pauses before the second, third and fourth try when Apple is busy or
/// out of reach.
const RETRIES: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(8),
];

/// How often to look whether a call still rings while Apple is asked.
const LOOK_EVERY: Duration = Duration::from_millis(500);

/// The phones of `user` are to ring for `call`, except the devices in `not`.
pub(crate) struct CallWake {
    pub(crate) call: Uuid,
    pub(crate) user: Uuid,
    pub(crate) not: Vec<Uuid>,
}

/// The queue of wake-ups for calls and what sends them.
pub(crate) struct CallWakes {
    queue: mpsc::Sender<CallWake>,
    /// Taken by `start`.
    waiting: Mutex<Option<mpsc::Receiver<CallWake>>>,
    shared: Arc<Shared>,
}

impl CallWakes {
    pub(super) fn new(shared: Arc<Shared>) -> CallWakes {
        let (queue, waiting) = mpsc::channel(QUEUE);
        CallWakes {
            queue,
            waiting: Mutex::new(Some(waiting)),
            shared,
        }
    }

    /// Queues `wake`; returns at once. `false` if it had to be dropped,
    /// because too many are waiting.
    pub(crate) fn wake(&self, wake: CallWake) -> bool {
        !matches!(
            self.queue.try_send(wake),
            Err(mpsc::error::TrySendError::Full(_))
        )
    }

    /// Starts sending, on the runtime of the caller, until the server stops.
    /// Once only. `rings` says whether a call still rings.
    pub(crate) fn start(&self, rings: impl Fn(Uuid) -> bool + Send + Sync + 'static) {
        let waiting = self
            .waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(waiting) = waiting {
            let work = Work {
                shared: self.shared.clone(),
                lane: Lane::new(Purpose::Calls, RETRIES),
                woken: Mutex::default(),
                rings,
            };
            tokio::spawn(Arc::new(work).run(waiting));
        }
    }
}

struct Work<R> {
    shared: Arc<Shared>,
    lane: Arc<Lane>,
    /// The devices woken for a call that rings, as `(call, device)`: Apple
    /// took it, or a try is under way.
    woken: Mutex<HashSet<(Uuid, Uuid)>>,
    rings: R,
}

impl<R: Fn(Uuid) -> bool + Send + Sync + 'static> Work<R> {
    /// Takes the queued wake-ups one by one until the server stops.
    async fn run(self: Arc<Self>, mut waiting: mpsc::Receiver<CallWake>) {
        let stop = self.shared.stop.clone();
        let work = async {
            while let Some(wake) = waiting.recv().await {
                self.wake(wake).await;
            }
        };
        tokio::select! {
            () = stop.cancelled() => {}
            () = work => {}
        }
    }

    /// Wakes the phones of one account, each in a task of its own. Waits only
    /// while eight requests are on their way.
    async fn wake(self: &Arc<Self>, CallWake { call, user, not }: CallWake) {
        // `rings` takes the lock of the calls, under which nobody asks for this
        // one.
        self.woken().retain(|(call, _)| (self.rings)(*call));
        if !(self.rings)(call) {
            return;
        }
        let store = self.shared.store.clone();
        let targets = match tokio::task::spawn_blocking(move || store.call_targets(user)).await {
            Ok(Ok(targets)) => targets,
            Ok(Err(e)) => return self.failed(&e),
            Err(e) => return self.failed(&e),
        };
        for (device, target) in targets {
            if not.contains(&device) || !self.woken().insert((call, device)) {
                continue;
            }
            let Ok(permit) = self.lane.permits.clone().acquire_owned().await else {
                return;
            };
            let work = self.clone();
            tokio::spawn(async move {
                let Work { shared, lane, .. } = &*work;
                let rings = || (work.rings)(call);
                tokio::select! {
                    () = shared.stop.cancelled() => {}
                    // Frees the place; what is noted goes with the call.
                    () = work.stops_ringing(call) => {}
                    taken = wake_one(shared, lane, device, &target, Push::Call, permit, rings) => {
                        if !taken {
                            work.woken().remove(&(call, device));
                        }
                    }
                }
            });
        }
    }

    /// Waits until `call` no longer rings.
    async fn stops_ringing(&self, call: Uuid) {
        while (self.rings)(call) {
            tokio::time::sleep(LOOK_EVERY).await;
        }
    }

    fn woken(&self) -> MutexGuard<'_, HashSet<(Uuid, Uuid)>> {
        self.woken.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn failed(&self, e: &dyn std::fmt::Display) {
        self.shared
            .log
            .write(format!("zerogrid-server: wake-up for a call failed: {e}"));
    }
}
