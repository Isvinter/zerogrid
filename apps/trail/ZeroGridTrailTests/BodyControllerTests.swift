import Combine
import XCTest
@testable import ZeroGridTrail

/// A stand-in for the core's body calls. A save that goes through stores what
/// it was sent at once, like the core, and answers it; a held save waits on its
/// own thread for `release` before answering, so that the test sees what happens
/// meanwhile. A password that is right stores its answer.
private final class FakeBodyCore: @unchecked Sendable {
    private let lock = NSLock()
    private var _state: BodyInfo
    private var _saveResult: Result<BodyInfo, Error>?
    private var _passwordResult: Result<BodyInfo, Error>
    private var _saves: [(fields: BodyFieldsInfo, todayStartMs: Int64)] = []
    private var _passwords = 0
    private var _answered = 0
    private var gate: DispatchSemaphore?

    init(_ state: BodyInfo) {
        _state = state
        _passwordResult = .success(state)
    }

    /// What `bodyState` reads.
    var state: BodyInfo {
        get { lock.withLock { _state } }
        set { lock.withLock { _state = newValue } }
    }
    /// What a save answers; nil: the fields sent, complete, with the sync of `state`.
    var saveResult: Result<BodyInfo, Error>? {
        get { lock.withLock { _saveResult } }
        set { lock.withLock { _saveResult = newValue } }
    }
    var passwordResult: Result<BodyInfo, Error> {
        get { lock.withLock { _passwordResult } }
        set { lock.withLock { _passwordResult = newValue } }
    }
    var saves: [(fields: BodyFieldsInfo, todayStartMs: Int64)] { lock.withLock { _saves } }
    var passwords: Int { lock.withLock { _passwords } }
    /// Saves that returned.
    var answered: Int { lock.withLock { _answered } }

    func holdSave() { lock.withLock { gate = DispatchSemaphore(value: 0) } }
    func releaseSave() { lock.withLock { gate }?.signal() }

    func read() throws -> BodyInfo { state }

    func save(_ fields: BodyFieldsInfo, _ todayStartMs: Int64) throws -> BodyInfo {
        let (gate, result): (DispatchSemaphore?, Result<BodyInfo, Error>) = lock.withLock {
            _saves.append((fields, todayStartMs))
            if let result = _saveResult { return (self.gate, result) }
            _state = BodyInfo(fields: fields, complete: true, sync: _state.sync)
            return (self.gate, .success(_state))
        }
        gate?.wait()
        lock.withLock { _answered += 1 }
        return try result.get()
    }

    func give(_ password: String) throws -> BodyInfo {
        let result = lock.withLock { () -> Result<BodyInfo, Error> in
            _passwords += 1
            if case .success(let state) = _passwordResult { _state = state }
            return _passwordResult
        }
        return try result.get()
    }
}

@MainActor
final class BodyControllerTests: XCTestCase {
    private let calendar: Calendar = {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }()

    private var now: Date { calendar.date(from: DateComponents(year: 2026, month: 6, day: 15, hour: 12))! }

    private let changes = PassthroughSubject<Void, Never>()

    private static let fields = BodyFieldsInfo(
        sex: "female", birthYear: 1990, heightCm: 168, bikeKg: 12.5, weightKg: 64.5)

    private static func info(_ fields: BodyFieldsInfo?, sync: String = "device_only") -> BodyInfo {
        BodyInfo(fields: fields, complete: fields != nil, sync: sync)
    }

    private func controller(_ core: FakeBodyCore) -> BodyController {
        let date = now
        return BodyController(
            state: { try core.read() }, save: { try core.save($0, $1) }, givePassword: { try core.give($0) },
            changes: changes.eraseToAnyPublisher(), now: { date }, calendar: calendar)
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

    func testLoadsTheFields() {
        let core = FakeBodyCore(Self.info(nil))
        let body = controller(core)
        // A fresh form: the default bike weight.
        body.load()
        XCTAssertEqual(body.sex, "unspecified")
        XCTAssertEqual(body.birthYear, "")
        XCTAssertEqual(body.height, "")
        XCTAssertEqual(body.weight, "")
        XCTAssertEqual(body.bike, "14")
        XCTAssertEqual(body.info?.complete, false)
        XCTAssertEqual(body.sync?.text, "Nur auf diesem Gerät")

        core.state = Self.info(Self.fields, sync: "ready")
        body.load()
        XCTAssertEqual(body.sex, "female")
        XCTAssertEqual(body.birthYear, "1990")
        XCTAssertEqual(body.height, "168")
        XCTAssertEqual(body.weight, "64,5")
        XCTAssertEqual(body.bike, "12,5")
        XCTAssertEqual(body.info?.complete, true)
        XCTAssertEqual(body.sync?.asksPassword, false)
        XCTAssertNil(body.fieldError)
        XCTAssertNil(body.message)
    }

    func testSavesWhatWasTyped() async {
        let core = FakeBodyCore(Self.info(nil))
        let body = controller(core)
        body.load()
        body.sex = "male"
        body.birthYear = " 1985 "
        body.height = "180"
        body.weight = "78,5"
        body.bike = "11"

        body.save()
        XCTAssertTrue(body.working)
        await wait("the save answered") { !body.working }

        XCTAssertEqual(core.saves.count, 1)
        let sent = core.saves.first
        XCTAssertEqual(sent?.fields.sex, "male")
        XCTAssertEqual(sent?.fields.birthYear, 1985)
        XCTAssertEqual(sent?.fields.heightCm, 180)
        XCTAssertEqual(sent?.fields.weightKg, 78.5)
        XCTAssertEqual(sent?.fields.bikeKg, 11)
        // The weight is valid from the start of the local day.
        XCTAssertEqual(sent?.todayStartMs, BodyInput.todayStartMs(now, calendar: calendar))
        XCTAssertEqual(
            sent?.todayStartMs,
            Int64(calendar.date(from: DateComponents(year: 2026, month: 6, day: 15))!.timeIntervalSince1970 * 1000))
        XCTAssertTrue(body.saved)
        XCTAssertEqual(body.info?.complete, true)
        // The answer fills the fields as the core keeps them.
        XCTAssertEqual(body.birthYear, "1985")
        XCTAssertEqual(body.weight, "78,5")
        XCTAssertNil(body.fieldError)
    }

    /// What is typed while a save runs stays in its field.
    func testTypingDuringASaveStays() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()
        body.weight = "66"
        core.holdSave()
        body.save()
        body.weight = "67"
        core.releaseSave()
        await wait("the save answered") { !body.working }

        XCTAssertEqual(core.saves.first?.fields.weightKg, 66)
        XCTAssertEqual(body.weight, "67")
        // Still typed: a signal does not overwrite it either.
        changes.send()
        XCTAssertEqual(body.weight, "67")
    }

    func testAnInvalidWeightIsNotSent() {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()
        body.weight = "64,55"

        body.save()

        XCTAssertFalse(body.working)
        XCTAssertTrue(core.saves.isEmpty)
        XCTAssertEqual(body.fieldError?.field, BodyController.weightField)
        XCTAssertEqual(body.fieldError?.text, "Das Gewicht muss zwischen 20 und 300 kg liegen.")
        XCTAssertEqual(body.weight, "64,55")
        XCTAssertFalse(body.saved)

        // An empty bike weight is no value either.
        body.weight = "64"
        body.bike = ""
        body.save()
        XCTAssertTrue(core.saves.isEmpty)
        XCTAssertEqual(body.fieldError?.field, BodyController.bikeField)
    }

    func testACoreErrorNamesTheFieldAndKeepsTheText() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        core.saveResult = .failure(CoreError.Failed(code: "body_height", message: "out of range"))
        let body = controller(core)
        body.load()
        body.height = "30"

        body.save()
        await wait("the save answered") { !body.working }

        XCTAssertEqual(core.saves.count, 1)
        XCTAssertEqual(body.fieldError?.field, BodyController.heightField)
        XCTAssertEqual(body.fieldError?.text, "Die Größe muss zwischen 80 und 250 cm liegen.")
        XCTAssertEqual(body.height, "30")
        XCTAssertFalse(body.saved)
        XCTAssertNil(body.message)
        // Nothing was stored: the reading stays the old one.
        XCTAssertEqual(body.info?.fields?.heightCm, 168)
    }

    func testTypingSurvivesAChangeSignal() {
        let core = FakeBodyCore(Self.info(Self.fields, sync: "device_only"))
        let body = controller(core)
        body.load()
        body.weight = "70"

        var other = Self.fields
        other.weightKg = 72
        core.state = Self.info(other, sync: "ready")
        changes.send()

        XCTAssertEqual(body.weight, "70")
        // The state line follows all the same.
        XCTAssertEqual(body.info?.sync, "ready")
    }

    func testAChangeSignalReloadsUntouchedFields() {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()

        var other = Self.fields
        other.weightKg = 72
        other.bikeKg = 9
        core.state = Self.info(other, sync: "ready")
        changes.send()

        XCTAssertEqual(body.weight, "72")
        XCTAssertEqual(body.bike, "9")
        XCTAssertEqual(body.info?.sync, "ready")
    }

    func testAWrongPasswordKeepsTheDataAndClearsTheField() async {
        let core = FakeBodyCore(Self.info(Self.fields, sync: "needs_password"))
        core.passwordResult = .failure(CoreError.Failed(code: "wrong_password", message: "wrong"))
        let body = controller(core)
        body.load()
        XCTAssertEqual(body.sync?.asksPassword, true)
        XCTAssertEqual(body.sync?.text, "Passwort nötig, um mit dem Server abzugleichen")

        body.givePassword("falsch")
        await wait("the password was answered") { !body.working }

        XCTAssertEqual(core.passwords, 1)
        XCTAssertEqual(body.passwordError, "Passwort falsch")
        XCTAssertEqual(body.info?.sync, "needs_password")
        XCTAssertEqual(body.weight, "64,5")
        XCTAssertEqual(body.info?.fields?.weightKg, 64.5)

        // Too many tries: the time to wait stands there instead.
        core.passwordResult = .failure(CoreError.TooManyAttempts(retryAfterS: 30, message: "wait"))
        body.givePassword("wieder falsch")
        await wait("the password was answered") { !body.working }
        XCTAssertEqual(body.passwordError, "Zu viele Versuche. Bitte in 30 Sekunden noch einmal.")

        // An empty field sends nothing.
        body.givePassword("")
        XCTAssertFalse(body.working)
        XCTAssertEqual(core.passwords, 2)
    }

    /// A stored height with a decimal (as Base keeps it) goes back unchanged when only the weight changed.
    func testAStoredDecimalHeightIsSentUnchanged() async {
        var stored = Self.fields
        stored.heightCm = 178.5
        let core = FakeBodyCore(Self.info(stored))
        let body = controller(core)
        body.load()
        XCTAssertEqual(body.height, "178,5")
        body.weight = "66"

        body.save()
        await wait("the save answered") { !body.working }

        XCTAssertNil(body.fieldError)
        XCTAssertEqual(core.saves.first?.fields.heightCm, 178.5)
        XCTAssertEqual(core.saves.first?.fields.weightKg, 66)
    }

    /// A stored weight with two decimals shows rounded, but is not rounded by a save of another field.
    func testAStoredWeightIsNotRoundedByASaveOfAnotherField() async {
        var stored = Self.fields
        stored.weightKg = 64.25
        let core = FakeBodyCore(Self.info(stored))
        let body = controller(core)
        body.load()
        XCTAssertEqual(body.weight, "64,3")
        body.bike = "10"

        body.save()
        await wait("the save answered") { !body.working }

        XCTAssertEqual(core.saves.first?.fields.weightKg, 64.25)
        XCTAssertEqual(core.saves.first?.fields.bikeKg, 10)
        XCTAssertEqual(core.saves.first?.fields.heightCm, 168)
    }

    /// A field that was edited sends what was typed, also back to the text it was filled with.
    func testAnEditedFieldSendsWhatWasTyped() async {
        var stored = Self.fields
        stored.heightCm = 178.5
        let core = FakeBodyCore(Self.info(stored))
        let body = controller(core)
        body.load()
        body.height = "180,5"
        body.save()
        await wait("the save answered") { !body.working }
        XCTAssertEqual(core.saves.last?.fields.heightCm, 180.5)

        // Stored now: 180.5. Typed anew with one decimal less, it is sent as typed.
        body.height = "181"
        body.save()
        await wait("the save answered") { !body.working }
        XCTAssertEqual(core.saves.count, 2)
        XCTAssertEqual(core.saves.last?.fields.heightCm, 181)
    }

    /// Another account: what was typed goes, and the answer of a save still running for the
    /// previous one shows nothing.
    func testAnAccountChangeDropsTypedTextAndALateAnswer() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()
        body.weight = "66"
        body.height = "175"
        core.holdSave()
        body.save()
        XCTAssertTrue(body.working)
        // The save reached the core (which stored it) before the account changes.
        await wait("the save runs") { core.saves.count == 1 }

        // The other account has its own body data.
        var other = Self.fields
        other.weightKg = 80
        other.heightCm = 190
        core.state = Self.info(other, sync: "ready")
        body.reset()
        XCTAssertFalse(body.working)
        XCTAssertEqual(body.weight, "80")
        XCTAssertEqual(body.height, "190")
        XCTAssertEqual(body.info?.sync, "ready")

        core.releaseSave()
        await wait("the save returned") { core.answered == 1 }
        await settle()

        XCTAssertEqual(body.weight, "80")
        XCTAssertEqual(body.height, "190")
        XCTAssertFalse(body.saved)
        XCTAssertFalse(body.working)
        XCTAssertNil(body.fieldError)
    }

    /// A sync round brings newer body data while a save runs: the newest state shows afterwards,
    /// not the one the save answered.
    func testAChangeDuringASaveShowsTheNewestState() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()
        body.weight = "66"
        core.holdSave()
        body.save()
        // The round comes after the save reached the core.
        await wait("the save runs") { core.saves.count == 1 }

        var newer = Self.fields
        newer.weightKg = 70
        core.state = Self.info(newer, sync: "ready")
        changes.send()
        // Still typed while the save runs: the field stays.
        XCTAssertEqual(body.weight, "66")

        core.releaseSave()
        await wait("the save answered") { !body.working }

        XCTAssertEqual(core.saves.first?.fields.weightKg, 66)
        XCTAssertEqual(body.weight, "70")
        XCTAssertEqual(body.info?.fields?.weightKg, 70)
        XCTAssertEqual(body.info?.sync, "ready")
        XCTAssertTrue(body.saved)
    }

    func testTheRightPasswordShowsReady() async {
        let core = FakeBodyCore(Self.info(Self.fields, sync: "needs_password"))
        core.passwordResult = .success(Self.info(Self.fields, sync: "ready"))
        let body = controller(core)
        body.load()

        body.givePassword("richtig")
        await wait("the password was answered") { !body.working }

        XCTAssertNil(body.passwordError)
        XCTAssertEqual(body.info?.sync, "ready")
        XCTAssertEqual(body.sync?.asksPassword, false)
        XCTAssertEqual(body.sync?.text, "Verschlüsselt auf dem Server · auf diesem Gerät lesbar")
    }
}
