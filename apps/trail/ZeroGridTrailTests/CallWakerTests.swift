import Combine
import XCTest
@testable import ZeroGridTrail

/// What the system, the core and the background time are told, in one order.
private final class WakerLog: @unchecked Sendable {
    private let lock = NSLock()
    private var _lines: [String] = []

    var lines: [String] { lock.withLock { _lines } }
    func add(_ line: String) { lock.withLock { _lines.append(line) } }
    func count(_ line: String) -> Int { lines.filter { $0 == line }.count }
}

/// Opening the core waits for `release`; a failure is used once.
private final class SlowCore: @unchecked Sendable {
    struct Locked: Error {}
    private let lock = NSLock()
    private let gate = DispatchSemaphore(value: 0)
    private let log: WakerLog
    private var failures = 0

    init(_ log: WakerLog) { self.log = log }

    func fail() { lock.withLock { failures += 1 } }
    func release() { gate.signal() }
    func open() throws -> String {
        XCTAssertFalse(Thread.isMainThread)
        log.add("open")
        gate.wait()
        try lock.withLock {
            guard failures > 0 else { return }
            failures -= 1
            throw Locked()
        }
        return "host"
    }
}

/// Shows calls; `said` is the answer of iOS, which may be held back.
@MainActor
private final class FakeSystem: CallSystem {
    weak var delegate: CallSystemDelegate?
    let showsIncoming = true
    var holds = false
    private(set) var ids: [UUID] = []
    private var waiting: [@MainActor (Bool) -> Void] = []
    private let log: WakerLog

    init(_ log: WakerLog) { self.log = log }

    var id: UUID { ids.last ?? UUID() }
    func said(_ shows: Bool) {
        let done = waiting
        waiting = []
        done.forEach { $0(shows) }
    }

    func start(_ id: UUID, name: String) {}
    func ring(_ id: UUID, name: String) async -> Bool {
        log.add("ring \(name)")
        return true
    }
    func ringNow(_ id: UUID, name: String, done: @escaping @MainActor (Bool) -> Void) {
        ids.append(id)
        log.add("ringNow \(name)")
        if holds { waiting.append(done) } else { done(true) }
    }
    func rename(_ id: UUID, name: String) { log.add("rename \(name)") }
    func answer(_ id: UUID) {}
    func end(_ id: UUID) {}
    func setMuted(_ id: UUID, _ on: Bool) {}
    func connecting(_ id: UUID) {}
    func connected(_ id: UUID) {}
    func ended(_ id: UUID, _ why: CallSystemEnd) {
        XCTAssertTrue(ids.contains(id))
        log.add("ended \(why)")
    }
    func microphoneAllowed() {}
}

@MainActor
private final class FakeBackground: BackgroundTime {
    private var next = 0
    private var open: [Int: @MainActor () -> Void] = [:]
    var holds: Bool { !open.isEmpty }

    func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? {
        next += 1
        open[next] = expired
        return next
    }
    func endBackgroundTask(_ id: Int) {
        XCTAssertNotNil(open.removeValue(forKey: id), "given back twice")
    }
    func expire() { open.values.forEach { $0() } }
}

@MainActor
private final class NoSound: CallSound {
    var onEvent: ((_ call: String, _ event: CallMediaEvent) -> Void)?
    func perform(_ order: CallMediaOrder, call: String) {}
    func setMuted(_ on: Bool) {}
    func close() {}
}

@MainActor
private final class SomeNetwork: CallNetworkWatching {
    let connected = true
    var onChange: (() -> Void)?
}

@MainActor
final class CallWakerTests: XCTestCase {
    private var log: WakerLog!
    private var core: SlowCore!
    private var system: FakeSystem!
    private var background: FakeBackground!
    private var news: PassthroughSubject<CallNews, Never>!
    private var made: [CallController] = []
    private var waker: CallWaker<String>!

    override func setUp() async throws {
        log = WakerLog()
        core = SlowCore(log)
        system = FakeSystem(log)
        background = FakeBackground()
        news = PassthroughSubject()
        made = []
        let (core, log, news, background) = (core!, log!, news!, background!)
        waker = CallWaker(system: system, background: background, open: { try core.open() }) { [weak self] host, system in
            XCTAssertEqual(host, "host")
            let calls = CallCalls(
                available: { true }, known: { true }, start: { _ in "A" },
                answer: { log.add("answer \($0)") }, decline: { log.add("decline \($0)") },
                hangup: { log.add("hangup \($0)") }, woken: { log.add("woken") }, listen: { _ in },
                networkChanged: {}, media: { _, _ in })
            let controller = CallController(
                calls: calls, system: system, sound: NoSound(), network: SomeNetwork(),
                permissions: AllowingPermissions(), background: background, news: news.eraseToAnyPublisher(),
                endSeconds: 0.1, tellSeconds: 0.1, expiredSeconds: 0.05)
            controller.onRuns = { log.add("runs \($0)") }
            self?.made.append(controller)
            return controller
        }
    }

    private func wait(for line: String, times: Int = 1, at source: UInt = #line) async {
        for _ in 0..<400 {
            if log.count(line) >= times { return }
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTFail("never: \(line); \(log.lines)", line: source)
    }

    private func settle() async {
        try? await Task.sleep(nanoseconds: 50_000_000)
    }

    private func kimCalls() {
        news.send(.call(CallInfo(
            call: "B", peer: "kim", name: "Kim", outgoing: false, phase: .incoming, talkingMs: nil)))
    }

    func testAPushShowsACallBeforeTheCoreOpens() async {
        waker.pushed()
        XCTAssertEqual(log.lines.first, "ringNow ZeroGrid")
        XCTAssertTrue(background.holds)
        await wait(for: "open")
        XCTAssertEqual(made.count, 0)
        core.release()
        await wait(for: "woken")
        kimCalls()
        XCTAssertEqual(log.lines, ["ringNow ZeroGrid", "open", "woken", "rename Kim"])
        XCTAssertEqual(made.count, 1)
        // From now on the controller hears of a push itself.
        waker.pushed()
        XCTAssertEqual(log.lines.suffix(2), ["ringNow Kim", "woken"])
        XCTAssertEqual(Set(system.ids).count, 1)
        news.send(.call(CallInfo(
            call: "B", peer: "kim", name: "Kim", outgoing: false, phase: .over(reason: "hangup"), talkingMs: nil)))
        news.send(.nothingRings)
        await settle()
        XCTAssertFalse(background.holds)
    }

    /// As before the first unlocking after a restart of the iPhone.
    func testACoreThatDoesNotOpenEndsTheCall() async {
        core.fail()
        waker.pushed()
        core.release()
        await wait(for: "ended failed")
        XCTAssertFalse(background.holds)
        XCTAssertEqual(made.count, 0)
        waker.pushed()
        XCTAssertEqual(Set(system.ids).count, 2, "nothing is kept of the first")
        core.release()
        await wait(for: "woken")
        kimCalls()
        XCTAssertEqual(log.lines.last, "rename Kim")
        XCTAssertEqual(log.count("ended failed"), 1)
    }

    func testACoreThatFailsBeforeTheSystemShowsTheCall() async {
        system.holds = true
        core.fail()
        waker.pushed()
        core.release()
        await wait(for: "open")
        await settle()
        XCTAssertEqual(log.count("ended failed"), 0, "iOS does not know the call yet")
        XCTAssertTrue(background.holds)
        system.said(true)
        XCTAssertEqual(log.count("ended failed"), 1)
        XCTAssertFalse(background.holds)
    }

    func testAnsweredWhileTheCoreOpens() async {
        waker.pushed()
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemAudio(active: true)
        system.delegate?.systemMuted(system.id, true)
        await wait(for: "open")
        core.release()
        await wait(for: "woken")
        kimCalls()
        XCTAssertEqual(log.count("answer B"), 1)
        XCTAssertEqual(log.count("runs true"), 1)
        XCTAssertEqual(made.first?.muted, true)
        XCTAssertEqual(made.first?.shown?.name, "Kim")
    }

    func testAnsweredBeforeACoreThatFails() async {
        core.fail()
        waker.pushed()
        system.delegate?.systemAnswered(system.id)
        core.release()
        await wait(for: "ended failed")
        XCTAssertFalse(background.holds)
    }

    func testDeclinedWhileTheCoreOpens() async {
        waker.pushed()
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemEnded(system.id)
        core.release()
        await wait(for: "woken")
        kimCalls()
        XCTAssertEqual(log.count("decline B"), 1)
        XCTAssertEqual(log.count("answer B"), 0)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("ended") || $0.hasPrefix("rename") })
    }

    func testDeclinedAndPushedAgainRingsNoMore() async {
        waker.pushed()
        system.delegate?.systemEnded(system.id)
        waker.pushed()
        XCTAssertEqual(log.lines.filter { $0 != "open" }, ["ringNow ZeroGrid", "ringNow ZeroGrid", "ended failed"])
        XCTAssertEqual(Set(system.ids).count, 2, "the system knows the first as ended")
        core.release()
        await wait(for: "woken")
        kimCalls()
        XCTAssertEqual(log.count("decline B"), 1)
    }

    func testRefusedAndPushedAgainHasANewId() async {
        system.holds = true
        waker.pushed()
        let old = system.id
        system.said(false)
        waker.pushed()
        XCTAssertNotEqual(system.id, old)
        system.delegate?.systemEnded(old)
        system.said(true)
        core.release()
        await wait(for: "woken")
        kimCalls()
        XCTAssertEqual(log.count("rename Kim"), 1)
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("answer B"), 1)
    }

    func testTheAppOpensWhileTheCoreOpens() async {
        system.holds = true
        waker.pushed()
        await wait(for: "open")
        let controller = waker.controller(host: "host")
        XCTAssertEqual(log.count("woken"), 1)
        XCTAssertTrue(system.delegate === controller)
        kimCalls()
        // The answer of iOS reaches the controller.
        XCTAssertEqual(log.count("rename Kim"), 0)
        system.said(true)
        XCTAssertEqual(log.count("rename Kim"), 1)
        core.release()
        await settle()
        XCTAssertTrue(waker.controller(host: "host") === controller)
        XCTAssertEqual(made.count, 1)
        XCTAssertEqual(log.count("woken"), 1)
        XCTAssertEqual(log.count("ended failed"), 0)
    }

    func testTheAppOpensWithoutAPush() async {
        let controller = waker.controller(host: "host")
        XCTAssertEqual(log.lines, [])
        waker.pushed()
        await settle()
        XCTAssertEqual(log.lines, ["ringNow ZeroGrid", "woken"])
        XCTAssertTrue(waker.controller(host: "host") === controller)
    }

    func testASecondPushWhileTheCoreOpens() async {
        waker.pushed()
        await wait(for: "open")
        waker.pushed()
        XCTAssertEqual(log.count("ringNow ZeroGrid"), 2)
        XCTAssertEqual(Set(system.ids).count, 1)
        core.release()
        await wait(for: "woken")
        await settle()
        XCTAssertEqual(log.count("open"), 1)
        XCTAssertEqual(log.count("woken"), 1)
        XCTAssertEqual(made.count, 1)
    }

    func testTimeRunsOutWhileTheCoreOpens() async {
        waker.pushed()
        await wait(for: "open")
        background.expire()
        XCTAssertEqual(log.count("ended unanswered"), 1)
        XCTAssertFalse(background.holds)
        core.release()
        await settle()
        XCTAssertEqual(made.count, 1, "the next push finds it")
        XCTAssertEqual(log.count("woken"), 0)
    }

    func testTimeRunsOutAfterAnswering() async {
        waker.pushed()
        system.delegate?.systemAnswered(system.id)
        background.expire()
        XCTAssertEqual(log.count("ended failed"), 1)
        XCTAssertEqual(log.count("ended unanswered"), 0)
        core.release()
        await settle()
    }
}
