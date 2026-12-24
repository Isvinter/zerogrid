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
        /// Tries that are under way: the core may begin the next one before the last is through.
        var tries = 1
        /// Both descriptions of a try are known, so WebRTC can find the new way.
        var described = false
    }

    /// Tries that begin this soon after the first belong to one restart.
    private static let together: TimeInterval = 3

    private let opened: TimeInterval
    private var connectedOnce = false
    private var connected = false
    private var broke: TimeInterval?
    private var restart: Restart?

    init(opened: TimeInterval) {
        self.opened = opened
    }

    /// False if this is only one more try of the restart under way. One that never came to an end
    /// (WebRTC does not tell when the old way stays the best) gives way to a later one.
    @discardableResult
    mutating func restartBegan(at now: TimeInterval) -> Bool {
        if let since = restart?.since, now - since <= Self.together {
            restart?.tries += 1
            return false
        }
        restart = Restart(since: now)
        return true
    }

    /// The newest try has its offer and its answer.
    mutating func restartDescribed() {
        restart?.described = true
    }

    /// The newest try came to nothing.
    mutating func restartFailed() {
        restart?.tries -= 1
        if restart?.tries == 0 { restart = nil }
    }

    /// Ends no restart: the old way often breaks before the new one is found.
    mutating func brokeOff(at now: TimeInterval) {
        if connected { broke = now }
        connected = false
    }

    mutating func connected(at now: TimeInterval) -> [Took] {
        var took: [Took] = []
        if !connectedOnce { took.append(.opening(Self.millis(opened, now))) }
        if let restart { took.append(.restart(Self.millis(restart.since, now))) }
        if let broke { took.append(.break(Self.millis(broke, now))) }
        connectedOnce = true
        connected = true
        broke = nil
        restart = nil
        return took
    }

    /// The sound takes another way. While it stays connected, WebRTC tells the end of a restart by
    /// nothing else. A restart without its descriptions cannot have led to it.
    mutating func pathChanged(at now: TimeInterval) -> [Took] {
        guard connected, let restart, restart.described else { return [] }
        self.restart = nil
        return [.restart(Self.millis(restart.since, now))]
    }

    private static func millis(_ start: TimeInterval, _ end: TimeInterval) -> Int {
        Int(((end - start) * 1000).rounded())
    }
}
