import Foundation

/// German texts for the page "Konto", the same as in Base where a device is named
/// ("iPhone" for "Rechner"). Passwords and codes never go into any of them.
enum AccountTexts {
    /// The maps' and the pairing's scanners, for a code of an account.
    static let accountCodeElsewhere = "Das ist ein Code für ein Konto. Bitte unter ‚Konto‘ scannen."
    /// The account's scanner, for any other code.
    static let notAnAccountCode = "Das ist kein Code für ein Konto."
    static let mismatch = "Die Passwörter stimmen nicht überein."
    static let weakPassword = "Das Passwort braucht mindestens 8 Zeichen."
    static let unknown = "Unerwarteter Fehler"

    /// The text for a failure of an account call; `account` names the account
    /// on this iPhone for `other_account_on_device`.
    static func error(_ error: Error, account: String) -> String {
        if case CoreError.TooManyAttempts(let seconds, _) = error {
            return "Zu viele Versuche. Bitte in \(seconds) Sekunden noch einmal."
        }
        guard case CoreError.Failed(let code, _) = error else { return unknown }
        return text(code: code, account: account)
    }

    static func text(code: String, account: String) -> String {
        switch code {
        case "wrong_password", "wrong_credentials": return "Passwort falsch"
        case "account_gone", "signed_out": return "Dieses iPhone wurde am Server abgemeldet. Bitte neu anmelden."
        case "account_disabled", "disabled": return "Dieses Konto ist gesperrt."
        case "no_local_password":
            return "Server nicht erreichbar. Dieses Konto wurde auf diesem iPhone noch nie mit Passwort angemeldet."
        case "expired_code": return "Der Code ist abgelaufen oder schon benutzt."
        case "invalid_code": return "Den Code gibt es nicht."
        case "weak_password": return weakPassword
        case "not_a_server": return "Unter dieser Adresse antwortet kein ZeroGrid-Server"
        case "accounts_off": return "Dieser Server hat keine Konten eingerichtet."
        case "unreachable": return "Server nicht erreichbar"
        case "no_server_address": return "Bitte zuerst die Adresse des Servers eintragen."
        case "not_signed_in": return "Niemand ist angemeldet."
        case "busy", "recording_active": return "Gerade nicht möglich: Eine Aufzeichnung läuft noch."
        case "bad_address": return "Das ist keine gültige Adresse."
        case "other_account_entry": return "Dieser Eintrag gehört schon zu einem anderen Konto auf diesem iPhone."
        case "other_account_on_device":
            return "Auf diesem iPhone liegen Touren des Kontos ‚\(account)‘. "
                + "Um ein anderes Konto anzumelden, zuerst dieses abmelden und die Touren vom iPhone löschen."
        case "server_not_found", "server_unsupported", "server_error":
            return "Der Server hat die Anfrage nicht angenommen."
        default: return "\(unknown) (\(code))"
        }
    }

    /// Whose the entries become: the account's name where it is known before
    /// the first request (a password sign-in), else the invitation's or the code's.
    enum Owner {
        case named(String)
        case invitation
        case code
    }

    /// „Die 3 Touren und 1 Route auf diesem iPhone gehören künftig zum Konto ‚alex‘.“
    /// Counts of 0 are left out; a single entry goes without its number:
    /// „Die Tour auf diesem iPhone gehört künftig zum Konto ‚alex‘.“
    static func claim(
        tours: UInt64, routes: UInt64, flights: UInt64, gear: UInt64, modules: UInt64, owner: Owner
    ) -> String {
        var parts: [String] = []
        if tours > 0 { parts.append(tours == 1 ? "1 Tour" : "\(tours) Touren") }
        if routes > 0 { parts.append(routes == 1 ? "1 Route" : "\(routes) Routen") }
        if flights > 0 { parts.append(flights == 1 ? "1 Flug" : "\(flights) Flüge") }
        if gear > 0 { parts.append(gear == 1 ? "1 Gegenstand" : "\(gear) Gegenstände") }
        if modules > 0 { parts.append(modules == 1 ? "1 Modul" : "\(modules) Module") }
        let what: String
        if parts.count <= 1 {
            what = parts.first ?? "Einträge"
        } else {
            what = parts.dropLast().joined(separator: ", ") + " und " + (parts.last ?? "")
        }
        let account: String
        switch owner {
        case .named(let name): account = "zum Konto ‚\(name)‘"
        case .invitation: account = "zum Konto dieser Einladung"
        case .code: account = "zum Konto dieses Codes"
        }
        if tours + routes + flights + gear + modules == 1 {
            let one: String
            if tours == 1 {
                one = "Die Tour"
            } else if routes == 1 {
                one = "Die Route"
            } else if flights == 1 {
                one = "Der Flug"
            } else if gear == 1 {
                one = "Der Gegenstand"
            } else {
                one = "Das Modul"
            }
            return "\(one) auf diesem iPhone gehört künftig \(account)."
        }
        return "Die \(what) auf diesem iPhone gehören künftig \(account)."
    }
}

/// Whether a scanned text is meant for the page "Konto". Only the beginning
/// counts, so that the other scanners can point there even if the rest is
/// broken; the core reads the code itself.
enum AccountLink {
    static func looksLikeOne(_ scanned: String) -> Bool {
        let text = scanned.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        return text.hasPrefix("zerogrid://invite?") || text.hasPrefix("zerogrid://login?")
    }
}

/// One way of signing in. Holds a password or a code only until the call is
/// done or the question about the entries is answered; never printed.
private enum AccountRequest {
    case password(login: String, password: String)
    case invite(code: String, password: String)
    case deviceCode(String)
}

/// The account of this iPhone, as the page "Konto" shows it. A phone has one
/// account; the core keeps it and does the work, this runs the calls off the
/// main thread, one at a time, and turns the answers into German.
@MainActor
final class AccountController: ObservableObject {
    /// „Die … gehören künftig zum Konto …“: asked before the first request;
    /// "Übernehmen" repeats the same request with the entries.
    struct ClaimQuestion {
        let text: String
        fileprivate let request: AccountRequest
    }

    /// „Sollen deine Touren auf diesem iPhone bleiben?“; `warning` names what
    /// is not at the server yet, empty if everything is.
    struct SignOutQuestion {
        let warning: String
    }

    /// A scanned code names another server than the one entered.
    struct ServerQuestion {
        let server: String
        fileprivate let code: ScannedCode
    }

    /// nil only if the core could not be read.
    @Published private(set) var status: AccountStatus?
    /// A sign-in or sign-out runs; the page shows progress and takes no other.
    @Published private(set) var working = false
    /// The page asks the server whether the access still holds.
    @Published private(set) var checking = false
    @Published var error: String?
    @Published var claim: ClaimQuestion?
    @Published var serverQuestion: ServerQuestion?
    /// A scanned invitation waits for the new password.
    @Published var scannedInvite: String?
    /// "Abmelden" was tapped: keep the tours or delete them from the iPhone.
    @Published var signOutQuestion: SignOutQuestion?
    /// "Vom iPhone löschen" with something not at the server yet: asked a second time.
    @Published var removalQuestion: SignOutQuestion?

    /// The synchronisation of this account, for the page "Konto".
    let sync: SyncController
    /// The status changed after a sign-in or sign-out: the tours may have
    /// changed hands or gone from the iPhone.
    var onChanged: (() -> Void)?

    /// Stores the address of a scanned code as the server's address (the
    /// card "Server" in "Einstellungen → Verbindungen"); false if it was not stored.
    var useServer: (@MainActor (String) async -> Bool)?

    private let core: CoreApp
    /// What is not at the server yet; the core's `accountUnsynced` unless a test stands in.
    private let readUnsynced: @Sendable (CoreApp) throws -> UnsyncedInfo
    private let deviceName: String
    /// Counts what changed the status; an older reading than the newest is dropped.
    private var reads = 0
    /// A server is being told of an earlier sign-out.
    private var finishing = false

    /// For the UI tests: shown instead of what the core says.
    private let standIn: AccountStatus?

    init(
        core: CoreApp, deviceName: String, sync: SyncController, standIn: AccountStatus? = nil,
        readUnsynced: @escaping @Sendable (CoreApp) throws -> UnsyncedInfo = { try $0.accountUnsynced() }
    ) {
        self.core = core
        self.readUnsynced = readUnsynced
        self.deviceName = deviceName
        self.sync = sync
        self.standIn = standIn
        status = standIn ?? (try? core.accountStatus())
    }

    /// The name of the account on this iPhone, for the texts.
    var accountName: String {
        guard let status else { return "" }
        return status.display.isEmpty ? status.login : status.display
    }

    /// Whether `text` is a code for an account the core can read.
    nonisolated func isAccountCode(_ text: String) -> Bool {
        if case .other = core.accountScan(text: text) { return false }
        return true
    }

    // MARK: Reading

    /// Reads the status again, from this iPhone only.
    func refresh() {
        read { core in try core.accountStatus() }
    }

    /// When the page opens: asks the server whether the access still holds,
    /// so that a phone signed out in Base shows it. Without network the
    /// status stays as it is.
    func check() {
        guard !checking else { return }
        checking = true
        read { core in try core.accountCheck() } then: { [weak self] in self?.checking = false }
    }

    /// At the start and in the foreground: a sign-out without a network is told to the
    /// server now, which otherwise goes on waking this iPhone. Nothing shows of it.
    func finishSignOuts() {
        guard standIn == nil, !finishing else { return }
        finishing = true
        let core = core
        Task {
            // Not through: the next return to the foreground tries again.
            _ = await Task.detached(priority: .utility) { try? core.accountFinishSignOuts() }.value
            finishing = false
        }
    }

    private func read(
        _ call: @escaping @Sendable (CoreApp) throws -> AccountStatus, then: @escaping @MainActor () -> Void = {}
    ) {
        guard standIn == nil else { return then() }
        reads += 1
        let number = reads
        let core = core
        Task {
            let result = await Task.detached(priority: .userInitiated) { Result { try call(core) } }.value
            then()
            guard number == reads else { return }
            switch result {
            case .success(let status): self.status = status
            case .failure(let error): self.error = AccountTexts.error(error, account: accountName)
            }
        }
    }

    // MARK: Signing in

    func signIn(login: String, password: String) {
        run(.password(login: login, password: password), claim: false)
    }

    /// The new password is typed twice; both must be the same.
    func redeemInvite(code: String, password: String, repeated: String) {
        guard password == repeated else {
            error = AccountTexts.mismatch
            return
        }
        // As the core counts: characters after NFC.
        guard password.precomposedStringWithCanonicalMapping.unicodeScalars.count >= 8 else {
            error = AccountTexts.weakPassword
            return
        }
        run(.invite(code: code, password: password), claim: false)
    }

    /// A code from "Code scannen". An invitation waits for the new password,
    /// a code of "Gerät hinzufügen" signs in at once. A code that names
    /// another server than the one entered asks first.
    func scanned(_ text: String) {
        let code = core.accountScan(text: text)
        let named: String?
        switch code {
        case .invite(_, let server): named = server
        case .login(_, let server): named = server
        case .other:
            error = AccountTexts.notAnAccountCode
            return
        }
        let entered = (try? core.serverSource()) ?? ""
        if let named, Self.sameServer(named, entered) == false {
            serverQuestion = ServerQuestion(server: named, code: code)
        } else {
            use(code)
        }
    }

    /// "Verwenden": the address of the scanned code becomes the server's, then the code is used.
    func useScannedServer(_ question: ServerQuestion) {
        serverQuestion = nil
        guard !working else { return }
        working = true
        Task {
            let stored = await useServer?(question.server) ?? false
            working = false
            if stored { use(question.code) }
        }
    }

    private func use(_ code: ScannedCode) {
        switch code {
        case .invite(let code, _): scannedInvite = code
        case .login(let code, _): run(.deviceCode(code), claim: false)
        case .other: break
        }
    }

    /// The answer to the question about the entries; "Übernehmen" asks again
    /// with them. Either way the password or code is let go here.
    func answerClaim(_ question: ClaimQuestion, yes: Bool) {
        claim = nil
        if yes { run(question.request, claim: true) }
    }

    private func run(_ request: AccountRequest, claim: Bool) {
        guard !working else { return }
        working = true
        error = nil
        let core = core
        let name = deviceName
        Task {
            let result = await Task.detached(priority: .userInitiated) {
                Result { try Self.send(request, claim: claim, core: core, deviceName: name) }
            }.value
            working = false
            reads += 1
            switch result {
            case .success(let status):
                self.status = status
                removalQuestion = nil
                onChanged?()
            case .failure(CoreError.ClaimNeeded(let tours, let routes, let flights, let gear, let modules, _)):
                self.claim = ClaimQuestion(
                    text: AccountTexts.claim(
                        tours: tours, routes: routes, flights: flights, gear: gear, modules: modules,
                        owner: Self.owner(of: request)),
                    request: request)
            case .failure(let error):
                self.error = AccountTexts.error(error, account: accountName)
                // A refused sign-in may still have changed something (an invitation is used up).
                refresh()
            }
        }
    }

    /// Blocks until the server answered, up to about 20 seconds.
    nonisolated private static func send(
        _ request: AccountRequest, claim: Bool, core: CoreApp, deviceName: String
    ) throws -> AccountStatus {
        switch request {
        case .password(let login, let password):
            return try core.accountSignIn(login: login, password: password, deviceName: deviceName, claim: claim)
        case .invite(let code, let password):
            return try core.accountRedeemInvite(code: code, password: password, deviceName: deviceName, claim: claim)
        case .deviceCode(let code):
            return try core.accountRedeemDeviceCode(code: code, deviceName: deviceName, claim: claim)
        }
    }

    nonisolated private static func owner(of request: AccountRequest) -> AccountTexts.Owner {
        switch request {
        case .password(let login, _): return .named(login.trimmingCharacters(in: .whitespaces))
        case .invite: return .invitation
        case .deviceCode: return .code
        }
    }

    // MARK: Signing out

    /// "Abmelden": first reads what is not at the server yet, then asks
    /// whether the tours stay on this iPhone.
    func askSignOut() {
        guard !working else { return }
        working = true
        error = nil
        let core = core
        let read = readUnsynced
        Task {
            let result = await Task.detached(priority: .userInitiated) {
                Result { try read(core) }
            }.value
            working = false
            switch result {
            case .success(let unsynced):
                signOutQuestion = SignOutQuestion(warning: SyncTexts.unsynced(unsynced))
            case .failure(let error):
                self.error = AccountTexts.error(error, account: accountName)
            }
        }
    }

    /// "Behalten" signs out and keeps everything here; "Vom iPhone löschen"
    /// asks a second time if something is not at the server yet.
    func answerSignOut(_ question: SignOutQuestion, keep: Bool) {
        signOutQuestion = nil
        if keep {
            signOut(keepEntries: true)
        } else if question.warning.isEmpty {
            signOut(keepEntries: false)
        } else {
            // One turn later: the first question is still closing, and an alert
            // asked for meanwhile may not be shown at all.
            let login = status?.login
            Task { @MainActor [weak self] in
                // Not if the account changed meanwhile.
                guard let self, self.status?.login == login else { return }
                self.removalQuestion = question
            }
        }
    }

    /// The page closed or the account changed: a second question not answered is not asked later.
    func dropRemovalQuestion() {
        removalQuestion = nil
    }

    /// The second answer before deleting what is not at the server yet.
    func answerRemoval(_ question: SignOutQuestion, yes: Bool) {
        removalQuestion = nil
        if yes { signOut(keepEntries: false) }
    }

    /// Tells the server to forget this iPhone. `keepEntries`: the tours and
    /// the account stay here; otherwise everything of the account goes from
    /// the iPhone (not while a recording runs).
    private func signOut(keepEntries: Bool) {
        guard !working else { return }
        working = true
        error = nil
        let core = core
        Task {
            let result = await Task.detached(priority: .userInitiated) {
                Result { () throws -> AccountStatus in
                    try core.accountSignOut(keepEntries: keepEntries)
                    return try core.accountStatus()
                }
            }.value
            working = false
            reads += 1
            switch result {
            case .success(let status):
                self.status = status
            case .failure(let error):
                self.error = AccountTexts.error(error, account: accountName)
                refresh()
            }
            // Also after a failure: part of it may have happened.
            removalQuestion = nil
            onChanged?()
        }
    }

    // MARK: Addresses

    /// Whether two addresses name the same server: without the scheme
    /// `http://`, a slash at the end and case. Only to decide whether to ask;
    /// the core compares for itself.
    nonisolated static func sameServer(_ one: String, _ other: String) -> Bool {
        func shape(_ address: String) -> String {
            var text = address.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
            if !text.contains("://") { text = "http://" + text }
            while text.hasSuffix("/") { text.removeLast() }
            return text
        }
        return !other.trimmingCharacters(in: .whitespaces).isEmpty && shape(one) == shape(other)
    }
}
