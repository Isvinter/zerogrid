import Combine
import CoreLocation
import XCTest
@testable import ZeroGridTrail

/// A stand-in for the core's live calls that behaves as the core does: a stop
/// cancels a start that waits for the server, and every change is told on the
/// main thread, later than the call that caused it. A held call waits for
/// `release`, so that the test decides when it returns: a start before it has
/// an answer of the server ("start") or once it began ("started"), any other
/// after it has taken its own.
private final class FakeLiveCore: @unchecked Sendable {
    let changes = PassthroughSubject<LiveNews, Never>()
    let positionsChanges = PassthroughSubject<Void, Never>()
    private let lock = NSLock()
    private var _log: [String] = []
    private var gates: [(name: String, gate: DispatchSemaphore, claimed: Bool)] = []
    private var failures: [String: String] = [:]
    private var _running: LiveInfo?
    private var _people: [LivePositionInfo] = []
    private var _missesStops = false
    private var _offline = false
    private var _ending = false
    private var orders = 0
    private var began: Int64 = 1_000

    var log: [String] { lock.withLock { _log } }
    var running: LiveInfo? {
        get { lock.withLock { _running } }
        set { lock.withLock { _running = newValue } }
    }
    var people: [LivePositionInfo] {
        get { lock.withLock { _people } }
        set { lock.withLock { _people = newValue } }
    }
    /// How many starts began something.
    var begins: Int64 { lock.withLock { began - 1_000 } }
    /// A start does not hear of a stop that came before it got through to the core.
    var missesStops: Bool {
        get { lock.withLock { _missesStops } }
        set { lock.withLock { _missesStops = newValue } }
    }

    /// Ends do not get through to the server.
    var offline: Bool {
        get { lock.withLock { _offline } }
        set { lock.withLock { _offline = newValue } }
    }
    /// An end waits for the server.
    var ending: Bool {
        get { lock.withLock { _ending } }
        set { lock.withLock { _ending = newValue } }
    }

    /// The server knows of the end now.
    func getThrough() {
        ending = false
        tell(nil)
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
    func fail(_ name: String, _ code: String) { lock.withLock { failures[name] = code } }

    /// The core ends it by itself.
    func end(_ how: String) {
        running = nil
        tell(nil, how)
    }

    func tell(_ status: LiveInfo?, _ ended: String = "") {
        DispatchQueue.main.async { self.changes.send(LiveNews(status: status, ended: ended)) }
    }

    /// Logs the call; returns what holds it. No call comes on the main thread.
    private func enter(_ name: String, _ args: String = "") throws -> DispatchSemaphore? {
        XCTAssertFalse(Thread.isMainThread, name)
        return try lock.withLock {
            _log.append(args.isEmpty ? name : "\(name) \(args)")
            if let code = failures.removeValue(forKey: name) { throw CoreError.Failed(code: code, message: "broken") }
            guard let index = gates.firstIndex(where: { $0.name == name && !$0.claimed }) else { return nil }
            gates[index].claimed = true
            return gates[index].gate
        }
    }

    private func start(_ recipients: [String], _ seconds: UInt64?) throws {
        let order = lock.withLock { () -> Int in
            orders += 1
            return orders
        }
        let lasting = seconds.map { "\($0)" } ?? "-"
        try enter("start", "\(recipients.joined(separator: ",")) \(lasting)")?.wait()
        try lock.withLock {
            guard orders == order || _missesStops else {
                throw CoreError.Failed(code: "live_cancelled", message: "cancelled")
            }
            if _running != nil { tell(nil, "stopped") }
            began += 1
            _running = LiveInfo(
                recipients: recipients, beganAtMs: began, untilMs: seconds.map { began + Int64($0) * 1000 },
                lastSentMs: nil, problem: "")
            tell(_running)
        }
        try enter("started")?.wait()
    }

    private func stop() throws {
        let ended = lock.withLock { () -> Bool in
            orders += 1
            defer { _running = nil }
            if _running != nil && _offline { _ending = true }
            return _running != nil
        }
        if ended { tell(nil, "stopped") }
        try enter("stop")?.wait()
    }

    var calls: LiveCalls {
        LiveCalls(
            start: { try self.start($0, $1) },
            stop: { try self.stop() },
            status: {
                let status = self.running
                try self.enter("status")?.wait()
                return status
            },
            ending: {
                let ending = self.ending
                (try? self.enter("ending"))??.wait()
                return ending
            },
            watch: { on in _ = try? self.enter("watch", "\(on)") },
            positions: {
                let people = self.people
                try self.enter("positions")?.wait()
                return people
            })
    }
}

@MainActor
private final class FakeBackground: BackgroundTime {
    var begun = 0
    var ended = 0
    var expire: (() -> Void)?
    var holds: Bool { begun > ended }

    func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? {
        begun += 1
        expire = expired
        return begun
    }

    func endBackgroundTask(_ id: Int) {
        XCTAssertEqual(id, begun)
        ended += 1
    }
}

@MainActor
final class LiveControllerTests: XCTestCase {
    private var sandbox: Sandbox!
    private var manager: FakeLocationManager!
    private var location: LocationService!
    private var core: FakeLiveCore!
    private var background: FakeBackground!

    override func setUp() async throws {
        sandbox = try Sandbox()
        core = FakeLiveCore()
        background = FakeBackground()
        locate(.authorizedWhenInUse)
    }

    override func tearDown() async throws {
        location = nil
        sandbox.remove()
    }

    /// The GPS with this permission.
    private func locate(_ status: CLAuthorizationStatus) {
        manager = FakeLocationManager()
        manager.authorizationStatus = status
        location = LocationService(core: sandbox.host.core, manager: manager)
    }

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

    private func controller(ageSeconds: Double = 10) -> LiveController {
        LiveController(
            calls: core.calls, location: location, changes: core.changes.eraseToAnyPublisher(),
            positions: core.positionsChanges.eraseToAnyPublisher(), background: background,
            ageSeconds: ageSeconds, endingSeconds: 0.3)
    }

    /// A controller that has read what runs.
    private func ready() async -> LiveController {
        let controller = controller()
        await wait("read") { self.core.count("positions") == 1 }
        await settle()
        return controller
    }

    /// One that sends to kim.
    private func sending(_ duration: LiveDuration = .hour) async -> LiveController {
        let controller = await ready()
        controller.start(to: ["kim"], lasting: duration)
        await wait("sending") { controller.status != nil && !controller.starting }
        return controller
    }

    private func info(_ began: Int64 = 5) -> LiveInfo {
        LiveInfo(recipients: ["kim"], beganAtMs: began, untilMs: nil, lastSentMs: nil, problem: "")
    }

    private func person(_ id: String) -> LivePositionInfo {
        LivePositionInfo(
            user: id, name: id, lat: 47.5, lon: 11.5, accuracyM: nil, courseDeg: nil, atMs: 1, untilMs: nil)
    }

    private var live: Bool { location.isRequired(.live) }

    // MARK: Sending

    func testAskingForTheGPSOnlyWhileSending() async {
        let controller = await ready()
        XCTAssertFalse(live)
        let held = core.hold("start")
        controller.start(to: ["kim", "sam"], lasting: .hour)
        XCTAssertTrue(controller.starting)
        await wait("asked") { self.core.count("start ") == 1 }
        XCTAssertTrue(live, "the phone may be locked before the server answers")
        XCTAssertNil(controller.status)
        // One start at a time.
        controller.start(to: ["sam"], lasting: .hour)

        core.release(held)
        await wait("sending") { controller.status != nil && !controller.starting }
        XCTAssertEqual(controller.status?.recipients, ["kim", "sam"])
        XCTAssertTrue(live)
        XCTAssertTrue(manager.updating)
        XCTAssertTrue(manager.allowsBackgroundLocationUpdates)
        XCTAssertNil(controller.message)

        XCTAssertEqual([manager.starts, manager.stops, manager.backgroundEnds], [1, 0, 0])

        controller.stop()
        await wait("stopped") { self.core.running == nil }
        await settle()
        XCTAssertFalse(live)
        XCTAssertFalse(manager.updating)
        XCTAssertNil(controller.status)
        XCTAssertNil(controller.message, "asked for: nothing to say")
        XCTAssertEqual(core.log.filter { $0.hasPrefix("start") }, ["start kim,sam 3600", "started"])
    }

    /// iOS does not let the GPS start again once the phone is locked: it runs through.
    func testReplacingKeepsTheGPS() async {
        let controller = await sending()
        var gone = false
        let watch = controller.$status.sink { if $0 == nil { gone = true } }
        let held = core.hold("started")
        let reading = core.hold("status")
        controller.start(to: ["sam"], lasting: .untilOff)
        // The end of the first one is known, the answer to the second is not.
        await wait("replaced") { self.core.running?.recipients == ["sam"] }
        await settle()
        XCTAssertTrue(live)
        core.release(reading)
        core.release(held)
        await wait("sending") { controller.status?.recipients == ["sam"] && !controller.starting }
        await settle()
        watch.cancel()
        XCTAssertFalse(gone, "the end of the old one is none for the user")
        XCTAssertTrue(live)
        XCTAssertTrue(manager.updating)
        XCTAssertTrue(manager.allowsBackgroundLocationUpdates)
        XCTAssertEqual([manager.starts, manager.stops, manager.backgroundEnds], [1, 0, 0])
        XCTAssertNil(controller.message)
    }

    /// The state read between the end of the old one and the begin of the new one says that nothing runs.
    func testReplacingKeepsTheGPSWhenAReadFallsBetween() async {
        let controller = await sending()
        let first = core.running
        let begun = core.hold("started")
        controller.start(to: ["sam"], lasting: .hour)
        await wait("replaced") { self.core.running?.recipients == ["sam"] }
        await settle()
        let second = core.running
        // This read takes "nothing runs" and comes back after the start was answered.
        let held = core.hold("status")
        let reads = core.count("status")
        core.running = nil
        core.tell(first)
        await wait("read") { self.core.count("status") > reads }
        core.running = second
        core.release(begun)
        await settle()
        XCTAssertTrue(controller.starting, "done only once the state is known")
        XCTAssertTrue(live)
        core.release(held)
        await wait("sending") { controller.status?.recipients == ["sam"] && !controller.starting }
        XCTAssertEqual([manager.starts, manager.stops, manager.backgroundEnds], [1, 0, 0])
    }

    /// The old one runs out while the new one waits: told, and the GPS stays for the new one.
    func testAnEndDuringAStartKeepsTheGPS() async {
        let controller = await sending()
        let held = core.hold("start")
        controller.start(to: ["sam"], lasting: .hour)
        await wait("asked") { self.core.count("start ") == 2 }
        core.end("over")
        await wait("over") { controller.status == nil }
        XCTAssertEqual(controller.message, "Dein Live-Standort ist abgelaufen.")
        XCTAssertTrue(live)
        core.release(held)
        await wait("sending") { controller.status?.recipients == ["sam"] && !controller.starting }
        XCTAssertEqual([manager.starts, manager.stops, manager.backgroundEnds], [1, 0, 0])
    }

    /// A start that fails leaves the one that runs as it is.
    func testAFailedReplacementKeepsWhatRuns() async {
        let controller = await sending()
        core.fail("start", "unreachable")
        controller.start(to: ["sam"], lasting: .hour)
        await wait("failed") { !controller.starting }
        XCTAssertEqual(controller.message, "Server nicht erreichbar")
        XCTAssertEqual(controller.status?.recipients, ["kim"])
        XCTAssertTrue(live)
        XCTAssertEqual(manager.stops, 0)
    }

    func testHowLong() async {
        let controller = await ready()
        for (duration, seconds) in [(LiveDuration.hour, "3600"), (.fourHours, "14400"), (.untilOff, "-")] {
            controller.start(to: ["kim"], lasting: duration)
            await wait("sending") { !controller.starting }
            XCTAssertEqual(core.log.last { $0.hasPrefix("start ") }, "start kim \(seconds)")
        }
        controller.start(to: [], lasting: .hour)
        XCTAssertFalse(controller.starting, "nobody to send it to")
    }

    /// "Abbrechen" ends also what ran before, and says so; nothing to say if nothing ran.
    func testACalledOffStartTellsThatTheOldOneEnded() async {
        let controller = await sending()
        controller.cancelStart()
        XCTAssertNotNil(controller.status, "nothing starts: what runs stays")
        let held = core.hold("start")
        controller.start(to: ["sam"], lasting: .hour)
        await wait("asked") { self.core.count("start ") == 2 }
        controller.cancelStart()
        XCTAssertNil(controller.status)
        XCTAssertFalse(controller.starting)
        XCTAssertFalse(live)
        XCTAssertEqual(controller.message, "Dein Live-Standort ist beendet.")
        core.release(held)
        await settle()
        XCTAssertNil(controller.status)
        XCTAssertEqual(controller.message, "Dein Live-Standort ist beendet.")
        XCTAssertEqual(controller.begun, 1)

        let again = core.hold("start")
        controller.start(to: ["sam"], lasting: .hour)
        XCTAssertNil(controller.message)
        controller.cancelStart()
        XCTAssertNil(controller.message)
        core.release(again)
        await settle()
        XCTAssertNil(controller.status)
    }

    func testStopReleasesTheGPSAtOnce() async {
        let controller = await sending()
        let held = core.hold("stop")
        controller.stop()
        XCTAssertFalse(live)
        XCTAssertFalse(manager.updating)
        XCTAssertNil(controller.status)
        await settle()
        XCTAssertFalse(live)
        XCTAssertNil(controller.status)
        core.release(held)
    }

    func testTheEndFromTheCoreReleasesTheGPS() async {
        let ends = [
            ("over", "Dein Live-Standort ist abgelaufen."),
            ("silent", "Dein Live-Standort ist beendet: 12 Stunden lang konnte nichts gesendet werden."),
            ("elsewhere", "Du sendest deinen Standort jetzt von einem anderen Gerät."),
            ("no_recipient", "Es ist niemand mehr da, der deinen Standort sehen kann."), ("signed_out", nil),
        ]
        for (word, text) in ends {
            core = FakeLiveCore()
            let controller = await sending()
            // At once, not only when the state was read anew.
            let held = core.hold("status")
            core.end(word)
            await wait(word) { !self.live }
            XCTAssertFalse(manager.updating, word)
            XCTAssertNil(controller.status, word)
            XCTAssertEqual(controller.message, text, word)
            core.release(held)
        }
    }

    /// "stopped", and an end that got through, may be about what ran before: only the state
    /// of the core says whether something runs.
    func testStoppedIsOnlyAReasonToRead() async {
        let controller = await sending()
        for word in ["stopped", ""] {
            let held = core.hold("status")
            let reads = core.count("status")
            core.tell(nil, word)
            await wait("read") { self.core.count("status") > reads }
            await settle()
            XCTAssertNotNil(controller.status, word)
            XCTAssertTrue(live)
            XCTAssertEqual(manager.stops, 0)
            core.release(held)
            await settle()
            XCTAssertNotNil(controller.status, "the core still sends")
        }

        core.end("stopped")
        await wait("ended") { controller.status == nil }
        XCTAssertFalse(live)
        XCTAssertNil(controller.message, "asked for: nothing to say")
    }

    /// The sheet closes with this, and stays with the error of a start that failed.
    func testTellsThatAStartBegan() async {
        let controller = await ready()
        core.fail("start", "unreachable")
        controller.start(to: ["kim"], lasting: .hour)
        await wait("failed") { !controller.starting }
        XCTAssertEqual(controller.begun, 0)
        controller.start(to: ["kim"], lasting: .hour)
        await wait("sending") { controller.begun == 1 }
        XCTAssertNotNil(controller.status)
        XCTAssertFalse(controller.starting)
    }

    /// What the core has at the start of the app goes on, and shows.
    func testGoesOnAfterARestart() async {
        core.running = info()
        let controller = controller()
        await wait("goes on") { controller.status != nil }
        XCTAssertEqual(controller.status, info())
        XCTAssertTrue(live)
        XCTAssertTrue(manager.allowsBackgroundLocationUpdates)
    }

    func testNewsOfTheCoreShow() async {
        let controller = await sending()
        var reported = controller.status
        reported?.problem = "unreachable"
        core.running = reported
        core.tell(reported)
        await wait("the problem") { controller.status?.problem == "unreachable" }
        XCTAssertTrue(live)
    }

    func testARecordingGoesOnWithoutIt() async {
        location.require(.recording)
        let controller = await sending()
        controller.stop()
        XCTAssertTrue(location.isRequired(.recording))
        XCTAssertTrue(manager.updating)
        XCTAssertTrue(manager.allowsBackgroundLocationUpdates)
    }

    func testErrorsOfAStart() async {
        let controller = await ready()
        core.fail("start", "live_unsupported")
        controller.start(to: ["kim"], lasting: .hour)
        XCTAssertTrue(live)
        await wait("refused") { !controller.starting }
        XCTAssertFalse(manager.updating)
        XCTAssertEqual(
            controller.message, "Der Server ist zu alt für den Live-Standort. Bitte den Server aktualisieren.")
        XCTAssertFalse(live)
        // Another start or a stop was faster: not an error of the one who asked.
        core.fail("start", "live_cancelled")
        controller.start(to: ["kim"], lasting: .hour)
        await wait("cancelled") { !controller.starting }
        XCTAssertNil(controller.message)
        XCTAssertFalse(live)
    }

    /// With the calls of the core itself, where nobody is signed in.
    func testTheCoreRefusesWithoutAnAccount() async {
        let controller = LiveController(host: sandbox.host, location: location)
        controller.setMapVisible(true)
        controller.start(to: ["01900000-0000-7000-8000-000000000001"], lasting: .untilOff)
        await wait("refused") { !controller.starting }
        XCTAssertEqual(controller.message, "Melde dich an einem Server an, um deinen Standort zu senden.")
        controller.stop()
        await settle()
        XCTAssertNil(controller.status)
        XCTAssertTrue(controller.people.isEmpty)
        XCTAssertFalse(live)
    }

    // MARK: An end the server does not know

    /// Longer than an end may wait before it shows.
    private func aWhile() async {
        try? await Task.sleep(nanoseconds: 500_000_000)
    }

    func testAnEndWithoutANetworkShowsUntilItIsThrough() async {
        let controller = await sending()
        core.offline = true
        controller.stop()
        XCTAssertTrue(background.holds, "at once: the phone may be locked now")
        XCTAssertFalse(live)
        await settle()
        XCTAssertFalse(controller.ending, "not yet")
        await wait("shows") { controller.ending }
        XCTAssertTrue(background.holds)
        XCTAssertFalse(live)
        XCTAssertNil(controller.status)
        core.getThrough()
        await wait("through") { !controller.ending }
        XCTAssertFalse(background.holds)
        XCTAssertEqual(background.begun, 1)
        XCTAssertNil(controller.message)
        XCTAssertFalse(live)
    }

    /// Also one that only takes a moment to get through.
    func testAnEndThatGetsThroughDoesNotShow() async {
        for moment in [false, true] {
            core = FakeLiveCore()
            background = FakeBackground()
            let controller = await sending()
            var shown = false
            let watch = controller.$ending.sink { if $0 { shown = true } }
            core.offline = moment
            controller.stop()
            XCTAssertTrue(background.holds)
            await settle()
            XCTAssertEqual(background.holds, moment)
            if moment { core.getThrough() }
            await aWhile()
            XCTAssertFalse(shown)
            XCTAssertFalse(background.holds)
            watch.cancel()
        }
    }

    /// iOS grants no more time: given back, and asked for again only once the app was in front.
    func testTheTimeInTheBackgroundIsGivenBack() async {
        let controller = await sending()
        core.offline = true
        controller.stop()
        await wait("shows") { controller.ending }
        background.expire?()
        XCTAssertFalse(background.holds)
        core.tell(nil, "stopped")
        await settle()
        XCTAssertEqual(background.begun, 1)
        XCTAssertTrue(controller.ending)
        controller.setMapVisible(true)
        XCTAssertTrue(background.holds)
        core.getThrough()
        await wait("through") { !controller.ending && !self.background.holds }
        XCTAssertEqual(background.begun, 2)
    }

    /// An end of before the app was closed waits as well.
    func testAnEndOfBeforeARestartShows() async {
        core.ending = true
        let controller = controller()
        await wait("shows") { controller.ending }
        XCTAssertTrue(background.holds)
        XCTAssertFalse(live)
        controller.reset()
        XCTAssertFalse(controller.ending, "not of another account")
        XCTAssertFalse(background.holds)
        core.ending = false
        await aWhile()
        XCTAssertFalse(controller.ending)
    }

    func testANewStartTakesThePlaceOfTheEnd() async {
        let controller = await sending()
        core.offline = true
        controller.stop()
        await wait("shows") { controller.ending }
        // One that fails changes nothing about it.
        core.fail("start", "unreachable")
        controller.start(to: ["kim"], lasting: .hour)
        XCTAssertFalse(controller.ending)
        await wait("failed") { !controller.starting }
        await wait("shows again") { controller.ending }
        controller.start(to: ["kim"], lasting: .hour)
        XCTAssertFalse(controller.ending)
        await wait("sending") { controller.status != nil }
        await aWhile()
        XCTAssertFalse(controller.ending, "the bar is there")
        // The old end gets through: what is sent now stays.
        core.ending = false
        core.tell(core.running)
        await aWhile()
        XCTAssertNotNil(controller.status)
        XCTAssertFalse(controller.ending)
        XCTAssertFalse(background.holds)
        XCTAssertTrue(live)
    }

    // MARK: Permission

    func testWithoutPermissionNothingStarts() async {
        locate(.denied)
        let controller = await ready()
        controller.start(to: ["kim"], lasting: .hour)
        await settle()
        XCTAssertFalse(controller.starting)
        XCTAssertEqual(controller.message, LiveTexts.noPermission)
        XCTAssertEqual(core.count("start "), 0)
        XCTAssertFalse(live)
    }

    /// Nobody was asked yet: first the question, then the start, unless it is refused.
    func testAsksForThePermissionFirst() async {
        for (answer, starts) in [(CLAuthorizationStatus.authorizedWhenInUse, 1), (.denied, 0)] {
            core = FakeLiveCore()
            locate(.notDetermined)
            let controller = await ready()
            controller.start(to: ["kim"], lasting: .hour)
            await settle()
            XCTAssertEqual(manager.authorizationRequests, 1)
            XCTAssertEqual(core.count("start "), 0)
            core.tell(nil, "over")
            await settle()
            XCTAssertFalse(live, "only once it is given, whatever the core tells meanwhile")
            manager.setAuthorization(answer)
            await wait("answered") { !controller.starting }
            XCTAssertEqual(core.count("start "), starts)
            XCTAssertEqual(live, starts == 1)
            XCTAssertEqual(controller.message, starts == 1 ? nil : LiveTexts.noPermission)
        }
    }

    /// Called off before iOS was answered: the answer starts nothing.
    func testAResetForgetsTheQuestion() async {
        locate(.notDetermined)
        let controller = await ready()
        controller.start(to: ["kim"], lasting: .hour)
        controller.reset()
        XCTAssertFalse(controller.starting)
        manager.setAuthorization(.authorizedWhenInUse)
        await settle()
        XCTAssertEqual(core.count("start "), 0)
        XCTAssertFalse(live)
    }

    func testLosingPermissionEnds() async {
        let controller = await sending()
        manager.setAuthorization(.denied)
        await wait("ended") { self.core.running == nil }
        XCTAssertFalse(live)
        XCTAssertNil(controller.status)
        XCTAssertEqual(controller.message, LiveTexts.noPermission)
    }

    /// "Einmal erlauben" has run out: iOS would ask again, but nobody is there to answer.
    func testAPermissionThatRanOutEnds() async {
        let controller = await sending()
        manager.setAuthorization(.notDetermined)
        await wait("ended") { self.core.running == nil }
        XCTAssertFalse(live)
        XCTAssertNil(controller.status)
        XCTAssertEqual(controller.message, LiveTexts.noPermission)
    }

    /// The same if it was only given for this share.
    func testAPermissionGivenOnceThatRanOutEnds() async {
        locate(.notDetermined)
        let controller = await ready()
        controller.start(to: ["kim"], lasting: .hour)
        manager.setAuthorization(.authorizedWhenInUse)
        await wait("sending") { controller.status != nil && !controller.starting }
        manager.setAuthorization(.notDetermined)
        await wait("ended") { self.core.running == nil }
        XCTAssertFalse(live)
        XCTAssertEqual(controller.message, LiveTexts.noPermission)
    }

    /// After a restart it is asked for again, and what runs goes on meanwhile. iOS
    /// tells the permission once at the start, also when it is as before.
    func testAfterARestartThePermissionIsAskedForAgain() async {
        locate(.notDetermined)
        core.running = info()
        let controller = controller()
        manager.setAuthorization(.notDetermined)
        await wait("goes on") { controller.status != nil }
        manager.setAuthorization(.notDetermined)
        await settle()
        XCTAssertGreaterThan(manager.authorizationRequests, 0)
        XCTAssertNotNil(core.running)
        XCTAssertTrue(live)
        manager.setAuthorization(.authorizedWhenInUse)
        XCTAssertTrue(manager.updating)
    }

    /// iOS ends the app when the permission is taken away in the settings: noticed at the next start.
    func testWithoutPermissionItDoesNotGoOnAfterARestart() async {
        locate(.denied)
        core.running = info()
        let controller = controller()
        await wait("ended") { self.core.running == nil && controller.message != nil }
        XCTAssertFalse(live)
        XCTAssertNil(controller.status)
        XCTAssertEqual(controller.message, LiveTexts.noPermission)
    }

    // MARK: What comes late

    func testALateStartAfterResetDoesNothing() async {
        for misses in [false, true] {
            core = FakeLiveCore()
            core.missesStops = misses
            let controller = await ready()
            let held = core.hold("start")
            controller.start(to: ["kim"], lasting: .hour)
            await wait("asked") { self.core.count("start ") == 1 }
            controller.reset()
            XCTAssertFalse(controller.starting)
            XCTAssertFalse(live, "at once")
            await wait("the stop does not wait for the start") { self.core.count("stop") == 1 }
            await settle()
            let reads = core.count("status")
            var asked = false
            let watch = controller.$status.sink { if $0 != nil { asked = true } }
            core.release(held)
            await wait("the start came back") { self.core.count("status") > reads }
            await wait("ended") { self.core.running == nil }
            await settle()
            XCTAssertFalse(asked, "never shown, not even for a moment")
            XCTAssertFalse(live)
            XCTAssertNil(controller.message)
            XCTAssertNil(core.running, "nothing is sent unseen")
            XCTAssertEqual(core.begins, misses ? 1 : 0)
            watch.cancel()
        }
    }

    func testALateStartAfterStopDoesNothing() async {
        for misses in [false, true] {
            core = FakeLiveCore()
            core.missesStops = misses
            let controller = await ready()
            let held = core.hold("start")
            controller.start(to: ["kim"], lasting: .hour)
            await wait("asked") { self.core.count("start ") == 1 }
            controller.stop()
            XCTAssertFalse(controller.starting)
            XCTAssertFalse(live, "at once")
            XCTAssertFalse(manager.updating)
            await wait("the stop does not wait for the start") { self.core.count("stop") == 1 }
            await settle()
            let reads = core.count("status")
            core.release(held)
            await wait("the start came back") { self.core.count("status") > reads }
            await wait("ended") { self.core.running == nil }
            await settle()
            XCTAssertFalse(live)
            XCTAssertNil(controller.status)
            XCTAssertNil(controller.message)
            XCTAssertNil(core.running)
            // The next one is not held up by it.
            controller.start(to: ["sam"], lasting: .hour)
            await wait("sending") { controller.status?.recipients == ["sam"] }
            XCTAssertTrue(live)
        }
    }

    /// It began in the core although it was called off, and the core says so before it can be ended.
    func testWhatACalledOffStartBeganIsNotShown() async {
        core.missesStops = true
        let controller = await ready()
        let held = core.hold("start")
        let begun = core.hold("started")
        controller.start(to: ["kim"], lasting: .hour)
        await wait("asked") { self.core.count("start ") == 1 }
        controller.reset()
        await wait("stop") { self.core.count("stop") == 1 }
        core.release(held)
        await wait("begun") { self.core.running != nil }
        await settle()
        XCTAssertNil(controller.status)
        XCTAssertFalse(live)
        core.release(begun)
        await wait("ended") { self.core.running == nil }
        await settle()
        XCTAssertNil(controller.status)
        XCTAssertFalse(live)
    }

    /// A start right after a stop is not the one the stop means.
    func testStartingAgainRightAfterAStop() async {
        let controller = await sending()
        let held = core.hold("stop")
        controller.stop()
        controller.start(to: ["sam"], lasting: .hour)
        await settle()
        XCTAssertEqual(core.count("start "), 1, "the stop comes first")
        core.release(held)
        await wait("sending") { controller.status?.recipients == ["sam"] && !controller.starting }
        await settle()
        XCTAssertEqual(controller.status?.recipients, ["sam"])
        XCTAssertTrue(live)
    }

    /// News and answers from before the end do not bring it back.
    func testAnOldStateDoesNotWinOverANewer() async {
        let controller = await sending()
        let old = controller.status
        var back = false
        // A status read before the stop, on its way when the stop comes.
        let held = core.hold("status")
        let reads = core.count("status")
        core.tell(old)
        await wait("read") { self.core.count("status") > reads }
        await settle()
        controller.stop()
        let watch = controller.$status.sink { if $0 != nil { back = true } }
        core.tell(old)
        core.release(held)
        await settle()
        XCTAssertFalse(back)
        XCTAssertFalse(live)
        watch.cancel()
    }

    // MARK: The positions of others

    func testPeopleAreReadAnew() async {
        core.people = [person("kim")]
        let controller = await ready()
        XCTAssertEqual(controller.people.map(\.user), ["kim"])
        core.people = [person("kim"), person("sam")]
        core.positionsChanges.send()
        await wait("sam") { controller.people.count == 2 }
    }

    /// Only while the map shows; on its return nobody is shown who is gone meanwhile.
    func testWatchesWhileTheMapShows() async {
        let controller = await ready()
        controller.setMapVisible(true)
        controller.setMapVisible(false)
        core.people = [person("kim")]
        controller.setMapVisible(true)
        await wait("read") { !controller.people.isEmpty }
        XCTAssertEqual(core.log.filter { $0.hasPrefix("watch") }, ["watch true", "watch false", "watch true"])
        XCTAssertFalse(live, "looking needs no GPS")
    }

    /// The age grows by itself, but only on screen and while there is one to show.
    func testTheAgeGrowsOnlyWhileItShows() async {
        let controller = controller(ageSeconds: 0.02)
        var shown: [[String]] = []
        controller.onPeople = { people, _ in shown.append(people.map(\.user)) }
        controller.setMapVisible(true)
        await settle()
        let nobody = shown.count
        await settle()
        XCTAssertEqual(shown.count, nobody, "nobody to see, nothing sent: nothing runs")

        core.people = [person("kim")]
        core.positionsChanges.send()
        await wait("kim") { shown.last == ["kim"] }
        let before = (shown.count, controller.now)
        await wait("older") { shown.count > before.0 + 2 }
        XCTAssertGreaterThan(controller.now, before.1)

        controller.setMapVisible(false)
        await settle()
        let hidden = shown.count
        await settle()
        XCTAssertEqual(shown.count, hidden, "no timer runs on in the background")
        controller.setMapVisible(true)
        XCTAssertGreaterThan(shown.count, hidden, "back on screen at once")

        core.people = []
        controller.reset()
        XCTAssertEqual(shown.last, [], "those of the account before are gone at once")
        await settle()
        let gone = shown.count
        await settle()
        XCTAssertEqual(shown.count, gone)
    }

    /// The time left in the bar too.
    func testTheTimeLeftFollowsWhileSending() async {
        let controller = controller(ageSeconds: 0.02)
        controller.setMapVisible(true)
        await wait("read") { self.core.count("positions") > 0 }
        controller.start(to: ["kim"], lasting: .hour)
        await wait("sending") { controller.status != nil }
        let before = controller.now
        await wait("later") { controller.now > before }
        controller.stop()
        await settle()
        let after = controller.now
        await settle()
        XCTAssertEqual(controller.now, after)
    }

    /// The stand-in of the UI tests: kim sends, and the own one runs without a server.
    func testTheFakeSendsAndEnds() async {
        let controller = LiveController.fake(location: location)
        await wait("kim") { controller.people.map(\.user) == ["kim"] }
        controller.start(to: ["sam"], lasting: .hour)
        await wait("sending") { controller.status?.recipients == ["sam"] && !controller.starting }
        XCTAssertNotNil(controller.status?.untilMs)
        controller.stop()
        await settle()
        XCTAssertNil(controller.status)
        XCTAssertNil(controller.message)
        XCTAssertFalse(live)
    }

    func testResetForgetsPeople() async {
        core.people = [person("kim")]
        let controller = await sending()
        XCTAssertEqual(controller.people.count, 1)
        controller.message = "Text"
        // An answer for the account before is still on its way.
        let held = core.hold("positions")
        core.positionsChanges.send()
        await wait("asked") { self.core.count("positions") == 2 }
        core.people = []
        core.running = nil
        controller.reset()
        XCTAssertTrue(controller.people.isEmpty)
        XCTAssertNil(controller.status)
        XCTAssertNil(controller.message)
        XCTAssertFalse(live)
        var back = false
        let watch = controller.$people.sink { if !$0.isEmpty { back = true } }
        core.release(held)
        await wait("read anew") { self.core.count("positions") == 3 }
        await settle()
        XCTAssertFalse(back, "not even for a moment")
        XCTAssertFalse(live)
        watch.cancel()
    }

    /// The same account again, with what it still sends: shown, and the GPS runs for it.
    func testAfterAResetShowsWhatTheCoreHas() async {
        let controller = await sending()
        controller.reset()
        XCTAssertFalse(live)
        await wait("shown again") { controller.status != nil }
        XCTAssertTrue(live)
        XCTAssertEqual(core.count("stop"), 0)
    }
}
