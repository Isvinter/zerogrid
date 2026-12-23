import Foundation

/// How long a call took to connect, and to come back after a restart or a break: for the log.
/// Times are seconds of one clock that never jumps.
struct CallTimes {
    /// What came to its end just now, in milliseconds.
    enum Took: Equatable {
        /// From opening to the first connection.
        case opening(Int)
        case restart(Int)
        case `break`(Int)
    }

    private struct Restart {
        let since: TimeInterval
        /// Both descriptions are known, so WebRTC can find the new way.
        var described = false
    }

    private let opened: TimeInterval
    private var connectedOnce = false
    private var connected = false
    private var broke: TimeInterval?
    /// Those that are not through yet, the oldest first.
    private var restarts: [Restart] = []

    init(opened: TimeInterval) {
        self.opened = opened
    }

    mutating func restartBegan(at now: TimeInterval) {
        restarts.append(Restart(since: now))
    }

    /// The newest restart has its offer and its answer.
    mutating func restartDescribed() {
        guard !restarts.isEmpty else { return }
        restarts[restarts.count - 1].described = true
    }

    /// The newest restart came to nothing.
    mutating func restartFailed() {
        _ = restarts.popLast()
    }

    /// Ends no restart: the old way often breaks before the new one is found.
    mutating func brokeOff(at now: TimeInterval) {
        if connected { broke = now }
        connected = false
    }

    mutating func connected(at now: TimeInterval) -> [Took] {
        var took: [Took] = []
        if !connectedOnce { took.append(.opening(Self.millis(opened, now))) }
        took += restarts.map { .restart(Self.millis($0.since, now)) }
        if let broke { took.append(.break(Self.millis(broke, now))) }
        connectedOnce = true
        connected = true
        broke = nil
        restarts = []
        return took
    }

    /// The sound takes another way. While it stays connected, WebRTC tells the end of a restart by
    /// nothing else. A restart without its descriptions cannot have led to it.
    mutating func pathChanged(at now: TimeInterval) -> [Took] {
        guard connected, let last = restarts.lastIndex(where: \.described) else { return [] }
        let took = restarts[...last].map { Took.restart(Self.millis($0.since, now)) }
        restarts.removeSubrange(...last)
        return took
    }

    private static func millis(_ start: TimeInterval, _ end: TimeInterval) -> Int {
        Int(((end - start) * 1000).rounded())
    }
}
