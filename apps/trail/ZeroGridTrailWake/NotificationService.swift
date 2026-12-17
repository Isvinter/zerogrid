import UserNotifications

/// Runs when a wake-up with `mutable-content` arrives, also while Trail is
/// closed, and puts the sender's name and the text into the notice. Without
/// access, without an answer or when iOS ends it early, the notice stays as
/// Apple brought it („ZeroGrid“, „Neue Nachricht“).
final class NotificationService: UNNotificationServiceExtension {
    private let lock = NSLock()
    private var deliver: ((UNNotificationContent) -> Void)?
    private var original: UNNotificationContent?
    private var work: Task<Void, Never>?

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        let content = request.content
        lock.withLock {
            deliver = contentHandler
            original = content
        }
        guard let wake = content.userInfo[WakeText.wakeKey] as? String, let access = WakeStore().load() else {
            finish(nil)
            return
        }
        let task = Task { self.finish(await WakeFetch.live.run(access, wake: wake)) }
        lock.withLock { work = task }
    }

    override func serviceExtensionTimeWillExpire() {
        lock.withLock { work }?.cancel()
        finish(nil)
    }

    /// The first call counts: iOS wants the handler called exactly once.
    private func finish(_ preview: WakePreview?) {
        let (handler, content) = lock.withLock {
            defer { deliver = nil }
            return (deliver, original)
        }
        guard let handler, let content else { return }
        guard let preview, let shown = content.mutableCopy() as? UNMutableNotificationContent else {
            handler(content)
            return
        }
        shown.title = WakeText.title(preview)
        shown.body = WakeText.body(preview)
        // iOS stacks the notices of one conversation; a tap opens it with the sender.
        shown.threadIdentifier = preview.chat
        shown.userInfo[WakeText.peerKey] = preview.from
        handler(shown)
    }
}
