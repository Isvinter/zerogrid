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
    /// The text under one field (`birthYearField`, `heightField`, `weightField`, `bikeField`); the range, never
    /// the input.
    @Published private(set) var fieldError: (field: String, text: String)?
    /// A failure that belongs to no single field, in German.
    @Published private(set) var message: String?
    /// "Gespeichert", for a while after a save went through.
    @Published private(set) var saved = false
    /// A save or the password runs; the page takes no other.
    @Published private(set) var working = false
    /// The text under the password field: "Passwort falsch", "Server nicht erreichbar", the time to wait.
    @Published private(set) var passwordError: String?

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

    // MARK: Reading

    /// The account changed (or there is none any more): nothing typed or told of the previous one stays,
    /// and no answer that is still on its way is shown.
    func reset() {
        generation += 1
        working = false
        typed = false
        filled = [:]
        fieldError = nil
        message = nil
        readError = nil
        passwordError = nil
        saved = false
        saves += 1
        load()
    }

    /// Reads the body data again (a quick local read); what was typed and not saved stays in the fields.
    func load() {
        do {
            apply(try state())
            if let readError, message == readError { message = nil }
            readError = nil
        } catch {
            // Damaged data or no reading: nothing of them shows, the reason does.
            info = nil
            let text = EnergyTexts.error(error)
            message = text
            readError = text
        }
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

    /// "Speichern": reads the fields; one that is no number gets the text of its range and nothing is sent.
    /// The core checks the range; its error stands under the field. The typed text stays either way.
    func save() {
        guard !working else { return }
        fieldError = nil
        message = nil
        saved = false
        guard case .value(let year) = BodyInput.whole(self.birthYear) else {
            return refuse(Self.birthYearField, code: "body_birth_year")
        }
        // The height takes one decimal like the weight: Base stores it so.
        guard case .value(let heightCm) = number(Self.heightField, self.height) else {
            return refuse(Self.heightField, code: "body_height")
        }
        guard case .value(let weightKg) = number(Self.weightField, self.weight) else {
            return refuse(Self.weightField, code: "body_weight")
        }
        // An empty bike weight is no value either: it has no "unknown".
        guard case .value(let bikeKg?) = number(Self.bikeField, self.bike) else {
            return refuse(Self.bikeField, code: "body_bike")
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
                // Typed while the save ran: that stays in the fields (and goes with the next "Speichern").
                if self.edits == edits { typed = false }
                // The newest stored state wins, also one a sync round wrote after this save.
                load()
                showSaved()
            case .failure(let error):
                show(error)
            }
        }
    }

    /// The text of `code` under `field`, as if the core had refused it.
    private func refuse(_ field: String, code: String) {
        fieldError = (field: field, text: EnergyTexts.error(CoreError.Failed(code: code, message: "")))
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
        }
    }

    /// "Abbrechen" of the password, or the field closed: its old error goes.
    func dropPasswordError() {
        passwordError = nil
    }
}
