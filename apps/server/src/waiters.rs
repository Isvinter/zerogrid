//! Requests that wait for something new for their account: a request
//! registers before it looks, so a change between looking and waiting still
//! wakes it. Each account has its own channel; nothing of one account
//! reaches the waiters of another.

use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use tokio::sync::watch;
use uuid::Uuid;

/// The accounts someone waits for, each with the channel that wakes them.
#[derive(Clone, Default)]
pub(crate) struct Waiters {
    state: Arc<Mutex<State>>,
}

#[derive(Default)]
struct State {
    users: HashMap<Uuid, watch::Sender<()>>,
    /// The server stops: nobody waits any more.
    closed: bool,
}

impl Waiters {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Wakes everyone waiting for one of `users`.
    pub(crate) fn wake(&self, users: impl IntoIterator<Item = Uuid>) {
        let state = self.lock();
        for user in users {
            if let Some(sender) = state.users.get(&user) {
                sender.send_replace(());
            }
        }
    }

    /// Wakes everyone; from now on `changed` returns at once.
    pub(crate) fn close(&self) {
        let mut state = self.lock();
        state.closed = true;
        for sender in state.users.values() {
            sender.send_replace(());
        }
    }

    /// For how many accounts a request waits now.
    pub(crate) fn accounts(&self) -> usize {
        self.lock().users.len()
    }

    /// Registers now, at the call, not at the first poll: the future returns
    /// once `wake` is called for `user` after this call, or `close` at any
    /// time.
    pub(crate) fn changed(&self, user: Uuid) -> impl Future<Output = ()> + Send + 'static {
        let waiting = {
            let mut state = self.lock();
            (!state.closed).then(|| {
                let receiver = state
                    .users
                    .entry(user)
                    .or_insert_with(|| watch::channel(()).0)
                    .subscribe();
                Waiting {
                    waiters: self.clone(),
                    user,
                    receiver,
                }
            })
        };
        async move {
            if let Some(mut waiting) = waiting {
                // The sender stays while this receiver lives (see `Drop`).
                let _ = waiting.receiver.changed().await;
            }
        }
    }
}

/// One registered waiter; the last one of an account removes its channel.
struct Waiting {
    waiters: Waiters,
    user: Uuid,
    receiver: watch::Receiver<()>,
}

impl Drop for Waiting {
    fn drop(&mut self) {
        let mut state = self.waiters.lock();
        // Registering happens under the same lock: 1 is this receiver alone.
        if state
            .users
            .get(&self.user)
            .is_some_and(|sender| sender.receiver_count() <= 1)
        {
            state.users.remove(&self.user);
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::time::Duration;

    use super::*;

    const SHORT: Duration = Duration::from_millis(50);

    #[tokio::test]
    async fn a_wake_after_registering_is_not_lost() {
        let waiters = Waiters::default();
        let user = Uuid::now_v7();
        let changed = waiters.changed(user);
        waiters.wake([user]);
        tokio::time::timeout(SHORT, changed).await.unwrap();
    }

    #[tokio::test]
    async fn others_and_earlier_wakes_do_not_count() {
        let waiters = Waiters::default();
        let (user, other) = (Uuid::now_v7(), Uuid::now_v7());
        let early = waiters.changed(user);
        waiters.wake([user]);
        drop(early);
        let changed = waiters.changed(user);
        waiters.wake([other]);
        assert!(tokio::time::timeout(SHORT, changed).await.is_err());
    }

    #[tokio::test]
    async fn the_last_waiter_cleans_up() {
        let waiters = Waiters::default();
        let user = Uuid::now_v7();
        let first = waiters.changed(user);
        let second = waiters.changed(user);
        drop(first);
        assert_eq!(waiters.lock().users.len(), 1);
        drop(second);
        assert!(waiters.lock().users.is_empty());
    }

    #[tokio::test]
    async fn close_wakes_everyone_now_and_later() {
        let waiters = Waiters::default();
        let before = waiters.changed(Uuid::now_v7());
        waiters.close();
        tokio::time::timeout(SHORT, before).await.unwrap();
        let after = waiters.changed(Uuid::now_v7());
        tokio::time::timeout(SHORT, after).await.unwrap();
    }
}
