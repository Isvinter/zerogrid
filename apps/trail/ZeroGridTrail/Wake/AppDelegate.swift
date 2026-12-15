import UIKit
import UserNotifications

/// The app's delegate, for what only it hears of: Apple's token for wake-ups.
/// A token that comes before the controller is there waits here for it. On its
/// own it asks and registers nothing: in the unit tests and with `-messageFakes`
/// no controller comes.
@MainActor
final class AppDelegate: NSObject, UIApplicationDelegate {
    private var wake: WakeController?
    private var heldToken: Data?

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
