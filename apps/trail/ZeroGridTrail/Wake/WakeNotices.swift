import Combine
import Foundation

/// What a tapped notice of a message opens.
enum WakeTap: Equatable {
    /// The conversation with this peer.
    case chat(String)
    /// "Neue Nachricht": the server was not reached, so the list.
    case list
}

/// The rules for the delivered notices of messages; iOS is asked in `AppDelegate`.
/// Only the server's wake-ups carry `wake`; the notices of the guidance do not and
/// are none of this.
enum WakeNotices {
    /// A delivered notice of a message.
    struct Notice: Equatable {
        let id: String
        /// The sender, as the extension put it in; nil without an answer of the server.
        let peer: String?
        let dateMs: Int64
    }

    /// The sender the extension put into a notice; nil without one.
    static func peer(_ userInfo: [AnyHashable: Any]) -> String? {
        guard let peer = userInfo[WakeText.peerKey] as? String, !peer.isEmpty else { return nil }
        return peer
    }

    /// What a tap on the notice opens; nil for one that is not of a message.
    static func tap(_ userInfo: [AnyHashable: Any]) -> WakeTap? {
        guard userInfo[WakeText.wakeKey] != nil else { return nil }
        return peer(userInfo).map(WakeTap.chat) ?? .list
    }

    /// Whether a notice of `peer` shows while Trail is in front: not over its own
    /// conversation in view, nor while the hint in the app can be seen.
    static func presents(peer: String?, openPeer: String?, hintVisible: Bool) -> Bool {
        if hintVisible { return false }
        if let peer, peer == openPeer { return false }
        return true
    }

    /// The notices that go, by id. Asked only while Trail is in front: then those
    /// without a peer go, since the list shows all. One of a conversation goes once
    /// it has nothing unread and is older than the end of the last good round: a
    /// count of 0 from before the round says nothing of a message that came after it.
    static func outdated(_ notices: [Notice], unread: [String: UInt32], lastOkMs: Int64?) -> [String] {
        notices.filter { notice in
            guard let peer = notice.peer else { return true }
            guard let lastOkMs, unread[peer] == 0 else { return false }
            return notice.dateMs < lastOkMs
        }
        .map(\.id)
    }
}

/// Tidies the delivered notices of messages: after each round, when a conversation
/// opens and when Trail comes to the front; never while it is not in front, where a
/// round of the grace period after leaving may still end.
@MainActor
final class WakeTidy {
    private let chats: () throws -> [ChatInfo]
    private let lastOkMs: () -> Int64?
    private let inFront: () -> Bool
    /// Removes what `WakeNotices.outdated` names, given the counts and the end of the round.
    private let remove: ([String: UInt32], Int64?) -> Void
    /// The core is not called on the main thread.
    private let queue = DispatchQueue(label: "de.zeibig.zerogrid.trail.wake-tidy", qos: .utility)
    private var opened: AnyCancellable?

    init(
        chats: @escaping () throws -> [ChatInfo], lastOkMs: @escaping () -> Int64?, inFront: @escaping () -> Bool,
        remove: @escaping ([String: UInt32], Int64?) -> Void
    ) {
        self.chats = chats
        self.lastOkMs = lastOkMs
        self.inFront = inFront
        self.remove = remove
    }

    /// A conversation that opens counts as read.
    func follow(_ openPeer: AnyPublisher<String?, Never>) {
        opened = openPeer.compactMap { $0 }.sink { [weak self] peer in self?.run(read: peer) }
    }

    /// `read`: a conversation that has just opened.
    func run(read peer: String? = nil) {
        // Those without a peer go only in front.
        guard inFront() else { return }
        // Taken before the counts are read, so that they are of after that round.
        let lastOkMs = lastOkMs()
        let chats = chats
        let remove = remove
        queue.async {
            // Without an account no counts: then only the notices without a peer go.
            var unread = Dictionary(
                ((try? chats()) ?? []).map { ($0.peer, $0.unread) }, uniquingKeysWith: { first, _ in first })
            if let peer { unread[peer] = 0 }
            remove(unread, lastOkMs)
        }
    }
}
