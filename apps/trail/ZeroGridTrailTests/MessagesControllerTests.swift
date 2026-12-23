import XCTest
@testable import ZeroGridTrail

private extension MessageInfo {
    /// A message without an attachment.
    init(id: String, fromMe: Bool, text: String, sentAtMs: Int64, state: String, reason: String) {
        self.init(
            id: id, fromMe: fromMe, text: text, attachment: nil, sentAtMs: sentAtMs, state: state, reason: reason,
            filesWaiting: 0)
    }

    /// A message that carries something.
    init(id: String, fromMe: Bool = false, _ attachment: AttachmentInfo, filesWaiting: UInt32 = 0) {
        self.init(
            id: id, fromMe: fromMe, text: "", attachment: attachment, sentAtMs: 3_000, state: "sent", reason: "",
            filesWaiting: filesWaiting)
    }
}

private extension ChatInfo {
    init(peer: String, name: String, lastText: String, lastAtMs: Int64, lastFromMe: Bool, unread: UInt32) {
        self.init(
            peer: peer, name: name, lastText: lastText, lastAttachment: nil, lastAtMs: lastAtMs,
            lastFromMe: lastFromMe, unread: unread)
    }
}

private extension AttachmentInfo {
    static func route(_ file: String) -> AttachmentInfo {
        .route(name: "Runde", profile: "hike", distanceM: 4_000, ascentM: nil, file: file, taken: nil)
    }

    static func tour(_ file: String) -> AttachmentInfo {
        .tour(
            name: "Risserkogel", activity: "hike", startedMs: nil, distanceM: nil, ascentM: nil, photos: 0, notes: 0,
            parts: 0, partsHere: 0, missing: 0, canAdd: 0, file: file, taken: nil)
    }

    static let hut = AttachmentInfo.point(lat: 47.5, lon: 11.5, name: "Hütte", address: nil)

    /// The same with its file in another state.
    func with(file: String) -> AttachmentInfo {
        switch self {
        case .route: return .route(file)
        case .tour: return .tour(file)
        default: return self
        }
    }
}

/// A stand-in for the core's message calls: a small store the test fills.
/// Every call is logged by name (with its arguments); a held call has taken
/// its answer already and waits for `release` on its own thread, so that the
/// test decides when it returns. `unread` is the sum of the conversations'.
private final class FakeMessageCore: @unchecked Sendable {
    private let lock = NSLock()
    private var _log: [String] = []
    private var gates: [(name: String, gate: DispatchSemaphore, claimed: Bool)] = []
    private var failures: [String: Error] = [:]
    private var _signedIn = true
    private var _contacts: [MessageContact] = []
    private var _chats: [ChatInfo] = []
    private var _lists: [String: [MessageInfo]] = [:]
    private var next = 1
    private var _leftOut: UInt32 = 0
    private var _taken = TakenOverInfo(item: "t1", kind: "tour", added: 0, missing: 0, existed: false)

    static let preview = TourPreviewInfo(name: "Risserkogel", activity: "hike", segments: [], media: [])
    static let plan = PlanResult(
        request: PlanInput(waypoints: [], legs: [], stageEnds: []), legs: [], elevation: [], stages: [],
        total: PlanTotals(
            distanceM: 4_000, ascentM: nil, descentM: nil, timeS: nil, minEleM: nil, maxEleM: nil, failedLegs: 0))

    var log: [String] { lock.withLock { _log } }
    var signedIn: Bool {
        get { lock.withLock { _signedIn } }
        set { lock.withLock { _signedIn = newValue } }
    }
    var contacts: [MessageContact] {
        get { lock.withLock { _contacts } }
        set { lock.withLock { _contacts = newValue } }
    }
    var chats: [ChatInfo] {
        get { lock.withLock { _chats } }
        set { lock.withLock { _chats = newValue } }
    }
    var lists: [String: [MessageInfo]] {
        get { lock.withLock { _lists } }
        set { lock.withLock { _lists = newValue } }
    }

    /// How many photos and notes a sent tour leaves out.
    var leftOut: UInt32 {
        get { lock.withLock { _leftOut } }
        set { lock.withLock { _leftOut = newValue } }
    }
    /// What taking over answers.
    var taken: TakenOverInfo {
        get { lock.withLock { _taken } }
        set { lock.withLock { _taken = newValue } }
    }

    func count(_ prefix: String) -> Int { log.filter { $0.hasPrefix(prefix) }.count }

    /// The next call named `name` not held yet waits; the token releases it.
    func hold(_ name: String) -> Int {
        lock.withLock {
            gates.append((name, DispatchSemaphore(value: 0), false))
            return gates.count - 1
        }
    }
    func release(_ token: Int) { lock.withLock { gates[token].gate }.signal() }
    /// The next call named `name`, or with its arguments `name args`, throws this code.
    func fail(_ name: String, _ code: String) {
        lock.withLock { failures[name] = CoreError.Failed(code: code, message: "kaputt") }
    }

    /// Logs the call, takes its answer from the store, then waits if held.
    private func call<T>(_ name: String, _ args: String = "", _ work: () throws -> T) throws -> T {
        let (gate, result): (DispatchSemaphore?, Result<T, Error>) = lock.withLock {
            _log.append(args.isEmpty ? name : "\(name) \(args)")
            var gate: DispatchSemaphore?
            if let index = gates.firstIndex(where: { $0.name == name && !$0.claimed }) {
                gates[index].claimed = true
                gate = gates[index].gate
            }
            if let failure = failures.removeValue(forKey: name)
                ?? failures.removeValue(forKey: "\(name) \(args)")
            { return (gate, .failure(failure)) }
            return (gate, Result { try work() })
        }
        gate?.wait()
        return try result.get()
    }

    // Store changes made by the test, as if they came from elsewhere.

    func setFile(_ id: String, _ file: String) {
        lock.withLock { self.file(id, file) }
    }

    private func file(_ id: String, _ file: String) {
        for (peer, list) in _lists {
            _lists[peer] = list.map { message in
                guard message.id == id else { return message }
                var message = message
                message.attachment = message.attachment?.with(file: file)
                return message
            }
        }
    }

    func arrive(_ peer: String, _ text: String, at ms: Int64, fromMe: Bool = false) {
        lock.withLock {
            let id = "x\(next)"
            next += 1
            _lists[peer, default: []].append(
                MessageInfo(id: id, fromMe: fromMe, text: text, sentAtMs: ms, state: "sent", reason: ""))
            let before = _chats.first { $0.peer == peer }
            let chat = ChatInfo(
                peer: peer, name: before?.name ?? _contacts.first { $0.id == peer }?.name ?? "", lastText: text,
                lastAtMs: ms, lastFromMe: fromMe, unread: (before?.unread ?? 0) + (fromMe ? 0 : 1))
            _chats.removeAll { $0.peer == peer }
            _chats.insert(chat, at: 0)
        }
    }

    private static func word(_ attachment: MessageAttachment) -> String {
        switch attachment {
        case .picture(let url): return url.lastPathComponent
        case .point(let point): return point.name
        case .route(let id): return id
        case .tour(let id, let withMedia): return "\(id) \(withMedia)"
        }
    }

    var calls: MessageCalls {
        MessageCalls(
            signedIn: { (try? self.call("signedIn") { self._signedIn }) ?? false },
            contacts: { try self.call("contacts") { self._contacts } },
            chats: { try self.call("chats") { self._chats } },
            list: { peer in try self.call("list", peer) { self._lists[peer] ?? [] } },
            send: { peer, text in
                try self.call("send", "\(peer) \(text)") {
                    let id = "s\(self.next)"
                    self.next += 1
                    self._lists[peer, default: []].append(
                        MessageInfo(id: id, fromMe: true, text: text, sentAtMs: 9_000, state: "pending", reason: ""))
                    return id
                }
            },
            markRead: { peer in
                try self.call("markRead", peer) {
                    self._chats = self._chats.map { chat in
                        guard chat.peer == peer else { return chat }
                        var chat = chat
                        chat.unread = 0
                        return chat
                    }
                }
            },
            delete: { id in
                try self.call("delete", id) {
                    for (peer, list) in self._lists { self._lists[peer] = list.filter { $0.id != id } }
                }
            },
            clear: { peer in
                try self.call("clear", peer) {
                    self._lists[peer] = nil
                    self._chats.removeAll { $0.peer == peer }
                }
            },
            retry: { id in
                try self.call("retry", id) {
                    for (peer, list) in self._lists {
                        self._lists[peer] = list.map { message in
                            guard message.id == id else { return message }
                            var message = message
                            message.state = "pending"
                            message.reason = ""
                            return message
                        }
                    }
                }
            },
            unread: { try self.call("unread") { self._chats.reduce(0) { $0 + $1.unread } } },
            attach: { peer, attachment, text in
                try self.call("attach", "\(peer) \(Self.word(attachment)) \(text)") {
                    let id = "s\(self.next)"
                    self.next += 1
                    self._lists[peer, default: []].append(
                        MessageInfo(id: id, fromMe: true, text: text, sentAtMs: 9_000, state: "pending", reason: ""))
                    return self._leftOut
                }
            },
            file: { _ in nil },
            fetch: { id, force in try self.call("fetch", "\(id) \(force)") { self.file(id, "loading") } },
            tour: { id in try self.call("tour", id) { Self.preview } },
            route: { id in try self.call("route", id) { Self.plan } },
            takeOver: { id in try self.call("takeOver", id) { self._taken } },
            textOk: { text, hasAttachment in hasAttachment || !text.isEmpty })
    }
}

@MainActor
final class MessagesControllerTests: XCTestCase {
    private let kim = MessageContact(id: "kim", name: "Kim", listed: true)
    private let sam = MessageContact(id: "sam", name: "Sam", listed: true)

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    /// Time for an answer that came back to reach the controller, which must ignore it.
    private func settle() async {
        try? await Task.sleep(nanoseconds: 100_000_000)
    }

    /// A core with the contacts kim and sam and a conversation with kim:
    /// one message of hers (unread) and one own one that failed.
    private func core() -> FakeMessageCore {
        let core = FakeMessageCore()
        core.contacts = [kim, sam]
        core.lists = [
            "kim": [
                MessageInfo(id: "m1", fromMe: false, text: "Hallo", sentAtMs: 1_000, state: "sent", reason: ""),
                MessageInfo(
                    id: "m2", fromMe: true, text: "Bin da", sentAtMs: 2_000, state: "failed", reason: "no_recipient"),
            ]
        ]
        core.chats = [
            ChatInfo(peer: "kim", name: "Kim", lastText: "Bin da", lastAtMs: 2_000, lastFromMe: true, unread: 1)
        ]
        return core
    }

    /// A controller that read once (the first read sets the base of the hints).
    private func started(_ core: FakeMessageCore, shown: Bool = true, active: Bool = true) async -> MessagesController {
        let controller = MessagesController(calls: core.calls)
        controller.setPagesShown(shown)
        controller.setAppActive(active)
        controller.refresh()
        await wait("read") { controller.signedIn && !controller.chats.isEmpty }
        return controller
    }

    /// A started controller with the conversation with kim open and read.
    private func opened(
        _ core: FakeMessageCore, shown: Bool = true, active: Bool = true
    ) async -> MessagesController {
        let controller = await started(core, shown: shown, active: active)
        controller.open(peer: "kim")
        await wait("open") { !controller.messages.isEmpty }
        return controller
    }

    // MARK: Reading

    func testReadsContactsChatsAndCount() async {
        let core = core()
        let controller = MessagesController(calls: core.calls)
        controller.refresh()
        await wait("read") { controller.signedIn }
        XCTAssertEqual(core.log, ["signedIn", "contacts", "chats", "unread"])
        XCTAssertEqual(controller.contacts, [kim, sam])
        XCTAssertEqual(controller.chats, core.chats)
        XCTAssertEqual(controller.unread, 1)
        XCTAssertNil(controller.openPeer)
        XCTAssertTrue(controller.messages.isEmpty)
        XCTAssertNil(controller.message)
    }

    func testSignedOutShowsNothing() async {
        let core = core()
        let controller = await opened(core, shown: false)
        core.signedIn = false
        let before = core.log.count
        controller.refresh()
        await wait("signed out") { !controller.signedIn }
        XCTAssertEqual(Array(core.log[before...]), ["signedIn"], "nothing else is asked")
        XCTAssertTrue(controller.contacts.isEmpty)
        XCTAssertTrue(controller.chats.isEmpty)
        XCTAssertEqual(controller.unread, 0)
        XCTAssertTrue(controller.messages.isEmpty)
    }

    func testAnOpenChatShowsAgainAfterAFailedAccountRead() async {
        let core = core()
        let controller = await opened(core, shown: false)
        core.signedIn = false
        controller.refresh()
        await wait("signed out") { !controller.signedIn }
        XCTAssertTrue(controller.messages(of: "kim").isEmpty)
        core.signedIn = true
        controller.refresh()
        await wait("shown again") { !controller.messages(of: "kim").isEmpty }
        XCTAssertEqual(controller.openPeer, "kim")
    }

    // MARK: Read marks

    func testAnOpenVisibleChatIsMarkedRead() async {
        let core = core()
        let controller = await opened(core)
        await wait("marked read") { core.count("markRead kim") == 1 }
        await wait("count read again") { controller.unread == 0 }
        XCTAssertEqual(controller.chats.first?.unread, 0)

        // Only one's own messages: nothing to mark.
        core.arrive("sam", "Hallo Sam", at: 5_000, fromMe: true)
        controller.open(peer: "sam")
        await wait("open") { controller.messages.first?.text == "Hallo Sam" }
        await settle()
        XCTAssertEqual(core.count("markRead sam"), 0)
    }

    func testAHiddenChatStaysUnread() async {
        for (shown, active) in [(false, true), (true, false)] {
            let core = core()
            let controller = await opened(core, shown: shown, active: active)
            await settle()
            XCTAssertEqual(core.count("markRead"), 0, "shown \(shown), active \(active)")
            XCTAssertEqual(controller.unread, 1)
        }
    }

    func testReadingIsCaughtUpWhenVisibleAgain() async {
        let core = core()
        let controller = await opened(core, shown: true, active: false)
        await settle()
        XCTAssertEqual(core.count("markRead"), 0)
        controller.setAppActive(true)
        await wait("caught up") { core.count("markRead kim") == 1 && controller.unread == 0 }

        controller.setPagesShown(false)
        core.arrive("kim", "Noch da?", at: 3_000)
        controller.messagesChanged()
        await wait("new message shown") { controller.messages.last?.text == "Noch da?" }
        await settle()
        XCTAssertEqual(core.count("markRead"), 1, "pages not in front")
        XCTAssertEqual(controller.unread, 1)
        controller.setPagesShown(true)
        await wait("caught up again") { core.count("markRead kim") == 2 && controller.unread == 0 }
    }

    // MARK: Sending

    func testSendClearsTheDraftAndReadsAgain() async {
        let core = core()
        let controller = await opened(core)
        controller.setDraft("Komme gleich", for: "kim")
        XCTAssertTrue(controller.canSend(controller.draft(for: "kim")))
        controller.send()
        XCTAssertEqual(controller.draft(for: "kim"), "", "empty at once")
        await wait("sent and read") { controller.messages.last?.text == "Komme gleich" }
        XCTAssertEqual(controller.messages.last?.state, "pending")
        let log = core.log
        let sent = log.firstIndex(of: "send kim Komme gleich")
        XCTAssertNotNil(sent)
        XCTAssertTrue(log[(sent ?? 0)...].contains("list kim"), "read after sending")
        XCTAssertNil(controller.message)
    }

    func testADoubleSendSendsOnce() async {
        let core = core()
        let controller = await opened(core)
        controller.setDraft("Einmal", for: "kim")
        controller.send()
        controller.send()
        await wait("sent") { controller.messages.last?.text == "Einmal" }
        await settle()
        XCTAssertEqual(core.count("send"), 1)
        XCTAssertFalse(controller.canSend(""))
    }

    func testAFailedSendRestoresTheDraft() async {
        for code in ["no_such_contact", "message_text"] {
            let core = core()
            let controller = await opened(core)
            core.fail("send", code)
            controller.setDraft("Hallo Kim", for: "kim")
            controller.send()
            await wait("failed \(code)") { controller.message != nil }
            XCTAssertEqual(controller.draft(for: "kim"), "Hallo Kim", code)
            XCTAssertEqual(controller.message, MessageTexts.error(CoreError.Failed(code: code, message: "kaputt")))
            XCTAssertEqual(controller.restored, 1, code)

            // The same failure again: the error text stays the same, the counter still rises.
            core.fail("send", code)
            controller.send()
            XCTAssertEqual(controller.draft(for: "kim"), "", "empty at once")
            await wait("restored again \(code)") { controller.restored == 2 }
            XCTAssertEqual(controller.draft(for: "kim"), "Hallo Kim", code)
            controller.clearMessage()
            XCTAssertNil(controller.message)
        }
    }

    func testAFailedSendKeepsNewerTyping() async {
        let core = core()
        let controller = await opened(core)
        let token = core.hold("send")
        core.fail("send", "no_such_contact")
        controller.setDraft("Alt", for: "kim")
        controller.send()
        await wait("asked") { core.count("send") == 1 }
        controller.setDraft("Neu", for: "kim")
        core.release(token)
        await wait("failed") { controller.message != nil }
        XCTAssertEqual(controller.draft(for: "kim"), "Alt\nNeu", "neither is lost")
        XCTAssertEqual(controller.restored, 1)
    }

    func testDraftsAreKeptPerChat() async {
        let core = core()
        let controller = await started(core)
        controller.setDraft("an Kim", for: "kim")
        controller.setDraft("an Sam", for: "sam")
        controller.open(peer: "kim")
        controller.open(peer: "sam")
        XCTAssertEqual(controller.draft(for: "kim"), "an Kim")
        XCTAssertEqual(controller.draft(for: "sam"), "an Sam")
        controller.send()
        XCTAssertEqual(controller.draft(for: "sam"), "")
        XCTAssertEqual(controller.draft(for: "kim"), "an Kim")
        await wait("sent to sam") { core.count("send sam an Sam") == 1 }
        controller.closeChat()
        XCTAssertEqual(controller.draft(for: "kim"), "an Kim", "kept after closing")
    }

    // MARK: Sending attachments

    private let pictures = ["1.jpg", "2.jpg", "3.jpg"].map { MessageAttachment.picture(URL(fileURLWithPath: "/\($0)")) }

    func testAttachSendsTextWithTheFirst() async {
        let core = core()
        let controller = await opened(core)
        controller.setDraft("Schau mal", for: "kim")
        var answers: [[MessageAttachment]] = []
        controller.attach(pictures) { answers.append($0) }
        XCTAssertTrue(controller.attaching)
        XCTAssertEqual(controller.draft(for: "kim"), "", "empty at once")
        await wait("sent") { !answers.isEmpty }
        XCTAssertEqual(answers, [[]], "told once, nothing is left")
        XCTAssertFalse(controller.attaching)
        XCTAssertEqual(
            core.log.filter { $0.hasPrefix("attach") },
            ["attach kim 1.jpg Schau mal", "attach kim 2.jpg ", "attach kim 3.jpg "])
        XCTAssertEqual(controller.draft(for: "kim"), "")
        XCTAssertNil(controller.message)
        await wait("read again") { controller.messages.count == 5 }
    }

    func testAttachStopsAtTheFirstFailure() async {
        let core = core()
        let controller = await opened(core)
        controller.setDraft("Schau mal", for: "kim")
        core.fail("attach kim 2.jpg ", "attachment_too_large")
        var left: [MessageAttachment]?
        controller.attach(pictures) { left = $0 }
        await wait("stopped") { left != nil }
        XCTAssertEqual(left, Array(pictures.dropFirst()))
        await settle()
        XCTAssertEqual(core.count("attach"), 2, "the third is not tried")
        XCTAssertFalse(controller.attaching)
        XCTAssertEqual(controller.message, "Das ist zu groß für eine Nachricht.")
        XCTAssertEqual(controller.draft(for: "kim"), "", "the text went with the first")
        XCTAssertEqual(controller.restored, 0)
        XCTAssertEqual(controller.messages.count, 3, "the first shows")
    }

    func testAttachRestoresTheDraft() async {
        let core = core()
        let controller = await opened(core)
        core.fail("attach", "no_such_contact")
        controller.setDraft("Schau mal", for: "kim")
        var left: [MessageAttachment]?
        controller.attach(pictures) { left = $0 }
        await wait("failed") { left != nil }
        XCTAssertEqual(left, pictures)
        XCTAssertEqual(controller.draft(for: "kim"), "Schau mal")
        XCTAssertEqual(controller.restored, 1)
        XCTAssertEqual(controller.message, MessageTexts.gone)
    }

    func testAFailedAttachKeepsCaptionAndNewerTyping() async {
        let core = core()
        let controller = await opened(core)
        let token = core.hold("attach")
        core.fail("attach", "no_such_contact")
        controller.setDraft("Schau mal", for: "kim")
        var left: [MessageAttachment]?
        controller.attach(pictures) { left = $0 }
        await wait("asked") { core.count("attach") == 1 }
        controller.setDraft("Noch etwas", for: "kim")
        core.release(token)
        await wait("failed") { left != nil }
        XCTAssertEqual(controller.draft(for: "kim"), "Schau mal\nNoch etwas")
        XCTAssertEqual(controller.restored, 1, "the page reads it again")
    }

    /// The synchronisation must not pause from the first picture to the last,
    /// nor while a sheet sends.
    func testSendingIsToldFromTheFirstToTheLast() async {
        let core = core()
        let controller = await opened(core)
        var told: [Bool] = []
        controller.onSending = { told.append($0) }
        var done = false
        controller.attach(pictures) { _ in done = true }
        XCTAssertEqual(told, [true])
        await wait("sent") { done }
        XCTAssertEqual(told, [true, false], "not between two pictures")

        // A failure ends it as well.
        core.fail("attach", "no_such_contact")
        done = false
        controller.attach(pictures) { _ in done = true }
        await wait("failed") { done }
        XCTAssertEqual(told, [true, false, true, false])

        // A sheet sends while the page does: it ends with the last of both.
        let sheet = controller.sendTo(SendWhat(attachment: .route("r1"), title: "Runde", facts: ""))
        sheet.load()
        await wait("contacts") { sheet.contacts.count == 2 }
        sheet.peer = "kim"
        told = []
        var tokens = [core.hold("attach")]
        controller.attach([pictures[0]]) { _ in }
        await wait("page sends") { core.count("attach") == 5 }
        tokens.append(core.hold("attach"))
        sheet.send()
        await wait("sheet sends") { core.count("attach") == 6 }
        core.release(tokens[0])
        await wait("the page is done") { !controller.attaching }
        XCTAssertEqual(told, [true])
        core.release(tokens[1])
        await wait("the sheet is done") { told == [true, false] }

        // A change of account ends what the page sent.
        told = []
        let token = core.hold("attach")
        controller.attach(pictures) { _ in }
        controller.reset()
        XCTAssertEqual(told, [true, false])
        core.release(token)
        await settle()
        XCTAssertEqual(told, [true, false])
    }

    func testASecondAttachWhileSendingDoesNothing() async {
        let core = core()
        let controller = await opened(core)
        let token = core.hold("attach")
        var answers = 0
        controller.attach([pictures[0]]) { _ in answers += 1 }
        controller.setDraft("Noch etwas", for: "kim")
        controller.attach([pictures[1]]) { _ in XCTFail("not sent, not answered") }
        XCTAssertEqual(controller.draft(for: "kim"), "Noch etwas", "the draft stays")
        core.release(token)
        await wait("sent") { answers == 1 }
        await settle()
        XCTAssertEqual(core.count("attach"), 1)
    }

    func testAttachStopsWithTheAccount() async {
        let core = core()
        let controller = await opened(core)
        let token = core.hold("attach")
        controller.attach(pictures) { _ in XCTFail("the page is gone") }
        await wait("asked") { core.count("attach") == 1 }
        controller.reset()
        XCTAssertFalse(controller.attaching)
        core.release(token)
        await settle()
        XCTAssertEqual(core.count("attach"), 1, "nothing more goes out")
    }

    func testLeftOutIsSaid() async {
        let core = core()
        let controller = await opened(core)
        core.leftOut = 2
        var done = false
        controller.attach([.tour("t1", withMedia: true)]) { _ in done = true }
        await wait("sent") { done }
        XCTAssertEqual(core.count("attach kim t1 true"), 1)
        XCTAssertEqual(controller.message, MessageTexts.leftOut(2))
    }

    /// The binding's own calls: what they prepare goes again, also when the core
    /// refuses (nobody is signed in), and the picture itself stays.
    func testThePreparedPictureGoesTheSourceStays() throws {
        let sandbox = try Sandbox()
        defer { sandbox.remove() }
        let source = sandbox.root.appendingPathComponent("bild.jpg")
        try MediaFakes.jpeg().write(to: source)
        let calls = MessageCalls(core: sandbox.host.core)
        let temporary = FileManager.default.temporaryDirectory.path
        for full in [false, true] {
            try sandbox.host.core.messageSetFullPictures(on: full)
            let before = Set(try FileManager.default.contentsOfDirectory(atPath: temporary))
            XCTAssertThrowsError(try calls.attach("01900000-0000-7000-8000-000000000001", .picture(source), "")) {
                XCTAssertEqual(MessageTexts.error($0), MessageTexts.signedOut, "full \(full)")
            }
            let after = Set(try FileManager.default.contentsOfDirectory(atPath: temporary))
            XCTAssertEqual(after.subtracting(before).filter { $0.hasSuffix(".jpg") }, [], "full \(full)")
            XCTAssertTrue(FileManager.default.fileExists(atPath: source.path), "full \(full)")
        }
    }

    // MARK: Looking and taking over

    /// The conversation with kim holds only one message `a` with `attachment`.
    private func opened(
        with attachment: AttachmentInfo, fromMe: Bool = false
    ) async -> (FakeMessageCore, MessagesController) {
        let core = core()
        core.lists = ["kim": [MessageInfo(id: "a", fromMe: fromMe, attachment)]]
        return (core, await opened(core, shown: false))
    }

    /// Reads the conversation and waits until the answer is there.
    private func read(_ core: FakeMessageCore, _ controller: MessagesController) async {
        let before = core.count("list")
        controller.messagesChanged()
        await wait("read") { core.count("list") > before }
        await settle()
    }

    func testLookFetchesFirstAndOpensOnce() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        controller.look("a")
        XCTAssertEqual(controller.wishes, ["a": .look])
        controller.look("a")
        await wait("fetched and read") { controller.messages.first?.attachment == .tour("loading") }
        XCTAssertEqual(core.count("fetch"), 1, "asked for once")
        XCTAssertEqual(core.count("fetch a false"), 1)
        XCTAssertNil(controller.showing)
        XCTAssertEqual(controller.wishes, ["a": .look], "still waits")

        core.setFile("a", "here")
        await read(core, controller)
        XCTAssertEqual(controller.showing?.id, "a")
        XCTAssertEqual(controller.showing?.content, .tour(FakeMessageCore.preview))
        XCTAssertTrue(controller.wishes.isEmpty)

        controller.showing = nil
        await read(core, controller)
        await read(core, controller)
        XCTAssertNil(controller.showing, "opens once")
        XCTAssertEqual(core.count("tour"), 1)
    }

    func testLookOpensWhatIsHere() async {
        var (core, controller) = await opened(with: .hut)
        controller.look("a")
        XCTAssertEqual(controller.showing?.content, .point, "at once")

        (core, controller) = await opened(with: .route("here"))
        controller.look("a")
        controller.look("a")
        await wait("shown") { controller.showing != nil }
        await settle()
        XCTAssertEqual(controller.showing?.content, .route(FakeMessageCore.plan))
        XCTAssertEqual(core.count("route a"), 1, "a second tap does not read again")
        XCTAssertEqual(core.count("fetch"), 0)

        (core, controller) = await opened(with: .tour("here"))
        core.fail("tour", "attachment_damaged")
        controller.look("a")
        await wait("told") { controller.message != nil }
        XCTAssertEqual(controller.message, MessageTexts.damaged)
        XCTAssertNil(controller.showing)
    }

    func testOnlyWhatCanComeIsFetched() async {
        // On its way: remembered, but not asked for again.
        var (core, controller) = await opened(with: .route("loading"))
        controller.look("a")
        XCTAssertEqual(controller.wishes, ["a": .look])
        core.setFile("a", "here")
        await read(core, controller)
        XCTAssertNotNil(controller.showing)
        XCTAssertEqual(core.count("fetch"), 0)

        // Not at the server yet: nothing happens.
        (core, controller) = await opened(with: .route("waiting"))
        controller.look("a")
        controller.take("a")
        XCTAssertTrue(controller.wishes.isEmpty)

        // Failed: that of another is fetched again, an own one could not be sent.
        (core, controller) = await opened(with: .route("failed"))
        controller.look("a")
        XCTAssertEqual(controller.wishes, ["a": .look])
        await wait("fetched") { core.count("fetch a false") == 1 }
        (core, controller) = await opened(with: .route("failed"), fromMe: true)
        controller.look("a")
        XCTAssertTrue(controller.wishes.isEmpty)
        await settle()
        XCTAssertEqual(core.count("fetch"), 0)
    }

    /// A read that was on its way before the fetch still shows the old state.
    func testAnOlderReadDoesNotEndAWish() async {
        let (core, controller) = await opened(with: .route("failed"))
        let token = core.hold("list")
        controller.messagesChanged()
        await wait("read runs") { core.count("list") == 2 }
        controller.look("a")
        core.release(token)
        await wait("fetched and read") { controller.messages.first?.attachment == .route("loading") }
        XCTAssertEqual(controller.wishes, ["a": .look])
    }

    func testAWishEndsWithTheChat() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        controller.look("a")
        await wait("loading") { controller.messages.first?.attachment == .tour("loading") }
        controller.closeChat()
        XCTAssertTrue(controller.wishes.isEmpty)
        core.setFile("a", "here")
        controller.open(peer: "kim")
        await wait("open again") { controller.messages.first?.attachment == .tour("here") }
        await settle()
        XCTAssertNil(controller.showing)
        XCTAssertEqual(core.count("tour"), 0)

        // Another conversation ends it as well.
        controller.look("a")
        await wait("shown") { controller.showing != nil }
        controller.open(peer: "sam")
        XCTAssertNil(controller.showing)
    }

    func testAWishEndsWithTheMessage() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        controller.take("a")
        await wait("loading") { controller.messages.first?.attachment == .tour("loading") }
        core.lists = ["kim": []]
        await read(core, controller)
        XCTAssertTrue(controller.wishes.isEmpty)
        XCTAssertEqual(core.count("takeOver"), 0)
        XCTAssertNil(controller.message)
    }

    func testAWishEndsWithTheAccount() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        controller.take("a")
        await wait("loading") { controller.messages.first?.attachment == .tour("loading") }
        controller.reset()
        XCTAssertTrue(controller.wishes.isEmpty)
        core.setFile("a", "here")
        controller.open(peer: "kim")
        await wait("open again") { controller.messages.first?.attachment == .tour("here") }
        await settle()
        XCTAssertEqual(core.count("takeOver"), 0)
    }

    func testAWishEndsWhenTheFileFails() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        controller.look("a")
        await wait("loading") { controller.messages.first?.attachment == .tour("loading") }
        core.setFile("a", "failed")
        await read(core, controller)
        XCTAssertTrue(controller.wishes.isEmpty)
        XCTAssertNil(controller.message, "the card says it")
        // It comes later after all: nobody waits any more.
        core.setFile("a", "here")
        await read(core, controller)
        XCTAssertNil(controller.showing)

        // The fetch itself is refused.
        core.setFile("a", "not_fetched")
        await read(core, controller)
        core.fail("fetch", "not_signed_in")
        core.fail("list", "storage")
        controller.look("a")
        await wait("told") { controller.message != nil }
        await settle()
        XCTAssertTrue(controller.wishes.isEmpty)
    }

    func testALateLookDoesNothing() async {
        for end in ["chat", "account"] {
            let (core, controller) = await opened(with: .tour("here"))
            let token = core.hold("tour")
            controller.look("a")
            await wait("asked") { core.count("tour") == 1 }
            // A closed conversation keeps its messages for its page.
            if end == "chat" { controller.closeChat() } else { controller.reset() }
            core.release(token)
            await settle()
            XCTAssertNil(controller.showing, end)
        }

        // The message went while the look waited behind the read that tells so.
        let (core, controller) = await opened(with: .tour("here"))
        let token = core.hold("list")
        core.lists = ["kim": []]
        controller.messagesChanged()
        await wait("read runs") { core.count("list") == 2 }
        controller.look("a")
        core.release(token)
        await wait("asked") { core.count("tour") == 1 }
        await settle()
        XCTAssertNil(controller.showing)
    }

    func testAFileIsOfItsAccount() async {
        let core = core()
        let gate = DispatchSemaphore(value: 0)
        var calls = core.calls
        calls.file = { id in
            XCTAssertFalse(Thread.isMainThread)
            if id == "late" { gate.wait() }
            return URL(fileURLWithPath: "/\(id)")
        }
        let controller = MessagesController(calls: calls)
        let url = await controller.file("a")
        XCTAssertEqual(url?.path, "/a")
        let late = Task { await controller.file("late") }
        await settle()
        controller.reset()
        gate.signal()
        let dropped = await late.value
        XCTAssertNil(dropped)
    }

    func testTakeFetchesFirst() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        var taken: [TakenOverInfo] = []
        controller.onTaken = { taken.append($0) }
        controller.take("a")
        XCTAssertEqual(controller.wishes, ["a": .take])
        await wait("loading") { controller.messages.first?.attachment == .tour("loading") }
        XCTAssertEqual(core.count("fetch a false"), 1)
        XCTAssertEqual(core.count("takeOver"), 0)
        core.setFile("a", "here")
        let lists = core.count("list")
        controller.messagesChanged()
        await wait("taken") { taken == [core.taken] }
        XCTAssertNil(controller.message)
        await wait("read after it") { core.count("list") >= lists + 2 }
        await read(core, controller)
        XCTAssertEqual(core.count("takeOver a"), 1, "once")
        XCTAssertTrue(controller.wishes.isEmpty)
    }

    func testTakingTellsALateEndAndErrors() async {
        // It was taken over, although the conversation closed meanwhile: the lists are told.
        var (core, controller) = await opened(with: .tour("here"))
        var taken = 0
        controller.onTaken = { _ in taken += 1 }
        core.taken = TakenOverInfo(item: "t1", kind: "tour", added: 0, missing: 2, existed: true)
        var token = core.hold("takeOver")
        controller.take("a")
        controller.take("a")
        await wait("asked") { core.count("takeOver") == 1 }
        controller.closeChat()
        core.release(token)
        await wait("told") { taken == 1 }
        await settle()
        XCTAssertEqual(core.count("takeOver"), 1, "a second tap takes nothing")
        XCTAssertNil(controller.message, "the conversation is closed")

        // Not after a change of account.
        controller.open(peer: "kim")
        await wait("open") { !controller.messages.isEmpty }
        token = core.hold("takeOver")
        controller.take("a")
        await wait("asked again") { core.count("takeOver") == 2 }
        controller.reset()
        core.release(token)
        await settle()
        XCTAssertEqual(taken, 1)

        (core, controller) = await opened(with: .tour("here"))
        controller.onTaken = { _ in XCTFail("nothing was taken") }
        core.fail("takeOver", "attachment_not_here")
        controller.take("a")
        await wait("failed") { controller.message == MessageTexts.fileMissing }
    }

    func testNothingNewIsSaid() async {
        for (added, missing, existed, says) in [
            (UInt32(0), UInt32(2), true, true), (1, 1, true, false), (0, 0, true, false), (0, 2, false, false),
        ] {
            let (core, controller) = await opened(with: .tour("here"))
            core.taken = TakenOverInfo(item: "t1", kind: "tour", added: added, missing: missing, existed: existed)
            var taken = false
            controller.onTaken = { _ in taken = true }
            controller.take("a")
            await wait("taken") { taken }
            XCTAssertEqual(
                controller.message, says ? "Es war nichts Neues dabei." : nil, "\(added) \(missing) \(existed)")
        }
    }

    /// What is looked at follows the core, as after it was taken over.
    func testWhatIsShownIsReadAnew() async {
        let (core, controller) = await opened(with: .tour("here"))
        controller.look("a")
        await wait("shown") { controller.showing != nil }
        core.setFile("a", "failed")
        await read(core, controller)
        XCTAssertEqual(controller.showing?.message, controller.messages.first)
        XCTAssertEqual(controller.showing?.content, .tour(FakeMessageCore.preview))
    }

    func testLoadNowForces() async {
        let (core, controller) = await opened(with: .tour("not_fetched"))
        controller.loadNow("a")
        await wait("read again") { controller.messages.first?.attachment == .tour("loading") }
        XCTAssertEqual(core.count("fetch a true"), 1)
        controller.fetchImage("a")
        await wait("fetched") { core.count("fetch a false") == 1 }
        XCTAssertTrue(controller.wishes.isEmpty, "nothing opens afterwards")
    }

    func testSendingFromElsewhereShows() async {
        let core = core()
        let controller = await opened(core)
        let sheet = controller.sendTo(SendWhat(attachment: .route("r1"), title: "Runde", facts: ""))
        sheet.load()
        await wait("contacts") { sheet.contacts.count == 2 }
        sheet.peer = "kim"
        sheet.send()
        await wait("sent") { controller.messages.count == 3 }
        XCTAssertEqual(core.count("attach kim r1"), 1)
    }

    // MARK: Other writes

    func testDeleteAndRetryReadAgain() async {
        let core = core()
        let controller = await opened(core)
        controller.retry("m2")
        await wait("retried") { controller.messages.last?.state == "pending" }
        XCTAssertEqual(core.count("retry m2"), 1)
        controller.delete("m1")
        await wait("deleted") { controller.messages.map(\.id) == ["m2"] }
        let log = core.log
        XCTAssertTrue(log[(log.firstIndex(of: "delete m1") ?? 0)...].contains("list kim"))
    }

    func testClearClosesTheChat() async {
        let core = core()
        let controller = await opened(core)
        controller.clear()
        await wait("closed") { controller.openPeer == nil }
        XCTAssertEqual(core.count("clear kim"), 1)
        await wait("list read again") { controller.chats.isEmpty }
        XCTAssertEqual(
            controller.messages(of: "kim").map(\.id), ["m1", "m2"], "kept for the page that slides away")

        // A read of a conversation that ends after it closed shows nothing.
        core.arrive("sam", "Hallo", at: 5_000)
        let read = core.hold("list")
        controller.open(peer: "sam")
        XCTAssertTrue(controller.messages(of: "kim").isEmpty, "another conversation opened")
        await wait("read runs") { core.count("list sam") == 1 }
        controller.closeChat()
        core.release(read)
        await settle()
        XCTAssertNil(controller.openPeer)
        XCTAssertTrue(controller.messages.isEmpty)
        XCTAssertTrue(controller.messages(of: "sam").isEmpty)
    }

    func testAClosedChatKeepsItsMessagesForItsPageOnly() async {
        let core = core()
        let controller = await opened(core, shown: false)
        controller.closeChat()
        XCTAssertNil(controller.openPeer)
        XCTAssertEqual(controller.messages(of: "kim").map(\.id), ["m1", "m2"])
        XCTAssertTrue(controller.messages(of: "sam").isEmpty, "never shown for another peer")

        // Kept, but not open: becoming visible marks nothing read and reads nothing.
        let before = core.log.count
        controller.setPagesShown(true)
        controller.setAppActive(false)
        controller.setAppActive(true)
        controller.settled()
        await settle()
        XCTAssertEqual(core.log.count, before)
        XCTAssertEqual(core.count("markRead"), 0)

        // Opened again, it starts empty and is read anew.
        controller.open(peer: "kim")
        XCTAssertTrue(controller.messages(of: "kim").isEmpty)
        await wait("read again") { controller.messages(of: "kim").count == 2 }
        await wait("marked read") { core.count("markRead kim") == 1 }

        // Another account drops what was kept.
        controller.closeChat()
        controller.reset()
        XCTAssertTrue(controller.messages.isEmpty)
        XCTAssertTrue(controller.messages(of: "kim").isEmpty)
    }

    func testNameAndCanWriteFollowThePeerNotTheOpenChat() async {
        let core = core()
        core.contacts = [MessageContact(id: "kim", name: "Kim", listed: false), sam]
        core.arrive("lee", "Hi", at: 3_000)
        let controller = await started(core)
        XCTAssertNil(controller.openPeer)
        XCTAssertEqual(controller.name(of: "kim"), "Kim")
        XCTAssertEqual(controller.name(of: "sam"), "Sam")
        XCTAssertEqual(controller.name(of: "lee"), "Unbekannt", "a conversation without a contact or name")
        XCTAssertEqual(controller.name(of: "nobody"), "Unbekannt")
        XCTAssertFalse(controller.canWrite(to: "kim"), "no longer listed")
        XCTAssertTrue(controller.canWrite(to: "sam"))
        XCTAssertFalse(controller.canWrite(to: "lee"), "not a contact")
        controller.open(peer: "sam")
        controller.closeChat()
        XCTAssertEqual(controller.name(of: "sam"), "Sam", "the same after closing")
        XCTAssertTrue(controller.canWrite(to: "sam"))
    }

    // MARK: Hints

    func testAHintForNewForeignMessages() async {
        let core = core()
        let controller = await started(core)
        core.arrive("kim", "Wo bist du?", at: 5_000)
        core.arrive("sam", "Bin am Parkplatz", at: 6_000)
        controller.messagesChanged()
        await wait("hint") { controller.hint != nil }
        let sam = core.chats.first { $0.peer == "sam" }!
        XCTAssertEqual(controller.hint, MessageHint(peer: "sam", text: MessageTexts.hint(sam)))
        XCTAssertEqual(controller.hint?.text, "Sam: Bin am Parkplatz")
        controller.open(peer: "sam")
        XCTAssertNil(controller.hint, "gone when its conversation opens")

        core.arrive("kim", "Hallo?", at: 7_000)
        controller.messagesChanged()
        await wait("second hint") { controller.hint?.peer == "kim" }
        controller.dismissHint()
        XCTAssertNil(controller.hint)
    }

    func testNoHintOnTheFirstRead() async {
        let core = core()
        let controller = await started(core)
        await settle()
        XCTAssertEqual(controller.unread, 1)
        XCTAssertNil(controller.hint)
    }

    func testNoHintForTheVisibleChat() async {
        let core = core()
        let controller = await opened(core)
        await wait("marked read") { controller.unread == 0 }
        core.arrive("kim", "Siehst du?", at: 5_000)
        controller.messagesChanged()
        await wait("marked read again") { core.count("markRead") == 2 && controller.unread == 0 }
        await settle()
        XCTAssertNil(controller.hint)
    }

    func testNoHintForMyOwnMessageFromElsewhere() async {
        let core = core()
        let controller = await started(core)
        core.arrive("kim", "Vom anderen Gerät", at: 5_000, fromMe: true)
        controller.messagesChanged()
        await wait("read") { controller.chats.first?.lastText == "Vom anderen Gerät" }
        await settle()
        XCTAssertNil(controller.hint)
    }

    func testTheHintGoesAfterItsTime() async {
        let seconds = MessagesController.hintSeconds
        MessagesController.hintSeconds = 0.3
        defer { MessagesController.hintSeconds = seconds }
        let core = core()
        let controller = await started(core)
        core.arrive("sam", "Hallo", at: 5_000)
        controller.messagesChanged()
        await wait("hint") { controller.hint != nil }
        await wait("gone") { controller.hint == nil }
    }

    func testTheHintGoesOnceItsChatIsRead() async {
        // Read by catching up: the conversation was open while the app was in the background.
        let core = core()
        let controller = await opened(core, shown: true, active: false)
        core.arrive("kim", "Noch da?", at: 5_000)
        controller.messagesChanged()
        await wait("hint") { controller.hint?.peer == "kim" }
        controller.setAppActive(true)
        await wait("read by catching up") { core.count("markRead kim") == 1 && controller.unread == 0 }
        XCTAssertNil(controller.hint)

        // Read on another device.
        core.arrive("sam", "Hallo", at: 6_000)
        controller.messagesChanged()
        await wait("hint for sam") { controller.hint?.peer == "sam" }
        core.chats = core.chats.map { chat in
            var chat = chat
            chat.unread = 0
            return chat
        }
        controller.messagesChanged()
        await wait("gone") { controller.hint == nil }
        XCTAssertEqual(controller.unread, 0)
    }

    func testATappedHintOfAClearedChatOpensEmpty() async {
        let core = core()
        let controller = await started(core)
        core.arrive("sam", "Hallo", at: 5_000)
        controller.messagesChanged()
        await wait("hint") { controller.hint?.peer == "sam" }
        // Sam's conversation is cleared on another device before the tap.
        core.lists["sam"] = nil
        core.chats.removeAll { $0.peer == "sam" }
        let peer = controller.tappedHint()
        XCTAssertEqual(peer, "sam")
        XCTAssertNil(controller.hint)
        controller.open(peer: "sam")
        await wait("read") { core.count("list sam") == 1 }
        await settle()
        XCTAssertEqual(controller.openPeer, "sam")
        XCTAssertTrue(controller.messages.isEmpty)
        XCTAssertNil(controller.message)
        XCTAssertEqual(controller.name(of: "sam"), "Sam")
        XCTAssertTrue(controller.canWrite(to: "sam"))
    }

    // MARK: Account

    func testResetDropsEverythingAndLateAnswers() async {
        let core = core()
        let controller = await opened(core, shown: false)
        core.arrive("sam", "Hallo", at: 5_000)
        controller.messagesChanged()
        await wait("hint") { controller.hint?.peer == "sam" }
        controller.setDraft("an Sam", for: "sam")

        // A read that runs (its contacts are taken already) and a send that will fail.
        let read = core.hold("contacts")
        let before = core.count("contacts")
        controller.messagesChanged()
        await wait("read runs") { core.count("contacts") == before + 1 }
        core.fail("send", "no_such_contact")
        controller.setDraft("Hallo Kim", for: "kim")
        controller.send()

        controller.reset()
        XCTAssertTrue(controller.closed)
        XCTAssertFalse(controller.signedIn)
        XCTAssertTrue(controller.contacts.isEmpty)
        XCTAssertTrue(controller.chats.isEmpty)
        XCTAssertEqual(controller.unread, 0)
        XCTAssertNil(controller.openPeer)
        XCTAssertTrue(controller.messages.isEmpty)
        XCTAssertNil(controller.hint)
        XCTAssertEqual(controller.draft(for: "kim"), "")
        XCTAssertEqual(controller.draft(for: "sam"), "")

        // The new account's first read waits, so that only the late answers can show.
        let fresh = core.hold("contacts")
        let lee = MessageContact(id: "lee", name: "Lee", listed: true)
        core.release(read)
        await wait("send and the new read ran") { core.count("send") == 1 && core.count("contacts") == before + 2 }
        await settle()
        XCTAssertTrue(controller.contacts.isEmpty, "the late read is dropped")
        XCTAssertTrue(controller.chats.isEmpty)
        XCTAssertEqual(controller.draft(for: "kim"), "", "the late failure restores nothing")
        XCTAssertNil(controller.message)
        XCTAssertNil(controller.hint)
        XCTAssertTrue(controller.closed)

        core.contacts = [lee]
        core.chats = [ChatInfo(peer: "lee", name: "Lee", lastText: "Hi", lastAtMs: 8_000, lastFromMe: false, unread: 1)]
        core.lists = [:]
        core.release(fresh)
        await wait("new account read") { controller.signedIn }
        XCTAssertEqual(controller.chats.map(\.peer), ["lee"])
        XCTAssertEqual(controller.contacts, [kim, sam], "taken before the hold, as the core gave them")
        XCTAssertNil(controller.hint, "the first read after reset gives no hint")
        controller.acknowledgeClosed()
        XCTAssertFalse(controller.closed)
        controller.refresh()
        await wait("read again") { controller.contacts == [lee] }
    }

    /// The server ended the access: all closes as after a change of account, and only once.
    func testEndedAccessClosesEverythingOnce() async {
        let core = core()
        core.lists["kim"]?.append(MessageInfo(id: "p", .hut))
        let controller = await opened(core)
        controller.look("p")
        await wait("shown") { controller.showing?.id == "p" }
        controller.setDraft("Entwurf", for: "kim")
        let attach = core.hold("attach")
        controller.attach([.route("r1")]) { _ in XCTFail("the account is gone") }
        controller.setDraft("Noch einer", for: "kim")
        await wait("sending") { core.count("attach") == 1 }

        core.signedIn = false
        XCTAssertTrue(controller.accessEnded())
        XCTAssertTrue(controller.closed)
        XCTAssertFalse(controller.signedIn)
        XCTAssertNil(controller.openPeer)
        XCTAssertNil(controller.showing)
        XCTAssertFalse(controller.attaching)
        XCTAssertTrue(controller.messages(of: "kim").isEmpty)
        XCTAssertTrue(controller.contacts.isEmpty)
        XCTAssertTrue(controller.chats.isEmpty)
        XCTAssertEqual(controller.draft(for: "kim"), "")
        controller.acknowledgeClosed()
        core.release(attach)
        await settle()

        // The next rounds say the same: pages opened since then stay.
        controller.setPagesShown(true)
        controller.refresh()
        await settle()
        for _ in 0..<3 { XCTAssertFalse(controller.accessEnded()) }
        XCTAssertFalse(controller.closed)
        XCTAssertFalse(controller.signedIn)
    }

    /// A read may notice it before the status comes: the conversation and what stands over it close all the same.
    func testEndedAccessClosesAChatAlsoAfterARead() async {
        let core = core()
        let controller = await opened(core)
        core.signedIn = false
        controller.refresh()
        await wait("signed out") { !controller.signedIn }
        XCTAssertEqual(controller.openPeer, "kim")
        XCTAssertFalse(controller.closed)
        XCTAssertTrue(controller.accessEnded())
        XCTAssertTrue(controller.closed)
        XCTAssertNil(controller.openPeer)
        controller.acknowledgeClosed()
        XCTAssertFalse(controller.accessEnded())
        XCTAssertFalse(controller.closed)
    }

    func testSigningInAgainAfterTheAccessEnded() async {
        let core = core()
        let controller = await opened(core)
        core.signedIn = false
        XCTAssertTrue(controller.accessEnded())
        controller.acknowledgeClosed()
        await settle()
        XCTAssertFalse(controller.signedIn)

        // Signing in is a change of account.
        core.signedIn = true
        controller.reset()
        controller.acknowledgeClosed()
        await wait("signed in") { controller.signedIn }
        XCTAssertEqual(controller.contacts, [kim, sam])
        controller.open(peer: "kim")
        await wait("open") { !controller.messages(of: "kim").isEmpty }
        XCTAssertFalse(controller.closed)
        core.signedIn = false
        XCTAssertTrue(controller.accessEnded(), "it can end again")
    }

    func testSettledOnlyReadsWhileSomethingWaits() async {
        let core = core()
        let controller = await opened(core, shown: false)
        await settle()
        var before = core.log.count
        controller.settled()
        await settle()
        XCTAssertEqual(core.log.count, before, "nothing waits: nothing is read")

        controller.setDraft("Warte", for: "kim")
        controller.send()
        await wait("pending shown") { controller.messages.last?.state == "pending" }
        await settle()
        core.lists["kim"] = core.lists["kim"]!.map { message in
            var message = message
            if message.state == "pending" { message.state = "sent" }
            return message
        }
        before = core.log.count
        controller.settled()
        await wait("read") { controller.messages.last?.state == "sent" }
        XCTAssertEqual(Array(core.log[before...]), ["list kim"], "only the open conversation")

        // A closed conversation keeps its messages for its page, a waiting one too: nothing is read.
        controller.setDraft("Noch eine", for: "kim")
        controller.send()
        await wait("pending shown again") { controller.messages.last?.text == "Noch eine" }
        await settle()
        controller.closeChat()
        XCTAssertEqual(controller.messages(of: "kim").last?.state, "pending")
        before = core.log.count
        controller.settled()
        await settle()
        XCTAssertEqual(core.log.count, before)
    }

    func testSettledReadsWhileFilesWait() async {
        let core = core()
        let image = AttachmentInfo.image(width: 3, height: 4, file: "here")
        core.lists = ["kim": [MessageInfo(id: "a", fromMe: true, image, filesWaiting: 1)]]
        let controller = await opened(core, shown: false)
        core.lists = ["kim": [MessageInfo(id: "a", fromMe: true, image)]]
        controller.settled()
        await wait("read") { controller.messages.first?.filesWaiting == 0 }
        let before = core.log.count
        controller.settled()
        await settle()
        XCTAssertEqual(core.log.count, before, "nothing waits any more")
    }

    func testAContactThatLeftCannotBeWrittenTo() async {
        let core = core()
        core.contacts = [MessageContact(id: "kim", name: "Kim", listed: false), sam]
        let controller = await opened(core)
        XCTAssertFalse(controller.canWrite(to: "kim"))
        XCTAssertEqual(controller.messages(of: "kim").map(\.id), ["m1", "m2"], "still readable")
        XCTAssertEqual(controller.name(of: "kim"), "Kim")
        controller.open(peer: "sam")
        XCTAssertTrue(controller.canWrite(to: "sam"))
    }

    // MARK: The fake for UI tests

    func testTheFakeSendsPendingThenSent() async {
        let controller = MessagesController(calls: .fake())
        controller.refresh()
        await wait("read") { controller.signedIn && !controller.chats.isEmpty }
        XCTAssertEqual(controller.contacts.map(\.id), ["kim", "sam"])
        XCTAssertEqual(controller.chats.map(\.peer), ["kim"])
        XCTAssertEqual(controller.unread, 1)
        controller.open(peer: "kim")
        await wait("open") { controller.messages.count == 6 }
        XCTAssertFalse(controller.messages.last?.fromMe ?? true)
        // A call one talked in and one of Kim's that was missed, before what was not sent.
        XCTAssertEqual(
            controller.messages[2...3].map(\.attachment),
            [.call(outcome: "answered", durationS: 272), .call(outcome: "no_answer", durationS: nil)])
        XCTAssertEqual(controller.messages[2...3].map(\.fromMe), [true, false])
        XCTAssertEqual(controller.messages.filter { $0.state == "failed" }.map(\.reason), ["no_recipient"])
        controller.setDraft("Komme", for: "kim")
        controller.send()
        await wait("pending") { controller.messages.last?.text == "Komme" }
        XCTAssertEqual(controller.messages.last?.state, "pending")
        controller.settled()
        await wait("sent") { controller.messages.last?.state == "sent" }
        let failed = controller.messages.first { $0.state == "failed" }!.id
        controller.retry(failed)
        await wait("retried") { controller.messages.first { $0.id == failed }?.state == "pending" }
    }

    /// The second conversation of `-messageAttachmentFakes`.
    func testTheFakeFetchesAndTakesOver() async {
        var controller: MessagesController!
        controller = MessagesController(calls: .fake(attachments: true) { controller.messagesChanged() })
        controller.refresh()
        await wait("read") { controller.signedIn && !controller.chats.isEmpty }
        XCTAssertEqual(controller.chats.map(\.peer), ["kim", "lea"])
        XCTAssertEqual(controller.unread, 1)
        controller.open(peer: "lea")
        await wait("open") { controller.messages.count == 4 }
        XCTAssertEqual(
            controller.messages.compactMap(\.attachment).map(MessageTexts.title),
            ["📷 Bild", "Hütte", "Runde über den Sattel", "Risserkogel"])

        let route = controller.messages[2].id
        controller.look(route)
        await wait("shown", { controller.showing?.id == route })
        guard case .route(let plan)? = controller.showing?.content else { return XCTFail("not a route") }
        XCTAssertFalse(plan.legs.isEmpty)

        let tour = controller.messages[3].id
        controller.take(tour)
        let missing = { () -> UInt32? in
            guard case .tour(_, _, _, _, _, _, _, _, _, let missing, _, _, .some)? =
                controller.messages(of: "lea").last?.attachment else { return nil }
            return missing
        }
        await wait("taken") { missing() == 3 }
        controller.loadNow(tour)
        await wait("more came") {
            if case .tour(_, _, _, _, _, _, _, _, _, _, 3, _, _)? = controller.messages.last?.attachment { return true }
            return false
        }
        controller.take(tour)
        await wait("all taken") { missing() == 0 }
    }
}
