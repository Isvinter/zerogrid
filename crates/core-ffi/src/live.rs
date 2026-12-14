//! The live position for the apps: sending the own one, and where those are
//! who share theirs with the open account.
//!
//! Field for field the views of `core_app::live`: ids as text, why a report
//! failed (the words of `SyncInfo`) and how sending ended as a word. What is
//! reported are the fixes given to `handle_fix`. News come by
//! `CoreListener::on_live` and `on_live_positions`.

use std::fmt;
use std::time::Duration;

use core_app::{LiveEnd, LivePosition, LiveStatus};

use crate::messages::contact_id;
use crate::sync::problem_name;
use crate::{CoreApp, CoreError};

/// The own live position while it is sent.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LiveInfo {
    /// The contacts who see it.
    pub recipients: Vec<String>,
    /// In milliseconds since the epoch, as every time here.
    pub began_at_ms: i64,
    /// `None`: until it is stopped.
    pub until_ms: Option<i64>,
    /// When the server last took a position, since the app was opened.
    pub last_sent_ms: Option<i64>,
    /// Why the last report failed, like `unreachable`; empty if it did not.
    pub problem: String,
}

/// Where somebody is who shares the position with the open account.
#[derive(Clone, PartialEq, uniffi::Record)]
pub struct LivePositionInfo {
    pub user: String,
    /// Their name among the contacts; empty if they are none of them.
    pub name: String,
    pub lat: f64,
    pub lon: f64,
    pub accuracy_m: Option<f32>,
    pub course_deg: Option<f32>,
    /// When it was taken, by the clock of this device.
    pub at_ms: i64,
    /// When it ends, by the clock of this device; `None`: until it is stopped.
    pub until_ms: Option<i64>,
}

// By hand: the place may not show up in a log.
impl fmt::Debug for LivePositionInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LivePositionInfo")
            .field("user", &self.user)
            .field("at_ms", &self.at_ms)
            .field("until_ms", &self.until_ms)
            .finish_non_exhaustive()
    }
}

impl From<LiveStatus> for LiveInfo {
    fn from(status: LiveStatus) -> Self {
        LiveInfo {
            recipients: status.recipients.iter().map(ToString::to_string).collect(),
            began_at_ms: status.began_at_ms,
            until_ms: status.until_ms,
            last_sent_ms: status.last_sent_ms,
            problem: problem_name(status.problem),
        }
    }
}

impl From<LivePosition> for LivePositionInfo {
    fn from(seen: LivePosition) -> Self {
        LivePositionInfo {
            user: seen.user.to_string(),
            name: seen.name,
            lat: seen.lat,
            lon: seen.lon,
            accuracy_m: seen.accuracy_m,
            course_deg: seen.course_deg,
            at_ms: seen.at_ms,
            until_ms: seen.until_ms,
        }
    }
}

/// Why it is no longer sent, as a word; empty while it is, and for the news
/// that the server knows of every end.
pub(crate) fn end_name(ended: Option<LiveEnd>) -> String {
    match ended {
        None => "",
        Some(LiveEnd::Stopped) => "stopped",
        Some(LiveEnd::Over) => "over",
        Some(LiveEnd::Silent) => "silent",
        Some(LiveEnd::Elsewhere) => "elsewhere",
        Some(LiveEnd::NoRecipient) => "no_recipient",
        Some(LiveEnd::SignedOut) => "signed_out",
    }
    .into()
}

#[uniffi::export]
impl CoreApp {
    /// Sends the own live position to the contacts `recipients` for `seconds`,
    /// a day at most, or with `None` until `live_stop`; each of them gets a message. It goes
    /// on when the app is opened again. Asks the server first, so call it off
    /// the main thread. Nothing has begun on an error: `live_unsupported` if
    /// the server cannot do it, `live_cancelled` if `live_stop` or another
    /// start came while it was asked, `no_such_contact` without recipients or
    /// for one the server does not list, `not_signed_in`, or why the server
    /// did not answer.
    pub fn live_start(
        &self,
        recipients: Vec<String>,
        seconds: Option<u64>,
    ) -> Result<LiveInfo, CoreError> {
        let ids: Result<Vec<_>, _> = recipients.iter().map(|id| contact_id(id)).collect();
        let lasts = seconds.map(Duration::from_secs);
        Ok(self.app.live_start(&ids?, lasts)?.into())
    }

    /// Ends it here at once, and at the server as soon as that can be reached;
    /// a `live_start` still waiting for the server begins nothing. On an error
    /// it has ended all the same, only the messages about it are missing. Does
    /// not wait for the server; call it off the main thread.
    pub fn live_stop(&self) -> Result<(), CoreError> {
        Ok(self.app.live_stop()?)
    }

    /// The own live position while it is sent. Call it off the main thread.
    pub fn live_status(&self) -> Result<Option<LiveInfo>, CoreError> {
        Ok(self.app.live_status()?.map(LiveInfo::from))
    }

    /// Whether it was ended and the server does not know yet, so that the
    /// recipients may still see the last position; not if it ended by itself
    /// (`over`, `silent`). `CoreListener::on_live` tells, without a state or
    /// a word, when that is through. Call it off the main thread.
    pub fn live_ending(&self) -> bool {
        self.app.live_ending()
    }

    /// The map shows, or no longer does: only meanwhile the positions of
    /// others are fetched. An end the server does not know yet is tried again
    /// at once when it comes back. Call it off the main thread.
    pub fn live_watch(&self, on: bool) {
        self.app.live_watch(on);
    }

    /// Where those are who share their position with the open account, by
    /// name, as last heard; nobody while signed out. Call it off the main
    /// thread.
    pub fn live_positions(&self) -> Result<Vec<LivePositionInfo>, CoreError> {
        let seen = self.app.live_positions()?.into_iter();
        Ok(seen.map(LivePositionInfo::from).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use core_app::testing::{LiveTiming, set_live_timing};
    use core_app::{AppError, LiveEnd};

    use super::{LivePositionInfo, end_name};
    use crate::account::tests::{Dir, open};
    use crate::messages::tests::{Pair, pair, round, wait_until};
    use crate::{AttachmentInfo, CoreError, FixInput};

    const LAT: f64 = 47.123_456;
    const LON: f64 = 11.654_321;

    fn now_ms() -> i64 {
        let elapsed = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
        i64::try_from(elapsed.as_millis()).unwrap()
    }

    fn fix() -> FixInput {
        FixInput {
            lat: LAT,
            lon: LON,
            ele: None,
            time_ms: now_ms(),
            h_accuracy_m: Some(12.0),
            speed_mps: None,
            course_deg: Some(90.0),
        }
    }

    /// What kim has of alex's live positions, the oldest message first.
    fn lives(p: &Pair) -> Vec<AttachmentInfo> {
        round(&p.kim);
        let messages = p.kim.message_list(p.alex_id.clone()).unwrap();
        messages.into_iter().filter_map(|m| m.attachment).collect()
    }

    #[test]
    fn live_crosses_the_boundary() {
        let p = pair("live-cross");
        let timing = LiveTiming {
            look: Duration::from_millis(200),
            look_idle: Duration::from_millis(200),
            ..LiveTiming::default()
        };
        set_live_timing(&p.kim.app, timing);
        p.kim.live_watch(true);
        assert_eq!(p.alex.live_status().unwrap(), None);
        assert!(p.kim.live_positions().unwrap().is_empty());

        let before = now_ms();
        let begun = p.alex.live_start(vec![p.kim_id.clone()], Some(3600));
        let begun = begun.unwrap();
        assert_eq!(begun.recipients, std::slice::from_ref(&p.kim_id));
        assert!((before..=now_ms()).contains(&begun.began_at_ms));
        assert_eq!(begun.until_ms, Some(begun.began_at_ms + 3_600_000));
        assert_eq!((begun.last_sent_ms, begun.problem.as_str()), (None, ""));
        assert_eq!(p.alex.live_status().unwrap(), Some(begun.clone()));
        let told = p.alex_heard.live();
        assert_eq!(told, [(Some(begun.clone()), String::new())]);

        // A fix like any other, without a recording or a guidance.
        p.alex.handle_fix(fix());
        wait_until("the position", || {
            !p.kim.live_positions().unwrap().is_empty()
        });
        wait_until("kim hears of it", || p.heard.positions() > 0);
        let seen = p.kim.live_positions().unwrap().remove(0);
        assert_eq!(
            (seen.user.as_str(), seen.name.as_str()),
            (&*p.alex_id, "Alex")
        );
        assert_eq!((seen.lat, seen.lon), (LAT, LON));
        assert_eq!((seen.accuracy_m, seen.course_deg), (Some(12.0), Some(90.0)));
        assert!((before - 5000..=now_ms()).contains(&seen.at_ms));
        let until = begun.until_ms.unwrap();
        assert!(seen.until_ms.unwrap().abs_diff(until) < 10_000);
        wait_until("the report is known", || {
            let status = p.alex.live_status().unwrap().unwrap();
            status.last_sent_ms.is_some()
        });

        wait_until("the message", || !lives(&p).is_empty());
        let live = |begins, until_ms, running| AttachmentInfo::Live {
            begins,
            until_ms,
            running,
        };
        // Its end counts from when the server took the message.
        let first = lives(&p);
        let [AttachmentInfo::Live { until_ms, .. }] = first[..] else {
            panic!("{first:?}");
        };
        assert!(until_ms.unwrap().abs_diff(until) < 10_000);
        assert_eq!(first, [live(true, until_ms, true)]);
        let chats = p.kim.message_chats().unwrap();
        assert_eq!(chats[0].last_attachment.as_deref(), Some("live"));

        p.alex.live_stop().unwrap();
        assert_eq!(p.alex.live_status().unwrap(), None);
        wait_until("alex hears of the end", || {
            p.alex_heard.live().contains(&(None, "stopped".to_owned()))
        });
        wait_until("the server knows it", || {
            p.alex_heard.live().last() == Some(&(None, String::new()))
        });
        assert!(!p.alex.live_ending());
        wait_until("nobody is seen", || {
            p.kim.live_positions().unwrap().is_empty()
        });
        wait_until("the second message", || lives(&p).len() == 2);
        let both = [live(true, until_ms, false), live(false, None, false)];
        assert_eq!(lives(&p), both);
        let chats = p.kim.message_chats().unwrap();
        assert_eq!(chats[0].last_attachment.as_deref(), Some("live_end"));

        let begun = p.alex.live_start(vec![p.kim_id.clone()], None).unwrap();
        assert_eq!(begun.until_ms, None);
        p.alex.live_stop().unwrap();
    }

    #[test]
    fn the_end_has_a_word() {
        let words = [
            (None, ""),
            (Some(LiveEnd::Stopped), "stopped"),
            (Some(LiveEnd::Over), "over"),
            (Some(LiveEnd::Silent), "silent"),
            (Some(LiveEnd::Elsewhere), "elsewhere"),
            (Some(LiveEnd::NoRecipient), "no_recipient"),
            (Some(LiveEnd::SignedOut), "signed_out"),
        ];
        for (end, word) in words {
            assert_eq!(end_name(end), word);
        }
    }

    #[test]
    fn errors_keep_their_codes() {
        let dir = Dir::new("live-errors");
        let app = open(&dir.sub("app"));
        let peer = uuid::Uuid::now_v7().to_string();
        let start = |app: &crate::CoreApp, to: Vec<String>| {
            let error = app.live_start(to, None).unwrap_err();
            assert!(matches!(error, CoreError::Failed { .. }));
            error.code().to_owned()
        };
        assert_eq!(start(&app, vec![peer.clone()]), "not_signed_in");
        assert_eq!(start(&app, vec!["kim".into()]), "contact_id");
        // Nothing is sent: nothing to end.
        app.live_stop().unwrap();

        let p = pair("live-codes");
        assert_eq!(start(&p.alex, vec![peer]), "no_such_contact");
        assert_eq!(start(&p.alex, Vec::new()), "no_such_contact");
        let refused = p.alex_heard.live();
        assert!(refused.is_empty(), "{refused:?}");

        let code = |error: AppError| CoreError::from(error).code().to_owned();
        assert_eq!(code(AppError::LiveUnsupported), "live_unsupported");
        assert_eq!(code(AppError::LiveCancelled), "live_cancelled");
    }

    #[test]
    fn a_position_shows_no_place_in_a_log() {
        let seen = LivePositionInfo {
            user: "u".into(),
            name: "Kim".into(),
            lat: LAT,
            lon: LON,
            accuracy_m: None,
            course_deg: None,
            at_ms: 1,
            until_ms: None,
        };
        let text = format!("{seen:?}");
        assert!(text.contains("at_ms: 1"), "{text}");
        for hidden in ["lat", "lon", "47.1", "11.6", "Kim"] {
            assert!(!text.contains(hidden), "{text}");
        }
    }
}
