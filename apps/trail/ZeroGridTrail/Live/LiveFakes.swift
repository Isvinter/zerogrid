import Combine
import Foundation

/// An in-memory stand-in for the core's live positions, for the UI tests (`-liveFakes`):
/// `kim` sends from within the fixture region `mini`, and the own position is "sent"
/// without a server.
private final class FakeLiveStore: @unchecked Sendable {
    private let lock = NSLock()
    private var own: LiveInfo?
    private let people: [LivePositionInfo]

    init(now: Date) {
        let ms = Self.ms(now)
        people = [
            LivePositionInfo(
                user: "kim", name: "Kim", lat: 47.5770, lon: 11.5545, accuracyM: 12, courseDeg: nil,
                atMs: ms - 60_000, untilMs: ms + 3_600_000)
        ]
    }

    private static func ms(_ date: Date) -> Int64 { Int64(date.timeIntervalSince1970 * 1000) }

    var calls: LiveCalls {
        LiveCalls(
            start: { [self] recipients, seconds in
                let ms = Self.ms(Date())
                let info = LiveInfo(
                    recipients: recipients, beganAtMs: ms, untilMs: seconds.map { ms + Int64($0) * 1000 },
                    lastSentMs: ms, problem: "")
                lock.withLock { own = info }
            },
            stop: { [self] in lock.withLock { own = nil } },
            status: { [self] in lock.withLock { own } },
            ending: { false },
            watch: { _ in },
            positions: { [self] in people })
    }
}

extension LiveController {
    /// With a fresh store that changes only by what is asked of it.
    static func fake(location: LocationService) -> LiveController {
        LiveController(
            calls: FakeLiveStore(now: Date()).calls, location: location,
            changes: PassthroughSubject<LiveNews, Never>().eraseToAnyPublisher(),
            positions: PassthroughSubject<Void, Never>().eraseToAnyPublisher(),
            background: SystemBackgroundTime(name: "Live-Standort beenden"))
    }
}
