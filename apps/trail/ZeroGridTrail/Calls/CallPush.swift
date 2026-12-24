import Foundation

/// PushKit, as `CallPush` needs it; `CallWake` in the app.
@MainActor
protocol CallPushSystem: AnyObject {
    /// Whether Trail wants pushes for calls, kept over a start. Off, Apple's token is no longer
    /// good; turned on again it comes once more through `CallPush.tokenArrived`.
    var on: Bool { get set }
}

/// Has the account's server wake this iPhone for calls, as soon as the server says that it
/// connects them. That needs no permission and has no switch. Signing out and a lost access turn
/// PushKit off at once, also without a network. Without PushKit itself, for the tests.
@MainActor
final class CallPush {
    private let register: (String, Bool, String) throws -> Void
    private let unregister: () throws -> Void
    private let system: CallPushSystem
    private let topic: String
    private let sandbox: Bool
    /// The core's calls, one after another in the order they were asked for.
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.call-push", qos: .utility)

    /// Changes whenever PushKit is turned off: what was asked before no longer counts.
    private var generation = 0
    /// The server has said that it connects calls.
    private var supported = false
    /// Apple's token, as it came last.
    private var token: Data?
    /// The token the server took since the start, and the one on its way there. The server keeps
    /// one for each device, so telling it again after a start does no harm.
    private var registered: Data?
    private var registering: Data?
    /// The network changed while a token was on its way: if that fails, it is told once more.
    private var again = false
    /// The server wakes another app: not asked again for this account until the next start.
    private var refused = false
    /// The access ended; each later round says so again.
    private var ended = false

    /// `register`: token (hex), sandbox, topic. Both block and run off the main thread.
    init(
        register: @escaping (String, Bool, String) throws -> Void, unregister: @escaping () throws -> Void,
        system: CallPushSystem, topic: String, sandbox: Bool
    ) {
        self.register = register
        self.unregister = unregister
        self.system = system
        self.topic = topic
        self.sandbox = sandbox
    }

    // MARK: - Events

    /// The server has said whether it connects calls (`CallController.onSupport`).
    func supportChanged(_ on: Bool) {
        // An answer from before the access ended.
        guard !ended else { return }
        guard on else { return turnOff() }
        supported = true
        system.on = true
        tell()
    }

    func tokenArrived(_ token: Data) {
        // Still on its way as PushKit was turned off.
        guard system.on else { return }
        self.token = token
        tell()
    }

    /// Apple no longer takes the token; another one follows.
    func tokenGone() {
        token = nil
        registered = nil
        registering = nil
    }

    /// Another account, or none: nothing of the previous one may ring here.
    func accountChanged() {
        ended = false
        refused = false
        turnOff()
        unregisterAtServer()
    }

    /// The server ended the access; only the first time counts.
    func accessEnded() {
        guard !ended else { return }
        ended = true
        turnOff()
        unregisterAtServer()
    }

    /// The phone has another network, or one again.
    func networkChanged() {
        again = registering != nil
        tell()
    }

    /// The app is in front again: what failed before may work now.
    func becameActive() { tell() }

    // MARK: - Steps

    /// Tells the server the token, if there is all it takes and it does not know it yet.
    private func tell() {
        guard supported, !refused, let token, registered != token, registering != token else { return }
        registering = token
        let generation = generation
        let (register, topic, sandbox) = (register, topic, sandbox)
        let hex = WakeController.hex(token)
        queue.async {
            let result = Result { try register(hex, sandbox, topic) }
            DispatchQueue.main.async { self.told(token, result, in: generation) }
        }
    }

    private func told(_ token: Data, _ result: Result<Void, Error>, in generation: Int) {
        // Otherwise it is an answer for an account that went.
        guard generation == self.generation else { return }
        if registering == token { registering = nil }
        switch result {
        case .success: registered = token
        case .failure(let error): refused = refused || WakeController.code(error) == "wrong_topic"
        }
        if again {
            again = false
            tell()
        }
    }

    /// At once and without a network.
    private func turnOff() {
        generation += 1
        supported = false
        token = nil
        registered = nil
        registering = nil
        again = false
        system.on = false
    }

    /// Fine without an access; what fails here `AccountController.finishSignOuts` makes up for,
    /// as the server forgets the token with the device.
    private func unregisterAtServer() {
        let unregister = unregister
        queue.async { try? unregister() }
    }
}
