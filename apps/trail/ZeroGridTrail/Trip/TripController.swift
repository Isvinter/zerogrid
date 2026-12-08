import Combine
import Foundation

/// The figures of the trip for the tiles: asks the core once a second while
/// a recording or the guidance runs, and keeps the chosen tiles.
@MainActor
final class TripController: ObservableObject {
    /// What the core said last.
    @Published private(set) var info: TripInfo
    /// When it said so; the tile "Uhrzeit" shows it.
    @Published private(set) var now: Date
    /// The chosen tiles, in order; stored as soon as they change.
    @Published var tiles: [TripTile] {
        didSet { TripTile.save(tiles, defaults) }
    }

    private let core: CoreApp
    private let defaults: UserDefaults
    private var ticking: Task<Void, Never>?

    init(core: CoreApp, defaults: UserDefaults = .standard) {
        self.core = core
        self.defaults = defaults
        let now = Date()
        self.now = now
        info = core.tripStatus(nowMs: Self.milliseconds(now))
        tiles = TripTile.load(defaults)
    }

    /// Asks once a second while `on`; off, it asks a last time, so that the
    /// figures of the ended trip go.
    func setRunning(_ on: Bool) {
        if on {
            guard ticking == nil else { return }
            refresh()
            ticking = Task { [weak self] in
                while !Task.isCancelled {
                    try? await Task.sleep(nanoseconds: 1_000_000_000)
                    guard !Task.isCancelled, let self else { return }
                    self.refresh()
                }
            }
        } else {
            ticking?.cancel()
            ticking = nil
            refresh()
        }
    }

    private func refresh() {
        let date = Date()
        now = date
        info = core.tripStatus(nowMs: Self.milliseconds(date))
    }

    private static func milliseconds(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }
}
