import Combine
import Foundation

/// An in-memory stand-in for the core's calls, for the UI tests (`-callFakes`): whoever is called
/// "rings" after half a second and takes the call after one. With `-callFakeIncoming` `kim` calls a
/// second after the app came to the front, once.
private final class FakeCallStore: @unchecked Sendable {
    let news = PassthroughSubject<CallNews, Never>()
    private let lock = NSLock()
    /// The call that rings or runs; nothing more is told of another one.
    private var call: CallInfo?
    private var next = 1
    /// `kim` is still to call.
    private var incoming: Bool

    init(incoming: Bool) { self.incoming = incoming }

    var calls: CallCalls {
        CallCalls(
            available: { true },
            known: { true },
            start: { [self] peer in
                let id = begin(peer, outgoing: true)
                tell(id, .ringing, after: 0.5)
                talk(id, after: 1)
                return id
            },
            answer: { [self] in talk($0, after: 0) },
            decline: { [self] in end($0) },
            hangup: { [self] in end($0) },
            woken: {},
            listen: { [self] in if $0 { kimCalls() } },
            networkChanged: {},
            media: { _, _ in })
    }

    private func kimCalls() {
        guard lock.withLock({ () -> Bool in
            defer { incoming = false }
            return incoming
        }) else { return }
        tell(begin("kim", outgoing: false), .incoming, after: 1)
    }

    private func begin(_ peer: String, outgoing: Bool) -> String {
        lock.withLock {
            let id = "fake-\(next)"
            next += 1
            call = CallInfo(
                call: id, peer: peer, name: peer.capitalized, outgoing: outgoing,
                phase: outgoing ? .calling : .incoming, talkingMs: nil)
            return id
        }
    }

    private func end(_ id: String) {
        lock.withLock { if call?.call == id { call = nil } }
    }

    private func talk(_ id: String, after seconds: Double) {
        tell(id, .connecting, talkingMs: 0, after: seconds)
        tell(id, .talking, talkingMs: 300, after: seconds + 0.3)
    }

    /// On the main thread, as the core's news come.
    private func tell(_ id: String, _ phase: CallPhaseInfo, talkingMs: UInt64? = nil, after seconds: Double) {
        DispatchQueue.main.asyncAfter(deadline: .now() + seconds) { [self] in
            let now = lock.withLock { () -> CallInfo? in
                guard call?.call == id else { return nil }
                call?.phase = phase
                call?.talkingMs = talkingMs
                return call
            }
            if let now { news.send(.call(now)) }
        }
    }
}

/// Without a sound.
@MainActor
private final class FakeCallSound: CallSound {
    var onEvent: ((_ call: String, _ event: CallMediaEvent) -> Void)?
    func perform(_ order: CallMediaOrder, call: String) {}
    func setMuted(_ on: Bool) {}
    func close() {}
}

extension CallController {
    /// With a fresh store; the microphone is allowed.
    static func fake(incoming: Bool = false) -> CallController {
        let store = FakeCallStore(incoming: incoming)
        return standIn(store.calls, news: store.news)
    }

    /// No calls at all, for the other fakes: nothing is asked, and there is no button.
    static func none() -> CallController {
        let calls = CallCalls(
            available: { false }, known: { false },
            start: { _ in throw CoreError.Failed(code: "calls_unsupported", message: "no calls") },
            answer: { _ in }, decline: { _ in }, hangup: { _ in }, woken: {}, listen: { _ in },
            networkChanged: {}, media: { _, _ in })
        return standIn(calls, news: PassthroughSubject())
    }

    private static func standIn(_ calls: CallCalls, news: PassthroughSubject<CallNews, Never>) -> CallController {
        CallController(
            // Not watched, the network counts as there.
            calls: calls, system: AppCallSystem(audio: nil), sound: FakeCallSound(), network: CallNetwork(),
            permissions: AllowingPermissions(), background: SystemBackgroundTime(name: "Anruf"),
            news: news.eraseToAnyPublisher())
    }
}
