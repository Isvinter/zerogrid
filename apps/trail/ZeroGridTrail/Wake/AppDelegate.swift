import UIKit
import UserNotifications

/// The app's delegate, for what only it hears of: Apple's token for wake-ups, the
/// notices of messages, tapped or arriving while Trail is in front, and the launch
/// for a call. A token or a tap that comes before the app has started waits here
/// for it. On its own it asks and registers nothing: in the unit tests and with
/// `-messageFakes` no controller comes.
@MainActor
final class AppDelegate: NSObject, UIApplicationDelegate {
    private var wake: WakeController?
    private var heldToken: Data?
    /// Opens what a tapped notice names; there once the map and its sheet stand.
    private var open: ((WakeTap) -> Void)?
    /// The last tap before that.
    private var heldTap: WakeTap?
    /// Whether a notice of this peer shows while Trail is in front.
    private var presents: ((String?) -> Bool)?
    /// The pushes for calls.
    let callWake = CallWake()

    func application(
        _ application: UIApplication,
        didFinishLaunchingWithOptions launchOptions: [UIApplication.LaunchOptionsKey: Any]?
    ) -> Bool {
        // Before the launch ends, or the tap that starts the app is not told.
        UNUserNotificationCenter.current().delegate = self
        callWake.launched()
        return true
    }

    /// From now on tokens go to `wake`; one that came before goes at once.
    func attach(_ wake: WakeController) {
        self.wake = wake
        if let token = heldToken {
            heldToken = nil
            wake.tokenArrived(token)
        }
    }

    func application(_ application: UIApplication, didRegisterForRemoteNotificationsWithDeviceToken deviceToken: Data) {
        if let wake {
            wake.tokenArrived(deviceToken)
        } else {
            heldToken = deviceToken
        }
    }

    func application(_ application: UIApplication, didFailToRegisterForRemoteNotificationsWithError error: Error) {
        // No token: the server cannot wake the phone; the next start asks Apple again.
    }

    /// The app has started: taps go to `open`, one that came before goes at once.
    func attachNotices(open: @escaping (WakeTap) -> Void, presents: @escaping (String?) -> Bool) {
        self.open = open
        self.presents = presents
        if let tap = heldTap {
            heldTap = nil
            open(tap)
        }
    }

    /// The account changed: a tap held for the start is not for the next one.
    func forgetTap() {
        heldTap = nil
    }

    private func tapped(_ tap: WakeTap) {
        if let open {
            open(tap)
        } else {
            heldTap = tap
        }
    }

    /// While starting nothing in the app shows the hint.
    private func shows(peer: String?) -> Bool {
        presents?(peer) ?? true
    }
}

extension AppDelegate: UNUserNotificationCenterDelegate {
    /// Trail is in front. iOS may ask from any thread; the answer is given on the main one.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, willPresent notification: UNNotification,
        withCompletionHandler completionHandler: @escaping (UNNotificationPresentationOptions) -> Void
    ) {
        let info = notification.request.content.userInfo
        // The guidance's notices show nothing while Trail is in front, as before.
        guard info[WakeText.wakeKey] != nil else {
            completionHandler([])
            return
        }
        let peer = WakeNotices.peer(info)
        DispatchQueue.main.async {
            let shows = MainActor.assumeIsolated { self.shows(peer: peer) }
            // Without a sound: Trail is in front.
            completionHandler(shows ? [.banner, .list] : [])
        }
    }

    /// A notice was tapped; also the one that starts the app.
    nonisolated func userNotificationCenter(
        _ center: UNUserNotificationCenter, didReceive response: UNNotificationResponse,
        withCompletionHandler completionHandler: @escaping () -> Void
    ) {
        let tap = response.actionIdentifier == UNNotificationDefaultActionIdentifier
            ? WakeNotices.tap(response.notification.request.content.userInfo) : nil
        DispatchQueue.main.async {
            if let tap { MainActor.assumeIsolated { self.tapped(tap) } }
            completionHandler()
        }
    }
}

/// iOS for the `WakeController`: the permission for notifications, Apple's
/// token and the notices of messages.
@MainActor
final class SystemWake: WakeSystem {
    private let center = UNUserNotificationCenter.current()

    func permission() async -> WakePermission {
        switch await center.notificationSettings().authorizationStatus {
        case .notDetermined: return .unknown
        case .denied: return .denied
        // Authorized, provisional, ephemeral.
        default: return .granted
        }
    }

    func askPermission() async -> Bool {
        // The same as the guidance asks for (`DeviationAlert`).
        (try? await center.requestAuthorization(options: [.alert, .sound])) ?? false
    }

    func register() {
        UIApplication.shared.registerForRemoteNotifications()
    }

    func unregister() {
        UIApplication.shared.unregisterForRemoteNotifications()
    }

    /// Removes the delivered notices of messages that `WakeNotices.outdated` names;
    /// `unread`: the counts per conversation read after the round of `lastOkMs`.
    /// Only while Trail is in front.
    nonisolated static func tidy(unread: [String: UInt32], lastOkMs: Int64?) {
        let center = UNUserNotificationCenter.current()
        center.getDeliveredNotifications { notices in
            let ours = notices
                .filter { $0.request.content.userInfo[WakeText.wakeKey] != nil }
                .map { notice in
                    WakeNotices.Notice(
                        id: notice.request.identifier, peer: WakeNotices.peer(notice.request.content.userInfo),
                        dateMs: Int64((notice.date.timeIntervalSince1970 * 1000).rounded()))
                }
            let gone = WakeNotices.outdated(ours, unread: unread, lastOkMs: lastOkMs)
            if !gone.isEmpty { center.removeDeliveredNotifications(withIdentifiers: gone) }
        }
    }

    func removeNotices() {
        // Only those the server woke the phone for carry `wake`; the guidance's stay.
        center.getDeliveredNotifications { [center] notices in
            let ids = notices
                .filter { $0.request.content.userInfo[WakeText.wakeKey] != nil }
                .map(\.request.identifier)
            center.removeDeliveredNotifications(withIdentifiers: ids)
        }
    }
}


/// Whether something iOS presents itself stands anywhere in the chain of presented
/// pages: an alert or a confirmation dialog (on the iPhone both a `UIAlertController`)
/// or the share sheet of a `ShareLink` (a `UIActivityViewController`). Nobody can register
/// those as pages; a page presented meanwhile would be dropped, and closing the page
/// below would take them along.
@MainActor
enum SystemAlerts {
    static func showing() -> Bool {
        let window = UIApplication.shared.connectedScenes
            .compactMap { $0 as? UIWindowScene }
            .flatMap(\.windows)
            .first(where: \.isKeyWindow)
        return holds(from: window?.rootViewController)
    }

    /// Whether `root` or any page presented over it is one of those.
    static func holds(from root: UIViewController?) -> Bool {
        var next = root
        while let page = next {
            if page is UIAlertController || page is UIActivityViewController { return true }
            next = page.presentedViewController
        }
        return false
    }
}
