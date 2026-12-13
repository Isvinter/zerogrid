import XCTest
@testable import ZeroGridTrail

@MainActor
final class SendToControllerTests: XCTestCase {
    /// What the sheet asks the core: a few answers, and a log of what was sent.
    private final class FakeCore: @unchecked Sendable {
        private let lock = NSLock()
        private var _sent: [String] = []
        private var _failure: Error?
        private var _loadFailure: Error?
        private var _leftOut: UInt32 = 2
        private let signedIn: Bool
        private let contacts: [MessageContact]
        /// A sending waits for it, if there is one.
        let gate: DispatchSemaphore?

        init(_ contacts: [MessageContact], signedIn: Bool = true, gate: DispatchSemaphore? = nil) {
            self.contacts = contacts
            self.signedIn = signedIn
            self.gate = gate
        }

        var sent: [String] { lock.withLock { _sent } }
        var failure: Error? {
            get { lock.withLock { _failure } }
            set { lock.withLock { _failure = newValue } }
        }

        /// How many photos and notes of a tour do not go along.
        var leftOut: UInt32 {
            get { lock.withLock { _leftOut } }
            set { lock.withLock { _leftOut = newValue } }
        }

        var loadFailure: Error? {
            get { lock.withLock { _loadFailure } }
            set { lock.withLock { _loadFailure = newValue } }
        }

        var calls: MessageCalls {
            var calls = MessageCalls.fake()
            calls.signedIn = { self.signedIn }
            calls.contacts = {
                if let failure = self.loadFailure { throw failure }
                return self.contacts
            }
            calls.attach = { peer, attachment, text in
                XCTAssertFalse(Thread.isMainThread)
                self.lock.withLock { self._sent.append("\(peer) \(attachment) \(text)") }
                self.gate?.wait()
                if let failure = self.failure { throw failure }
                return self.leftOut
            }
            calls.textOk = { text, hasAttachment in hasAttachment && text.count <= 4000 }
            return calls
        }
    }

    private let kim = MessageContact(id: "kim", name: "Kim", listed: true)
    private let sam = MessageContact(id: "sam", name: "", listed: true)
    private let lea = MessageContact(id: "lea", name: "Lea", listed: false)
    private let tour = MessageAttachment.tour("t1", withMedia: true)

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    private func loaded(_ core: FakeCore, _ attachment: MessageAttachment? = nil) async -> SendToController {
        let what = SendWhat(attachment: attachment ?? tour, title: "Risserkogel", facts: "Wandern")
        let controller = SendToController(what: what, calls: core.calls)
        controller.load()
        await wait("loaded") { controller.loaded }
        return controller
    }

    func testOneContactIsChosen() async {
        let one = await loaded(FakeCore([kim]))
        XCTAssertEqual(one.peer, "kim")
        XCTAssertTrue(one.canSend)

        let two = await loaded(FakeCore([kim, sam]))
        XCTAssertNil(two.peer)
        XCTAssertFalse(two.canSend, "nobody chosen")
        two.peer = "sam"
        XCTAssertTrue(two.canSend)
    }

    func testUnlistedContactsAreLeftOut() async {
        let controller = await loaded(FakeCore([kim, lea]))
        XCTAssertEqual(controller.contacts, [kim])
        XCTAssertEqual(controller.peer, "kim", "the only one left")
    }

    func testSignedOut() async {
        let core = FakeCore([kim], signedIn: false)
        let controller = await loaded(core)
        XCTAssertFalse(controller.signedIn)
        XCTAssertTrue(controller.contacts.isEmpty)
        XCTAssertFalse(controller.canSend)
        controller.send()
        XCTAssertEqual(controller.phase, .editing)
        XCTAssertTrue(core.sent.isEmpty)
    }

    func testSendsOnceWithTextAndMedia() async {
        for withMedia in [true, false] {
            let gate = DispatchSemaphore(value: 0)
            let core = FakeCore([kim, sam], gate: gate)
            let controller = await loaded(core)
            XCTAssertTrue(controller.withMedia)
            controller.peer = "sam"
            controller.text = "Für dich"
            controller.withMedia = withMedia
            controller.send()
            XCTAssertEqual(controller.phase, .sending)
            XCTAssertFalse(controller.canSend)
            controller.send()
            gate.signal()
            gate.signal()
            await wait("sent") { controller.phase == .sent(name: "Unbekannt", leftOut: 2) }
            controller.send()
            try? await Task.sleep(nanoseconds: 50_000_000)
            XCTAssertEqual(core.sent, ["sam \(MessageAttachment.tour("t1", withMedia: withMedia)) Für dich"])
        }
    }

    /// The switch is about tours; anything else goes as it is.
    func testOtherAttachmentsStayAsTheyAre() async {
        let core = FakeCore([kim])
        let controller = await loaded(core, .route("r1"))
        controller.withMedia = false
        controller.send()
        await wait("sent") { controller.phase == .sent(name: "Kim", leftOut: 2) }
        XCTAssertEqual(core.sent, ["kim \(MessageAttachment.route("r1")) "])
    }

    func testAFailureKeepsPersonAndText() async {
        let core = FakeCore([kim, sam])
        let controller = await loaded(core)
        core.failure = CoreError.Failed(code: "attachment_not_here", message: "kaputt")
        controller.peer = "kim"
        controller.text = "Für dich"
        controller.send()
        await wait("failed") { controller.phase == .failed(MessageTexts.fileMissing) }
        XCTAssertEqual(controller.peer, "kim")
        XCTAssertEqual(controller.text, "Für dich")
        XCTAssertTrue(controller.canSend, "it can be tried again")
        core.failure = nil
        controller.send()
        await wait("sent") { controller.phase == .sent(name: "Kim", leftOut: 2) }
        XCTAssertEqual(core.sent.count, 2)
    }

    func testALoadThatWorksEndsTheErrorOfOneThatDidNot() async {
        let core = FakeCore([kim])
        core.loadFailure = CoreError.Failed(code: "not_signed_in", message: "kaputt")
        let controller = await loaded(core)
        XCTAssertEqual(controller.phase, .failed(MessageTexts.signedOut))
        core.loadFailure = nil
        controller.load()
        await wait("read") { controller.contacts == [kim] }
        XCTAssertEqual(controller.phase, .editing)

        // The error of a sending is none of the reading: it stays.
        core.failure = CoreError.Failed(code: "attachment_not_here", message: "kaputt")
        controller.send()
        await wait("failed") { controller.phase == .failed(MessageTexts.fileMissing) }
        controller.load()
        try? await Task.sleep(nanoseconds: 50_000_000)
        XCTAssertEqual(controller.phase, .failed(MessageTexts.fileMissing))

        // Nor does it end what was sent since a reading failed.
        let gate = DispatchSemaphore(value: 0)
        let slow = FakeCore([kim], gate: gate)
        let second = await loaded(slow)
        slow.loadFailure = CoreError.Failed(code: "not_signed_in", message: "kaputt")
        second.load()
        await wait("told") { second.phase == .failed(MessageTexts.signedOut) }
        slow.loadFailure = nil
        second.load()
        second.send()
        try? await Task.sleep(nanoseconds: 100_000_000)
        XCTAssertEqual(second.phase, .sending, "the reading came meanwhile")
        gate.signal()
        await wait("sent") { second.phase == .sent(name: "Kim", leftOut: 2) }
    }

    /// Why there is nobody to choose; nothing is said before it is known, nor beside an error.
    func testSaysWhyThereIsNobody() async {
        let core = FakeCore([lea])
        XCTAssertNil(SendToController(what: SendWhat(attachment: tour, title: "", facts: ""), calls: core.calls).nobody)
        let alone = await loaded(core)
        XCTAssertEqual(alone.nobody, MessageTexts.noContacts)
        let signedOut = await loaded(FakeCore([kim], signedIn: false))
        XCTAssertEqual(signedOut.nobody, MessageTexts.signedOut)
        let someone = await loaded(FakeCore([kim]))
        XCTAssertNil(someone.nobody)
        let broken = FakeCore([kim])
        broken.loadFailure = CoreError.Failed(code: "storage", message: "kaputt")
        let failed = await loaded(broken)
        XCTAssertNil(failed.nobody)
    }

    /// The sheet closes by itself once all was sent; what was left out is to be read first.
    func testClosesItselfOnlyIfNothingWasLeftOut() async {
        for leftOut in [UInt32(0), 2] {
            let core = FakeCore([kim])
            core.leftOut = leftOut
            let controller = await loaded(core)
            XCTAssertFalse(controller.closesItself)
            controller.send()
            XCTAssertFalse(controller.closesItself)
            await wait("sent") { controller.phase == .sent(name: "Kim", leftOut: leftOut) }
            XCTAssertEqual(controller.closesItself, leftOut == 0)
        }
    }

    func testTooLongATextLocksSending() async {
        let core = FakeCore([kim])
        let controller = await loaded(core)
        controller.text = String(repeating: "a", count: 4001)
        XCTAssertFalse(controller.canSend)
        controller.send()
        XCTAssertEqual(controller.phase, .editing)
        XCTAssertTrue(core.sent.isEmpty)
        controller.text.removeLast()
        XCTAssertTrue(controller.canSend)
    }
}
