import Combine
import SwiftUI
import UIKit

/// The page of a call in a window of its own over everything else: it needs no page below it
/// to be free, and closes none. The window is there only while the page is open.
@MainActor
final class CallWindow {
    /// The window of the app stays the key one: what asks for the page in front goes on finding it.
    private final class Window: UIWindow {
        override var canBecomeKey: Bool { false }
    }

    private let calls: CallController
    private let route = CallRoute()
    private let pages: OpenPages
    /// The look of the app, which it sets itself.
    private var dark = false
    private var window: Window?
    /// The page as `pages` knows it.
    private var page: UUID?
    /// The call whose end VoiceOver was told last.
    private var announced: UUID?
    private var watches: Set<AnyCancellable> = []

    init(calls: CallController, pages: OpenPages, dark: AnyPublisher<Bool, Never>) {
        self.calls = calls
        self.pages = pages
        dark.sink { [weak self] dark in
            self?.dark = dark
            self?.window?.overrideUserInterfaceStyle = dark ? .dark : .light
        }
        .store(in: &watches)
        // Both tell before they change, so it is looked at a turn later. A call that takes the
        // place of another at once then keeps the page.
        calls.objectWillChange.merge(with: route.objectWillChange)
            .sink { [weak self] in
                DispatchQueue.main.async { self?.update() }
            }
            .store(in: &watches)
    }

    /// Shows or hides the page as the call stands. Also asked when the app comes to the front:
    /// a call may have been answered before it had a screen.
    func update() {
        if calls.pageOpen, calls.shown != nil { show() } else { hide() }
        announceEnd()
        // At the ear the screen goes dark, and the cheek presses nothing.
        let near = window != nil && route.earpiece && UIApplication.shared.applicationState != .background
        if UIDevice.current.isProximityMonitoringEnabled != near {
            UIDevice.current.isProximityMonitoringEnabled = near
        }
    }

    /// The end takes the page or the bar away soon, too soon to be found by VoiceOver. Said here,
    /// once for both, as there are several bars and the page need not be open.
    private func announceEnd() {
        guard let call = calls.shown, case .over(let reason) = call.phase, call.id != announced else { return }
        announced = call.id
        UIAccessibility.post(notification: .announcement, argument: CallTexts.end(reason))
    }

    private func show() {
        guard window == nil, let scene = Self.scene else { return }
        // The keyboard would lie over the page.
        for window in scene.windows { window.endEditing(true) }
        let host = UIHostingController(rootView: CallPage(calls: calls, route: route).tint(ZG.Color.accent))
        let window = Window(windowScene: scene)
        window.windowLevel = .normal + 1
        window.overrideUserInterfaceStyle = dark ? .dark : .light
        window.rootViewController = host
        // VoiceOver stays on the page, as nothing below it can be seen.
        window.accessibilityViewIsModal = true
        window.alpha = 0
        window.isHidden = false
        UIView.animate(withDuration: 0.2, delay: 0, options: .allowUserInteraction) { window.alpha = 1 }
        self.window = window
        // A tapped notice puts the page away; the call goes on.
        page = pages.opened(.look) { [weak calls] in calls?.pageOpen = false }
        UIAccessibility.post(notification: .screenChanged, argument: host.view)
    }

    private func hide() {
        guard let window else { return }
        self.window = nil
        // At once, not only when it has faded: touches go to the pages below.
        window.isUserInteractionEnabled = false
        window.accessibilityViewIsModal = false
        window.accessibilityElementsHidden = true
        UIView.animate(withDuration: 0.2) {
            window.alpha = 0
        } completion: { _ in
            window.isHidden = true
            window.rootViewController = nil
            window.windowScene = nil
        }
        UIAccessibility.post(notification: .screenChanged, argument: nil)
        if let page {
            self.page = nil
            pages.closed(page)
        }
    }

    private static var scene: UIWindowScene? {
        let scenes = UIApplication.shared.connectedScenes.compactMap { $0 as? UIWindowScene }
        return scenes.first { $0.activationState == .foregroundActive } ?? scenes.first
    }
}
