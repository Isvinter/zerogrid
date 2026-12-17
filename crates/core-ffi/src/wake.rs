//! Wake-ups through Apple, for Trail: whether the server of the account wakes
//! this app, and the registration of the phone with it. Thin over
//! `core_app::wake`; the token and the preview key pass through to the
//! server and are never logged or put into an error.

use crate::{CoreApp, CoreError};

#[uniffi::export]
impl CoreApp {
    /// The address of the server of the account if it wakes the app `topic`,
    /// otherwise `None`; `not_signed_in` without an access. Call it off the
    /// main thread.
    pub fn push_server(&self, topic: String) -> Result<Option<String>, CoreError> {
        Ok(self.app.push_server(topic)?)
    }

    /// What `push_server` found last, without asking the server: for a start
    /// without a network. `None` without an access. Call it off the main thread.
    pub fn push_server_known(&self) -> Result<Option<String>, CoreError> {
        Ok(self.app.push_server_known()?)
    }

    /// Has the server wake this phone with Apple's `token`, replacing an
    /// earlier registration; `wrong_topic` if the server wakes another app,
    /// `not_signed_in` without an access. Call it off the main thread.
    pub fn push_register(
        &self,
        token: String,
        sandbox: bool,
        topic: String,
        preview_key: String,
    ) -> Result<(), CoreError> {
        Ok(self.app.push_register(token, sandbox, topic, preview_key)?)
    }

    /// Has the server stop waking this phone; fine without an access. Call it
    /// off the main thread.
    pub fn push_unregister(&self) -> Result<(), CoreError> {
        Ok(self.app.push_unregister()?)
    }

    /// Whether the phone wants to be woken; on until turned off. Call it off
    /// the main thread.
    pub fn push_wanted(&self) -> Result<bool, CoreError> {
        Ok(self.app.push_wanted()?)
    }

    /// Sets what `push_wanted` tells. Call it off the main thread.
    pub fn push_set_wanted(&self, on: bool) -> Result<(), CoreError> {
        Ok(self.app.push_set_wanted(on)?)
    }
}

#[cfg(test)]
mod tests {
    use crate::account::tests::{Dir, open};

    #[test]
    fn wake_codes_reach_swift() {
        let dir = Dir::new("wake-codes");
        let app = open(&dir.sub("app"));
        // On until turned off, and kept.
        assert!(app.push_wanted().unwrap());
        app.push_set_wanted(false).unwrap();
        assert!(!app.push_wanted().unwrap());

        // Without an access: asking fails, stopping is fine.
        let topic = "de.zeibig.zerogrid.trail".to_owned();
        let error = app.push_server(topic.clone()).unwrap_err();
        assert_eq!(error.code(), "not_signed_in");
        assert_eq!(app.push_server_known().unwrap(), None);
        let error = app
            .push_register("ab".repeat(32), true, topic, "cd".repeat(32))
            .unwrap_err();
        assert_eq!(error.code(), "not_signed_in");
        app.push_unregister().unwrap();

        // What the server answers to a registration for another app.
        let wrong = core_app::AppError::Sync(core_app::SyncError::WrongTopic);
        assert_eq!(crate::CoreError::from(wrong).code(), "wrong_topic");
    }
}
