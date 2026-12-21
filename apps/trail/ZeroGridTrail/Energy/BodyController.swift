import Combine
import Foundation

/// The body data of the page "Körperdaten": what is stored, what is typed in
/// the fields and the state of their copy on the server. The core checks every
/// value; this reads the typed numbers and puts the core's error under its
/// field. Saving and the password run off the main thread (key derivation,
/// possibly the network). No value, typed or stored, and no password is ever
/// printed.
@MainActor
final class BodyController: ObservableObject {
    /// The field names of `fieldError`.
    static let birthYearField = "birthYear"
    static let heightField = "height"
    static let weightField = "weight"
    static let bikeField = "bike"
    /// What a fresh form shows as bike weight (the core's default).
    static let defaultBikeKg = 14.0
    /// How long "Gespeichert" stays.
    static var savedSeconds: TimeInterval = 2

    /// As the core read or stored it last; nil before the first reading or if it failed.
    @Published private(set) var info: BodyInfo?
    /// `female`, `male` or `unspecified`.
    @Published var sex = "unspecified" { didSet { typedSomething() } }
    @Published var birthYear = "" { didSet { typedSomething() } }
    @Published var height = "" { didSet { typedSomething() } }
    @Published var weight = "" { didSet { typedSomething() } }
    @Published var bike = "" { didSet { typedSomething() } }
    /// The text under one field (`birthYearField`, `heightField`, `weightField`, `bikeField`): what to type or
    /// the range, never the input.
    @Published private(set) var fieldError: (field: String, text: String)?
    /// A failure that belongs to no single field, in German.
    @Published private(set) var message: String?
    /// "Gespeichert", for a while after a save went through.
    @Published private(set) var saved = false
    /// A save or the password runs; the page takes no other.
    @Published private(set) var working = false
    /// The text under the password field: "Passwort falsch", "Server nicht erreichbar", the time to wait.
    @Published private(set) var passwordError: String?
    /// The device is signed out (it had an account): the page shows only "Niemand ist angemeldet.", no
    /// form, and the settings row no value.
    @Published private(set) var signedOut = false

    private let state: @Sendable () throws -> BodyInfo
    private let saveCall: @Sendable (BodyFieldsInfo, Int64) throws -> BodyInfo
    private let passwordCall: @Sendable (String) throws -> BodyInfo
    private let now: () -> Date
    private let calendar: Calendar
    private var watches: [AnyCancellable] = []
    /// The fields are being filled from the core: that is no typing.
    private var filling = false
    /// Something was typed since the fields were filled last: a reading does not overwrite it.
    private var typed = false
    /// Counts what is typed, so that a save keeps what was typed while it ran.
    private var edits = 0
    /// Counts the saves that went through: only the latest one hides "Gespeichert".
    private var saves = 0
    /// The message of the last reading that failed; the next reading that works takes it away.
    private var readError: String?
    /// Per number field the text `fill` wrote and the stored value behind it: a field still showing that
    /// text sends the stored value unchanged, so that a value with more decimals is never rounded by a save
    /// of another field.
    private var filled: [String: (text: String, value: Double)] = [:]
    /// Counts the account changes: an answer that started before the last one is dropped.
    private var generation = 0
    /// The page went while a save ran: its draft goes once the save answers.
    private var dropAfterSave = false

    /// The calls into the core, replaceable in tests. `changes`: the body data changed (a save, the
    /// password, a sync round), on the main thread.
    init(
        state: @escaping @Sendable () throws -> BodyInfo,
        save: @escaping @Sendable (BodyFieldsInfo, Int64) throws -> BodyInfo,
        givePassword: @escaping @Sendable (String) throws -> BodyInfo,
        changes: AnyPublisher<Void, Never>,
        now: @escaping () -> Date = Date.init, calendar: Calendar = .current
    ) {
        self.state = state
        saveCall = save
        passwordCall = givePassword
        self.now = now
        self.calendar = calendar
        fill(nil)
        watches.append(changes.sink { [weak self] in self?.load() })
    }

    convenience init(core: CoreApp, host: CoreHost) {
        self.init(
            state: { [core] in try core.bodyState() },
            save: { [core] fields, todayStartMs in try core.bodySave(fields: fields, todayStartMs: todayStartMs) },
            givePassword: { [core] password in try core.bodyGivePassword(password: password) },
            changes: host.bodyChanges)
    }

    /// The state line below the form and whether it offers "Passwort eingeben"; nil before a reading.
    var sync: (text: String, asksPassword: Bool)? {
        info.map { EnergyTexts.sync($0.sync) }
    }

    /// The value of the row "Körperdaten" in the settings: nothing while signed out, "Passwort nötig" while
    /// the key is missing (the values of the account's other devices cannot come before), "Noch nicht
    /// eingetragen" while they are incomplete or unread, else the state line.
    var rowText: String {
        guard !signedOut else { return "" }
        if info?.sync == "needs_password" { return "Passwort nötig" }
        guard let info, info.complete else { return "Noch nicht eingetragen" }
        return EnergyTexts.sync(info.sync).text
    }

    // MARK: Reading

    /// The account changed (or there is none any more): nothing typed or told of the previous one stays,
    /// and no answer that is still on its way is shown.
    func reset() {
        generation += 1
        working = false
        dropAfterSave = false
        fill(nil)
        fieldError = nil
        message = nil
        readError = nil
        passwordError = nil
        saved = false
        saves += 1
        load()
    }

    /// The page "Körperdaten" appears (again): the body data are read again; a draft still to be dropped once a
    /// running save or password answers stays now.
    func appeared() {
        dropAfterSave = false
        load()
    }

    /// Reads the body data again (a quick local read); what was typed and not saved stays in the fields.
    func load() {
        do {
            apply(try state())
            signedOut = false
            if let readError, message == readError { message = nil }
            readError = nil
        } catch {
            // Damaged data, no reading or signed out: no stored value shows (the fields are fresh unless
            // something is typed), the reason does.
            info = nil
            if !typed { fill(nil) }
            var nobody = false
            if case CoreError.Failed(let code, _) = error, code == "not_signed_in" { nobody = true }
            signedOut = nobody
            let text = EnergyTexts.error(error)
            message = text
            readError = text
        }
    }

    /// The page left the navigation path (gone back): what was typed and not saved goes, with the texts under
    /// the fields, and the fields show what is stored. A save or a password that runs finishes first: a save
    /// is stored and shown as usual; if it fails, or once the password answers, the draft goes then instead of
    /// an error under a field showing.
    func dropDraft() {
        guard !working else {
            dropAfterSave = true
            return
        }
        discardTyped()
    }

    private func discardTyped() {
        dropAfterSave = false
        fieldError = nil
        // A failure of the reading stays: it is still true.
        if message != readError { message = nil }
        fill(info?.fields)
    }

    private func apply(_ state: BodyInfo) {
        info = state
        if !typed { fill(state.fields) }
    }

    /// The values into the fields; without any a fresh form with the default bike weight.
    private func fill(_ fields: BodyFieldsInfo?) {
        filling = true
        defer { filling = false }
        sex = fields?.sex ?? "unspecified"
        birthYear = fields?.birthYear.map { String($0) } ?? ""
        filled = [:]
        height = filledText(Self.heightField, fields?.heightCm)
        weight = filledText(Self.weightField, fields?.weightKg)
        bike = filledText(Self.bikeField, fields?.bikeKg ?? Self.defaultBikeKg)
        typed = false
    }

    /// The text of a stored number, remembered with it for `number(_:_:)`.
    private func filledText(_ field: String, _ value: Double?) -> String {
        guard let value else { return "" }
        let text = BodyInput.kgText(value)
        filled[field] = (text: text, value: value)
        return text
    }

    /// A number field as it goes to the core: the stored value while the field shows what `fill` wrote,
    /// else the typed text read with one decimal.
    private func number(_ field: String, _ text: String) -> Parsed<Double?> {
        if let kept = filled[field], kept.text == text { return .value(kept.value) }
        return BodyInput.kg(text)
    }

    private func typedSomething() {
        guard !filling else { return }
        typed = true
        edits += 1
        saved = false
    }

    // MARK: Saving

    /// "Speichern": reads the fields; one that is no number the app reads gets what to type, a whole number too
    /// long to read the text of its range, and nothing is sent. The core checks the range; its error stands
    /// under the field. The typed text stays either way.
    func save() {
        // Signed out or the last reading failed: what would be saved over is unknown.
        guard !working, !signedOut, readError == nil else { return }
        fieldError = nil
        message = nil
        saved = false
        guard case .value(let year) = BodyInput.whole(self.birthYear) else {
            return refuse(Self.birthYearField, code: "body_birth_year", text: self.birthYear)
        }
        // The height takes one decimal like the weight: Base stores it so.
        guard case .value(let heightCm) = number(Self.heightField, self.height) else {
            return refuse(Self.heightField, code: "body_height", text: self.height)
        }
        guard case .value(let weightKg) = number(Self.weightField, self.weight) else {
            return refuse(Self.weightField, code: "body_weight", text: self.weight)
        }
        // An empty bike weight is no value either: it has no "unknown".
        guard case .value(let bikeKg?) = number(Self.bikeField, self.bike) else {
            return refuse(Self.bikeField, code: "body_bike", text: self.bike)
        }
        let fields = BodyFieldsInfo(
            sex: sex, birthYear: year, heightCm: heightCm, bikeKg: bikeKg, weightKg: weightKg)
        let today = BodyInput.todayStartMs(now(), calendar: calendar)
        let edits = edits
        let generation = generation
        let call = saveCall
        working = true
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try call(fields, today) } }.value
            // Of an account that is gone: nothing of it shows.
            guard generation == self.generation else { return }
            working = false
            switch result {
            case .success:
                // Typed while the save ran: that stays in the fields (and goes with the next "Speichern"),
                // unless the page went meanwhile.
                if self.edits == edits || dropAfterSave { typed = false }
                dropAfterSave = false
                // The newest stored state wins, also one a sync round wrote after this save.
                load()
                showSaved()
            case .failure(let error):
                // The page went meanwhile: nothing of the draft stays, its error neither.
                if dropAfterSave { discardTyped() } else { show(error) }
            }
        }
    }

    /// The text under `field` whose `text` the app does not read: a whole number (too long to read) is out of
    /// range and gets the text of `code`, as if the core had refused it; anything else gets what to type.
    private func refuse(_ field: String, code: String, text: String) {
        let trimmed = text.trimmingCharacters(in: .whitespacesAndNewlines)
        let digits = !trimmed.isEmpty && trimmed.utf8.allSatisfy { (0x30...0x39).contains($0) }
        let range = EnergyTexts.error(CoreError.Failed(code: code, message: ""))
        fieldError = (field: field, text: digits ? range : Self.hint(field))
    }

    /// What to type into `field` when its text is no number the app reads; never the input.
    static func hint(_ field: String) -> String {
        switch field {
        case birthYearField: return "Bitte das Jahr als Zahl eingeben, zum Beispiel 1985."
        case heightField: return "Bitte eine Zahl in cm eingeben, zum Beispiel 172."
        case bikeField: return "Bitte eine Zahl in kg eingeben, zum Beispiel 12,5."
        default: return "Bitte eine Zahl in kg eingeben, zum Beispiel 72,5."
        }
    }

    /// A failure of the core: under its field if it names one, else above "Speichern".
    private func show(_ error: Error) {
        if case CoreError.Failed(let code, _) = error, let field = Self.field(of: code) {
            fieldError = (field: field, text: EnergyTexts.error(error))
        } else {
            message = EnergyTexts.error(error)
        }
    }

    /// The field a code of the core is about; nil for one that names no field.
    static func field(of code: String) -> String? {
        switch code {
        case "body_birth_year": return birthYearField
        case "body_height": return heightField
        case "body_weight": return weightField
        case "body_bike": return bikeField
        default: return nil
        }
    }

    private func showSaved() {
        saves += 1
        let number = saves
        saved = true
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(Self.savedSeconds * 1_000_000_000))
            if self?.saves == number { self?.saved = false }
        }
    }

    // MARK: The password

    /// The password of the account, once on a device without the key: the body data open and go to the
    /// server from then on. A wrong one changes nothing; the text stands under the field.
    func givePassword(_ password: String) {
        guard !password.isEmpty, !working else { return }
        passwordError = nil
        let generation = generation
        let call = passwordCall
        working = true
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try call(password) } }.value
            guard generation == self.generation else { return }
            working = false
            switch result {
            case .success: load()
            case .failure(let error): passwordError = EnergyTexts.error(error)
            }
            // The page was left meanwhile: its draft goes now.
            if dropAfterSave { discardTyped() }
        }
    }

    /// "Abbrechen" of the password, or the field closed: its old error goes.
    func dropPasswordError() {
        passwordError = nil
    }
}
