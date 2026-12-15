import Foundation

/// What the notification extension needs to ask for a preview: the account's
/// server as the core gives it (`http://host:port/`) and the preview key of
/// this device. The key opens nothing but previews.
struct WakeAccess: Codable, Equatable {
    let server: String
    let previewKey: String
}

/// The server's answer to a wake-up (`WakePreview` in `crates/core-sync/src/wire.rs`).
/// Ids stay strings: the extension only passes them on.
struct WakePreview: Decodable {
    let from: String
    /// The sender's display name.
    let name: String
    let chat: String
    /// At most 500 characters, cut by the server.
    let text: String
    /// The kind of the attachment, as `AttachmentWords` knows it.
    let attachment: String?
}

/// How one question for a preview went.
enum WakeAnswer {
    case preview(WakePreview)
    /// The server refuses: the message is gone, the key changed, the wake is
    /// unknown. Asking again would not change that.
    case notFound
    /// No answer, or none that could be read.
    case failed
}

/// Asks the server for the preview of a wake-up while iOS holds the notice back:
/// at most 3 s per try and 15 s in all, with half a second between tries.
struct WakeFetch {
    static let attempt: TimeInterval = 3
    static let total: TimeInterval = 15
    static let pause: TimeInterval = 0.5

    var ask: (URLRequest) async -> WakeAnswer
    var sleep: (TimeInterval) async -> Void
    var now: () -> Date

    /// The preview, or nil once the server refused or the time is over.
    func run(_ access: WakeAccess, wake: String) async -> WakePreview? {
        guard !access.previewKey.isEmpty, let url = Self.address(access.server, wake: wake) else { return nil }
        let start = now()
        func left() -> TimeInterval { Self.total - now().timeIntervalSince(start) }
        // A cancelled task would otherwise go on without pausing: its sleep returns at once.
        while left() > 0, !Task.isCancelled {
            var request = URLRequest(
                url: url, cachePolicy: .reloadIgnoringLocalCacheData, timeoutInterval: min(Self.attempt, left()))
            request.httpMethod = "GET"
            // Only here: an address ends up in logs of proxies and servers.
            request.setValue("Bearer \(access.previewKey)", forHTTPHeaderField: "Authorization")
            switch await ask(request) {
            case .preview(let preview): return preview
            case .notFound: return nil
            case .failed: break
            }
            guard left() > Self.pause else { return nil }
            await sleep(Self.pause)
        }
        return nil
    }

    /// `server` with or without the slash at its end; nil unless `wake` is
    /// 32 hex digits, as the server makes them, since it goes into the path.
    static func address(_ server: String, wake: String) -> URL? {
        let hex = Set("0123456789abcdefABCDEF")
        guard wake.count == 32, wake.allSatisfy(hex.contains) else { return nil }
        var base = server.trimmingCharacters(in: .whitespacesAndNewlines)
        while base.hasSuffix("/") { base.removeLast() }
        guard let url = URL(string: "\(base)/api/v1/push/preview/\(wake)"),
              let scheme = url.scheme?.lowercased(), scheme == "http" || scheme == "https",
              url.host?.isEmpty == false
        else { return nil }
        return url
    }
}

extension WakeFetch {
    /// Through the network, each try in a session of its own whose whole
    /// time is that of the request: `timeoutInterval` alone only limits silence.
    /// It does not wait for a network (`waitsForConnectivity` is off by default).
    static var live: WakeFetch {
        WakeFetch(
            ask: { request in
                let setup = URLSessionConfiguration.ephemeral
                setup.timeoutIntervalForRequest = request.timeoutInterval
                setup.timeoutIntervalForResource = request.timeoutInterval
                setup.urlCache = nil
                let session = URLSession(configuration: setup)
                defer { session.invalidateAndCancel() }
                do {
                    let (data, response) = try await session.data(for: request)
                    switch (response as? HTTPURLResponse)?.statusCode {
                    case 200:
                        guard let preview = try? JSONDecoder().decode(WakePreview.self, from: data) else {
                            return .failed
                        }
                        return .preview(preview)
                    case 404:
                        return .notFound
                    default:
                        return .failed
                    }
                } catch {
                    return .failed
                }
            },
            sleep: { seconds in try? await Task.sleep(nanoseconds: UInt64(seconds * 1_000_000_000)) },
            now: { Date() })
    }
}

/// What a notice of a new message says once the preview came, and the keys
/// the app finds in it when it is tapped.
enum WakeText {
    /// `userInfo` key of the sender, set by the extension.
    static let peerKey = "peer"
    /// `userInfo` key of the wake-up, set by the server.
    static let wakeKey = "wake"
    /// As `MessageTexts.unknown`.
    static let unknown = "Unbekannt"
    /// What the server sends to Apple, for a message with neither text nor attachment.
    static let newMessage = "Neue Nachricht"

    /// The sender's name, "Unbekannt" for an empty one.
    static func title(_ preview: WakePreview) -> String {
        preview.name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty ? unknown : preview.name
    }

    /// The text of the message, or else the word for its attachment.
    static func body(_ preview: WakePreview) -> String {
        guard preview.text.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty else { return preview.text }
        return preview.attachment.map(AttachmentWords.word) ?? newMessage
    }
}
