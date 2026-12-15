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
