import Foundation

/// Lets the synchronisation go on in the background until one's own messages
/// and their files are at the server, as long as iOS grants time for it; then
/// it pauses, and the rest goes up the next time the app is in front.
@MainActor
final class SyncGrace {
    private let background: BackgroundTime
    /// Whether something still has to go up; asked on the main thread, so it must be quick.
    private let pending: () -> Bool
    private let pause: () -> Void
    /// The time that runs; nil in front, and once the synchronisation paused.
    private var task: Int?

    init(background: BackgroundTime, pending: @escaping () -> Bool, pause: @escaping () -> Void) {
        self.background = background
        self.pending = pending
        self.pause = pause
    }

    /// The app went to the background.
    func entered() {
        guard task == nil else { return }
        guard pending() else {
            pause()
            return
        }
        task = background.beginBackgroundTask { [weak self] in self?.end(pausing: true) }
    }

    /// A round ended: what waited may be up.
    func settled() {
        guard task != nil, !pending() else { return }
        end(pausing: true)
    }

    /// The app is in front again.
    func left() {
        end(pausing: false)
    }

    /// Gives the time back, after the pause: iOS may stop the app right then.
    private func end(pausing: Bool) {
        guard let task else { return }
        self.task = nil
        if pausing { pause() }
        background.endBackgroundTask(task)
    }
}
