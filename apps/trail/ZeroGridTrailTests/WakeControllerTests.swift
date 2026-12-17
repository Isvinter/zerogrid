import XCTest
@testable import ZeroGridTrail

/// One log for the core and the keychain, so that a test sees their order.
private final class CallLog: @unchecked Sendable {
    private let lock = NSLock()
    private var entries: [String] = []

    var all: [String] { lock.withLock { entries } }
    func add(_ entry: String) { lock.withLock { entries.append(entry) } }
    func count(_ prefix: String) -> Int { all.filter { $0.hasPrefix(prefix) }.count }
}

/// A stand-in for the core's wake calls. The account's server wakes the app
/// `trail`; `signedIn` false answers `not_signed_in` as the core does without an
/// access. A held call waits on its own thread for `release`; a failure is used once.
private final class FakeWakeCore: @unchecked Sendable {
    private let lock = NSLock()
    private let log: CallLog
    private var _signedIn = true
    private var _server: String? = "http://10.0.0.1:8080/"
    private var _wakes = true
    private var _wanted = true
    private var _known: String?
    private var gates: [(name: String, gate: DispatchSemaphore, claimed: Bool)] = []
    private var failures: [String: [Error]] = [:]
    /// The keys of the registrations, in their order.
    private var _keys: [String] = []

    static let topic = "de.zeibig.zerogrid.trail"

    init(log: CallLog) {
        self.log = log
    }

    var signedIn: Bool {
        get { lock.withLock { _signedIn } }
        set { lock.withLock { _signedIn = newValue } }
    }
    var server: String? {
        get { lock.withLock { _server } }
        set { lock.withLock { _server = newValue } }
    }
    /// Whether the server wakes at all.
    var wakes: Bool {
        get { lock.withLock { _wakes } }
        set { lock.withLock { _wakes = newValue } }
    }
    /// What the server answered last, as the core keeps it.
    var known: String? {
        get { lock.withLock { _known } }
        set { lock.withLock { _known = newValue } }
    }
    var keys: [String] { lock.withLock { _keys } }

    func hold(_ name: String) -> Int {
        lock.withLock {
            gates.append((name, DispatchSemaphore(value: 0), false))
            return gates.count - 1
        }
    }
    func release(_ token: Int) { lock.withLock { gates[token].gate }.signal() }
    func fail(_ name: String, _ code: String) {
        lock.withLock { failures[name, default: []].append(CoreError.Failed(code: code, message: "kaputt")) }
    }

    private func call<T>(_ name: String, _ args: String = "", _ work: () throws -> T) throws -> T {
        let (gate, result): (DispatchSemaphore?, Result<T, Error>) = lock.withLock {
            log.add(args.isEmpty ? "core.\(name)" : "core.\(name) \(args)")
            var gate: DispatchSemaphore?
            if let index = gates.firstIndex(where: { $0.name == name && !$0.claimed }) {
                gates[index].claimed = true
                gate = gates[index].gate
            }
            if var list = failures[name], !list.isEmpty {
                let failure = list.removeFirst()
                failures[name] = list
                return (gate, .failure(failure))
            }
            return (gate, Result { try work() })
        }
        gate?.wait()
        return try result.get()
    }

    private func access() throws {
        guard _signedIn else { throw CoreError.Failed(code: "not_signed_in", message: "nobody") }
    }

    var calls: WakeCalls {
        WakeCalls(
            server: { topic in
                try self.call("server", topic) {
                    try self.access()
                    return self._wakes && topic == Self.topic ? self._server : nil
                }
            },
            known: { try self.call("known") { self._signedIn ? self._known : nil } },
            register: { token, sandbox, topic, key in
                try self.call("register", "\(token) \(sandbox) \(topic)") {
                    try self.access()
                    self._keys.append(key)
                }
            },
            unregister: { try self.call("unregister") {} },
            wanted: { try self.call("wanted") { self._wanted } },
            setWanted: { on in try self.call("setWanted", "\(on)") { self._wanted = on } })
    }
}

/// The keychain in memory; `failSave` makes the next save fail after it deleted, as `WakeStore` does.
private final class FakeStore: WakeStoring {
    private let log: CallLog
    private(set) var access: WakeAccess?
    var failSave = false

    init(log: CallLog, access: WakeAccess? = nil) {
        self.log = log
        self.access = access
    }

    func load() -> WakeAccess? { access }

    func save(_ access: WakeAccess) -> Bool {
        log.add("store.save \(access.server)")
        self.access = nil
        guard !failSave else {
            failSave = false
            return false
        }
        self.access = access
        return true
    }

    func clear() {
        log.add("store.clear")
        access = nil
    }
}

/// iOS: the permission as the test sets it, and Apple, which answers `register()` with the token.
@MainActor
private final class FakeSystem: WakeSystem {
    var state = WakePermission.unknown
    /// What the user answers to the question.
    var answer = true
    var token = Data([0xab, 0x01, 0xff])
    weak var controller: WakeController?
    private(set) var asked = 0
    private(set) var registered = 0
    private(set) var unregistered = 0
    private(set) var removed = 0

    func permission() async -> WakePermission { state }

    func askPermission() async -> Bool {
        asked += 1
        // The question stays a moment on screen.
        try? await Task.sleep(nanoseconds: 20_000_000)
        state = answer ? .granted : .denied
        return answer
    }

    func register() {
        registered += 1
        let token = token
        Task { @MainActor in self.controller?.tokenArrived(token) }
    }

    func unregister() { unregistered += 1 }
    func removeNotices() { removed += 1 }
}

@MainActor
final class WakeControllerTests: XCTestCase {
    private let server = "http://10.0.0.1:8080/"
    private let tokenHex = "ab01ff"
    private var log = CallLog()
    private var core: FakeWakeCore!
    private var store: FakeStore!
    private var system: FakeSystem!

    override func setUp() async throws {
        log = CallLog()
        core = FakeWakeCore(log: log)
        store = FakeStore(log: log)
        system = FakeSystem()
    }

    private func controller(topic: String = FakeWakeCore.topic, sandbox: Bool = true) -> WakeController {
        let controller = WakeController(
            calls: core.calls, store: store, system: system, topic: topic, sandbox: sandbox)
        system.controller = controller
        return controller
    }

    private func wait(_ what: String, _ condition: @MainActor () -> Bool) async {
        for _ in 0..<400 where !condition() {
            try? await Task.sleep(nanoseconds: 5_000_000)
        }
        XCTAssertTrue(condition(), what)
    }

    /// Time for answers that are on their way to arrive, and for those that must not come.
    private func settle() async {
        try? await Task.sleep(nanoseconds: 100_000_000)
    }

    private func isKey(_ key: String?) -> Bool {
        guard let key else { return false }
        return key.count == 64 && key.allSatisfy { "0123456789abcdef".contains($0) }
    }

    /// Started with the permission there and registered once.
    private func registered(topic: String = FakeWakeCore.topic) async -> WakeController {
        system.state = .granted
        let controller = controller(topic: topic)
        controller.started()
        await wait("registered") { self.core.keys.count == 1 }
        await settle()
        return controller
    }

    // MARK: Asking

    func testStartNeverAsks() async {
        let controller = controller()
        controller.started()
        await wait("row") { controller.row == .on }
        await settle()
        XCTAssertEqual(system.asked, 0)
        XCTAssertEqual(system.registered, 0)
        XCTAssertEqual(log.count("core.register"), 0)
        XCTAssertEqual(log.count("core.server \(FakeWakeCore.topic)"), 1)
    }

    func testFirstOpeningAsksOnce() async {
        let controller = controller()
        controller.started()
        await wait("row") { controller.row == .on }
        // Twice at once, and once more after the answer.
        controller.messagesOpened()
        controller.messagesOpened()
        await wait("registered") { self.core.keys.count == 1 }
        controller.messagesOpened()
        await settle()
        XCTAssertEqual(system.asked, 1)
        XCTAssertEqual(controller.row, .on)
        XCTAssertEqual(core.keys.count, 1)
        XCTAssertTrue(log.all.contains("core.register \(tokenHex) true \(FakeWakeCore.topic)"), "\(log.all)")
    }

    func testRefusedQuestionShowsTheWayToTheSettings() async {
        system.answer = false
        let controller = controller()
        controller.messagesOpened()
        await wait("denied") { controller.row == .denied }
        controller.messagesOpened()
        await settle()
        XCTAssertEqual(system.asked, 1)
        XCTAssertEqual(system.registered, 0)
        XCTAssertNil(store.access)
    }

    func testGrantedByNavigationNeedsNoQuestion() async {
        system.state = .granted
        let controller = controller()
        controller.started()
        await wait("registered") { self.core.keys.count == 1 }
        controller.messagesOpened()
        await settle()
        XCTAssertEqual(system.asked, 0)
        XCTAssertEqual(controller.row, .on)
        XCTAssertEqual(store.access?.server, server)
    }

    func testServerWithoutWakeHidesTheRow() async {
        core.wakes = false
        let controller = controller()
        controller.started()
        controller.messagesOpened()
        await wait("asked the server twice") { self.log.count("core.server") == 2 }
        await settle()
        XCTAssertEqual(controller.row, .hidden)
        XCTAssertEqual(system.asked, 0)
        XCTAssertEqual(system.registered, 0)
    }

    func testOtherTopicHidesTheRowAndNeverAsks() async {
        let controller = controller(topic: "de.example.trail")
        controller.started()
        controller.messagesOpened()
        await wait("asked the server twice") { self.log.count("core.server de.example.trail") == 2 }
        await settle()
        XCTAssertEqual(controller.row, .hidden)
        XCTAssertEqual(system.asked, 0)
        XCTAssertEqual(log.count("core.register"), 0)
    }

    func testNoAccountSilencesTheDeviceAndNeverAsks() async {
        // Signed out offline in an earlier run, or the app was put back from a backup:
        // the keychain, Apple's registration and the notices of the old account outlive it.
        store = FakeStore(log: log, access: WakeAccess(server: server, previewKey: String(repeating: "a", count: 64)))
        core.signedIn = false
        let controller = controller()
        controller.started()
        await wait("cleared") { self.store.access == nil }
        XCTAssertEqual(system.unregistered, 1, "Apple still delivers")
        XCTAssertEqual(system.removed, 1, "the old notices stay")
        controller.messagesOpened()
        await settle()
        XCTAssertEqual(controller.row, .hidden)
        XCTAssertEqual(system.asked, 0)
        XCTAssertEqual(system.registered, 0)
        XCTAssertEqual(core.keys.count, 0)
    }

    // MARK: Registering

    func testKeyIsStoredBeforeRegistering() async {
        _ = await registered()
        let save = log.all.firstIndex(of: "store.save \(server)")
        let register = log.all.firstIndex { $0.hasPrefix("core.register") }
        XCTAssertNotNil(save)
        XCTAssertNotNil(register)
        if let save, let register { XCTAssertLessThan(save, register) }
        XCTAssertTrue(isKey(core.keys.first), "\(core.keys)")
        XCTAssertEqual(store.access, WakeAccess(server: server, previewKey: core.keys.first ?? ""))
    }

    func testKeyIsKeptAcrossStarts() async {
        let key = String(repeating: "c", count: 64)
        store = FakeStore(log: log, access: WakeAccess(server: server, previewKey: key))
        _ = await registered()
        XCTAssertEqual(core.keys, [key])
        // The next start of the app: the same key again.
        let next = controller()
        next.started()
        await wait("registered again") { self.core.keys.count == 2 }
        XCTAssertEqual(core.keys, [key, key])
        XCTAssertEqual(store.access?.previewKey, key)
    }

    func testKeyOfAnotherServerIsNotTaken() async {
        let key = String(repeating: "c", count: 64)
        store = FakeStore(log: log, access: WakeAccess(server: "http://10.9.9.9:8080/", previewKey: key))
        _ = await registered()
        XCTAssertNotEqual(core.keys.first, key)
        XCTAssertTrue(isKey(core.keys.first))
        XCTAssertEqual(store.access?.server, server)
    }

    func testStoreThatRefusesMeansNoRegistration() async {
        system.state = .granted
        store.failSave = true
        let controller = controller()
        controller.started()
        await wait("tried to store") { self.log.count("store.save") == 1 }
        await settle()
        XCTAssertEqual(log.count("core.register"), 0)
        // Tried again in the foreground.
        controller.becameActive()
        await wait("registered") { self.core.keys.count == 1 }
        XCTAssertEqual(store.access?.previewKey, core.keys.first)
    }

    func testFailedRegistrationIsTriedAgain() async {
        system.state = .granted
        core.fail("register", "connection")
        let controller = controller()
        controller.started()
        await wait("tried") { self.log.count("core.register") == 1 }
        await settle()
        XCTAssertEqual(core.keys.count, 0)
        controller.becameActive()
        await wait("tried again") { self.core.keys.count == 1 }
        // Registered now: the foreground asks nothing more.
        controller.becameActive()
        await settle()
        XCTAssertEqual(log.count("core.register"), 2)
    }

    func testUnreachableServerAtStartIsAskedAgain() async {
        system.state = .granted
        core.fail("server", "connection")
        let controller = controller()
        controller.started()
        await wait("tried") { self.log.count("core.server") == 1 }
        await settle()
        XCTAssertEqual(controller.row, .hidden)
        controller.becameActive()
        await wait("registered") { self.core.keys.count == 1 }
        XCTAssertEqual(controller.row, .on)
    }

    // MARK: Started without a network

    func testStartOfflineShowsTheSwitchAsKnown() async {
        system.state = .granted
        core.known = server
        core.fail("server", "unreachable")
        let controller = controller()
        controller.started()
        await wait("shown") { controller.row == .on }
        await settle()
        XCTAssertEqual(log.count("core.register"), 0)
        controller.becameActive()
        await wait("registered later") { self.core.keys.count == 1 }
        XCTAssertEqual(controller.row, .on)
    }

    func testSwitchOffAfterAStartOfflineReachesTheServerLater() async {
        system.state = .granted
        core.known = server
        store = FakeStore(log: log, access: WakeAccess(server: server, previewKey: String(repeating: "a", count: 64)))
        core.fail("server", "unreachable")
        core.fail("unregister", "unreachable")
        let controller = controller()
        controller.started()
        await wait("shown") { controller.row == .on }
        controller.setWanted(false)
        XCTAssertEqual(controller.row, .off)
        XCTAssertNil(store.access)
        await wait("tried at the server") { self.log.count("core.unregister") == 1 }
        await settle()
        controller.becameActive()
        await wait("told later") { self.log.count("core.unregister") == 2 }
        await settle()
        XCTAssertEqual(controller.row, .off)
        XCTAssertEqual(core.keys.count, 0)
    }

    func testStartOfflineShowsTheSwitchOff() async {
        system.state = .granted
        core.known = server
        try? core.calls.setWanted(false)
        core.fail("server", "unreachable")
        let controller = controller()
        controller.started()
        await wait("shown") { controller.row == .off }
        XCTAssertEqual(system.registered, 0)
    }

    func testOpeningMessagesOfflineDoesNotAsk() async {
        core.known = server
        core.fail("server", "unreachable")
        let controller = controller()
        controller.messagesOpened()
        await wait("shown") { controller.row == .on }
        await settle()
        XCTAssertEqual(system.asked, 0)
    }

    func testEndedAccessStaysHiddenOffline() async {
        let controller = await registered()
        core.known = server
        controller.accessEnded()
        core.fail("server", "signed_out")
        controller.started()
        await wait("asked") { self.log.count("core.server") == 2 }
        await settle()
        XCTAssertEqual(controller.row, .hidden)
    }

    func testTwoTokensAtOnceShareTheKey() async {
        let controller = await registered()
        let gate = core.hold("register")
        controller.tokenArrived(Data([0x01]))
        controller.tokenArrived(Data([0x02]))
        // The second is stored while the first still waits for its answer.
        await wait("both stored") { self.log.count("store.save") == 3 }
        core.release(gate)
        await wait("both") { self.core.keys.count == 3 }
        XCTAssertEqual(Set(core.keys).count, 1)
        XCTAssertEqual(store.access?.previewKey, core.keys.first)
        let last = log.all.filter { $0.hasPrefix("core.register") }.last
        XCTAssertEqual(last, "core.register 02 true \(FakeWakeCore.topic)")
    }

    func testTokenBeforeTheStartWaitsForIt() async {
        system.state = .granted
        let controller = controller()
        // Held by the delegate and handed over before the start answered.
        controller.tokenArrived(Data([0x07]))
        controller.started()
        await wait("registered") { self.core.keys.count >= 1 }
        XCTAssertEqual(log.all.first { $0.hasPrefix("core.register") }, "core.register 07 true \(FakeWakeCore.topic)")
    }

    // MARK: The switch

    func testSwitchOffSilencesAndOnRegistersAgain() async {
        let controller = await registered()
        controller.setWanted(false)
        XCTAssertEqual(controller.row, .off)
        XCTAssertNil(store.access)
        XCTAssertEqual(system.unregistered, 1)
        XCTAssertEqual(system.removed, 1)
        await wait("off at the server") { self.log.count("core.unregister") == 1 }
        XCTAssertTrue(log.all.contains("core.setWanted false"))
        controller.setWanted(true)
        XCTAssertEqual(controller.row, .on)
        await wait("registered again") { self.core.keys.count == 2 }
        XCTAssertEqual(store.access?.previewKey, core.keys.last)
        XCTAssertTrue(log.all.contains("core.setWanted true"))
        XCTAssertEqual(system.asked, 0)
    }

    func testSwitchOffKeepsOffAtTheNextStart() async {
        let controller = await registered()
        controller.setWanted(false)
        await wait("stored") { self.log.count("core.setWanted") == 1 }
        let next = self.controller()
        next.started()
        await wait("off") { next.row == .off }
        await settle()
        XCTAssertEqual(core.keys.count, 1)
        XCTAssertEqual(system.registered, 1)
    }

    func testSwitchOffOfflineReachesTheServerLater() async {
        let controller = await registered()
        core.fail("unregister", "unreachable")
        controller.setWanted(false)
        await wait("tried at the server") { self.log.count("core.unregister") == 1 }
        await settle()
        controller.becameActive()
        await wait("told later") { self.log.count("core.unregister") == 2 }
        await settle()
        // Told: the next return asks nobody.
        controller.becameActive()
        await settle()
        XCTAssertEqual(log.count("core.unregister"), 2)
        XCTAssertEqual(controller.row, .off)
        XCTAssertEqual(core.keys.count, 1)
        XCTAssertNil(store.access)
    }

    func testSwitchOffOfflineReachesTheServerAtTheNextStart() async {
        let controller = await registered()
        core.fail("unregister", "unreachable")
        controller.setWanted(false)
        await wait("tried at the server") { self.log.count("core.unregister") == 1 }
        let next = self.controller()
        next.started()
        await wait("told at the start") { self.log.count("core.unregister") == 2 }
        await settle()
        XCTAssertEqual(next.row, .off)
        XCTAssertEqual(core.keys.count, 1)
    }

    func testSwitchOffWhileRegisteringRegistersAfreshWhenOn() async {
        system.state = .granted
        let gate = core.hold("register")
        let controller = controller()
        controller.started()
        await wait("registering") { self.log.count("core.register") == 1 }
        controller.setWanted(false)
        core.release(gate)
        await wait("off at the server") { self.log.count("core.unregister") == 1 }
        await settle()
        XCTAssertNil(store.access)
        XCTAssertEqual(controller.row, .off)
        // The answer to the registration of before must not make this one look done.
        controller.setWanted(true)
        await wait("registered again") { self.core.keys.count == 2 }
        XCTAssertEqual(store.access?.previewKey, core.keys.last)
    }

    // MARK: Signing out

    func testSigningOutOfflineSilencesTheDevice() async {
        let controller = await registered()
        core.fail("unregister", "connection")
        core.signedIn = false
        controller.accountChanged()
        XCTAssertNil(store.access)
        XCTAssertEqual(system.unregistered, 1)
        XCTAssertEqual(system.removed, 1)
        XCTAssertEqual(controller.row, .hidden)
        await wait("tried at the server") { self.log.count("core.unregister") == 1 }
        await wait("asked for the new account") { self.log.count("core.server") == 2 }
        await settle()
        XCTAssertNil(store.access)
        XCTAssertEqual(controller.row, .hidden)
        XCTAssertEqual(core.keys.count, 1)
        XCTAssertEqual(system.registered, 1)
    }

    func testAccessEndedSilencesOnce() async {
        let controller = await registered()
        controller.accessEnded()
        controller.accessEnded()
        await wait("tried at the server") { self.log.count("core.unregister") == 1 }
        await settle()
        XCTAssertNil(store.access)
        XCTAssertEqual(system.unregistered, 1)
        XCTAssertEqual(system.removed, 1)
        XCTAssertEqual(controller.row, .hidden)
        XCTAssertEqual(log.count("core.unregister"), 1)
    }

    func testNewAccountRegistersWithItsServer() async {
        let controller = await registered()
        core.server = "http://10.0.0.2:8080/"
        controller.accountChanged()
        await wait("registered for the new one") { self.core.keys.count == 2 }
        XCTAssertEqual(store.access?.server, "http://10.0.0.2:8080/")
        XCTAssertNotEqual(core.keys[0], core.keys[1])
        XCTAssertEqual(controller.row, .on)
    }

    func testLateAnswerOfTheOldAccountIsDropped() async {
        system.state = .granted
        // The old account's server takes the registration, but answers late.
        let gate = core.hold("register")
        let controller = controller()
        controller.started()
        await wait("registering") { self.log.count("core.register") == 1 }
        core.server = "http://10.0.0.2:8080/"
        controller.accountChanged()
        core.release(gate)
        // The same token must still go to the new account's server, with a key of its own.
        await wait("registered for the new one") { self.core.keys.count == 2 }
        await settle()
        XCTAssertEqual(controller.row, .on)
        XCTAssertEqual(store.access?.server, "http://10.0.0.2:8080/")
        XCTAssertEqual(store.access?.previewKey, core.keys.last)
        XCTAssertNotEqual(core.keys.first, core.keys.last)
    }

    func testLateRefusalOfTheOldAccountKeepsTheRow() async {
        system.state = .granted
        let gate = core.hold("register")
        core.fail("register", "wrong_topic")
        let controller = controller()
        controller.started()
        await wait("registering") { self.log.count("core.register") == 1 }
        core.server = "http://10.0.0.2:8080/"
        controller.accountChanged()
        core.release(gate)
        await wait("registered for the new one") { self.core.keys.count == 1 }
        await settle()
        XCTAssertEqual(controller.row, .on)
        XCTAssertEqual(store.access?.previewKey, core.keys.first)
    }

    func testLateServerAnswerOfTheOldAccountIsDropped() async {
        system.state = .granted
        let gate = core.hold("server")
        let controller = controller()
        controller.started()
        await wait("asking") { self.log.count("core.server") == 1 }
        core.signedIn = false
        controller.accountChanged()
        core.release(gate)
        await wait("asked for the new account") { self.log.count("core.server") == 2 }
        await settle()
        XCTAssertEqual(controller.row, .hidden)
        XCTAssertEqual(system.registered, 0)
        XCTAssertNil(store.access)
    }

    // MARK: The settings of the iPhone

    func testComingBackFromTheSettingsRegisters() async {
        system.state = .denied
        let controller = controller()
        controller.started()
        await wait("denied") { controller.row == .denied }
        system.state = .granted
        controller.becameActive()
        await wait("registered") { self.core.keys.count == 1 }
        XCTAssertEqual(controller.row, .on)
        XCTAssertEqual(system.asked, 0)
    }

    func testTurnedOffInTheSettingsShowsTheWayThere() async {
        let controller = await registered()
        system.state = .denied
        controller.becameActive()
        await wait("denied") { controller.row == .denied }
        await settle()
        XCTAssertEqual(core.keys.count, 1)
    }

    // MARK: Environment

    func testSandboxIsReadFromTheProfile() {
        func profile(_ environment: String?) -> Data {
            let entitlement = environment.map { "<key>aps-environment</key><string>\($0)</string>" } ?? ""
            let plist = """
                <?xml version="1.0" encoding="UTF-8"?>
                <!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
                <plist version="1.0"><dict><key>Name</key><string>Trail</string>
                <key>Entitlements</key><dict>\(entitlement)<key>get-task-allow</key><true/></dict></dict></plist>
                """
            // The plist lies inside the signature, between bytes that are no text.
            return Data([0x30, 0x82, 0x0f, 0xff, 0x00, 0x06]) + Data(plist.utf8) + Data([0xa0, 0x00, 0x31, 0xfe])
        }
        XCTAssertTrue(WakeController.isSandbox(profile: profile("development")))
        XCTAssertFalse(WakeController.isSandbox(profile: profile("production")))
        XCTAssertFalse(WakeController.isSandbox(profile: profile(nil)))
        XCTAssertFalse(WakeController.isSandbox(profile: nil))
        XCTAssertFalse(WakeController.isSandbox(profile: Data([0x30, 0x82, 0x00])))
    }

    func testSandboxGoesToTheServer() async {
        system.state = .granted
        let controller = controller(sandbox: false)
        controller.started()
        await wait("registered") { self.core.keys.count == 1 }
        XCTAssertTrue(log.all.contains("core.register \(tokenHex) false \(FakeWakeCore.topic)"))
    }
}
