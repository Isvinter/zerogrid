import Foundation

/// An in-memory stand-in for the core's messages, for UI tests and previews:
/// two contacts, `kim` and `sam`, and one conversation with `kim`. No server,
/// no core; the same every time, only the times follow the clock.
private final class FakeMessageStore: @unchecked Sendable {
    private let lock = NSLock()
    private let contacts = [
        MessageContact(id: "kim", name: "Kim", listed: true),
        MessageContact(id: "sam", name: "Sam", listed: true),
    ]
    /// Per peer, oldest first.
    private var messages: [String: [MessageInfo]]
    private var unread: [String: UInt32]
    private var next = 1

    init(now: Date) {
        let ms = Int64(now.timeIntervalSince1970 * 1000)
        let minute: Int64 = 60_000
        let day = 24 * 60 * minute
        messages = [
            "kim": [
                MessageInfo(
                    id: "m1", fromMe: false, text: "Fährst du morgen mit auf den Berg?",
                    sentAtMs: ms - day - 2 * 60 * minute, state: "sent", reason: ""),
                MessageInfo(
                    id: "m2", fromMe: true, text: "Ja, gern. Um acht am Parkplatz?",
                    sentAtMs: ms - day - 110 * minute, state: "sent", reason: ""),
                MessageInfo(
                    id: "m3", fromMe: true, text: "Bin unterwegs.",
                    sentAtMs: ms - 6 * minute, state: "failed", reason: "no_recipient"),
                MessageInfo(
                    id: "m4", fromMe: false, text: "Bin am Parkplatz",
                    sentAtMs: ms - 5 * minute, state: "sent", reason: ""),
            ]
        ]
        unread = ["kim": 1]
    }

    func allContacts() -> [MessageContact] { contacts }

    func chats() -> [ChatInfo] {
        lock.withLock {
            messages.compactMap { peer, list -> ChatInfo? in
                guard let last = list.last else { return nil }
                let name = contacts.first { $0.id == peer }?.name ?? ""
                return ChatInfo(
                    peer: peer, name: name, lastText: last.text, lastAtMs: last.sentAtMs, lastFromMe: last.fromMe,
                    unread: unread[peer] ?? 0)
            }
            .sorted { $0.lastAtMs > $1.lastAtMs }
        }
    }

    /// The messages as they are; own ones that wait are sent after this read.
    func list(_ peer: String) -> [MessageInfo] {
        lock.withLock {
            let list = messages[peer] ?? []
            messages[peer] = list.map { message in
                var message = message
                if message.state == "pending" { message.state = "sent" }
                return message
            }
            return list
        }
    }

    func send(_ peer: String, _ text: String) throws -> String {
        guard Self.textOk(text) else { throw CoreError.Failed(code: "message_text", message: "bad text") }
        return try lock.withLock {
            guard contacts.contains(where: { $0.id == peer && $0.listed }) else {
                throw CoreError.Failed(code: "no_such_contact", message: "no such contact")
            }
            let id = "f\(next)"
            next += 1
            let ms = Int64(Date().timeIntervalSince1970 * 1000)
            messages[peer, default: []].append(
                MessageInfo(id: id, fromMe: true, text: text, sentAtMs: ms, state: "pending", reason: ""))
            return id
        }
    }

    func markRead(_ peer: String) {
        lock.withLock { unread[peer] = 0 }
    }

    func delete(_ id: String) {
        lock.withLock {
            for (peer, list) in messages {
                let left = list.filter { $0.id != id }
                messages[peer] = left.isEmpty ? nil : left
            }
        }
    }

    func clear(_ peer: String) {
        lock.withLock {
            messages[peer] = nil
            unread[peer] = nil
        }
    }

    func retry(_ id: String) {
        lock.withLock {
            for (peer, list) in messages {
                messages[peer] = list.map { message in
                    guard message.id == id, message.state == "failed" else { return message }
                    var message = message
                    message.state = "pending"
                    message.reason = ""
                    return message
                }
            }
        }
    }

    func totalUnread() -> UInt32 {
        lock.withLock { unread.values.reduce(0, +) }
    }

    /// The fake's own stand-in for the core's check: not blank, at most 4000 characters.
    static func textOk(_ text: String) -> Bool {
        !text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty && text.count <= 4000
    }
}

extension MessageCalls {
    /// Calls into a fresh in-memory store, signed in.
    static func fake() -> MessageCalls {
        let store = FakeMessageStore(now: Date())
        return MessageCalls(
            signedIn: { true },
            contacts: { store.allContacts() },
            chats: { store.chats() },
            list: { store.list($0) },
            send: { try store.send($0, $1) },
            markRead: { store.markRead($0) },
            delete: { store.delete($0) },
            clear: { store.clear($0) },
            retry: { store.retry($0) },
            unread: { store.totalUnread() },
            textOk: { FakeMessageStore.textOk($0) })
    }
}
