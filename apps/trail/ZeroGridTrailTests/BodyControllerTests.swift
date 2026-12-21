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
    private var _readError: Error?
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
    /// What `bodyState` throws instead of reading, such as `not_signed_in` after signing out.
    var readError: Error? {
        get { lock.withLock { _readError } }
        set { lock.withLock { _readError = newValue } }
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

    func read() throws -> BodyInfo {
        let (error, state) = lock.withLock { (_readError, _state) }
        if let error { throw error }
        return state
    }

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

    /// Two decimals are a weight in range, but not one the app reads: what to type stands below the field,
    /// not the range.
    func testAnInvalidWeightIsNotSent() {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()
        body.weight = "64,55"

        body.save()

        XCTAssertFalse(body.working)
        XCTAssertTrue(core.saves.isEmpty)
        XCTAssertEqual(body.fieldError?.field, BodyController.weightField)
        XCTAssertEqual(body.fieldError?.text, "Bitte eine Zahl in kg eingeben, zum Beispiel 72,5.")
        XCTAssertEqual(body.weight, "64,55")
        XCTAssertFalse(body.saved)

        // An empty bike weight is no value either.
        body.weight = "64"
        body.bike = ""
        body.save()
        XCTAssertTrue(core.saves.isEmpty)
        XCTAssertEqual(body.fieldError?.field, BodyController.bikeField)
        XCTAssertEqual(body.fieldError?.text, "Bitte eine Zahl in kg eingeben, zum Beispiel 12,5.")
    }

    /// Each field that is no number the app reads gets what to type; a whole number too long to read is out of
    /// range and gets the range. Nothing is sent either way.
    func testWhatToTypeAndTheRangeStandApart() {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()

        body.bike = "12,55"
        body.save()
        XCTAssertEqual(body.fieldError?.field, BodyController.bikeField)
        XCTAssertEqual(body.fieldError?.text, "Bitte eine Zahl in kg eingeben, zum Beispiel 12,5.")
        body.bike = "123456789"
        body.save()
        XCTAssertEqual(body.fieldError?.text, "Das Radgewicht muss zwischen 0 und 50 kg liegen.")
        body.bike = "12,5"

        // A stored decimal height edited to two decimals (the number pad has no comma, the field kept it).
        body.height = "178,55"
        body.save()
        XCTAssertEqual(body.fieldError?.field, BodyController.heightField)
        XCTAssertEqual(body.fieldError?.text, "Bitte eine Zahl in cm eingeben, zum Beispiel 172.")
        body.height = "1234567890"
        body.save()
        XCTAssertEqual(body.fieldError?.text, "Die Größe muss zwischen 80 und 250 cm liegen.")
        body.height = "168"

        body.weight = "123456789"
        body.save()
        XCTAssertEqual(body.fieldError?.field, BodyController.weightField)
        XCTAssertEqual(body.fieldError?.text, "Das Gewicht muss zwischen 20 und 300 kg liegen.")
        body.weight = "64,5"

        // Ten digits fit no year; pasted letters are no number.
        body.birthYear = "1234567890"
        body.save()
        XCTAssertEqual(body.fieldError?.field, BodyController.birthYearField)
        XCTAssertEqual(body.fieldError?.text, "Das Geburtsjahr muss zwischen 1900 und diesem Jahr liegen.")
        body.birthYear = "19x5"
        body.save()
        XCTAssertEqual(body.fieldError?.text, "Bitte das Jahr als Zahl eingeben, zum Beispiel 1985.")

        XCTAssertTrue(core.saves.isEmpty)
        XCTAssertFalse(body.working)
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

    // MARK: Signed out, the settings row, a draft that is left

    /// Signed out after an account: the core reads nothing; no value of the account stays in the fields,
    /// the page says why and the row has no value. Signed in again, the page reads as before.
    func testSigningOutEmptiesTheFields() {
        let core = FakeBodyCore(Self.info(Self.fields, sync: "ready"))
        let body = controller(core)
        body.load()
        XCTAssertEqual(body.weight, "64,5")
        XCTAssertFalse(body.signedOut)

        core.readError = CoreError.Failed(code: "not_signed_in", message: "nobody")
        body.reset()

        XCTAssertEqual(body.sex, "unspecified")
        XCTAssertEqual(body.birthYear, "")
        XCTAssertEqual(body.height, "")
        XCTAssertEqual(body.weight, "")
        XCTAssertEqual(body.bike, "14")
        XCTAssertNil(body.info)
        XCTAssertNil(body.sync)
        XCTAssertTrue(body.signedOut)
        XCTAssertEqual(body.message, "Niemand ist angemeldet.")
        XCTAssertEqual(body.rowText, "")
        // No "Speichern" either: nothing is sent.
        body.weight = "70"
        body.save()
        XCTAssertFalse(body.working)
        XCTAssertTrue(core.saves.isEmpty)

        core.readError = nil
        core.state = Self.info(Self.fields, sync: "needs_password")
        body.reset()
        XCTAssertFalse(body.signedOut)
        XCTAssertNil(body.message)
        XCTAssertEqual(body.weight, "64,5")
        XCTAssertEqual(body.rowText, "Passwort nötig")
    }

    /// A reading that fails without a reset (a change signal, the page appearing) empties untouched fields
    /// too; what is typed stays.
    func testAFailedReadingEmptiesUntouchedFieldsOnly() {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.load()
        core.readError = CoreError.Failed(code: "not_signed_in", message: "nobody")
        changes.send()
        XCTAssertEqual(body.weight, "")
        XCTAssertEqual(body.height, "")
        XCTAssertEqual(body.bike, "14")
        XCTAssertTrue(body.signedOut)

        // Damaged data: no value either, but the page is no signed-out one.
        core.readError = CoreError.Failed(code: "body_damaged", message: "damaged")
        body.height = "175"
        body.appeared()
        XCTAssertFalse(body.signedOut)
        XCTAssertEqual(body.height, "175")
        XCTAssertEqual(
            body.message, "Die Körperdaten auf diesem iPhone lassen sich nicht lesen. Sie bleiben, wie sie sind.")
    }

    /// The row in the settings: the key missing says "Passwort nötig", also before anything is entered.
    func testTheRowText() {
        let core = FakeBodyCore(Self.info(nil, sync: "needs_password"))
        let body = controller(core)
        // Unread yet.
        XCTAssertEqual(body.rowText, "Noch nicht eingetragen")
        body.load()
        XCTAssertEqual(body.rowText, "Passwort nötig")
        core.state = Self.info(Self.fields, sync: "needs_password")
        body.load()
        XCTAssertEqual(body.rowText, "Passwort nötig")
        core.state = Self.info(nil, sync: "device_only")
        body.load()
        XCTAssertEqual(body.rowText, "Noch nicht eingetragen")
        core.state = Self.info(nil, sync: "ready")
        body.load()
        XCTAssertEqual(body.rowText, "Noch nicht eingetragen")
        core.state = Self.info(Self.fields, sync: "ready")
        body.load()
        XCTAssertEqual(body.rowText, "Verschlüsselt auf dem Server · auf diesem Gerät lesbar")
        core.state = Self.info(Self.fields, sync: "device_only")
        body.load()
        XCTAssertEqual(body.rowText, "Nur auf diesem Gerät")
    }

    /// The page goes with something typed and an error under a field: both go, the fields show what is
    /// stored, and a change signal fills them again.
    func testLeavingThePageDropsTheDraft() {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.appeared()
        body.weight = "64,55"
        body.save()
        XCTAssertNotNil(body.fieldError)
        body.height = "175"

        body.dropDraft()

        XCTAssertNil(body.fieldError)
        XCTAssertNil(body.message)
        XCTAssertEqual(body.weight, "64,5")
        XCTAssertEqual(body.height, "168")
        XCTAssertTrue(core.saves.isEmpty)
        var other = Self.fields
        other.weightKg = 72
        core.state = Self.info(other)
        changes.send()
        XCTAssertEqual(body.weight, "72", "nothing typed any more")
    }

    /// The page goes while a save runs: the save goes through and shows what it stored, "Gespeichert"
    /// included; what was typed meanwhile goes.
    func testLeavingThePageDuringASaveKeepsTheSave() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        let body = controller(core)
        body.appeared()
        body.weight = "66"
        core.holdSave()
        body.save()
        body.height = "175"
        body.dropDraft()
        // Nothing changes while it runs.
        XCTAssertTrue(body.working)
        XCTAssertEqual(body.height, "175")

        core.releaseSave()
        await wait("the save answered") { !body.working }

        XCTAssertEqual(core.saves.first?.fields.weightKg, 66)
        XCTAssertEqual(body.weight, "66")
        XCTAssertEqual(body.height, "168")
        XCTAssertTrue(body.saved)
        changes.send()
        XCTAssertEqual(body.height, "168")
    }

    /// The last reading failed (here damaged data): "Speichern" sends nothing, the stored data stay untouched.
    func testNothingIsSavedWhileTheReadingFails() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        core.readError = CoreError.Failed(code: "body_damaged", message: "damaged")
        let body = controller(core)
        body.load()
        XCTAssertFalse(body.signedOut)
        body.sex = "male"
        body.birthYear = "1985"
        body.height = "180"
        body.weight = "78"

        body.save()

        XCTAssertFalse(body.working)
        XCTAssertTrue(core.saves.isEmpty)
        XCTAssertEqual(
            body.message, "Die Körperdaten auf diesem iPhone lassen sich nicht lesen. Sie bleiben, wie sie sind.")

        // Readable again: saving goes.
        core.readError = nil
        body.load()
        body.save()
        XCTAssertTrue(body.working)
        await wait("the save answered") { !body.working }
        XCTAssertEqual(core.saves.count, 1)
    }

    /// The page goes while the password runs: once it answers (right or wrong), the draft goes.
    func testLeavingThePageDuringThePasswordDropsTheDraft() async {
        let core = FakeBodyCore(Self.info(Self.fields, sync: "needs_password"))
        core.passwordResult = .failure(CoreError.Failed(code: "wrong_password", message: "wrong"))
        let body = controller(core)
        body.appeared()
        body.weight = "70"
        body.givePassword("falsch")
        XCTAssertTrue(body.working)
        body.dropDraft()
        await wait("the password was answered") { !body.working }
        XCTAssertEqual(body.weight, "64,5")
        changes.send()
        XCTAssertEqual(body.weight, "64,5", "nothing typed any more")

        core.passwordResult = .success(Self.info(Self.fields, sync: "ready"))
        body.height = "175"
        body.givePassword("richtig")
        body.dropDraft()
        await wait("the password was answered") { !body.working }
        XCTAssertEqual(body.height, "168")
        XCTAssertEqual(body.info?.sync, "ready")
    }

    /// The page goes while a save runs that fails: no error waits for the next visit, the fields show what
    /// is stored.
    func testLeavingThePageDuringAFailingSaveDropsItsError() async {
        let core = FakeBodyCore(Self.info(Self.fields))
        core.saveResult = .failure(CoreError.Failed(code: "body_height", message: "out of range"))
        let body = controller(core)
        body.appeared()
        body.height = "30"
        core.holdSave()
        body.save()
        body.dropDraft()
        core.releaseSave()
        await wait("the save answered") { !body.working }

        XCTAssertNil(body.fieldError)
        XCTAssertNil(body.message)
        XCTAssertEqual(body.height, "168")
        XCTAssertFalse(body.saved)

        // Back on the page before the answer: the error shows as usual.
        body.height = "30"
        core.holdSave()
        body.save()
        body.dropDraft()
        body.appeared()
        core.releaseSave()
        await wait("the save answered") { !body.working }
        XCTAssertEqual(body.fieldError?.field, BodyController.heightField)
        XCTAssertEqual(body.height, "30")
    }
}
