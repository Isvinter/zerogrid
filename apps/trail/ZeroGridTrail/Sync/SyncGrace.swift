import Foundation

/// Lets the synchronisation go on in the background while one's own messages
/// and their files can still go up, as long as iOS grants time for it; then it
/// pauses, and the rest goes up the next time the app is in front.
///
/// A round that says `idle` need not be the last: between two files it makes way
/// for one that is due, which then begins at once. So `idle` ends the time only
/// if no round follows within a short wait. What a round leaves behind (refused,
/// or held back for Wi-Fi) brings no further round and holds nothing.
@MainActor
final class SyncGrace {
    private let background: BackgroundTime
    /// Asks the core whether something can go up; answers later, on the main thread.
    private let pending: (@escaping @MainActor (Bool) -> Void) -> Void
    private let pause: () -> Void
    /// Calls back on the main thread once a round that is due would have begun.
    private let wait: (@escaping @MainActor () -> Void) -> Void

    /// The time that runs; nil in front, and once the synchronisation paused.
    private var task: Int?
    /// Counts the times in the background: an answer to an earlier one does nothing.
    private var visit = 0
    /// Whether something of one's own was to go up in this time; nil until the core answered.
    private var needed: Bool?
    /// The phase the core told last.
    private var phase = "off"
    /// Attachments are being prepared and stored.
    private var isSending = false
    /// The wait that runs, nil if none does; the others do nothing any more.
    private var waiting: Int?
    private var waits = 0

    init(
        background: BackgroundTime, pending: @escaping (@escaping @MainActor (Bool) -> Void) -> Void,
        pause: @escaping () -> Void, wait: @escaping (@escaping @MainActor () -> Void) -> Void
    ) {
        self.background = background
        self.pending = pending
        self.pause = pause
        self.wait = wait
    }

    /// Whether a round could bring up something of one's own messages. `status.entries`
    /// leaves out what the server refused; `heldBack` is as of the last whole round.
    nonisolated static func canGoUp(messages: UInt64, _ status: SyncInfo) -> Bool {
        guard messages > 0, status.phase != "off" else { return false }
        return status.phase == "running" || status.entries > 0 || status.uploads > status.heldBack
    }

    /// Every status the core tells, also in front.
    func told(phase: String) {
        self.phase = phase
        check()
    }

    /// Attachments are being sent, or no more.
    func sending(_ on: Bool) {
        isSending = on
        // What was stored may be newer than the core's answer.
        if on { needed = true }
        check()
    }

    /// The app went to the background. The time is taken before anything is asked.
    func entered() {
        guard task == nil else { return }
        task = background.beginBackgroundTask { [weak self] in self?.end(pausing: true) }
        guard task != nil else {
            pause()
            return
        }
        visit += 1
        let visit = visit
        needed = isSending ? true : nil
        pending { [weak self] canGoUp in
            guard let self, visit == self.visit, self.needed == nil else { return }
            self.needed = canGoUp
            self.check()
        }
        check()
    }

    /// The app is in front again.
    func left() {
        end(pausing: false)
    }

    private func check() {
        guard task != nil, let needed else { return }
        guard needed else {
            end(pausing: true)
            return
        }
        if isSending || phase == "running" || phase == "retrying" {
            waiting = nil
            return
        }
        guard waiting == nil else { return }
        waits += 1
        let number = waits
        waiting = number
        wait { [weak self] in
            guard let self, number == self.waiting else { return }
            self.end(pausing: true)
        }
    }

    /// Gives the time back, after the pause: iOS may stop the app right then.
    private func end(pausing: Bool) {
        guard let task else { return }
        self.task = nil
        visit += 1
        waiting = nil
        if pausing { pause() }
        background.endBackgroundTask(task)
    }
}
