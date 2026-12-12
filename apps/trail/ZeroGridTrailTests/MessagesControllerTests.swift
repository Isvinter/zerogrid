import XCTest
@testable import ZeroGridTrail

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

    func count(_ prefix: String) -> Int { log.filter { $0.hasPrefix(prefix) }.count }

    /// The next call named `name` not held yet waits; the token releases it.
    func hold(_ name: String) -> Int {
        lock.withLock {
            gates.append((name, DispatchSemaphore(value: 0), false))
            return gates.count - 1
        }
    }
    func release(_ token: Int) { lock.withLock { gates[token].gate }.signal() }
    /// The next call named `name` throws this code.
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
            if let failure = failures.removeValue(forKey: name) { return (gate, .failure(failure)) }
            return (gate, Result { try work() })
        }
        gate?.wait()
        return try result.get()
    }

    // Store changes made by the test, as if they came from elsewhere.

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
            textOk: { !$0.isEmpty })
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
        XCTAssertEqual(controller.draft(for: "kim"), "Neu")
        XCTAssertEqual(controller.restored, 0, "nothing was put back")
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
        await wait("open") { controller.messages.count == 4 }
        XCTAssertFalse(controller.messages.last?.fromMe ?? true)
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
}
