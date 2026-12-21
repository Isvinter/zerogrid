//! Messages between the users of a server for the apps: contacts,
//! conversations and their messages of the open account.
//!
//! Field for field the views of `core_app::messages`: ids as text, the state
//! of a message as a word. Signed out the reading calls give nothing and the
//! writing ones fail with `not_signed_in`. A round brings news of them by
//! `CoreListener::on_messages_changed`.

use core_app::{ChatSummary, Contact, MessageState, MessageView};
use uuid::Uuid;

use crate::attachments::AttachmentInfo;
use crate::{CoreApp, CoreError};

/// Someone of the server the account can write to, or could once.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MessageContact {
    pub id: String,
    pub name: String,
    /// The server lists them still; only then can a message go to them.
    pub listed: bool,
}

/// A conversation as the list of conversations shows it.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct ChatInfo {
    /// The other member.
    pub peer: String,
    /// Their name among the contacts; empty if they are none of them.
    pub name: String,
    /// Empty if the last message has no text.
    pub last_text: String,
    /// The type of what the last message carries: `image`, `point`, `route`,
    /// `tour`, `live` (`live_end` for the message that one is over), or
    /// `unknown` for one of a newer version.
    pub last_attachment: Option<String>,
    /// When the last message was written, in milliseconds since the epoch.
    pub last_at_ms: i64,
    pub last_from_me: bool,
    pub unread: u32,
}

/// A message of a conversation.
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct MessageInfo {
    pub id: String,
    pub from_me: bool,
    /// Empty if there is none; then there is an attachment.
    pub text: String,
    pub attachment: Option<AttachmentInfo>,
    /// When it was written, in milliseconds since the epoch.
    pub sent_at_ms: i64,
    /// `sent` (the server has it), `pending` (one's own, not accepted yet)
    /// or `failed` (one's own, refused; sent again only by `message_retry`).
    pub state: String,
    /// Why the server refused it, like `no_recipient`; empty unless `failed`.
    pub reason: String,
    /// Of an own message: how many of its files the server does not have
    /// yet; otherwise 0.
    pub files_waiting: u32,
}

impl From<Contact> for MessageContact {
    fn from(contact: Contact) -> Self {
        MessageContact {
            id: contact.id.to_string(),
            name: contact.name,
            listed: contact.listed,
        }
    }
}

impl From<ChatSummary> for ChatInfo {
    fn from(chat: ChatSummary) -> Self {
        ChatInfo {
            peer: chat.peer.to_string(),
            name: chat.name,
            last_text: chat.last_text,
            last_attachment: chat.last_attachment,
            last_at_ms: chat.last_at_ms,
            last_from_me: chat.last_from_me,
            unread: chat.unread,
        }
    }
}

impl From<MessageView> for MessageInfo {
    fn from(view: MessageView) -> Self {
        let (state, reason) = match view.state {
            MessageState::Sent => ("sent", String::new()),
            MessageState::Pending => ("pending", String::new()),
            MessageState::Failed { reason } => ("failed", reason),
        };
        MessageInfo {
            id: view.id.to_string(),
            from_me: view.from_me,
            text: view.text,
            attachment: view.attachment.map(AttachmentInfo::from),
            sent_at_ms: view.sent_at_ms,
            state: state.into(),
            reason,
            files_waiting: view.files_waiting,
        }
    }
}

pub(crate) fn contact_id(id: &str) -> Result<Uuid, CoreError> {
    Uuid::parse_str(id).map_err(|_| CoreError::Failed {
        code: "contact_id".into(),
        message: format!("not a contact id: {id}"),
    })
}

pub(crate) fn message_id(id: &str) -> Result<Uuid, CoreError> {
    Uuid::parse_str(id).map_err(|_| CoreError::Failed {
        code: "message_id".into(),
        message: format!("not a message id: {id}"),
    })
}

/// Whether `text` can be sent: 1 to 4000 characters without the spaces at
/// both ends, the rule `message_send` applies; with an attachment it may also
/// be empty. Unlike the other calls here it is pure (no store, no lock, no
/// network), so it may run on the main thread.
#[uniffi::export]
pub fn message_text_ok(text: String, has_attachment: bool) -> bool {
    core_sync::chat::message_text_ok(text.trim(), has_attachment)
}

#[uniffi::export]
impl CoreApp {
    /// The contacts of the open account, by name. Call it off the main thread.
    pub fn message_contacts(&self) -> Result<Vec<MessageContact>, CoreError> {
        let contacts = self.app.contacts()?;
        Ok(contacts.into_iter().map(MessageContact::from).collect())
    }

    /// The conversations of the open account, the one with the latest message
    /// first. Call it off the main thread.
    pub fn message_chats(&self) -> Result<Vec<ChatInfo>, CoreError> {
        let chats = self.app.chats()?;
        Ok(chats.into_iter().map(ChatInfo::from).collect())
    }

    /// The messages of the conversation with `peer`, in its order. Call it off
    /// the main thread.
    pub fn message_list(&self, peer: String) -> Result<Vec<MessageInfo>, CoreError> {
        let messages = self.app.chat_messages(contact_id(&peer)?)?;
        Ok(messages.into_iter().map(MessageInfo::from).collect())
    }

    /// Writes `text`, without spaces at both ends, to `peer` and returns the
    /// id of the message; a round to send it is asked for at once.
    /// `message_text` unless the text has 1 to 4000 characters,
    /// `no_such_contact` unless the server lists `peer`; then nothing is
    /// stored. Call it off the main thread.
    pub fn message_send(&self, peer: String, text: String) -> Result<String, CoreError> {
        Ok(self
            .app
            .send_message(contact_id(&peer)?, &text)?
            .to_string())
    }

    /// The conversation with `peer` is read, also on the other devices of the
    /// account. Call it off the main thread.
    pub fn message_mark_read(&self, peer: String) -> Result<(), CoreError> {
        Ok(self.app.mark_chat_read(contact_id(&peer)?)?)
    }

    /// Deletes a message for the open account, on all its devices; the other
    /// member keeps theirs. Call it off the main thread.
    pub fn message_delete(&self, id: String) -> Result<(), CoreError> {
        Ok(self.app.delete_message(message_id(&id)?)?)
    }

    /// Deletes every message of the conversation with `peer` for the open
    /// account, as `message_delete` does. Call it off the main thread.
    pub fn message_clear(&self, peer: String) -> Result<(), CoreError> {
        Ok(self.app.clear_chat(contact_id(&peer)?)?)
    }

    /// Sends one's own message again that the server refused; any other stays
    /// as it is. Call it off the main thread.
    pub fn message_retry(&self, id: String) -> Result<(), CoreError> {
        Ok(self.app.retry_message(message_id(&id)?)?)
    }

    /// How many messages of others the open account has not read. Call it off
    /// the main thread.
    pub fn message_unread(&self) -> Result<u32, CoreError> {
        Ok(self.app.unread_messages()?)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    use core_app::testing::{SyncTiming, set_sync_timing};
    use zerogrid_server::testing::RunningServer;

    use super::message_text_ok;
    use crate::account::tests::{Dir, PASSWORD, invite, open, server};
    use crate::{CoreApp, CoreListener, GuidanceInfo, LiveInfo, RecordingInfo, SyncInfo};

    const WAIT: Duration = Duration::from_secs(10);

    /// Waits until `done` holds, at most `WAIT`.
    pub(crate) fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
        let start = Instant::now();
        while !done() {
            assert!(start.elapsed() < WAIT, "waited in vain for: {what}");
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// A round soon after a change, without the watcher.
    pub(crate) fn quick(app: &CoreApp) {
        set_sync_timing(
            &app.app,
            SyncTiming {
                after_change: Duration::from_millis(50),
                watch_wait: Duration::ZERO,
                ..SyncTiming::default()
            },
        );
    }

    /// A whole round of `app`, started now.
    pub(crate) fn round(app: &CoreApp) {
        let before = app.sync_status().unwrap().last_ok_ms;
        std::thread::sleep(Duration::from_millis(5));
        app.sync_now();
        wait_until("a round", || {
            app.sync_status().unwrap().last_ok_ms != before
        });
    }

    /// Counts what the core tells of messages and of the positions of others,
    /// and notes what it tells of the own live position.
    #[derive(Default)]
    pub(crate) struct Counting {
        messages: AtomicUsize,
        positions: AtomicUsize,
        live: Mutex<Vec<(Option<LiveInfo>, String)>>,
    }

    impl Counting {
        pub(crate) fn heard(&self) -> usize {
            self.messages.load(Ordering::SeqCst)
        }

        pub(crate) fn positions(&self) -> usize {
            self.positions.load(Ordering::SeqCst)
        }

        pub(crate) fn live(&self) -> Vec<(Option<LiveInfo>, String)> {
            self.live.lock().unwrap().clone()
        }
    }

    impl CoreListener for Counting {
        fn on_error(&self, _message: String) {}
        fn on_region_progress(&self, _region: String, _done: u64, _total: u64) {}
        fn on_recording(&self, _status: RecordingInfo) {}
        fn on_guidance(&self, _status: Option<GuidanceInfo>) {}
        fn on_sync(&self, _status: SyncInfo) {}
        fn on_tours_changed(&self, _tracks: Vec<String>) {}
        fn on_routes_changed(&self, _routes: Vec<String>) {}
        fn on_pack_changed(&self) {}
        fn on_messages_changed(&self) {
            self.messages.fetch_add(1, Ordering::SeqCst);
        }
        fn on_live(&self, status: Option<LiveInfo>, ended: String) {
            self.live.lock().unwrap().push((status, ended));
        }
        fn on_live_positions(&self) {
            self.positions.fetch_add(1, Ordering::SeqCst);
        }
        fn on_body_changed(&self) {}
    }

    pub(crate) fn open_with(data: &Path, listener: Arc<dyn CoreListener>) -> Arc<CoreApp> {
        CoreApp::open(data.display().to_string(), listener).unwrap()
    }

    /// alex and kim at the same server, each in the other's contacts.
    pub(crate) struct Pair {
        pub(crate) _dir: Dir,
        pub(crate) server: RunningServer,
        pub(crate) alex: Arc<CoreApp>,
        pub(crate) kim: Arc<CoreApp>,
        pub(crate) alex_id: String,
        pub(crate) kim_id: String,
        pub(crate) heard: Arc<Counting>,
        /// What alex was told; `heard` is kim's.
        pub(crate) alex_heard: Arc<Counting>,
    }

    /// Signed in, not in the foreground yet.
    pub(crate) fn signed_in(server: &RunningServer, app: &CoreApp, login: &str) {
        app.set_server_source(server.url.clone()).unwrap();
        let invite = invite(server, login);
        app.account_redeem_invite(invite, PASSWORD.into(), "Phone".into(), false)
            .unwrap();
    }

    /// The id of `name` among the contacts of `app`, once it is listed there.
    fn contact(app: &CoreApp, name: &str) -> String {
        let mut id = String::new();
        wait_until(&format!("{name} among the contacts"), || {
            let contacts = app.message_contacts().unwrap();
            match contacts.iter().find(|c| c.name == name && c.listed) {
                Some(c) => {
                    id = c.id.clone();
                    true
                }
                None => false,
            }
        });
        id
    }

    /// Both with a first round behind them; `timing` is set before it.
    fn pair_with(name: &str, timing: impl Fn(&CoreApp)) -> Pair {
        let dir = Dir::new(name);
        let server = server(&dir.sub("server"));
        let alex_heard = Arc::new(Counting::default());
        let alex = open_with(&dir.sub("alex"), alex_heard.clone());
        let heard = Arc::new(Counting::default());
        let kim = open_with(&dir.sub("kim"), heard.clone());
        timing(&alex);
        timing(&kim);
        signed_in(&server, &alex, "alex");
        signed_in(&server, &kim, "kim");
        alex.sync_resume(true);
        kim.sync_resume(true);
        let kim_id = contact(&alex, "Kim");
        let alex_id = contact(&kim, "Alex");
        Pair {
            _dir: dir,
            server,
            alex,
            kim,
            alex_id,
            kim_id,
            heard,
            alex_heard,
        }
    }

    pub(crate) fn pair(name: &str) -> Pair {
        pair_with(name, quick)
    }

    /// alex sent "Hallo", kim has it.
    fn delivered(name: &str) -> (Pair, String) {
        let p = pair(name);
        let id = p
            .alex
            .message_send(p.kim_id.clone(), " Hallo ".into())
            .unwrap();
        arrives(&p.kim, &p.alex_id, "Hallo");
        all_sent(&p.alex, &p.kim_id);
        (p, id)
    }

    /// Waits for rounds of `app` until the server's time of each of its
    /// messages to `peer` is there: they are `sent`.
    pub(crate) fn all_sent(app: &CoreApp, peer: &str) {
        wait_until("all sent", || {
            round(app);
            let messages = app.message_list(peer.into()).unwrap();
            messages.iter().all(|m| m.state == "sent")
        });
    }

    /// Waits for rounds of `app` until `text` is among the messages from `peer`.
    pub(crate) fn arrives(app: &CoreApp, peer: &str, text: &str) {
        wait_until(&format!("{text} arrived"), || {
            round(app);
            app.message_list(peer.into())
                .unwrap()
                .iter()
                .any(|m| m.text == text && !m.from_me)
        });
    }

    #[test]
    fn a_message_crosses_the_boundary() {
        let p = pair("msg-cross");
        assert_eq!(p.alex.message_contacts().unwrap().len(), 1);
        assert_eq!(p.kim.message_contacts().unwrap().len(), 1);

        p.alex.sync_pause();
        let id = p
            .alex
            .message_send(p.kim_id.clone(), "Hallo".into())
            .unwrap();
        let mine = p.alex.message_list(p.kim_id.clone()).unwrap();
        assert_eq!(mine.len(), 1);
        assert_eq!(mine[0].id, id);
        assert!(mine[0].from_me);
        assert_eq!(mine[0].text, "Hallo");
        assert_eq!(mine[0].state, "pending");
        assert_eq!(mine[0].reason, "");
        assert!(mine[0].sent_at_ms > 0);

        p.alex.sync_resume(true);
        arrives(&p.kim, &p.alex_id, "Hallo");
        let theirs = p.kim.message_list(p.alex_id.clone()).unwrap();
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].id, id);
        assert!(!theirs[0].from_me);
        assert_eq!(theirs[0].state, "sent");
        assert_eq!(theirs[0].reason, "");
        assert_eq!(p.kim.message_unread().unwrap(), 1);
        let chats = p.kim.message_chats().unwrap();
        assert_eq!(chats.len(), 1);
        assert_eq!(chats[0].peer, p.alex_id);
        assert_eq!(chats[0].name, "Alex");
        assert_eq!(chats[0].last_text, "Hallo");
        assert_eq!(chats[0].last_at_ms, mine[0].sent_at_ms);
        assert!(!chats[0].last_from_me);
        assert_eq!(chats[0].unread, 1);

        all_sent(&p.alex, &p.kim_id);
        let chats = p.alex.message_chats().unwrap();
        assert_eq!(chats[0].name, "Kim");
        assert!(chats[0].last_from_me);
        assert_eq!(chats[0].unread, 0);
    }

    #[test]
    fn reading_clears_the_count() {
        let (p, _) = delivered("msg-read");
        assert_eq!(p.kim.message_unread().unwrap(), 1);
        p.kim.message_mark_read(p.alex_id.clone()).unwrap();
        assert_eq!(p.kim.message_unread().unwrap(), 0);
        assert_eq!(p.kim.message_chats().unwrap()[0].unread, 0);
        p.kim.message_mark_read(p.alex_id.clone()).unwrap();
        assert_eq!(p.kim.message_unread().unwrap(), 0);
        assert_eq!(p.kim.message_list(p.alex_id.clone()).unwrap().len(), 1);
    }

    #[test]
    fn deleting_and_clearing_are_mine() {
        let (p, id) = delivered("msg-delete");
        p.kim.message_delete(id).unwrap();
        assert!(p.kim.message_list(p.alex_id.clone()).unwrap().is_empty());
        assert!(p.kim.message_chats().unwrap().is_empty());
        round(&p.kim);
        round(&p.alex);
        assert_eq!(p.alex.message_list(p.kim_id.clone()).unwrap().len(), 1);
        assert_eq!(p.alex.message_chats().unwrap().len(), 1);

        p.alex
            .message_send(p.kim_id.clone(), "Noch eins".into())
            .unwrap();
        arrives(&p.kim, &p.alex_id, "Noch eins");
        p.alex.message_clear(p.kim_id.clone()).unwrap();
        assert!(p.alex.message_list(p.kim_id.clone()).unwrap().is_empty());
        assert!(p.alex.message_chats().unwrap().is_empty());
        round(&p.alex);
        round(&p.kim);
        let theirs = p.kim.message_list(p.alex_id.clone()).unwrap();
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].text, "Noch eins");
        assert_eq!(p.kim.message_chats().unwrap().len(), 1);
    }

    #[test]
    fn a_refused_message_says_why_and_can_be_retried() {
        let p = pair("msg-refused");
        // kim stays away while the server does not let them in.
        p.kim.sync_pause();
        let accounts = p.server.accounts().unwrap();
        accounts.set_disabled("kim", true).unwrap();

        let id = p
            .alex
            .message_send(p.kim_id.clone(), "Hallo".into())
            .unwrap();
        wait_until("Hallo refused", || {
            p.alex.message_list(p.kim_id.clone()).unwrap()[0].state == "failed"
        });
        let mine = p.alex.message_list(p.kim_id.clone()).unwrap();
        assert_eq!(mine[0].reason, "no_recipient");

        accounts.set_disabled("kim", false).unwrap();
        p.alex.message_retry(id.clone()).unwrap();
        all_sent(&p.alex, &p.kim_id);
        let mine = p.alex.message_list(p.kim_id.clone()).unwrap();
        assert_eq!(mine[0].reason, "");
        p.kim.sync_resume(true);
        arrives(&p.kim, &p.alex_id, "Hallo");
        assert_eq!(p.kim.message_list(p.alex_id.clone()).unwrap()[0].id, id);
    }

    #[test]
    fn errors_keep_their_codes() {
        let dir = Dir::new("msg-errors");
        let server = server(&dir.sub("server"));
        let app = open(&dir.sub("app"));
        let peer = uuid::Uuid::now_v7().to_string();

        // Without an account: nothing to read, nothing to write.
        let error = app.message_send(peer.clone(), "Hallo".into()).unwrap_err();
        assert_eq!(error.code(), "not_signed_in");
        assert!(app.message_contacts().unwrap().is_empty());
        assert!(app.message_chats().unwrap().is_empty());
        assert!(app.message_list(peer.clone()).unwrap().is_empty());
        assert_eq!(app.message_unread().unwrap(), 0);

        signed_in(&server, &app, "alex");
        let code = |text: String| {
            app.message_send(peer.clone(), text)
                .unwrap_err()
                .code()
                .to_owned()
        };
        assert_eq!(code(String::new()), "message_text");
        assert_eq!(code(" \n ".into()), "message_text");
        assert_eq!(code("a".repeat(4001)), "message_text");
        assert_eq!(code("Hallo".into()), "no_such_contact");

        let error = app.message_send("x".into(), "Hallo".into()).unwrap_err();
        assert_eq!(error.code(), "contact_id");
        assert_eq!(
            app.message_list("x".into()).unwrap_err().code(),
            "contact_id"
        );
        assert_eq!(
            app.message_mark_read("x".into()).unwrap_err().code(),
            "contact_id"
        );
        assert_eq!(
            app.message_clear("x".into()).unwrap_err().code(),
            "contact_id"
        );
        assert_eq!(
            app.message_delete("x".into()).unwrap_err().code(),
            "message_id"
        );
        assert_eq!(
            app.message_retry("x".into()).unwrap_err().code(),
            "message_id"
        );

        assert!(app.message_chats().unwrap().is_empty());
        assert!(app.message_list(peer).unwrap().is_empty());
        assert_eq!(app.account_unsynced().unwrap().messages, 0);
    }

    #[test]
    fn the_text_rule_is_the_cores() {
        assert!(!message_text_ok(String::new(), false));
        assert!(!message_text_ok("  \n".into(), false));
        assert!(message_text_ok("  hi  ".into(), false));
        assert!(message_text_ok("😀".repeat(4000), false));
        assert!(!message_text_ok("ä".repeat(4001), false));
        // An attachment may go without text, but not with too much.
        assert!(message_text_ok(String::new(), true));
        assert!(message_text_ok(" \n ".into(), true));
        assert!(!message_text_ok("ä".repeat(4001), true));
    }

    #[test]
    fn the_listener_hears_of_messages() {
        let p = pair("msg-listener");
        // The first round brought the contacts.
        round(&p.kim);
        let before = p.heard.heard();
        p.alex
            .message_send(p.kim_id.clone(), "Hallo".into())
            .unwrap();
        arrives(&p.kim, &p.alex_id, "Hallo");
        let after = p.heard.heard();
        assert!(after > before, "{before} -> {after}");
        round(&p.kim);
        round(&p.kim);
        assert_eq!(p.heard.heard(), after);
    }

    #[test]
    fn a_message_arrives_in_the_foreground_without_a_round() {
        let p = pair_with("msg-watch", |app| {
            set_sync_timing(
                &app.app,
                SyncTiming {
                    regular: Duration::from_secs(600),
                    after_change: Duration::from_millis(50),
                    watch_wait: Duration::from_secs(2),
                    ..SyncTiming::default()
                },
            );
        });
        let has = |text: &str| {
            p.kim
                .message_list(p.alex_id.clone())
                .unwrap()
                .iter()
                .any(|m| m.text == text)
        };
        let start = Instant::now();
        p.alex
            .message_send(p.kim_id.clone(), "eins".into())
            .unwrap();
        while !has("eins") {
            assert!(start.elapsed() < Duration::from_secs(6), "eins not there");
            std::thread::sleep(Duration::from_millis(20));
        }

        p.kim.sync_pause();
        p.alex
            .message_send(p.kim_id.clone(), "zwei".into())
            .unwrap();
        wait_until("zwei sent", || {
            p.alex
                .message_list(p.kim_id.clone())
                .unwrap()
                .iter()
                .all(|m| m.state == "sent")
        });
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(4) {
            assert!(!has("zwei"), "zwei came while paused");
            std::thread::sleep(Duration::from_millis(50));
        }
        p.kim.sync_resume(true);
        wait_until("zwei after resuming", || has("zwei"));
    }

    #[test]
    fn unsynced_counts_messages() {
        let p = pair("msg-unsynced");
        p.alex.sync_pause();
        assert_eq!(p.alex.account_unsynced().unwrap().messages, 0);
        p.alex
            .message_send(p.kim_id.clone(), "Hallo".into())
            .unwrap();
        assert_eq!(p.alex.account_unsynced().unwrap().messages, 1);
    }
}
