import Combine
import Foundation
import Security

/// The calls into the core for wake-ups, replaceable in tests. They block:
/// the controller runs them on its own queue, never on the main thread.
struct WakeCalls {
    /// topic; the address of the account's server if it wakes this app, nil if
    /// not; `not_signed_in` without an access.
    var server: (String) throws -> String?
    /// What `server` found last, without asking; nil if not known.
    var known: () throws -> String?
    /// token (hex), sandbox, topic, preview key
    var register: (String, Bool, String, String) throws -> Void
    var unregister: () throws -> Void
    var wanted: () throws -> Bool
    var setWanted: (Bool) throws -> Void
}

extension WakeCalls {
    init(core: CoreApp) {
        self.init(
            server: { try core.pushServer(topic: $0) },
            known: { try core.pushServerKnown() },
            register: { try core.pushRegister(token: $0, sandbox: $1, topic: $2, previewKey: $3) },
            unregister: { try core.pushUnregister() },
            wanted: { try core.pushWanted() },
            setWanted: { try core.pushSetWanted(on: $0) })
    }
}

/// Whether iOS lets the app show notifications.
enum WakePermission {
    case unknown, granted, denied
}

/// What the page "Konto" shows of the wake-ups.
enum WakeRow {
    /// No account, or its server does not wake this app.
    case hidden
    /// The switch, on or off.
    case on, off
    /// Turned off in the settings of the iPhone.
    case denied
}

/// What the controller needs of iOS; `SystemWake` in the app.
@MainActor
protocol WakeSystem {
    func permission() async -> WakePermission
    /// Shows iOS's question; true if allowed.
    func askPermission() async -> Bool
    /// Asks Apple for the token; it comes through `WakeController.tokenArrived`.
    func register()
    func unregister()
    /// Takes away the delivered notices of messages; those of the guidance stay.
    func removeNotices()
}

/// The words of the row on the page "Konto".
enum WakeTexts {
    static let toggle = "Mitteilungen bei neuen Nachrichten"
    static let hint = "Apple erfährt nur, dass und wann eine Nachricht kam."
    static let denied = "In den iPhone-Einstellungen ausgeschaltet"
    static let openSettings = "Einstellungen öffnen"
}

/// Registers this iPhone for wake-ups at the account's server: the notification
/// extension finds the server and a preview key in the keychain, the server gets
/// Apple's token and the same key. It asks iOS for the permission only when the
/// messages are opened (or the switch is turned on), never at the start. Signing
/// out, a lost access and the switch turned off silence the phone at once, also
/// without a network: the keychain entry, Apple's token and the notices go.
@MainActor
final class WakeController: ObservableObject {
    @Published private(set) var row = WakeRow.hidden

    private let calls: WakeCalls
    private let store: WakeStoring
    private let system: WakeSystem
    private let topic: String
    private let sandbox: Bool
    /// The core's calls, one after another in the order they were asked for.
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.wake", qos: .utility)

    /// Changes whenever what was asked before no longer counts: another account,
    /// the access ended, the switch turned off.
    private var generation = 0
    /// The account's server if it wakes this app, without a network as it said last;
    /// nil if not or not known.
    private var server: String?
    private var wanted = true
    /// As read last.
    private var permission = WakePermission.unknown
    /// Apple's token, as it came last; dropped when the phone was taken off at Apple.
    private var token: Data?
    /// The token the server took in this generation, and the one on its way there.
    private var registered: Data?
    private var registering: Data?
    /// Something failed on the way (no connection, the keychain): the return to
    /// the foreground tries again.
    private var retry = false
    /// iOS's question is on screen.
    private var asking = false
    /// The access ended and the phone was silenced for it; each later round says so again.
    private var ended = false
    /// Counts the changes of the switch: what an older read found is dropped.
    private var wantedCalls = 0

    init(calls: WakeCalls, store: WakeStoring, system: WakeSystem, topic: String, sandbox: Bool) {
        self.calls = calls
        self.store = store
        self.system = system
        self.topic = topic
        self.sandbox = sandbox
    }

    // MARK: - Events

    /// The app started: registers again if all is there. Never asks.
    func started() {
        Task { await refresh(ask: false) }
    }

    /// The message pages opened: asks iOS once, if the server wakes this app.
    func messagesOpened() {
        guard permission == .unknown, !asking else { return }
        Task { await refresh(ask: true) }
    }

    /// Apple's token, after `WakeSystem.register()`.
    func tokenArrived(_ token: Data) {
        self.token = token
        Task { await register(token) }
    }

    /// Another account, or none: nothing of the previous one may wake the phone.
    func accountChanged() {
        ended = false
        silence()
        server = nil
        show()
        unregisterAtServer()
        started()
    }

    /// The server ended the access; only the first time counts.
    func accessEnded() {
        guard !ended else { return }
        ended = true
        silence()
        server = nil
        show()
        unregisterAtServer()
    }

    /// The switch on the page "Konto"; it follows the finger at once.
    func setWanted(_ on: Bool) {
        wanted = on
        wantedCalls += 1
        let call = wantedCalls
        show()
        let calls = calls
        // Queued now, so that every later read of the core finds it.
        queue.async {
            try? calls.setWanted(on)
            let now = try? calls.wanted()
            Task { @MainActor in
                // Only if storing failed does the switch go back.
                guard call == self.wantedCalls, let now, now != self.wanted else { return }
                self.wanted = now
                self.show()
            }
        }
        if on {
            Task { await refresh(ask: true) }
        } else {
            silence()
            unregisterAtServer()
        }
    }

    /// The app is in front again, maybe back from the settings of the iPhone.
    func becameActive() {
        Task {
            let before = permission
            permission = await system.permission()
            show()
            guard !asking else { return }
            let allowedNow = permission == .granted && before != .granted && server != nil
            if retry || allowedNow { await refresh(ask: false) }
        }
    }

    // MARK: - Steps

    /// Asks the server whether it wakes this app, then iOS, then registers.
    private func refresh(ask: Bool) async {
        let generation = generation
        let wantedCall = wantedCalls
        let (calls, topic) = (calls, topic)
        let (found, known, wanted) = await background {
            let found = Result { try calls.server(topic) }
            var known: String?
            if case .failure = found { known = (try? calls.known()) ?? nil }
            return (found, known, try? calls.wanted())
        }
        guard generation == self.generation else { return }
        if let wanted, wantedCall == wantedCalls { self.wanted = wanted }
        switch found {
        case .failure(let error) where Self.code(error) == "not_signed_in":
            // The keychain, Apple's registration and the notices outlive the app (or a
            // sign-out offline): nothing of an earlier account may stay.
            silence()
            server = nil
            show()
            return
        case .failure:
            // No answer: tried again in the foreground. Until then the switch shows
            // as the server answered last, so that it can be turned off offline.
            retry = true
            guard server == nil, let known, !ended else { return }
            server = known
            permission = await system.permission()
            show()
            return
        case .success(let address):
            server = address
        }
        permission = await system.permission()
        guard generation == self.generation else { return }
        if ask, permission == .unknown, server != nil, self.wanted, !asking {
            asking = true
            _ = await system.askPermission()
            asking = false
            permission = await system.permission()
            guard generation == self.generation else {
                show()
                return
            }
        }
        retry = false
        show()
        guard server != nil else { return }
        guard self.wanted else {
            // Turned off without a network, the server may not know it yet.
            unregisterAtServer()
            return
        }
        guard permission == .granted else { return }
        if let token { await register(token) }
        // Apple's token may have changed; the same one again is not registered twice.
        system.register()
    }

    /// Stores the preview key for the extension, then has the server wake this phone.
    private func register(_ token: Data) async {
        guard let server, wanted, permission == .granted, registered != token, registering != token else { return }
        let generation = generation
        let key: String
        if let access = store.load(), access.server == server, Self.isKey(access.previewKey) {
            key = access.previewKey
        } else if let new = Self.newKey() {
            key = new
        } else {
            retry = true
            return
        }
        // The extension must find the key before the server can wake the phone.
        guard store.save(WakeAccess(server: server, previewKey: key)) else {
            retry = true
            return
        }
        registering = token
        let (calls, topic, sandbox) = (calls, topic, sandbox)
        let hex = Self.hex(token)
        let result = await background { Result { try calls.register(hex, sandbox, topic, key) } }
        // An answer for an account that went, or from before the switch was turned off.
        guard generation == self.generation else { return }
        if registering == token { registering = nil }
        switch result {
        case .success:
            registered = token
        case .failure(let error) where Self.code(error) == "wrong_topic":
            self.server = nil
            show()
        case .failure(let error) where Self.code(error) == "not_signed_in":
            // The account went; `accountChanged` or `accessEnded` follows.
            break
        case .failure:
            retry = true
        }
    }

    /// At once and without a network: the extension finds no key, Apple no
    /// longer delivers, and what was delivered goes.
    private func silence() {
        generation += 1
        store.clear()
        system.unregister()
        system.removeNotices()
        token = nil
        registered = nil
        registering = nil
        retry = false
    }

    /// Tells the server; fine without an access, where `AccountController.finishSignOuts`
    /// does it. While the switch is off, a failure is tried again in the foreground.
    private func unregisterAtServer() {
        let generation = generation
        let calls = calls
        queue.async {
            guard (try? calls.unregister()) == nil else { return }
            Task { @MainActor in
                guard generation == self.generation, !self.wanted else { return }
                self.retry = true
            }
        }
    }

    private func show() {
        let next: WakeRow
        if server == nil {
            next = .hidden
        } else if permission == .denied {
            next = .denied
        } else {
            next = wanted ? .on : .off
        }
        if row != next { row = next }
    }

    private func background<T>(_ work: @escaping () -> T) async -> T {
        await withCheckedContinuation { continuation in
            queue.async { continuation.resume(returning: work()) }
        }
    }

    private nonisolated static func code(_ error: Error) -> String? {
        guard case CoreError.Failed(let code, _) = error else { return nil }
        return code
    }

    // MARK: - Keys and the environment

    /// 32 random bytes as 64 lower-case hex characters.
    private nonisolated static func newKey() -> String? {
        var bytes = [UInt8](repeating: 0, count: 32)
        guard SecRandomCopyBytes(kSecRandomDefault, bytes.count, &bytes) == errSecSuccess else { return nil }
        return hex(Data(bytes))
    }

    private nonisolated static func isKey(_ key: String) -> Bool {
        key.count == 64 && key.allSatisfy { "0123456789abcdef".contains($0) }
    }

    private nonisolated static func hex(_ data: Data) -> String {
        let digits = Array("0123456789abcdef")
        return String(data.flatMap { [digits[Int($0 >> 4)], digits[Int($0 & 0x0f)]] })
    }

    /// Whether Apple's test environment delivers to this build: always in the
    /// simulator, else as the profile Xcode embedded says; without one (App Store)
    /// it is the production.
    nonisolated static var sandbox: Bool {
        #if targetEnvironment(simulator)
        return true
        #else
        let url = Bundle.main.url(forResource: "embedded", withExtension: "mobileprovision")
        return isSandbox(profile: url.flatMap { try? Data(contentsOf: $0) })
        #endif
    }

    /// `aps-environment` of the plist inside a signed provisioning profile is `development`.
    nonisolated static func isSandbox(profile: Data?) -> Bool {
        guard let profile, let start = profile.range(of: Data("<?xml".utf8)),
              let end = profile.range(of: Data("</plist>".utf8), in: start.lowerBound..<profile.endIndex),
              let plist = try? PropertyListSerialization.propertyList(
                  from: profile.subdata(in: start.lowerBound..<end.upperBound), format: nil) as? [String: Any],
              let entitlements = plist["Entitlements"] as? [String: Any]
        else { return false }
        return entitlements["aps-environment"] as? String == "development"
    }
}
