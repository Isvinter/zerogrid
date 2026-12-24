#if DEBUG && targetEnvironment(simulator)
import Foundation

/// Presses the buttons of calls in a simulator without a window, from the shell of the Mac:
/// `xcrun simctl spawn <sim> notifyutil -p de.zeibig.zerogrid.trail.call.start`
/// (or `answer`, `decline`, `hangup`, `mute`). Not in the app for a phone.
@MainActor
enum CallRemote {
    private enum Command: String, CaseIterable {
        case start, answer, decline, hangup, mute
    }

    private nonisolated static let prefix = "de.zeibig.zerogrid.trail.call."
    private static weak var calls: CallController?
    private static weak var messages: MessagesController?

    static func start(calls: CallController, messages: MessagesController) {
        self.calls = calls
        self.messages = messages
        let center = CFNotificationCenterGetDarwinNotifyCenter()
        for command in Command.allCases {
            CFNotificationCenterAddObserver(
                center, nil,
                { _, _, name, _, _ in
                    guard let name = name?.rawValue as String? else { return }
                    let command = String(name.dropFirst(CallRemote.prefix.count))
                    DispatchQueue.main.async { MainActor.assumeIsolated { CallRemote.run(command) } }
                },
                "\(prefix)\(command.rawValue)" as CFString, nil, .deliverImmediately)
        }
    }

    private static func run(_ name: String) {
        guard let command = Command(rawValue: name), let calls else { return }
        switch command {
        case .start:
            // The contact of the conversation on top.
            guard let chat = messages?.chats.first else { return }
            calls.call(peer: chat.peer, name: messages?.name(of: chat.peer) ?? "")
        case .answer: calls.answer()
        case .decline: calls.decline()
        case .hangup: calls.hangup()
        case .mute: calls.toggleMute()
        }
    }
}
#endif
