import Combine
import Foundation

/// What can go with a message. A route and a tour are named by their id.
enum MessageAttachment: Equatable {
    case picture(URL)
    case point(PointInput)
    case route(String)
    case tour(String, withMedia: Bool)
}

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
    /// peer, what goes along, text (may be empty); how many photos and notes of a
    /// tour could not go along. The file of a picture stays where it is.
    var attach: (String, MessageAttachment, String) throws -> UInt32
    /// id of a message or of a part of one; nil unless its file is here
    var file: (String) -> URL?
    /// id, also over mobile data
    var fetch: (String, Bool) throws -> Void
    /// id
    var tour: (String) throws -> TourPreviewInfo
    /// id
    var route: (String) throws -> PlanResult
    /// id
    var takeOver: (String) throws -> TakenOverInfo
    /// Whether the core would send this text, alone or (true) with an attachment.
    var textOk: (String, Bool) -> Bool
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
            attach: { try Self.attach(core, peer: $0, $1, text: $2) },
            file: { core.messageFile(id: $0).map { URL(fileURLWithPath: $0) } },
            fetch: { try core.messageFetch(id: $0, force: $1) },
            tour: { try core.messageTour(id: $0) },
            route: { try core.messageRoute(id: $0) },
            takeOver: { try core.messageTakeOver(id: $0) },
            textOk: { messageTextOk(text: $0, hasAttachment: $1) })
    }

    private static func attach(
        _ core: CoreApp, peer: String, _ attachment: MessageAttachment, text: String
    ) throws -> UInt32 {
        switch attachment {
        case .picture(let url):
            let picture = try PictureFile.prepare(url, full: core.messageFullPictures())
            // The core keeps a copy; without the switch `url` itself is none of ours to delete.
            defer {
                if picture.temporary { try? FileManager.default.removeItem(at: picture.url) }
            }
            _ = try core.messageSendPicture(
                peer: peer, path: picture.url.path, width: picture.width, height: picture.height, text: text)
        case .point(let point):
            _ = try core.messageSendPoint(peer: peer, point: point, text: text)
        case .route(let id):
            _ = try core.messageSendRoute(peer: peer, route: id, text: text)
        case .tour(let id, let withMedia):
            return try core.messageSendTour(peer: peer, track: id, withMedia: withMedia, text: text).leftOut
        }
        return 0
    }
}

/// A notice of a new message in a conversation that is not on screen.
struct MessageHint: Equatable {
    let peer: String
    let text: String
}

/// What came with a message, opened to be looked at.
struct MessageLook: Identifiable {
    enum Content: Equatable {
        /// All there is to it stands in the message.
        case point
        case route(PlanResult)
        case tour(TourPreviewInfo)
    }

    /// As the core gave it last.
    var message: MessageInfo
    let content: Content

    var id: String { message.id }
}

/// The state of the message pages: contacts, conversations, the unread count
/// and the one open conversation. The core decides everything (what can be
/// sent, the order, what is unread); this only shows its answers. The core's
/// calls run one after another on a serial queue, never on the main thread.
@MainActor
final class MessagesController: ObservableObject {
    /// What is to happen with a message once its file is here.
    enum Wish {
        case look, take
    }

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
    /// The account changed or its access ended: the pages close; `acknowledgeClosed()` once they did.
    @Published private(set) var closed = false
    /// Rises each time a failed send put its text back into a draft, so that the
    /// page reads the draft again even when the error text is the same as before.
    @Published private(set) var restored = 0
    /// Attachments are being sent; until then no others can be.
    @Published private(set) var attaching = false {
        didSet { if attaching != oldValue { sending += attaching ? 1 : -1 } }
    }
    /// What was asked for and waits for its file, by the id of the message.
    @Published private(set) var wishes: [String: Wish] = [:]
    /// What is looked at; the page sets it to nil when it closes.
    @Published var showing: MessageLook?

    /// A tour or route became one's own, or got more photos and notes.
    var onTaken: ((TakenOverInfo) -> Void)?

    /// Attachments are being sent, here or from a sheet, or no more.
    var onSending: ((Bool) -> Void)?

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
    /// The wishes whose fetch did not return yet: until then a read shows the state before it.
    private var fetching: Set<String> = []
    /// What is being carried out, so that a second tap does not do it twice.
    private var running: Set<Run> = []
    /// How many send attachments: the open conversation and the sheets.
    private var sending = 0 {
        didSet { if (sending > 0) != (oldValue > 0) { onSending?(sending > 0) } }
    }
    /// Changes with every hint, so that only the last one's timer removes it.
    private var hintNumber = 0

    private struct Run: Hashable {
        let id: String
        let wish: Wish
        let session: Int
    }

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
        calls.textOk(text, false)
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
            dropWishes()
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
        dropWishes()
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
        guard calls.textOk(text, false) else { return }
        drafts[peer] = ""
        let account = account
        let calls = calls
        queue.async {
            let result = Result { try calls.send(peer, text) }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                if case .failure(let error) = result {
                    self.putBack(text, for: peer)
                    self.message = MessageTexts.error(error)
                }
                self.refresh()
            }
        }
    }

    /// Sends `list` to the open conversation, one after another; the draft goes
    /// with the first and is empty at once. The first failure ends it: `done` gets
    /// what was not sent, that one and all after it. Does nothing, and answers
    /// nothing, while others are being sent; after a change of account `done` does
    /// not come.
    func attach(_ list: [MessageAttachment], done: @escaping (_ notSent: [MessageAttachment]) -> Void) {
        guard !attaching else { return }
        guard let peer = openPeer, !list.isEmpty else {
            done(list)
            return
        }
        let text = draft(for: peer)
        drafts[peer] = ""
        attaching = true
        attachFirst(of: list, text: text, to: peer, leftOut: 0, done: done)
    }

    private func attachFirst(
        of list: [MessageAttachment], text: String, to peer: String, leftOut: UInt32,
        done: @escaping ([MessageAttachment]) -> Void
    ) {
        guard let first = list.first else {
            attaching = false
            if let leftOut = MessageTexts.leftOut(leftOut) { message = leftOut }
            done([])
            return
        }
        let account = account
        let calls = calls
        queue.async {
            let result = Result { try calls.attach(peer, first, text) }
            DispatchQueue.main.async {
                guard account == self.account else { return }
                // Before the next one goes, so that each shows as soon as it is sent.
                self.refresh()
                switch result {
                case .success(let count):
                    self.attachFirst(
                        of: Array(list.dropFirst()), text: "", to: peer, leftOut: leftOut + count, done: done)
                case .failure(let error):
                    self.attaching = false
                    self.putBack(text, for: peer)
                    self.message = MessageTexts.error(error)
                    done(list)
                }
            }
        }
    }

    /// The controller of a sheet that sends `what` from anywhere in the app.
    func sendTo(_ what: SendWhat) -> SendToController {
        let controller = SendToController(what: what, calls: calls)
        controller.onSent = { [weak self] in self?.refresh() }
        controller.onSending = { [weak self] on in self?.sending += on ? 1 : -1 }
        return controller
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

    // MARK: - Attachments

    /// Opens what came with the message `id`, after fetching it if need be.
    func look(_ id: String) {
        ask(.look, of: id)
    }

    /// Makes the tour or route of the message `id` an own one, after fetching it if need be.
    func take(_ id: String) {
        ask(.take, of: id)
    }

    /// Fetches the files of a message, also over mobile data.
    func loadNow(_ id: String) {
        let calls = calls
        write { try calls.fetch(id, true) }
    }

    /// Fetches the picture of a message.
    func fetchImage(_ id: String) {
        let calls = calls
        write { try calls.fetch(id, false) }
    }

    /// The file of a picture, or of a part of a tour; nil unless it is here.
    func file(_ id: String) async -> URL? {
        let account = account
        let calls = calls
        let url = await withCheckedContinuation { continuation in
            queue.async { continuation.resume(returning: calls.file(id)) }
        }
        return account == self.account ? url : nil
    }

    // MARK: - From outside

    /// The core took or changed messages.
    func messagesChanged() {
        refresh()
    }

    /// A sync round ended: own messages and files that wait may have gone out.
    func settled() {
        guard openPeer != nil,
              messages.contains(where: { $0.fromMe && ($0.state == "pending" || $0.filesWaiting > 0) })
        else { return }
        readChat()
    }

    /// The account changed: nothing of the previous one shows, not even from a call that runs.
    func reset() {
        account += 1
        session += 1
        dropWishes()
        attaching = false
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

    /// The server ended the access: all closes as after a change of account. True only
    /// the first time, as each later round says the same; what opened since then stays.
    /// A read may have noticed it already: then only a conversation is left to close.
    func accessEnded() -> Bool {
        guard signedIn || openPeer != nil else { return false }
        reset()
        return true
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
        dropWishes()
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
            if let shown = showing?.id, let message = value.first(where: { $0.id == shown }) {
                showing?.message = message
            }
            grantWishes()
            if visible && value.contains(where: { !$0.fromMe }) { markRead(peer) }
        case .failure(let error):
            message = MessageTexts.error(error)
        }
    }

    /// A text that could not be sent is a draft again, before what was typed since.
    private func putBack(_ text: String, for peer: String) {
        guard !text.isEmpty else { return }
        let newer = draft(for: peer)
        drafts[peer] = newer.isEmpty ? text : "\(text)\n\(newer)"
        restored += 1
    }

    /// Where the file of `message` is, for what `wish` can open or take over; else nil.
    private static func file(of message: MessageInfo, for wish: Wish) -> String? {
        switch message.attachment {
        case .route(_, _, _, _, let file, _): return file
        case .tour(_, _, _, _, _, _, _, _, _, _, _, let file, _): return file
        case .point: return wish == .look ? "here" : nil
        case .image, .live, .call, .unknown, nil: return nil
        }
    }

    /// Does it at once if the file is here; if it is on its way or can be fetched,
    /// once it came (`grantWishes`). The last wish for a message counts.
    private func ask(_ wish: Wish, of id: String) {
        guard openPeer != nil, let message = messages.first(where: { $0.id == id }) else { return }
        switch Self.file(of: message, for: wish) {
        case "here":
            carryOut(wish, message)
        case "loading":
            wishes[id] = wish
        case "failed" where message.fromMe:
            // It could not be sent: there is nothing to fetch.
            break
        case "not_fetched", "failed":
            let asked = wishes.updateValue(wish, forKey: id) != nil
            if !asked { fetchWished(id) }
        default:
            break
        }
    }

    private func fetchWished(_ id: String) {
        fetching.insert(id)
        let account = account
        let session = session
        let calls = calls
        queue.async {
            let result = Result { try calls.fetch(id, false) }
            DispatchQueue.main.async {
                guard account == self.account, session == self.session else { return }
                self.fetching.remove(id)
                if case .failure(let error) = result {
                    self.wishes[id] = nil
                    self.message = MessageTexts.error(error)
                }
                self.readChat()
            }
        }
    }

    /// After a read: carries out, once, the wishes whose file is here now, and ends
    /// those whose message went or whose file does not come.
    private func grantWishes() {
        for (id, wish) in wishes {
            guard let message = messages.first(where: { $0.id == id }) else {
                wishes[id] = nil
                continue
            }
            switch Self.file(of: message, for: wish) {
            case "here":
                wishes[id] = nil
                carryOut(wish, message)
            case "loading":
                break
            default:
                if !fetching.contains(id) { wishes[id] = nil }
            }
        }
    }

    private func dropWishes() {
        wishes = [:]
        fetching = []
        showing = nil
    }

    private func carryOut(_ wish: Wish, _ message: MessageInfo) {
        let run = Run(id: message.id, wish: wish, session: session)
        guard running.insert(run).inserted else { return }
        switch wish {
        case .look: readLook(message, run)
        case .take: takeOver(run)
        }
    }

    /// Reads what came with `message` and shows it, if its conversation is still open.
    private func readLook(_ message: MessageInfo, _ run: Run) {
        let id = message.id
        let read: () throws -> MessageLook.Content
        let calls = calls
        switch message.attachment {
        case .route: read = { .route(try calls.route(id)) }
        case .tour: read = { .tour(try calls.tour(id)) }
        default:
            running.remove(run)
            showing = MessageLook(message: message, content: .point)
            return
        }
        queue.async {
            let result = Result { try read() }
            DispatchQueue.main.async {
                self.running.remove(run)
                guard run.session == self.session, let message = self.messages.first(where: { $0.id == id })
                else { return }
                switch result {
                case .success(let content): self.showing = MessageLook(message: message, content: content)
                case .failure(let error): self.message = MessageTexts.error(error)
                }
            }
        }
    }

    /// Takes over. `onTaken` hears of it also if the conversation closed meanwhile:
    /// the tour or route is there. The texts are only for the open conversation.
    private func takeOver(_ run: Run) {
        let account = account
        let calls = calls
        queue.async {
            let result = Result { try calls.takeOver(run.id) }
            DispatchQueue.main.async {
                self.running.remove(run)
                guard account == self.account else { return }
                let stillOpen = run.session == self.session
                switch result {
                case .success(let taken):
                    if stillOpen && taken.existed && taken.added == 0 && taken.missing > 0 {
                        self.message = MessageTexts.nothingNew
                    }
                    self.onTaken?(taken)
                case .failure(let error):
                    if stillOpen { self.message = MessageTexts.error(error) }
                }
                self.refresh()
            }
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
