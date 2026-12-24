import Combine
import XCTest
@testable import ZeroGridTrail

/// What the parts of a call are told, one list for all, so that the order between them shows.
private final class CallLog: @unchecked Sendable {
    private let lock = NSLock()
    private var _lines: [String] = []

    var lines: [String] { lock.withLock { _lines } }
    func add(_ line: String) { lock.withLock { _lines.append(line) } }
    func count(_ line: String) -> Int { lines.filter { $0 == line }.count }
    func clear() { lock.withLock { _lines = [] } }
}

/// The core's calls. A held `start` waits for `release`, so that the test decides when the id comes.
private final class FakeCallCore: @unchecked Sendable {
    private let log: CallLog
    private let lock = NSLock()
    private let gate = DispatchSemaphore(value: 0)
    private var _ids: [Result<String, Error>] = []
    private var _holds = false
    private var _known: Bool? = true
    private var _available: Bool? = true
    private var _why = "unreachable"
    private var _holdsSupport = false
    private let supportGate = DispatchSemaphore(value: 0)

    init(_ log: CallLog) { self.log = log }

    var holds: Bool {
        get { lock.withLock { _holds } }
        set { lock.withLock { _holds = newValue } }
    }
    /// nil fails.
    var known: Bool? {
        get { lock.withLock { _known } }
        set { lock.withLock { _known = newValue } }
    }
    var available: Bool? {
        get { lock.withLock { _available } }
        set { lock.withLock { _available = newValue } }
    }

    /// The error of `available` when it is nil.
    var why: String {
        get { lock.withLock { _why } }
        set { lock.withLock { _why = newValue } }
    }
    /// `available` waits for `answerSupport`.
    var holdsSupport: Bool {
        get { lock.withLock { _holdsSupport } }
        set { lock.withLock { _holdsSupport = newValue } }
    }
    func answerSupport() { supportGate.signal() }

    func willReturn(_ id: String) { lock.withLock { _ids.append(.success(id)) } }
    func willFail(_ code: String) {
        lock.withLock { _ids.append(.failure(CoreError.Failed(code: code, message: "broken"))) }
    }
    func release() { gate.signal() }

    private func offMain(_ name: String) {
        XCTAssertFalse(Thread.isMainThread, name)
        log.add(name)
    }

    private func answer(_ value: Bool?) throws -> Bool {
        guard let value else { throw CoreError.Failed(code: why, message: "broken") }
        return value
    }

    var calls: CallCalls {
        CallCalls(
            available: {
                self.offMain("core available")
                if self.holdsSupport { self.supportGate.wait() }
                return try self.answer(self.available)
            },
            known: { self.offMain("core known"); return try self.answer(self.known) },
            start: { peer in
                self.offMain("core start \(peer)")
                if self.holds { self.gate.wait() }
                return try self.lock.withLock { self._ids.isEmpty ? .success("A") : self._ids.removeFirst() }.get()
            },
            answer: { self.log.add("core answer \($0)") },
            decline: { self.log.add("core decline \($0)") },
            hangup: { self.log.add("core hangup \($0)") },
            woken: { self.log.add("core woken") },
            listen: { self.log.add("core listen \($0)") },
            networkChanged: { self.log.add("core network") },
            media: { call, _ in self.log.add("core media \(call)") })
    }
}

/// Confirms at once, as the one of the simulator does, unless told otherwise.
@MainActor
private final class FakeSystem: CallSystem {
    weak var delegate: CallSystemDelegate?
    var showsIncoming = true
    var confirms = true
    /// What `ring` returns; nil waits for `rang`.
    var rings: Bool? = true
    /// What `ringNow` tells before it returns; nil waits for `rangNow`.
    var ringsNow: Bool? = true
    private(set) var ids: [UUID] = []
    private var ringingNow: [@MainActor (Bool) -> Void] = []
    private var ringing: CheckedContinuation<Bool, Never>?
    private let log: CallLog

    init(_ log: CallLog) { self.log = log }

    /// The call it was told of last.
    var id: UUID { ids.last ?? UUID() }

    private func note(_ what: String, _ id: UUID) {
        if !ids.contains(id) { ids.append(id) }
        log.add("system \(what)")
    }

    func start(_ id: UUID, name: String) {
        note("start \(name)", id)
        if confirms { delegate?.systemStarted(id) }
    }
    func ring(_ id: UUID, name: String) async -> Bool {
        note("ring \(name)", id)
        if let rings { return rings }
        return await withCheckedContinuation { ringing = $0 }
    }
    func rang(_ shows: Bool) {
        ringing?.resume(returning: shows)
        ringing = nil
    }
    func ringNow(_ id: UUID, name: String, done: @escaping @MainActor (Bool) -> Void) {
        note("ringNow \(name)", id)
        if let ringsNow { done(ringsNow) } else { ringingNow.append(done) }
    }
    func rangNow(_ shows: Bool) {
        let done = ringingNow
        ringingNow = []
        done.forEach { $0(shows) }
    }
    func rename(_ id: UUID, name: String) { note("rename \(name)", id) }
    func answer(_ id: UUID) {
        note("answer", id)
        if confirms { delegate?.systemAnswered(id) }
    }
    func end(_ id: UUID) {
        note("end", id)
        if confirms { delegate?.systemEnded(id) }
    }
    func setMuted(_ id: UUID, _ on: Bool) {
        note("muted \(on)", id)
        if confirms { delegate?.systemMuted(id, on) }
    }
    func connecting(_ id: UUID) { note("connecting", id) }
    func connected(_ id: UUID) { note("connected", id) }
    func ended(_ id: UUID, _ why: CallSystemEnd) { note("ended \(why)", id) }
    func microphoneAllowed() { log.add("system microphone") }
}

@MainActor
private final class FakeSound: CallSound {
    var onEvent: ((_ call: String, _ event: CallMediaEvent) -> Void)?
    private let log: CallLog

    init(_ log: CallLog) { self.log = log }

    func perform(_ order: CallMediaOrder, call: String) {
        switch order {
        case .open: log.add("sound open \(call)")
        case .setOffer(let sdp): log.add("sound offer \(sdp)")
        case .addCandidate(let sdp, _, _): log.add("sound candidate \(sdp)")
        default: log.add("sound other")
        }
    }
    func setMuted(_ on: Bool) { log.add("sound muted \(on)") }
    func close() { log.add("sound close") }
}

@MainActor
private final class FakeNetwork: CallNetworkWatching {
    var connected = true
    var onChange: (() -> Void)?
}

private final class FakePermission: PermissionAsking, @unchecked Sendable {
    private let lock = NSLock()
    private var _state = PermissionState.allowed
    private var _asked = 0
    private var waiting: CheckedContinuation<Bool, Never>?

    var now: PermissionState {
        get { lock.withLock { _state } }
        set { lock.withLock { _state = newValue } }
    }
    var asked: Int { lock.withLock { _asked } }

    func state(_ permission: MediaPermission) -> PermissionState {
        XCTAssertEqual(permission, .microphone)
        return now
    }
    func request(_ permission: MediaPermission) async -> Bool {
        await withCheckedContinuation { continuation in
            lock.withLock {
                _asked += 1
                waiting = continuation
            }
        }
    }
    func answer(_ allowed: Bool) {
        now = allowed ? .allowed : .denied
        let continuation = lock.withLock { () -> CheckedContinuation<Bool, Never>? in
            defer { waiting = nil }
            return waiting
        }
        continuation?.resume(returning: allowed)
    }
}

@MainActor
private final class FakeBackground: BackgroundTime {
    private(set) var begun = 0
    /// What was granted and not given back.
    private var open: [Int: @MainActor () -> Void] = [:]
    var holds: Bool { !open.isEmpty }

    func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? {
        begun += 1
        open[begun] = expired
        return begun
    }
    func endBackgroundTask(_ id: Int) {
        XCTAssertNotNil(open.removeValue(forKey: id), "given back twice")
    }
    /// iOS grants no more, and tells it for each.
    func expire() {
        for expired in open.sorted(by: { $0.key < $1.key }).map(\.value) { expired() }
    }
}

@MainActor
final class CallControllerTests: XCTestCase {
    private var log: CallLog!
    private var core: FakeCallCore!
    private var system: FakeSystem!
    private var sound: FakeSound!
    private var network: FakeNetwork!
    private var microphone: FakePermission!
    private var background: FakeBackground!
    private var news: PassthroughSubject<CallNews, Never>!
    private var calls: CallController!

    override func setUp() async throws {
        log = CallLog()
        core = FakeCallCore(log)
        system = FakeSystem(log)
        sound = FakeSound(log)
        network = FakeNetwork()
        microphone = FakePermission()
        background = FakeBackground()
        news = PassthroughSubject()
        calls = CallController(
            calls: core.calls, system: system, sound: sound, network: network, permissions: microphone,
            background: background, news: news.eraseToAnyPublisher(), endSeconds: 0.1,
            tellSeconds: 0.4, expiredSeconds: 0.05, wokenSeconds: 0.3)
        let log = log!
        calls.onRuns = { log.add("runs \($0)") }
        calls.onRinging = { log.add("tone \($0)") }
    }

    // MARK: - Helpers

    private func wait(_ what: String, line: UInt = #line, until done: () -> Bool) async {
        for _ in 0..<400 {
            if done() { return }
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTFail("never: \(what); \(log.lines)", line: line)
    }

    private func wait(for logged: String, line: UInt = #line) async {
        await wait(logged, line: line) { log.count(logged) > 0 }
    }

    /// Lets everything run that has been asked for.
    private func settle() async {
        try? await Task.sleep(nanoseconds: 40_000_000)
    }

    private func info(
        _ call: String, _ phase: CallPhaseInfo, peer: String = "kim", own: Bool = true, ms: UInt64? = nil
    ) -> CallInfo {
        CallInfo(call: call, peer: peer, name: peer.capitalized, outgoing: own, phase: phase, talkingMs: ms)
    }

    private func tell(
        _ call: String, _ phase: CallPhaseInfo, peer: String = "kim", own: Bool = true, ms: UInt64? = nil
    ) {
        calls.told(info(call, phase, peer: peer, own: own, ms: ms))
    }

    /// The own call A to Kim, which the core has begun.
    private func callKim(line: UInt = #line) async {
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim", line: line)
        await settle()
        tell("A", .calling)
    }

    /// One more own call to Kim, with this id.
    private func callAgain(_ id: String, line: UInt = #line) async {
        log.clear()
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim", line: line)
        await settle()
        tell(id, .calling)
    }

    /// The call B of Kim, which rings here.
    private func kimCalls(line: UInt = #line) async {
        tell("B", .incoming, own: false)
        await wait(for: "system ring Kim", line: line)
        await settle()
    }

    private func talkToKim() async {
        await kimCalls()
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemAudio(active: true)
        tell("B", .connecting, own: false)
        tell("B", .talking, own: false, ms: 1_000)
    }

    // MARK: - An own call

    func testStartWaitsForTheSystem() async {
        system.confirms = false
        calls.call(peer: "kim", name: "Kim")
        await settle()
        XCTAssertEqual(log.lines, ["runs true", "system start Kim"])
        XCTAssertEqual(calls.shown?.phase, .calling)
        XCTAssertTrue(calls.pageOpen)
        system.delegate?.systemStarted(system.id)
        system.delegate?.systemStarted(system.id)
        await wait(for: "core start kim")
        await settle()
        XCTAssertEqual(log.count("core start kim"), 1)
    }

    func testTheNewsMayComeBeforeTheId() async {
        core.holds = true
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        tell("A", .calling)
        tell("A", .ringing)
        XCTAssertEqual(calls.shown?.phase, .ringing)
        core.release()
        await settle()
        tell("A", .connecting)
        XCTAssertEqual(calls.shown?.phase, .connecting)
        XCTAssertEqual(log.count("system connecting"), 1)
        calls.hangup()
        XCTAssertEqual(log.count("core hangup A"), 1)
    }

    func testHangingUpBeforeTheCallHasAnId() async {
        core.holds = true
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        calls.hangup()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core hangup") })
        core.release()
        await wait(for: "core hangup A")
        // What the core still tells of it shows nothing.
        tell("A", .calling)
        tell("A", .over(reason: "hangup"))
        await settle()
        XCTAssertNil(calls.shown)
        XCTAssertEqual(log.count("core hangup A"), 1)
    }

    func testTheNewsOfACallHungUpBeforeItsIdEndIt() async {
        core.holds = true
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        calls.hangup()
        tell("A", .calling)
        XCTAssertEqual(log.count("core hangup A"), 1)
        core.release()
        await settle()
        XCTAssertEqual(log.count("core hangup A"), 1)
    }

    func testCallingAgainIsNotTheCallHungUpBefore() async {
        core.holds = true
        core.willReturn("A")
        core.willReturn("C")
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        calls.hangup()
        calls.call(peer: "kim", name: "Kim")
        tell("A", .calling)
        tell("A", .over(reason: "hangup"))
        XCTAssertEqual(calls.shown?.phase, .calling, "the second call goes on")
        core.release()
        core.release()
        await wait("the second start") { log.count("core start kim") == 2 }
        await settle()
        tell("C", .ringing)
        XCTAssertEqual(calls.shown?.phase, .ringing)
        XCTAssertEqual(log.count("core hangup A"), 1)
        XCTAssertEqual(log.count("core hangup C"), 0)
        calls.hangup()
        XCTAssertEqual(log.count("core hangup C"), 1)
    }

    func testNoNetworkStartsNothing() async {
        network.connected = false
        calls.call(peer: "kim", name: "Kim")
        await settle()
        XCTAssertEqual(calls.message, "Kein Netz – Anruf nicht möglich")
        XCTAssertNil(calls.shown)
        XCTAssertEqual(log.lines, [])
        XCTAssertEqual(background.begun, 0)
    }

    func testNoMicrophoneStartsNothing() async {
        microphone.now = .denied
        calls.call(peer: "kim", name: "Kim")
        XCTAssertTrue(calls.microphoneMissing)
        XCTAssertEqual(microphone.asked, 0)

        microphone.now = .undetermined
        calls.call(peer: "kim", name: "Kim")
        calls.call(peer: "kim", name: "Kim")
        await wait("the question") { microphone.asked > 0 }
        XCTAssertFalse(calls.microphoneMissing)
        microphone.answer(false)
        await settle()
        XCTAssertTrue(calls.microphoneMissing)
        XCTAssertEqual(microphone.asked, 1)
        XCTAssertNil(calls.shown)
        XCTAssertEqual(log.lines, [])

        microphone.now = .undetermined
        calls.call(peer: "kim", name: "Kim")
        await wait("the question") { microphone.asked == 2 }
        microphone.answer(true)
        await wait(for: "core start kim")
        XCTAssertFalse(calls.microphoneMissing)
    }

    func testTheButtonAnswersWhoRingsAlready() async {
        await kimCalls()
        calls.call(peer: "alex", name: "Alex")
        XCTAssertEqual(calls.message, "Du bist schon in einem Anruf")
        calls.call(peer: "kim", name: "Kim")
        XCTAssertNil(calls.message)
        XCTAssertEqual(log.count("system answer"), 1)
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core start") || $0.hasPrefix("system start") })
    }

    /// iOS knows nothing of a call it did not let ring, so it begins there as an own one.
    func testTheButtonAnswersWhoRingsInSilence() async {
        system.rings = false
        await kimCalls()
        calls.call(peer: "kim", name: "Kim")
        await settle()
        XCTAssertEqual(system.ids.count, 2, "a new call for iOS")
        XCTAssertEqual(log.count("system start Kim"), 1)
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertEqual(log.count("core start kim"), 0)
        tell("B", .talking, own: false, ms: 0)
        XCTAssertEqual(calls.shown?.phase, .talking)
    }

    func testTheButtonBeforeTheSystemRings() async {
        system.rings = nil
        await kimCalls()
        calls.call(peer: "kim", name: "Kim")
        XCTAssertEqual(log.count("system answer"), 0, "iOS does not know the call yet")
        system.rang(true)
        await wait(for: "core answer B")
    }

    func testAnErrorOfTheStartIsSaid() async {
        let texts = [
            "calls_unsupported": "Dieser Server kann keine Anrufe",
            "call_running": "Du bist schon in einem Anruf",
            "no_such_contact": MessageTexts.gone,
            "not_signed_in": MessageTexts.signedOut,
            "sync_unreachable": "Server nicht erreichbar",
        ]
        for (code, text) in texts {
            log.clear()
            core.willFail(code)
            calls.call(peer: "kim", name: "Kim")
            await wait(for: "system ended failed")
            XCTAssertEqual(calls.message, text)
            XCTAssertNil(calls.shown)
            XCTAssertFalse(calls.pageOpen)
            XCTAssertFalse(background.holds)
            XCTAssertEqual(log.count("runs false"), 1)
        }
    }

    /// What is said about a call belongs to the conversation in which the button was pressed.
    func testTheHintsStayInTheirConversation() async {
        network.connected = false
        calls.call(peer: "kim", name: "Kim")
        XCTAssertNotNil(calls.message)
        calls.leftConversation(with: "kim")
        XCTAssertNil(calls.message)
        network.connected = true

        microphone.now = .denied
        calls.call(peer: "kim", name: "Kim")
        XCTAssertTrue(calls.microphoneMissing)
        calls.leftConversation(with: "kim")
        XCTAssertFalse(calls.microphoneMissing)

        // Refused only after the conversation was left.
        microphone.now = .undetermined
        calls.call(peer: "kim", name: "Kim")
        await wait("the question") { microphone.asked == 1 }
        calls.leftConversation(with: "kim")
        microphone.answer(false)
        await settle()
        XCTAssertFalse(calls.microphoneMissing)

        // The start fails only then.
        microphone.now = .allowed
        core.holds = true
        core.willFail("sync_unreachable")
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        calls.leftConversation(with: "kim")
        core.release()
        await wait(for: "system ended failed")
        XCTAssertNil(calls.message)
    }

    func testLeavingTheConversationKeepsTheWarningOfTheCall() async {
        microphone.now = .denied
        await talkToKim()
        calls.leftConversation(with: "kim")
        XCTAssertTrue(calls.microphoneMissing)
    }

    // MARK: - Both at once

    func testBothCallingEachOtherIsOneCall() async {
        await callKim()
        tell("A", .ringing)
        tell("B", .connecting, own: false, ms: 0)
        calls.ordered("B", .open(access: CallAccess(urls: [], username: "", credential: ""), offer: false))
        tell("B", .talking, own: false, ms: 500)
        await settle()
        XCTAssertEqual(calls.shown?.phase, .talking)
        XCTAssertEqual(calls.shown?.id, system.ids.first)
        XCTAssertEqual(system.ids.count, 1, "one call for iOS")
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system ring") || $0.hasPrefix("system ended") })
        XCTAssertEqual(log.count("sound open B"), 1)
        XCTAssertEqual(log.count("system connected"), 1)
        calls.hangup()
        XCTAssertEqual(log.count("core hangup B"), 1)
        XCTAssertEqual(log.count("core hangup A"), 0)
    }

    /// The other one was faster: the core refuses the own call, as that one rings already.
    func testTheOtherCallComesBeforeTheOwnBegan() async {
        core.holds = true
        core.willFail("call_running")
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        tell("B", .incoming, own: false)
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("core answer B"), 1)
        core.release()
        await settle()
        tell("B", .connecting, own: false)
        XCTAssertNil(calls.message)
        XCTAssertEqual(calls.shown?.phase, .connecting)
        XCTAssertEqual(system.ids.count, 1)
        XCTAssertEqual(log.count("system ring Kim"), 0)
    }

    func testTheOtherCallComesBeforeTheSystemStarted() async {
        system.confirms = false
        calls.call(peer: "kim", name: "Kim")
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("core answer B"), 0)
        system.delegate?.systemStarted(system.id)
        await settle()
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertEqual(log.count("core start kim"), 0)
    }

    /// The id came from `start`, but what the core told before that is still on its way.
    func testLateNewsOfAnEarlierCallChangeNothing() async {
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        await settle()
        tell("B", .incoming, own: false)
        tell("B", .connecting, own: false)
        tell("B", .over(reason: "cancelled"), own: false)
        tell("A", .calling)
        await settle()
        XCTAssertEqual(calls.shown?.phase, .calling)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system ring") || $0.hasPrefix("system ended") })
    }

    /// Somebody else calls while the own call waits for the server: the core takes only one.
    func testAnotherCallRingsOnceTheOwnIsRefused() async {
        core.holds = true
        core.willFail("call_running")
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        tell("X", .incoming, peer: "alex", own: false)
        await settle()
        XCTAssertEqual(log.count("system ring Alex"), 0)
        core.release()
        await wait(for: "system ring Alex")
        XCTAssertEqual(calls.message, "Du bist schon in einem Anruf")
        let lines = log.lines
        XCTAssertLessThan(lines.firstIndex(of: "system ended failed")!, lines.firstIndex(of: "system ring Alex")!)
        XCTAssertLessThan(lines.firstIndex(of: "runs false")!, lines.firstIndex(of: "system ring Alex")!)
    }

    // MARK: - Being called

    func testAnIncomingCallRingsOnce() async {
        await kimCalls()
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(log.lines, ["system ring Kim"])
        XCTAssertNil(calls.shown, "iOS shows it")
        system.delegate?.systemEnded(system.id)
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(log.count("system ring Kim"), 1, "also not once it is over")
    }

    func testTheAppShowsWhatTheSystemDoesNot() async {
        system.showsIncoming = false
        await kimCalls()
        XCTAssertEqual(calls.shown?.phase, .incoming)
        XCTAssertTrue(calls.pageOpen)
        calls.answer()
        XCTAssertEqual(calls.shown?.phase, .connecting)
        XCTAssertEqual(log.lines, ["system ring Kim", "system answer", "runs true", "core answer B"])
        calls.answer()
        XCTAssertEqual(log.count("system answer"), 1)
    }

    func testNotDisturbedDeclinesNothing() async {
        system.rings = false
        await kimCalls()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(background.holds)
        XCTAssertEqual(log.lines, ["system ring Kim"])
        tell("B", .over(reason: "no_answer"), own: false)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core") || $0.hasPrefix("system ended") })
        XCTAssertNil(calls.shown)
        // The next one is asked anew.
        system.rings = true
        tell("D", .incoming, own: false)
        await wait("the next one") { log.count("system ring Kim") == 2 }
    }

    func testDecliningWhileItRings() async {
        system.showsIncoming = false
        await kimCalls()
        calls.decline()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(calls.pageOpen)
        XCTAssertEqual(log.lines, ["system ring Kim", "system end", "core decline B", "sound close"])
        tell("B", .over(reason: "declined"), own: false)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system ended") })
        XCTAssertNil(calls.shown)
    }

    func testAnsweredElsewhereStopsTheRinging() async {
        await kimCalls()
        let id = system.id
        tell("B", .over(reason: "elsewhere"), own: false)
        XCTAssertEqual(log.lines, ["system ring Kim", "system ended elsewhere", "sound close"])
        XCTAssertNil(calls.shown)
        // The answer here was on its way.
        system.delegate?.systemAnswered(id)
        XCTAssertNil(calls.shown)
        XCTAssertEqual(log.count("core answer B"), 0)
        XCTAssertEqual(log.count("runs true"), 0)
    }

    func testACallThatEndsBeforeTheSystemShowsIt() async {
        system.rings = nil
        await kimCalls()
        tell("B", .over(reason: "cancelled"), own: false)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system ended") }, "iOS does not know it yet")
        system.rang(true)
        await wait(for: "system ended remote")

        // Not even asked for yet.
        log.clear()
        tell("D", .incoming, own: false)
        tell("D", .over(reason: "cancelled"), own: false)
        await settle()
        XCTAssertEqual(log.lines, ["sound close"])
    }

    func testAnAnswerMayComeBeforeRingReturns() async {
        system.rings = nil
        await kimCalls()
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("core answer B"), 1)
        calls.hangup()
        XCTAssertEqual(log.count("core hangup B"), 1)
        system.rang(true)
        await settle()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system ended") })
    }

    func testRingingEndsWhenTheTimeInTheBackgroundIsOver() async {
        await kimCalls()
        XCTAssertTrue(background.holds)
        background.expire()
        XCTAssertFalse(background.holds, "nothing is left to tell")
        XCTAssertEqual(log.count("system ended unanswered"), 1)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core") }, "the server knows best")
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(log.count("system ring Kim"), 1)
        tell("B", .over(reason: "no_answer"), own: false)
        XCTAssertEqual(log.lines.filter { $0.hasPrefix("system ended") }.count, 1)
    }

    func testTheTimeInTheBackgroundEndsAnOwnCall() async {
        await callKim()
        XCTAssertTrue(background.holds)
        background.expire()
        XCTAssertEqual(log.count("core hangup A"), 1)
        XCTAssertEqual(log.count("system ended failed"), 1)
        XCTAssertNil(calls.shown)
    }

    /// The active audio alone keeps nobody awake: something has to play.
    func testTheAudioTakesOverFromTheTime() async {
        await callKim()
        system.delegate?.systemAudio(active: true)
        XCTAssertTrue(background.holds, "still calling, nothing plays")
        tell("A", .ringing)
        XCTAssertEqual(log.count("tone true"), 1)
        XCTAssertFalse(background.holds, "the tone plays")
        tell("A", .over(reason: "busy"))
        system.delegate?.systemAudio(active: false)

        await kimCalls()
        XCTAssertTrue(background.holds)
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemAudio(active: true)
        tell("B", .connecting, own: false)
        XCTAssertTrue(background.holds, "still connecting, nothing plays")
        tell("B", .talking, own: false, ms: 0)
        XCTAssertFalse(background.holds)
    }

    /// The tone stops when the other one accepts, and the voice is not there yet.
    func testTheTimeIsTakenAgainWhileATakenCallConnects() async {
        await callKim()
        system.delegate?.systemAudio(active: true)
        tell("A", .ringing)
        XCTAssertFalse(background.holds, "the tone plays")
        tell("A", .connecting)
        XCTAssertTrue(background.holds, "nothing plays")
        tell("A", .connecting)
        XCTAssertEqual(background.begun, 2, "held once")
        tell("A", .talking, ms: 0)
        XCTAssertFalse(background.holds)
        tell("A", .over(reason: "hangup"))

        // Over before the voice came.
        core.willReturn("C")
        await callAgain("C")
        tell("C", .ringing)
        tell("C", .connecting)
        XCTAssertTrue(background.holds)
        tell("C", .over(reason: "failed"))
        XCTAssertFalse(background.holds)

        // iOS grants no more meanwhile.
        core.willReturn("D")
        await callAgain("D")
        tell("D", .ringing)
        tell("D", .connecting)
        log.clear()
        background.expire()
        XCTAssertFalse(background.holds)
        XCTAssertEqual(calls.shown?.phase, .connecting)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core hangup") || $0.hasPrefix("system ended") })
    }

    /// Both called each other, and the call of the other one is taken while the tone plays.
    func testTheTimeIsTakenAgainWithTheCallOfTheOtherOne() async {
        await callKim()
        system.delegate?.systemAudio(active: true)
        tell("A", .ringing)
        tell("B", .incoming, own: false)
        XCTAssertTrue(background.holds)
        tell("B", .connecting, own: false)
        XCTAssertEqual(background.begun, 2)
        tell("B", .talking, own: false, ms: 0)
        XCTAssertFalse(background.holds)
    }

    func testAnAcceptedCallGoesOnWhenTheTimeIsOver() async {
        await kimCalls()
        system.delegate?.systemAnswered(system.id)
        background.expire()
        XCTAssertFalse(background.holds)
        XCTAssertEqual(calls.shown?.phase, .connecting)
        tell("B", .over(reason: "hangup"), own: false)

        log.clear()
        await callKim()
        tell("A", .connecting)
        XCTAssertTrue(background.holds)
        background.expire()
        XCTAssertFalse(background.holds)
        XCTAssertEqual(calls.shown?.phase, .connecting, "also the own one")
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core hangup") || $0.hasPrefix("system ended") })
    }

    /// The core only queues what it is told: iOS must not halt Trail before it is sent.
    func testTheTimeLastsUntilAnEndIsSent() async {
        await kimCalls()
        system.delegate?.systemEnded(system.id)
        XCTAssertEqual(log.count("core decline B"), 1)
        XCTAssertTrue(background.holds)
        await wait("given back") { !background.holds }

        // While they talk there is none left, so it is taken anew.
        log.clear()
        tell("D", .incoming, own: false)
        await wait(for: "system ring Kim")
        system.delegate?.systemAnswered(system.id)
        tell("D", .talking, own: false, ms: 0)
        XCTAssertFalse(background.holds)
        calls.hangup()
        XCTAssertTrue(background.holds)
        await wait("given back") { !background.holds }
    }

    func testTheTimeOfAnEndIsNotThatOfTheNextCall() async {
        await callKim()
        calls.hangup()
        core.willReturn("C")
        calls.call(peer: "kim", name: "Kim")
        XCTAssertEqual(background.begun, 2)
        try? await Task.sleep(nanoseconds: 600_000_000)
        XCTAssertTrue(background.holds, "the second call still has its own")
        tell("C", .calling)
        tell("C", .talking, ms: 0)
        XCTAssertFalse(background.holds)
    }

    /// iOS ends an app that keeps the time for long after it is over.
    func testTheTimeThatIsOverIsGivenBackSoon() async {
        await callKim()
        background.expire()
        XCTAssertEqual(log.count("core hangup A"), 1)
        XCTAssertTrue(background.holds, "the core has only queued it")
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertFalse(background.holds)

        // Over while the last end is being sent, with the next call begun.
        core.willReturn("C")
        calls.call(peer: "kim", name: "Kim")
        calls.hangup()
        await kimCalls()
        background.expire()
        XCTAssertEqual(log.count("system ended unanswered"), 1)
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertFalse(background.holds)
    }

    // MARK: - Woken by a push

    private func ended() -> [String] { log.lines.filter { $0.hasPrefix("system ended") } }

    func testAPushShowsACallBeforeItReturns() {
        calls.woken()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken"])
        XCTAssertTrue(background.holds)
        XCTAssertNil(calls.shown)
    }

    func testTheNameFollows() async {
        calls.woken()
        let id = system.id
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken", "system rename Kim"])
        XCTAssertNil(calls.shown, "iOS shows it")
        XCTAssertTrue(background.holds)
        // The core has told, so its silence means nothing any more.
        try? await Task.sleep(nanoseconds: 400_000_000)
        XCTAssertEqual(ended(), [])
        system.delegate?.systemAnswered(id)
        XCTAssertEqual(calls.shown?.name, "Kim")
        XCTAssertEqual(log.count("runs true"), 1)
        XCTAssertEqual(log.count("core answer B"), 1)
        tell("B", .talking, own: false, ms: 0)
        XCTAssertFalse(background.holds)
        XCTAssertEqual(system.ids, [id])
        XCTAssertEqual(background.begun, 1)
    }

    func testTheNameWaitsUntilTheSystemShowsTheCall() async {
        system.ringsNow = nil
        calls.woken()
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken"])
        system.rangNow(true)
        XCTAssertEqual(log.lines.last, "system rename Kim")

        // Answered before that.
        tell("B", .over(reason: "cancelled"), own: false)
        log.clear()
        calls.woken()
        tell("D", .incoming, own: false)
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("core answer D"), 1)
        XCTAssertEqual(log.count("system rename Kim"), 1)
        system.rangNow(true)
        XCTAssertEqual(log.count("system rename Kim"), 1)
        XCTAssertEqual(log.count("core answer D"), 1)
    }

    func testTheAppShowsTheCallOfAPushOnceItIsKnown() {
        system.showsIncoming = false
        calls.woken()
        XCTAssertNil(calls.shown)
        tell("B", .incoming, own: false)
        XCTAssertEqual(calls.shown?.phase, .incoming)
        XCTAssertEqual(calls.shown?.id, system.id)
    }

    func testAnsweringBeforeTheCallIsKnown() async {
        calls.woken()
        let id = system.id
        system.delegate?.systemAnswered(id)
        system.delegate?.systemAnswered(id)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core answer") })
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(
            log.lines,
            ["system ringNow ZeroGrid", "core woken", "runs true", "core answer B", "system rename Kim"])
        XCTAssertEqual(calls.shown?.id, id)
        XCTAssertEqual(calls.shown?.phase, .connecting)
        XCTAssertTrue(calls.pageOpen)
        tell("B", .talking, own: false, ms: 0)
        XCTAssertFalse(background.holds)
        calls.hangup()
        XCTAssertEqual(log.count("core hangup B"), 1)
        XCTAssertEqual(log.count("runs false"), 1)
    }

    func testDecliningBeforeTheCallIsKnown() async {
        calls.woken()
        system.delegate?.systemEnded(system.id)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core decline") })
        XCTAssertTrue(background.holds, "the core has not told yet")
        tell("B", .incoming, own: false)
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken", "core decline B"])
        XCTAssertNil(calls.shown)
        XCTAssertTrue(background.holds, "the core has only queued it")
        await wait("given back") { !background.holds }
        tell("B", .over(reason: "declined"), own: false)
        XCTAssertEqual(ended(), [])
    }

    func testAPushAfterDecliningDoesNotRingAgain() async {
        system.ringsNow = nil
        calls.woken()
        system.delegate?.systemEnded(system.id)
        calls.woken()
        XCTAssertEqual(system.ids.count, 2, "the system knows the first as ended")
        XCTAssertEqual(log.count("core woken"), 2)
        tell("B", .incoming, own: false)
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended failed"])
        XCTAssertEqual(log.count("core decline B"), 1)
        await wait("given back") { !background.holds }
    }

    func testAnsweringAnUnknownCallTakesTheAudio() async {
        calls.woken()
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.lines.last, "runs true")
        XCTAssertNil(calls.shown)
        XCTAssertFalse(calls.pageOpen)
        news.send(.nothingRings)
        XCTAssertEqual(
            log.lines, ["system ringNow ZeroGrid", "core woken", "runs true", "runs false", "system ended remote"])
        XCTAssertNil(calls.shown, "nothing to say")
        XCTAssertFalse(background.holds)
    }

    func testHangingUpAnUnknownCall() {
        calls.woken()
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemEnded(system.id)
        XCTAssertEqual(log.lines.suffix(2), ["runs true", "runs false"])
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.lines.last, "core decline B")
        XCTAssertNil(calls.shown)
    }

    /// The mute button of iOS is there as soon as the call is answered.
    func testMutingAnUnknownCall() {
        calls.woken()
        system.delegate?.systemMuted(system.id, true)
        XCTAssertFalse(calls.muted, "it only rings")
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemMuted(system.id, true)
        tell("B", .incoming, own: false)
        XCTAssertTrue(calls.muted)
        tell("B", .over(reason: "hangup"), own: false)
        XCTAssertFalse(calls.muted)

        calls.woken()
        system.delegate?.systemAnswered(system.id)
        system.delegate?.systemMuted(system.id, true)
        news.send(.nothingRings)
        XCTAssertFalse(calls.muted)
    }

    func testNothingRingsEndsTheCall() async {
        calls.woken()
        news.send(.nothingRings)
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken", "system ended remote"])
        XCTAssertFalse(background.holds)
        news.send(.nothingRings)
        // The answer here was on its way.
        system.delegate?.systemAnswered(system.id)
        try? await Task.sleep(nanoseconds: 400_000_000)
        XCTAssertEqual(ended().count, 1)
        XCTAssertEqual(log.count("runs true"), 0)
        // The next call rings as ever.
        await kimCalls()
        XCTAssertEqual(system.ids.count, 2)
    }

    func testNothingRingsBeforeTheSystemShowsTheCall() async {
        system.ringsNow = nil
        calls.woken()
        news.send(.nothingRings)
        XCTAssertEqual(ended(), [], "iOS does not know it yet")
        XCTAssertTrue(background.holds, "somebody has to end it")
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended remote"])
        await wait("given back") { !background.holds }
    }

    func testACallOfAPushThatEndsBeforeTheSystemShowsIt() {
        system.ringsNow = nil
        calls.woken()
        tell("B", .incoming, own: false)
        tell("B", .over(reason: "cancelled"), own: false)
        XCTAssertEqual(ended(), [])
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended remote"])
        XCTAssertEqual(log.count("system rename Kim"), 0)
    }

    func testNoAnswerOfTheCoreEndsTheCall() async {
        calls.woken()
        await wait(for: "system ended remote")
        XCTAssertFalse(background.holds)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core decline") })
    }

    /// The core waits anew with every push.
    func testASecondPushIsTheSameCallAndWaitsAnew() async {
        calls.woken()
        try? await Task.sleep(nanoseconds: 200_000_000)
        system.ringsNow = false
        calls.woken()
        XCTAssertEqual(system.ids.count, 1)
        XCTAssertEqual(log.count("system ringNow ZeroGrid"), 2)
        XCTAssertEqual(log.count("core woken"), 2)
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertEqual(ended(), [])
        await wait(for: "system ended remote")
        XCTAssertEqual(background.begun, 1)
        XCTAssertFalse(background.holds)
    }

    func testAPushForTheCallThatRingsIsTheSameCall() async {
        await kimCalls()
        let id = system.id
        system.ringsNow = false
        calls.woken()
        XCTAssertEqual(log.lines, ["system ring Kim", "system ringNow Kim", "core woken"])
        // The core tells it once more.
        tell("B", .incoming, own: false)
        await settle()
        XCTAssertEqual(system.ids, [id])
        XCTAssertEqual(log.lines.count, 3)
        system.delegate?.systemAnswered(id)
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertEqual(background.begun, 1)
    }

    func testAPushBeforeTheSystemWasAskedForTheCall() async {
        tell("B", .incoming, own: false)
        calls.woken()
        await settle()
        XCTAssertEqual(log.lines, ["system ringNow Kim", "core woken"], "one is enough")
        tell("B", .over(reason: "cancelled"), own: false)
        XCTAssertEqual(ended(), ["system ended remote"])

        // It ends before the system has answered.
        system.ringsNow = nil
        log.clear()
        tell("D", .incoming, own: false)
        calls.woken()
        tell("D", .over(reason: "cancelled"), own: false)
        await settle()
        XCTAssertEqual(ended(), [])
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended remote"])
    }

    /// Trail was halted while Kim's call B rang in silence, so nobody told of its end. The push is
    /// for the next call, but the core still takes it for B.
    private func pushAfterAnUnheardEnd(refused: Bool, line: UInt = #line) async {
        system.rings = !refused
        await kimCalls(line: line)
        if !refused { background.expire() }
        XCTAssertFalse(background.holds, line: line)
        system.rings = true
        log.clear()
        calls.woken()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken"], "it may be somebody else", line: line)
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.lines.last, "system rename Kim", line: line)
        tell("B", .over(reason: "no_answer"), own: false)
        XCTAssertEqual(ended(), ["system ended unanswered"], line: line)
        XCTAssertEqual(log.count("core woken"), 2, "is there another one?", line: line)
        XCTAssertTrue(background.holds, line: line)
    }

    private func theNextCallRings(line: UInt = #line) async {
        tell("D", .incoming, peer: "alex", own: false)
        await wait(for: "system ring Alex", line: line)
        await settle()
        XCTAssertEqual(system.ids.count, 3, "B had two", line: line)
        XCTAssertTrue(background.holds, line: line)
        system.delegate?.systemAnswered(system.id)
        tell("D", .talking, peer: "alex", own: false, ms: 0)
        XCTAssertFalse(background.holds, line: line)
        tell("D", .over(reason: "hangup"), peer: "alex", own: false)
        XCTAssertEqual(log.count("core woken"), 2, "one question for a push", line: line)
        XCTAssertFalse(background.holds, line: line)
    }

    func testTheCallAfterAnUnheardEndRings() async {
        await pushAfterAnUnheardEnd(refused: false)
        await theNextCallRings()
    }

    func testTheCallAfterOneThatDidNotRingRings() async {
        await pushAfterAnUnheardEnd(refused: true)
        await theNextCallRings()
    }

    func testNoCallAfterAnUnheardEnd() async {
        await pushAfterAnUnheardEnd(refused: false)
        news.send(.nothingRings)
        XCTAssertFalse(background.holds)
        news.send(.nothingRings)
        try? await Task.sleep(nanoseconds: 400_000_000)
        XCTAssertEqual(log.count("core woken"), 2)
        XCTAssertEqual(ended().count, 1)
    }

    func testNoAnswerAfterAnUnheardEnd() async {
        await pushAfterAnUnheardEnd(refused: true)
        await wait("given back") { !background.holds }
        news.send(.nothingRings)
        XCTAssertEqual(log.count("core woken"), 2)
        XCTAssertEqual(ended().count, 1)
    }

    func testAnAnsweredCallThatWasOverAsksForTheNext() async {
        await kimCalls()
        background.expire()
        calls.woken()
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("system rename Kim"), 0)
        tell("B", .connecting, own: false)
        XCTAssertEqual(log.count("system rename Kim"), 1)
        tell("B", .over(reason: "cancelled"), own: false)
        XCTAssertEqual(log.count("core woken"), 2)
        news.send(.nothingRings)
        XCTAssertFalse(background.holds)
    }

    func testNothingIsAskedAfterATalkOrADecisionHere() async {
        await kimCalls()
        calls.woken()
        system.delegate?.systemEnded(system.id)
        tell("B", .over(reason: "declined"), own: false)
        XCTAssertEqual(log.count("core woken"), 1)

        tell("D", .incoming, own: false)
        await wait("the next one") { log.count("system ring Kim") == 2 }
        await settle()
        calls.woken()
        system.delegate?.systemAnswered(system.id)
        tell("D", .talking, own: false, ms: 0)
        tell("D", .over(reason: "hangup"), own: false)
        XCTAssertEqual(log.count("core woken"), 2)
    }

    /// The button takes the silent call by one of its own; the push was for the next one all the same.
    func testTheButtonForASilentCallThatWasOver() async {
        system.rings = false
        await kimCalls()
        system.ringsNow = false
        calls.woken()
        calls.call(peer: "kim", name: "Kim")
        XCTAssertEqual(log.count("core answer B"), 1)
        tell("B", .over(reason: "no_answer"), own: false)
        XCTAssertEqual(log.count("core woken"), 2)
    }

    /// iOS did not let the call ring, or no longer; the push may bring it back.
    func testAPushForACallThatRingsInSilence() async {
        system.rings = false
        await kimCalls()
        system.ringsNow = false
        calls.woken()
        XCTAssertFalse(background.holds)
        system.ringsNow = true
        calls.woken()
        XCTAssertTrue(background.holds)
        XCTAssertEqual(system.ids.count, 3, "never again one that was refused")
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("core answer B"), 1)
    }

    /// The system may refuse an id that it was told is over, and the phone would stay silent.
    func testAPushForASilentCallHasANewId() async {
        await kimCalls()
        let old = system.id
        background.expire()
        XCTAssertEqual(ended(), ["system ended unanswered"])
        calls.woken()
        let new = system.id
        XCTAssertNotEqual(new, old)
        // What comes late for the old one touches nothing.
        system.delegate?.systemAnswered(old)
        system.delegate?.systemEnded(old)
        calls.wokenShows(old, false)
        XCTAssertEqual(log.count("runs true"), 0)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core answer") || $0.hasPrefix("core decline") })
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("system rename Kim"), 1)
        // One more push for the one that is shown now.
        calls.woken()
        XCTAssertEqual(system.ids, [old, new])
        system.delegate?.systemAnswered(new)
        XCTAssertEqual(log.count("core answer B"), 1)
        let shown = calls.shown?.id
        tell("B", .talking, own: false, ms: 0)
        XCTAssertEqual(calls.shown?.id, shown)
        XCTAssertEqual(calls.shown?.phase, .talking)
        system.delegate?.systemMuted(old, true)
        system.delegate?.systemEnded(old)
        XCTAssertFalse(calls.muted)
        XCTAssertEqual(calls.shown?.phase, .talking)
        tell("B", .over(reason: "hangup"), own: false)
        XCTAssertEqual(ended(), ["system ended unanswered", "system ended remote"])
        XCTAssertEqual(log.count("runs true"), 1)
        XCTAssertEqual(log.count("runs false"), 1)
        XCTAssertFalse(background.holds)
    }

    func testAPushForADeclinedCallHasANewId() async {
        calls.woken()
        let old = system.id
        system.delegate?.systemEnded(old)
        system.ringsNow = nil
        calls.woken()
        let new = system.id
        XCTAssertNotEqual(new, old)
        for id in [old, new] {
            system.delegate?.systemAnswered(id)
            system.delegate?.systemEnded(id)
        }
        XCTAssertEqual(log.count("runs true"), 0)
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended failed"])
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("core decline B"), 1)
        XCTAssertEqual(log.count("core answer B"), 0)
        await wait("given back") { !background.holds }
        XCTAssertEqual(ended().count, 1)
    }

    func testAPushAfterARefusedOneHasANewId() async {
        system.ringsNow = false
        calls.woken()
        let old = system.id
        system.ringsNow = true
        calls.woken()
        XCTAssertNotEqual(system.id, old)
        calls.wokenShows(old, false)
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("system rename Kim"), 1)
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertEqual(background.begun, 1)
    }

    /// The end waits for the answer of the system; the push takes it back, and there is one display.
    func testAPushForASilentCallTheSystemHasNotAnsweredFor() async {
        system.rings = nil
        await kimCalls()
        background.expire()
        XCTAssertEqual(ended(), [], "the system does not know it yet")
        calls.woken()
        XCTAssertEqual(system.ids.count, 1)
        system.rang(true)
        await settle()
        XCTAssertEqual(ended(), [])
        system.delegate?.systemAnswered(system.id)
        XCTAssertEqual(log.count("core answer B"), 1)
    }

    func testAPushDuringATalkShowsAndEndsAtOnce() async {
        await talkToKim()
        let id = system.id
        log.clear()
        system.ringsNow = nil
        calls.woken()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid"], "the core is not asked")
        XCTAssertNotEqual(system.id, id)
        system.rangNow(true)
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "system ended failed"])
        XCTAssertEqual(calls.shown?.id, id)
        XCTAssertEqual(calls.shown?.phase, .talking)

        log.clear()
        system.ringsNow = false
        calls.woken()
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid"], "nothing to end")
    }

    func testAPushDuringAnOwnCallLeavesIt() async {
        await callKim()
        calls.woken()
        XCTAssertEqual(ended(), ["system ended failed"])
        XCTAssertEqual(log.count("core woken"), 0)
        XCTAssertEqual(calls.shown?.phase, .calling)
    }

    func testNotDisturbedAfterAPushDeclinesNothing() async {
        for late in [false, true] {
            log.clear()
            system.ringsNow = late ? nil : false
            calls.woken()
            tell(late ? "D" : "B", .incoming, own: false)
            system.rangNow(false)
            await settle()
            XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken"])
            XCTAssertNil(calls.shown)
            XCTAssertFalse(background.holds)
            tell(late ? "D" : "B", .over(reason: "no_answer"), own: false)
            XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken", "sound close"])
        }
        // Nobody calls.
        log.clear()
        system.ringsNow = false
        calls.woken()
        news.send(.nothingRings)
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken"])
        XCTAssertFalse(background.holds)
    }

    func testTheButtonWhileACallIsUnknown() async {
        calls.woken()
        calls.call(peer: "kim", name: "Kim")
        XCTAssertEqual(calls.message, CallTexts.running)
        await settle()
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system start") })
        // It was Kim: now the button takes the call.
        tell("B", .incoming, own: false)
        calls.call(peer: "kim", name: "Kim")
        XCTAssertNil(calls.message)
        XCTAssertEqual(log.count("core answer B"), 1)
    }

    func testAPushWhileTheMicrophoneIsAskedFor() async {
        microphone.now = .undetermined
        calls.call(peer: "kim", name: "Kim")
        await wait("the question") { microphone.asked == 1 }
        calls.woken()
        microphone.answer(true)
        await settle()
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system start") })
        XCTAssertEqual(calls.message, CallTexts.running)
    }

    func testAnUnknownCallEndsWhenTheTimeInTheBackgroundIsOver() {
        calls.woken()
        background.expire()
        XCTAssertEqual(ended(), ["system ended unanswered"])
        XCTAssertFalse(background.holds)

        // A declined one is still declined should the core tell of it.
        calls.woken()
        system.delegate?.systemEnded(system.id)
        background.expire()
        XCTAssertFalse(background.holds)
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("core decline B"), 1)
        XCTAssertEqual(ended().count, 1)
    }

    func testResetEndsAWokenCall() {
        calls.woken()
        system.delegate?.systemAnswered(system.id)
        calls.reset()
        XCTAssertEqual(ended(), ["system ended failed"])
        XCTAssertEqual(log.count("runs false"), 1)
        XCTAssertFalse(background.holds)
        news.send(.nothingRings)
        XCTAssertEqual(ended().count, 1)
    }

    func testTheSystemForgetsAWokenCall() {
        calls.woken()
        system.delegate?.systemReset()
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.lines, ["system ringNow ZeroGrid", "core woken", "core decline B"])
    }

    func testTheEndForLackOfTimeIsNotHeldForLong() async {
        system.ringsNow = nil
        calls.woken()
        background.expire()
        XCTAssertTrue(background.holds, "somebody has to end it")
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertFalse(background.holds)
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended unanswered"])
    }

    func testADeclinedCallThatIsShownAgainIsEndedInTime() async {
        calls.woken()
        system.delegate?.systemEnded(system.id)
        system.ringsNow = nil
        calls.woken()
        news.send(.nothingRings)
        XCTAssertTrue(background.holds, "somebody has to end it")
        system.rangNow(true)
        XCTAssertEqual(ended(), ["system ended failed"])
        await wait("given back") { !background.holds }
    }

    func testACallShownBeforeIsTooMuchBesideAnother() async {
        await kimCalls()
        let id = system.id
        log.clear()
        calls.woken(shown: UUID(), shows: true)
        XCTAssertEqual(log.lines, ["system ended failed", "core woken"])
        log.clear()
        let late = UUID()
        calls.woken(shown: late, shows: nil)
        XCTAssertEqual(log.lines, ["core woken"])
        calls.wokenShows(late, true)
        XCTAssertEqual(ended(), ["system ended failed"])
        system.delegate?.systemAnswered(id)
        XCTAssertEqual(log.count("core answer B"), 1)
        calls.reset()
        // The question for the support, which is on another thread.
        await settle()

        // Beside one that waits.
        calls.woken()
        let waits = system.id
        log.clear()
        calls.woken(shown: UUID(), shows: true)
        XCTAssertEqual(log.lines, ["system ended failed", "core woken"])
        tell("D", .incoming, own: false)
        XCTAssertEqual(calls.shown, nil)
        system.delegate?.systemAnswered(waits)
        XCTAssertEqual(log.count("core answer D"), 1)
    }

    /// The push came before there was a controller.
    func testACallTheSystemWasAskedToShowBefore() async {
        let id = UUID()
        calls.woken(shown: id, shows: nil)
        XCTAssertEqual(log.lines, ["core woken"])
        XCTAssertTrue(background.holds)
        tell("B", .incoming, own: false)
        calls.wokenShows(id, true)
        XCTAssertEqual(log.lines, ["core woken", "system rename Kim"])
        XCTAssertEqual(system.id, id)
        tell("B", .over(reason: "cancelled"), own: false)

        // iOS has said so before.
        log.clear()
        calls.woken(shown: UUID(), shows: true)
        news.send(.nothingRings)
        XCTAssertEqual(log.lines, ["core woken", "system ended remote"])

        // Over before iOS has said whether it shows the call.
        log.clear()
        let last = UUID()
        calls.woken(shown: last, shows: nil)
        news.send(.nothingRings)
        calls.wokenShows(last, true)
        XCTAssertEqual(log.lines, ["core woken", "system ended remote"])
    }

    // MARK: - The microphone

    func testAnsweringWithoutTheMicrophoneSaysSo() async {
        microphone.now = .denied
        await talkToKim()
        XCTAssertTrue(calls.microphoneMissing)
        XCTAssertEqual(calls.shown?.phase, .talking)
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertEqual(microphone.asked, 0)
        tell("B", .over(reason: "hangup"), own: false)
        XCTAssertFalse(calls.microphoneMissing)
    }

    func testTheMicrophoneIsAskedForOnceInFront() async {
        microphone.now = .undetermined
        await talkToKim()
        await settle()
        XCTAssertEqual(microphone.asked, 0, "answered on the lock screen")
        calls.setInFront(true)
        await wait("the question") { microphone.asked == 1 }
        XCTAssertEqual(log.count("system microphone"), 0)
        microphone.answer(true)
        await wait(for: "system microphone")
        XCTAssertFalse(calls.microphoneMissing)
    }

    func testRefusingTheMicrophoneDuringTheCall() async {
        microphone.now = .undetermined
        calls.setInFront(true)
        await talkToKim()
        await wait("the question") { microphone.asked == 1 }
        microphone.answer(false)
        await wait("the hint") { calls.microphoneMissing }
        XCTAssertEqual(calls.shown?.phase, .talking)
        // Allowed in the settings meanwhile.
        calls.setInFront(false)
        microphone.now = .allowed
        calls.setInFront(true)
        XCTAssertFalse(calls.microphoneMissing)
        XCTAssertEqual(log.count("system microphone"), 1)
    }

    // MARK: - The end

    func testHangingUpWhileTalking() async {
        await talkToKim()
        log.clear()
        calls.hangup()
        XCTAssertEqual(log.lines, ["system end", "core hangup B", "sound close", "runs false"])
        XCTAssertNil(calls.shown)
        XCTAssertFalse(calls.pageOpen)
    }

    func testOwnHangupReportsNoEnd() async {
        await callKim()
        calls.hangup()
        tell("A", .over(reason: "hangup"))
        await settle()
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system ended") })
        XCTAssertNil(calls.shown)
        XCTAssertEqual(log.count("core hangup A"), 1)
    }

    func testEveryReasonHasItsWords() async {
        let ends: [(String, String, String)] = [
            ("busy", "Besetzt", "remote"), ("declined", "Abgelehnt", "remote"),
            ("no_answer", "Nicht angenommen", "unanswered"), ("unavailable", "Nicht erreichbar", "failed"),
            ("no_server", "Server nicht erreichbar", "failed"), ("failed", "Verbindung abgebrochen", "failed"),
            ("hangup", "Beendet", "remote"), ("signed_out", "Beendet", "failed"),
            ("elsewhere", "Beendet", "elsewhere"), ("cancelled", "Beendet", "remote"),
        ]
        for (index, (reason, text, why)) in ends.enumerated() {
            log.clear()
            core.willReturn("\(index)")
            calls.call(peer: "kim", name: "Kim")
            await wait(for: "core start kim")
            tell("\(index)", .calling)
            tell("\(index)", .over(reason: reason))
            XCTAssertEqual(calls.shown.flatMap { CallTexts.state($0.phase) }, text)
            XCTAssertEqual(log.count("system ended \(why)"), 1, reason)
            XCTAssertEqual(log.count("sound close"), 1)
            XCTAssertEqual(log.count("runs false"), 1)
            // The next round takes its place at once.
            await settle()
        }
        XCTAssertNotNil(calls.shown)
        await wait("the page closes") { calls.shown == nil }
        XCTAssertFalse(calls.pageOpen)
    }

    func testTheReasonOfTheCallBeforeDoesNotCloseTheNext() async {
        await callKim()
        tell("A", .over(reason: "busy"))
        core.willReturn("C")
        calls.call(peer: "kim", name: "Kim")
        try? await Task.sleep(nanoseconds: 200_000_000)
        XCTAssertEqual(calls.shown?.phase, .calling)
        XCTAssertTrue(calls.pageOpen)
    }

    // MARK: - While it runs

    func testMuteFromBothSides() async {
        await talkToKim()
        log.clear()
        calls.toggleMute()
        XCTAssertTrue(calls.muted)
        XCTAssertEqual(log.lines, ["sound muted true", "system muted true"])
        system.delegate?.systemMuted(system.id, false)
        XCTAssertFalse(calls.muted)
        XCTAssertEqual(log.lines, ["sound muted true", "system muted true", "sound muted false"])
        calls.toggleMute()
        calls.hangup()
        XCTAssertFalse(calls.muted, "the next call begins with sound")
        XCTAssertEqual(log.lines.last { $0.hasPrefix("sound muted") }, "sound muted false")
    }

    func testMinutesGoOnFromTheCore() async {
        await talkToKim()
        tell("B", .reconnecting, own: false, ms: 65_000)
        let since = calls.shown?.talkingSince
        XCTAssertEqual(since.map { -$0.timeIntervalSinceNow } ?? 0, 65, accuracy: 1)
        tell("B", .over(reason: "hangup"), own: false, ms: 70_000)
        XCTAssertEqual(calls.shown?.phase, .over(reason: "hangup"))
    }

    func testOrdersGoToTheSoundInOrder() async {
        await kimCalls()
        system.delegate?.systemAnswered(system.id)
        log.clear()
        let access = CallAccess(urls: [], username: "", credential: "")
        news.send(.call(info("B", .connecting, own: false, ms: 0)))
        news.send(.media("B", .open(access: access, offer: false)))
        news.send(.media("B", .setOffer(sdp: "1")))
        news.send(.media("old", .setOffer(sdp: "2")))
        news.send(.media("B", .addCandidate(sdp: "3", mid: nil, index: 0)))
        XCTAssertEqual(log.lines, ["sound open B", "sound offer 1", "sound candidate 3"])
        sound.onEvent?("B", .connected)
        XCTAssertEqual(log.lines.last, "core media B")
        news.send(.call(info("B", .over(reason: "hangup"), own: false)))
        log.clear()
        news.send(.media("B", .open(access: access, offer: false)))
        XCTAssertEqual(log.lines, [])
    }

    func testTheToneNeedsTheRingingAndTheAudio() async {
        await callKim()
        tell("A", .ringing)
        XCTAssertEqual(log.count("tone true"), 0)
        system.delegate?.systemAudio(active: true)
        system.delegate?.systemAudio(active: true)
        tell("A", .connecting)
        XCTAssertEqual(log.lines.filter { $0.hasPrefix("tone") }, ["tone true", "tone false"])
        tell("A", .over(reason: "failed"))
        await talkToKim()
        XCTAssertEqual(log.count("tone true"), 1, "never for a call of the other one")
    }

    func testTheToneEndsWithTheCallOfTheOtherOne() async {
        await callKim()
        system.delegate?.systemAudio(active: true)
        tell("A", .ringing)
        tell("B", .incoming, own: false)
        XCTAssertEqual(log.count("core answer B"), 1)
        XCTAssertEqual(log.lines.filter { $0.hasPrefix("tone") }, ["tone true", "tone false"])
    }

    func testAnotherNetworkReachesTheCore() {
        network.onChange?()
        XCTAssertEqual(log.lines, ["core network"])
    }

    // MARK: - Account and support

    func testSupportIsReadComingToTheFront() async {
        core.known = true
        core.available = nil
        calls.setInFront(true)
        await wait("the support") { calls.supported }
        XCTAssertEqual(log.lines.first, "core listen true")
        await wait(for: "core available")
        await settle()
        XCTAssertTrue(calls.supported, "an error changes nothing")
        core.known = nil
        core.available = false
        calls.setInFront(false)
        XCTAssertEqual(log.lines.last, "core listen false")
        calls.setInFront(true)
        await wait("the server's answer") { !calls.supported }
    }

    /// What was known before is no answer of the server, nor is an error.
    func testTheServersOwnAnswerIsTold() async {
        var told: [Bool] = []
        calls.onSupport = { told.append($0) }
        core.known = true
        core.available = nil
        calls.refreshSupport()
        await wait(for: "core available")
        await settle()
        XCTAssertEqual(told, [])
        core.available = true
        calls.refreshSupport()
        await wait("the answer") { !told.isEmpty }
        XCTAssertEqual(told, [true], "also when nothing changes here")
        core.known = false
        core.available = false
        calls.refreshSupport()
        await wait("the answer") { told.count == 2 }
        XCTAssertEqual(told, [true, false])
    }

    /// Signed out, but Trail ended before it could say so: nothing may go on ringing here.
    func testNobodySignedInIsToldAsNoCalls() async {
        var told: [Bool] = []
        calls.onSupport = { told.append($0) }
        core.known = false
        core.available = nil
        calls.refreshSupport()
        await wait(for: "core available")
        await settle()
        XCTAssertEqual(told, [], "not reached")
        core.why = "not_signed_in"
        calls.refreshSupport()
        await wait("the answer") { !told.isEmpty }
        XCTAssertEqual(told, [false])
        // Of an account that went.
        core.holdsSupport = true
        calls.refreshSupport()
        await wait("the question") { log.count("core available") == 3 }
        core.holdsSupport = false
        core.available = true
        calls.reset()
        core.answerSupport()
        await wait("the new account") { told.count == 2 }
        await settle()
        XCTAssertEqual(told, [false, true])
    }

    /// Back from the Control Centre, where the network was turned on: Trail was in front all along.
    func testTheServerIsAskedAgainUntilItAnswers() async {
        core.known = false
        core.available = nil
        calls.setInFront(true)
        await wait(for: "core available")
        await settle()
        core.available = true
        calls.setInFront(true)
        await wait("the support") { calls.supported }
        await settle()
        calls.setInFront(true)
        await settle()
        XCTAssertEqual(log.count("core available"), 2, "it has answered")
        XCTAssertEqual(log.count("core listen true"), 1)
        calls.reset()
        await wait("the new account") { log.count("core available") == 3 }
        await settle()
        calls.setInFront(true)
        await settle()
        XCTAssertEqual(log.count("core available"), 3)
    }

    /// The network came by itself while Trail was in front all along.
    func testTheServerIsAskedAgainWithTheNetwork() async {
        core.known = false
        core.available = nil
        network.onChange?()
        await settle()
        XCTAssertEqual(log.count("core available"), 0, "not in front")
        calls.setInFront(true)
        await wait(for: "core available")
        await settle()
        core.available = true
        network.onChange?()
        await wait("the support") { calls.supported }
        await settle()
        network.onChange?()
        await settle()
        XCTAssertEqual(log.count("core available"), 2, "it has answered")
        XCTAssertEqual(log.count("core network"), 3)
    }

    func testAnotherNetworkIsTold() {
        var told = 0
        calls.onNetwork = { told += 1 }
        network.onChange?()
        XCTAssertEqual(told, 1)
    }

    func testOneQuestionForTheSupportAtATime() async {
        core.known = false
        core.available = nil
        core.holdsSupport = true
        calls.setInFront(true)
        await wait(for: "core available")
        calls.setInFront(true)
        calls.setInFront(true)
        await settle()
        XCTAssertEqual(log.count("core available"), 1)
        core.holdsSupport = false
        core.available = true
        core.answerSupport()
        await wait("the support") { calls.supported }
        await settle()
        XCTAssertEqual(log.count("core available"), 1)
    }

    /// iOS halts Trail with the question under way, which then fails: that must not use up the return.
    func testAQuestionThatFailsAfterTheReturnIsAskedAgainOnce() async {
        core.known = false
        core.available = nil
        core.holdsSupport = true
        calls.setInFront(true)
        await wait(for: "core available")
        calls.setInFront(false)
        calls.setInFront(true)
        core.holdsSupport = false
        core.answerSupport()
        await wait("the second question") { log.count("core available") == 2 }
        await settle()
        XCTAssertEqual(log.count("core available"), 2)
    }

    func testTheCallerOfAPushIsTold() async {
        var known = 0
        calls.onCallerKnown = { known += 1 }
        calls.woken()
        XCTAssertEqual(known, 0)
        tell("B", .incoming, own: false)
        XCTAssertEqual(known, 1)
    }

    func testResetEndsEverything() async {
        await talkToKim()
        log.clear()
        core.known = false
        core.available = false
        calls.reset()
        XCTAssertNil(calls.shown)
        XCTAssertFalse(calls.pageOpen)
        XCTAssertEqual(log.count("core hangup B"), 1)
        XCTAssertEqual(log.count("system ended failed"), 1)
        XCTAssertEqual(log.count("sound close"), 1)
        XCTAssertEqual(log.count("runs false"), 1)
        await wait(for: "core available")
        await settle()
        XCTAssertFalse(calls.supported)
        // What the core told before is still on its way.
        tell("B", .talking, own: false, ms: 0)
        tell("B", .over(reason: "signed_out"), own: false)
        XCTAssertNil(calls.shown)
        await wait("given back") { !background.holds }
    }

    func testResetWhileItRingsDeclinesNothing() async {
        await kimCalls()
        calls.reset()
        XCTAssertFalse(background.holds)
        XCTAssertEqual(log.count("system ended failed"), 1)
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("core decline") || $0.hasPrefix("core hangup") })
    }

    func testResetBeforeTheIdHangsUp() async {
        core.holds = true
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        calls.reset()
        core.release()
        await wait(for: "core hangup A")
        await settle()
        XCTAssertNil(calls.shown)
        XCTAssertNil(calls.message)
    }

    func testResetWhileTheMicrophoneIsAskedFor() async {
        microphone.now = .undetermined
        calls.call(peer: "kim", name: "Kim")
        await wait("the question") { microphone.asked == 1 }
        calls.reset()
        microphone.answer(true)
        await settle()
        XCTAssertFalse(log.lines.contains { $0.hasPrefix("system") })
    }

    func testTheSystemForgetsEverything() async {
        await talkToKim()
        log.clear()
        system.delegate?.systemReset()
        XCTAssertEqual(log.lines, ["core hangup B", "sound close", "runs false"])
        XCTAssertNil(calls.shown)
    }

    /// The system does not say that the audio of before is gone.
    func testTheToneAfterTheSystemForgotWaitsForTheAudio() async {
        await callKim()
        system.delegate?.systemAudio(active: true)
        tell("A", .ringing)
        system.delegate?.systemReset()
        XCTAssertEqual(log.lines.filter { $0.hasPrefix("tone") }, ["tone true", "tone false"])
        log.clear()
        core.willReturn("C")
        calls.call(peer: "kim", name: "Kim")
        await wait(for: "core start kim")
        tell("C", .ringing)
        XCTAssertEqual(log.count("tone true"), 0)
        system.delegate?.systemAudio(active: true)
        XCTAssertEqual(log.count("tone true"), 1)
    }
}
