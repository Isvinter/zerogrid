import UserNotifications

/// Runs when a push with `mutable-content` arrives, also while the app is closed.
final class NotificationService: UNNotificationServiceExtension {
    private let lock = NSLock()
    private var deliver: ((UNNotificationContent) -> Void)?
    private var content = UNMutableNotificationContent()
    private var probe: Probe?

    override func didReceive(
        _ request: UNNotificationRequest,
        withContentHandler contentHandler: @escaping (UNNotificationContent) -> Void
    ) {
        let probe = Probe()
        lock.withLock {
            deliver = contentHandler
            content = (request.content.mutableCopy() as? UNMutableNotificationContent) ?? content
            self.probe = probe
        }
        // iOS grants about 30 s.
        Task { self.finish(await probe.run(limit: 24)) }
    }

    override func serviceExtensionTimeWillExpire() {
        finish(lock.withLock { probe }?.report("ABGEBROCHEN von iOS") ?? "ABGEBROCHEN von iOS")
    }

    /// The first result counts; iOS wants the handler called once.
    private func finish(_ text: String) {
        let (handler, shown) = lock.withLock {
            defer { deliver = nil }
            return (deliver, content)
        }
        guard let handler else { return }
        shown.body = text
        handler(shown)
    }
}
