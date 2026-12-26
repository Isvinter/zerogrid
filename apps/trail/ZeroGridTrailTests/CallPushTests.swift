import XCTest
@testable import ZeroGridTrail

/// The order of what the core and PushKit are told.
private final class PushLog: @unchecked Sendable {
    private let lock = NSLock()
    private var _lines: [String] = []

    var lines: [String] { lock.withLock { _lines } }
    func add(_ line: String) { lock.withLock { _lines.append(line) } }
    func count(_ prefix: String) -> Int { lines.filter { $0.hasPrefix(prefix) }.count }
}

/// The core. A held `register` waits for `release`; a failure is used once.
private final class FakePushCore: @unchecked Sendable {
    private let log: PushLog
    private let lock = NSLock()
    private let gate = DispatchSemaphore(value: 0)
    private var _holds = false
    private var failures: [String] = []

    init(_ log: PushLog) { self.log = log }

    var holds: Bool {
        get { lock.withLock { _holds } }
        set { lock.withLock { _holds = newValue } }
    }
    func fail(_ code: String) { lock.withLock { failures.append(code) } }
    func release() { gate.signal() }

    func register(_ token: String, _ sandbox: Bool, _ topic: String) throws {
        XCTAssertFalse(Thread.isMainThread)
        log.add("register \(token) \(sandbox) \(topic)")
        if holds { gate.wait() }
        let code = lock.withLock { failures.isEmpty ? nil : failures.removeFirst() }
        if let code { throw CoreError.Failed(code: code, message: "broken") }
    }

    func unregister() throws {
        XCTAssertFalse(Thread.isMainThread)
        log.add("unregister")
    }
}

@MainActor
private final class FakePushKit: CallPushSystem {
    private let log: PushLog
    var on: Bool {
        didSet { if on != oldValue { log.add("on \(on)") } }
    }

    init(_ log: PushLog, on: Bool) {
        self.log = log
        self.on = on
    }
}

@MainActor
final class CallPushTests: XCTestCase {
    private let token = Data([0xab, 0x01, 0xff])
    private let told = "register ab01ff true trail"
    private var log: PushLog!
    private var core: FakePushCore!
    private var kit: FakePushKit!

    private func push(on: Bool = false) -> CallPush {
        log = PushLog()
        core = FakePushCore(log)
        kit = FakePushKit(log, on: on)
        let core = core!
        return CallPush(
            register: { try core.register($0, $1, $2) }, unregister: { try core.unregister() },
            system: kit, topic: "trail", sandbox: true)
    }

    private func wait(_ what: String, line: UInt = #line, until done: () -> Bool) async {
        for _ in 0..<400 {
            if done() { return }
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTFail("never: \(what); \(log.lines)", line: line)
    }

    /// Lets everything run that has been asked for.
    private func settle() async {
        try? await Task.sleep(nanoseconds: 50_000_000)
    }

    func testRegistersOnceTheServerConnectsCalls() async {
        let push = push()
        push.becameActive()
        await settle()
        XCTAssertEqual(log.lines, [])
        push.supportChanged(true)
        XCTAssertTrue(kit.on)
        push.tokenArrived(token)
        await settle()
        XCTAssertEqual(log.lines, ["on true", told])
    }

    /// The type was on since the launch, so the token is there first.
    func testATokenBeforeTheServerWaits() async {
        let push = push(on: true)
        push.tokenArrived(token)
        await settle()
        XCTAssertEqual(log.lines, [])
        push.supportChanged(true)
        await settle()
        XCTAssertEqual(log.lines, [told])
    }

    func testTheSameTokenIsNotToldTwice() async {
        let push = push()
        push.supportChanged(true)
        push.tokenArrived(token)
        push.tokenArrived(token)
        await settle()
        push.supportChanged(true)
        push.tokenArrived(token)
        push.becameActive()
        await settle()
        XCTAssertEqual(log.count("register"), 1)
        push.tokenArrived(Data([0x02]))
        await settle()
        XCTAssertEqual(log.count("register"), 2)
        XCTAssertEqual(log.lines.last, "register 02 true trail")
    }

    func testATokenThatIsGoneIsNotTold() async {
        let push = push(on: true)
        push.tokenArrived(token)
        push.tokenGone()
        push.supportChanged(true)
        await settle()
        XCTAssertEqual(log.lines, [])
        push.tokenArrived(token)
        await settle()
        XCTAssertEqual(log.lines, [told])
    }

    func testWithoutNetworkItTriesAgainInFront() async {
        let push = push()
        core.fail("unreachable")
        push.supportChanged(true)
        push.tokenArrived(token)
        await settle()
        XCTAssertEqual(log.count("register"), 1)
        push.becameActive()
        await settle()
        push.becameActive()
        await settle()
        XCTAssertEqual(log.count("register"), 2)
        XCTAssertTrue(kit.on)
    }

    func testWithoutNetworkItTriesAgainOnceThereIsOne() async {
        let push = push()
        core.fail("unreachable")
        push.supportChanged(true)
        push.tokenArrived(token)
        await settle()
        push.networkChanged()
        await settle()
        push.networkChanged()
        await settle()
        XCTAssertEqual(log.count("register"), 2)
    }

    /// The one under way began without the network and still fails.
    func testTheNetworkComesWhileItTries() async {
        let push = push()
        core.holds = true
        core.fail("unreachable")
        push.supportChanged(true)
        push.tokenArrived(token)
        await wait("the first") { log.count("register") == 1 }
        push.networkChanged()
        core.holds = false
        core.release()
        await wait("the second") { log.count("register") == 2 }
        await settle()
        XCTAssertEqual(log.count("register"), 2)
    }

    func testAccessEndedTurnsPushKitOff() async {
        let push = push(on: true)
        push.tokenArrived(token)
        push.accessEnded()
        XCTAssertFalse(kit.on, "at once")
        await settle()
        // Each later round says so again, and an answer of the server may come late.
        push.accessEnded()
        push.supportChanged(true)
        push.tokenArrived(token)
        push.becameActive()
        await settle()
        XCTAssertFalse(kit.on)
        XCTAssertEqual(log.lines, ["on false", "unregister"])
    }

    func testAnotherAccountRegistersAnew() async {
        let push = push()
        push.supportChanged(true)
        push.tokenArrived(token)
        await settle()
        push.accountChanged()
        XCTAssertFalse(kit.on, "at once")
        await settle()
        // Still on its way as PushKit was turned off.
        push.tokenArrived(token)
        push.supportChanged(true)
        await settle()
        XCTAssertEqual(log.lines, ["on true", told, "on false", "unregister", "on true"])
        push.tokenArrived(token)
        await settle()
        XCTAssertEqual(log.lines.last, told)
    }

    func testALateAnswerForTheLastAccountDoesNotCount() async {
        for late in [nil, "wrong_topic"] {
            let push = push()
            core.holds = true
            if let late { core.fail(late) }
            push.supportChanged(true)
            push.tokenArrived(token)
            await wait("the first") { log.count("register") == 1 }
            push.accountChanged()
            core.holds = false
            core.release()
            await wait("the end of the first") { log.count("unregister") == 1 }
            await settle()
            push.supportChanged(true)
            push.tokenArrived(token)
            await settle()
            XCTAssertEqual(log.count("register"), 2, late ?? "taken")
        }
    }

    func testAServerWithoutCallsTurnsPushKitOff() async {
        let push = push(on: true)
        push.tokenArrived(token)
        push.supportChanged(false)
        XCTAssertFalse(kit.on)
        push.becameActive()
        await settle()
        XCTAssertEqual(log.count("register"), 0)
    }

    /// No answer of the server is no answer that it has no calls.
    func testAnUnreachableServerChangesNothing() async {
        let push = push(on: true)
        push.tokenArrived(token)
        push.becameActive()
        await settle()
        XCTAssertTrue(kit.on)
        XCTAssertEqual(log.lines, [])
        push.supportChanged(true)
        await settle()
        XCTAssertEqual(log.lines, [told], "the token was kept")
    }

    func testAWrongTopicIsNotTriedAgain() async {
        let push = push()
        core.fail("wrong_topic")
        push.supportChanged(true)
        push.tokenArrived(token)
        await settle()
        push.becameActive()
        push.supportChanged(true)
        push.tokenArrived(Data([0x02]))
        await settle()
        XCTAssertEqual(log.count("register"), 1)
        // Another account may have another server.
        push.accountChanged()
        push.supportChanged(true)
        push.tokenArrived(token)
        await settle()
        XCTAssertEqual(log.count("register"), 2)
    }
}
