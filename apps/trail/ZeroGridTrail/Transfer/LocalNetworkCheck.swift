import Foundation
import Network
import UIKit

/// Whether iOS keeps Trail off the local network ("Lokales Netzwerk" in the settings).
protocol LocalNetworkChecking: Sendable {
    /// True only if iOS refuses the local network for `address`; asked only after
    /// `transfer_unreachable`, and answers within 2 s.
    func denied(_ address: String) async -> Bool
}

/// Opens a connection to Base and looks at why it waits: `localNetworkDenied`.
struct LocalNetworkCheck: LocalNetworkChecking {
    var timeout: TimeInterval = 2

    func denied(_ address: String) async -> Bool {
        guard let (host, port) = Self.hostAndPort(address) else { return false }
        let connection = NWConnection(host: NWEndpoint.Host(host), port: port, using: .tcp)
        let answer = Answer()
        return await withCheckedContinuation { continuation in
            answer.continuation = continuation
            answer.onGiven = { connection.cancel() }
            connection.stateUpdateHandler = { state in
                switch state {
                case .waiting, .failed:
                    answer.give(connection.currentPath?.unsatisfiedReason == .localNetworkDenied)
                case .ready, .cancelled:
                    answer.give(false)
                default:
                    break
                }
            }
            connection.pathUpdateHandler = { path in
                if path.unsatisfiedReason == .localNetworkDenied { answer.give(true) }
            }
            let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.local-network")
            connection.start(queue: queue)
            queue.asyncAfter(deadline: .now() + timeout) { answer.give(false) }
        }
    }

    /// `http://192.0.2.5:8765/` (or without the scheme) → host and port.
    static func hostAndPort(_ address: String) -> (String, NWEndpoint.Port)? {
        let text = address.contains("://") ? address : "http://\(address)"
        guard let parts = URLComponents(string: text), let host = parts.host, !host.isEmpty else { return nil }
        let number = parts.port ?? (parts.scheme == "https" ? 443 : 80)
        guard let port = NWEndpoint.Port(rawValue: UInt16(clamping: number)) else { return nil }
        return (host, port)
    }

    /// The first answer wins; the others are dropped.
    private final class Answer: @unchecked Sendable {
        private let lock = NSLock()
        var continuation: CheckedContinuation<Bool, Never>?
        var onGiven: (() -> Void)?

        func give(_ value: Bool) {
            let (continuation, given) = lock.withLock { () -> (CheckedContinuation<Bool, Never>?, (() -> Void)?) in
                defer { self.continuation = nil; self.onGiven = nil }
                return (self.continuation, self.onGiven)
            }
            guard let continuation else { return }
            given?()
            continuation.resume(returning: value)
        }
    }
}

/// Keeps the screen on while sending (`UIApplication.isIdleTimerDisabled`).
@MainActor
protocol ScreenKeeping: AnyObject {
    var isIdleTimerDisabled: Bool { get set }
}

@MainActor
final class SystemScreen: ScreenKeeping {
    var isIdleTimerDisabled: Bool {
        get { UIApplication.shared.isIdleTimerDisabled }
        set { UIApplication.shared.isIdleTimerDisabled = newValue }
    }
}

/// The time iOS grants in the background (`beginBackgroundTask`).
@MainActor
protocol BackgroundTime: AnyObject {
    /// `expired` runs on the main thread when the time is up; nil, and no `expired`, if iOS grants none.
    func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int?
    func endBackgroundTask(_ id: Int)
}

@MainActor
final class SystemBackgroundTime: BackgroundTime {
    /// Names the task in Xcode and in the logs.
    private let name: String

    init(name: String) {
        self.name = name
    }

    func beginBackgroundTask(expired: @escaping @MainActor () -> Void) -> Int? {
        let task = UIApplication.shared.beginBackgroundTask(withName: name) {
            MainActor.assumeIsolated { expired() }
        }
        return task == .invalid ? nil : task.rawValue
    }

    func endBackgroundTask(_ id: Int) {
        UIApplication.shared.endBackgroundTask(UIBackgroundTaskIdentifier(rawValue: id))
    }
}
