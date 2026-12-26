import Foundation
import PushKit
import UIKit

/// PushKit around `CallWaker` and `CallPush`. The app's delegate holds it from the launch on: a
/// push may start Trail without a screen, and iOS ends an app that shows no call for one. On an
/// iPhone it also holds the one CallKit and the one `CallController` of the process.
@MainActor
final class CallWake: NSObject, CallPushSystem {
    private static let key = "call.push"

    /// Makes CallKit with it.
    private lazy var waker = CallWaker<CoreHost>(
        // Before the first connection is opened: with that WebRTC takes the audio as it is set up.
        system: CallKitSystem(), background: SystemBackgroundTime(name: "Anruf"),
        open: { try CoreHost.shared.get() }, make: { CallController(host: $0, system: $1) })
    private var registry: PKPushRegistry?
    private var push: CallPush?

    /// In `didFinishLaunching`, or the push that started Trail is not told.
    func launched() {
        #if !targetEnvironment(simulator)
        // The tests bring their own core, and `-resetData` wipes the data before it opens.
        guard ProcessInfo.processInfo.environment["XCTestConfigurationFilePath"] == nil,
              !AppStart.Options().selftest else { return }
        _ = waker
        if on || unreadable { listen() }
        #endif
    }

    /// Not in the simulator, which has no CallKit.
    func controller(host: CoreHost) -> CallController { waker.controller(host: host) }

    /// From now on tokens go to `push`; one that came before goes at once.
    func attach(_ push: CallPush) {
        self.push = push
        // The launch may not have been able to read that it is off.
        if isSet, !on { registry?.desiredPushTypes = [] }
        handOn()
    }

    var on: Bool {
        get { UserDefaults.standard.bool(forKey: Self.key) }
        set {
            UserDefaults.standard.set(newValue, forKey: Self.key)
            if newValue {
                listen()
                // It comes only once by itself, and may have come long since.
                handOn()
            } else {
                registry?.desiredPushTypes = []
            }
        }
    }

    /// Before the first unlocking after a restart iOS starts Trail for a push, but its settings
    /// cannot be read yet and look as if never set. Once set, `on` is always there, on or off.
    /// Protected data is not available on any locked iPhone; that does no harm, as `on` has to be
    /// missing too.
    private var unreadable: Bool { !isSet && !UIApplication.shared.isProtectedDataAvailable }

    private var isSet: Bool { UserDefaults.standard.object(forKey: Self.key) != nil }

    private func listen() {
        let registry = registry ?? PKPushRegistry(queue: .main)
        self.registry = registry
        registry.delegate = self
        if registry.desiredPushTypes != [.voIP] { registry.desiredPushTypes = [.voIP] }
    }

    /// The registry keeps the token.
    private func handOn() {
        if on, let token = registry?.pushToken(for: .voIP) { push?.tokenArrived(token) }
    }
}

/// PushKit answers on the main queue.
extension CallWake: PKPushRegistryDelegate {
    nonisolated func pushRegistry(
        _ registry: PKPushRegistry, didUpdate pushCredentials: PKPushCredentials, for type: PKPushType
    ) {
        MainActor.assumeIsolated { push?.tokenArrived(pushCredentials.token) }
    }

    nonisolated func pushRegistry(_ registry: PKPushRegistry, didInvalidatePushTokenFor type: PKPushType) {
        MainActor.assumeIsolated { push?.tokenGone() }
    }

    nonisolated func pushRegistry(
        _ registry: PKPushRegistry, didReceiveIncomingPushWith payload: PKPushPayload, for type: PKPushType,
        completion: @escaping () -> Void
    ) {
        // Here, without a turn in between: Apple wants the call shown before this returns.
        MainActor.assumeIsolated { waker.pushed() }
        completion()
    }
}
