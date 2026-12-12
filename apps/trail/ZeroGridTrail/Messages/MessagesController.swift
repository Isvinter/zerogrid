import Combine
import Foundation

/// The calls into the core that the message pages use, replaceable in tests.
/// Each runs on the controller's queue, never on the main thread, except
/// `textOk`, which only looks at a text.
struct MessageCalls {
    var signedIn: () -> Bool
    var contacts: () throws -> [MessageContact]
    var chats: () throws -> [ChatInfo]
    /// peer
    var list: (String) throws -> [MessageInfo]
    /// peer, text; the id of the new message
    var send: (String, String) throws -> String
    /// peer
    var markRead: (String) throws -> Void
    /// id
    var delete: (String) throws -> Void
    /// peer
    var clear: (String) throws -> Void
    /// id
    var retry: (String) throws -> Void
    var unread: () throws -> UInt32
    /// Whether the core would send this text.
    var textOk: (String) -> Bool
}

extension MessageCalls {
    init(core: CoreApp) {
        self.init(
            signedIn: { (try? core.accountStatus().state) == "signed_in" },
            contacts: { try core.messageContacts() },
            chats: { try core.messageChats() },
            list: { try core.messageList(peer: $0) },
            send: { try core.messageSend(peer: $0, text: $1) },
            markRead: { try core.messageMarkRead(peer: $0) },
            delete: { try core.messageDelete(id: $0) },
            clear: { try core.messageClear(peer: $0) },
            retry: { try core.messageRetry(id: $0) },
            unread: { try core.messageUnread() },
            textOk: { messageTextOk(text: $0) })
    }
}

/// A notice of a new message in a conversation that is not on screen.
struct MessageHint: Equatable {
    let peer: String
    let text: String
}

/// The state of the message pages: contacts, conversations, the unread count
/// and the one open conversation. The core decides everything (what can be
/// sent, the order, what is unread); this only shows its answers. The core's
/// calls run one after another on a serial queue, never on the main thread.
@MainActor
final class MessagesController: ObservableObject {
    /// How long a hint stays.
    static var hintSeconds: Double = 8

    @Published private(set) var signedIn = false
    @Published private(set) var contacts: [MessageContact] = []
    @Published private(set) var chats: [ChatInfo] = []
    @Published private(set) var unread: UInt32 = 0
    /// The conversation that is open, nil on the list.
    @Published private(set) var openPeer: String?
    /// The messages of the open conversation, in the core's order. They stay after
    /// it closes, for its page while it slides away, until another one opens;
    /// `messages(of:)` gives them only to their own conversation.
    @Published private(set) var messages: [MessageInfo] = []
    /// The peer whose messages `messages` holds; nil when it holds none.
    private var messagesPeer: String?
    @Published private(set) var hint: MessageHint?
    /// An error for the page in front; `clearMessage()` once shown.
    @Published private(set) var message: String?
    /// The account changed: the pages close; `acknowledgeClosed()` once they did.
    @Published private(set) var closed = false
    /// Rises each time a failed send put its text back into a draft, so that the
    /// page reads the draft again even when the error text is the same as before.
    @Published private(set) var restored = 0

    private let calls: MessageCalls
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.messages", qos: .userInitiated)
    /// Changes with the account: an answer asked for before belongs to the previous one.
    private var account = 0
    /// Changes whenever another conversation opens or the open one closes.
    private var session = 0
    /// The drafts per peer, as long as the app runs.
    private var drafts: [String: String] = [:]
    private var pagesShown = false
    private var appActive = false
    /// The unread count per conversation at the previous read of the conversations;
    /// nil before the first read since start or `reset()`.
    private var previousUnread: [String: UInt32]?
    /// Changes with every hint, so that only the last one's timer removes it.
    private var hintNumber = 0

    init(calls: MessageCalls) {
        self.calls = calls
    }

    convenience init(core: CoreApp) {
        self.init(calls: MessageCalls(core: core))
    }

    // MARK: - Drafts

    func draft(for peer: String) -> String {
        drafts[peer] ?? ""
    }

    func setDraft(_ text: String, for peer: String) {
        drafts[peer] = text
    }

    func canSend(_ text: String) -> Bool {
        calls.textOk(text)
    }

    /// The name of `peer`, from the contacts or else its conversation.
    func name(of peer: String) -> String {
        let name = contacts.first { $0.id == peer }?.name ?? chats.first { $0.peer == peer }?.name ?? ""
        return MessageTexts.name(name)
    }

    /// Whether one can write to `peer`.
    func canWrite(to peer: String) -> Bool {
        MessageTexts.canWrite(peer: peer, contacts: contacts)
    }

    /// The messages of the conversation with `peer`: the open one's, or the
    /// closed one's while nothing else opened; empty for any other peer.
    func messages(of peer: String) -> [MessageInfo] {
        messagesPeer == peer ? messages : []
    }

    // MARK: - Reading

    /// Reads the account, the contacts, the conversations, the count and the open conversation.
    func refresh() {
        let account = account
        let session = session
        let peer = openPeer
        let calls = calls
        queue.async {
            guard calls.signedIn() else {
                DispatchQueue.main.async { self.signedOut(account: account) }
                return
            }
            let contacts = Result { try calls.contacts() }
            let chats = Result { try calls.chats() }
            let unread = Result { try calls.unread() }
            let list = peer.map { peer in Result { try calls.list(peer) } }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                self.signedIn = true
                switch contacts {
                case .success(let value): self.contacts = value
                case .failure(let error): self.message = MessageTexts.error(error)
                }
                self.chatsRead(chats, unread)
                if let peer, let list { self.chatRead(list, peer: peer, session: session) }
            }
        }
    }

    /// Opens the conversation with `peer` and reads it.
    func open(peer: String) {
        if openPeer != peer {
            session += 1
            openPeer = peer
            messages = []
            messagesPeer = peer
        }
        if hint?.peer == peer { removeHint() }
        readChat()
    }

    /// Closes the open conversation; its messages stay for its page (see `messages`).
    func closeChat() {
        session += 1
        openPeer = nil
    }

    // MARK: - Visibility

    /// The message pages are in front.
    func setPagesShown(_ shown: Bool) {
        let was = visible
        pagesShown = shown
        if !was && visible { readChat() }
    }

    func setAppActive(_ active: Bool) {
        let was = visible
        appActive = active
        if !was && visible { readChat() }
    }

    /// The open conversation can be seen: its messages count as read.
    private var visible: Bool { openPeer != nil && pagesShown && appActive }

    // MARK: - Writing

    /// Sends the draft of the open conversation; the draft is empty at once.
    func send() {
        guard let peer = openPeer else { return }
        let text = draft(for: peer)
        guard calls.textOk(text) else { return }
        drafts[peer] = ""
        let account = account
        let calls = calls
        queue.async {
            let result = Result { try calls.send(peer, text) }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                if case .failure(let error) = result {
                    if self.draft(for: peer).isEmpty {
                        self.drafts[peer] = text
                        self.restored += 1
                    }
                    self.message = MessageTexts.error(error)
                }
                self.refresh()
            }
        }
    }

    /// Deletes one message on this device.
    func delete(_ id: String) {
        let calls = calls
        write { try calls.delete(id) }
    }

    /// Sends a message that failed again.
    func retry(_ id: String) {
        let calls = calls
        write { try calls.retry(id) }
    }

    /// Deletes all messages of the open conversation on this device and closes it.
    func clear() {
        guard let peer = openPeer else { return }
        let calls = calls
        write({ try calls.clear(peer) }) {
            if self.openPeer == peer { self.closeChat() }
        }
    }

    // MARK: - From outside

    /// The core took or changed messages.
    func messagesChanged() {
        refresh()
    }

    /// A sync round ended: own messages that wait may have gone out.
    func settled() {
        guard openPeer != nil, messages.contains(where: { $0.fromMe && $0.state == "pending" }) else { return }
        readChat()
    }

    /// The account changed: nothing of the previous one shows, not even from a call that runs.
    func reset() {
        account += 1
        session += 1
        signedIn = false
        contacts = []
        chats = []
        unread = 0
        openPeer = nil
        messages = []
        messagesPeer = nil
        drafts = [:]
        message = nil
        previousUnread = nil
        removeHint()
        closed = true
        refresh()
    }

    /// The pages closed after `closed`.
    func acknowledgeClosed() {
        closed = false
    }

    /// The hint was tapped: the peer to open, and the hint is gone.
    func tappedHint() -> String? {
        let peer = hint?.peer
        removeHint()
        return peer
    }

    func dismissHint() {
        removeHint()
    }

    func clearMessage() {
        message = nil
    }

    // MARK: - Private

    private func signedOut(account: Int) {
        guard account == self.account else { return }
        signedIn = false
        contacts = []
        chats = []
        unread = 0
        messages = []
        messagesPeer = nil
    }

    private func readChat() {
        guard let peer = openPeer else { return }
        let session = session
        let account = account
        let calls = calls
        queue.async {
            let list = Result { try calls.list(peer) }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                self.chatRead(list, peer: peer, session: session)
            }
        }
    }

    /// Shows the messages of the open conversation; if it can be seen and has
    /// messages of the other, the core marks them read and the count is read again.
    private func chatRead(_ list: Result<[MessageInfo], Error>, peer: String, session: Int) {
        guard session == self.session, peer == openPeer else { return }
        switch list {
        case .success(let value):
            messages = value
            // Also after a read of the account failed in between, which dropped them.
            messagesPeer = peer
            if visible && value.contains(where: { !$0.fromMe }) { markRead(peer) }
        case .failure(let error):
            message = MessageTexts.error(error)
        }
    }

    private func markRead(_ peer: String) {
        let account = account
        let calls = calls
        queue.async {
            let marked = Result { try calls.markRead(peer) }
            let chats = Result { try calls.chats() }
            let unread = Result { try calls.unread() }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                if case .failure(let error) = marked { self.message = MessageTexts.error(error) }
                self.chatsRead(chats, unread)
            }
        }
    }

    private func chatsRead(_ chats: Result<[ChatInfo], Error>, _ unread: Result<UInt32, Error>) {
        switch chats {
        case .success(let value):
            self.chats = value
            updateHint(value)
        case .failure(let error):
            message = MessageTexts.error(error)
        }
        switch unread {
        case .success(let value): self.unread = value
        case .failure(let error): message = MessageTexts.error(error)
        }
    }

    /// The conversation with the latest message among those whose unread count
    /// rose since the previous read gets a hint, unless it can be seen. The first
    /// read since start or `reset()` only takes the counts. A hint whose
    /// conversation has nothing unread any more (read here or on another device)
    /// goes at once.
    private func updateHint(_ chats: [ChatInfo]) {
        let now = Dictionary(chats.map { ($0.peer, $0.unread) }, uniquingKeysWith: { first, _ in first })
        defer { previousUnread = now }
        if let shown = hint, (now[shown.peer] ?? 0) == 0 { removeHint() }
        guard let previous = previousUnread else { return }
        let rose = chats.filter { chat in
            chat.unread > (previous[chat.peer] ?? 0) && !(visible && chat.peer == openPeer)
        }
        guard let chat = rose.max(by: { $0.lastAtMs < $1.lastAtMs }) else { return }
        showHint(MessageHint(peer: chat.peer, text: MessageTexts.hint(chat)))
    }

    private func showHint(_ hint: MessageHint) {
        hintNumber += 1
        let number = hintNumber
        self.hint = hint
        DispatchQueue.main.asyncAfter(deadline: .now() + Self.hintSeconds) { [weak self] in
            guard let self, number == self.hintNumber else { return }
            self.hint = nil
        }
    }

    private func removeHint() {
        hintNumber += 1
        hint = nil
    }

    /// Runs a write on the queue, then reads everything again; `done` runs after a success.
    private func write(_ work: @escaping () throws -> Void, done: (() -> Void)? = nil) {
        let account = account
        let queue = queue
        queue.async {
            let result = Result { try work() }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                switch result {
                case .success: done?()
                case .failure(let error): self.message = MessageTexts.error(error)
                }
                self.refresh()
            }
        }
    }
}
