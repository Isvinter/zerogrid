import Foundation

/// The calls into the core that `CallController` uses, replaceable in tests. What they do is
/// described at `CoreApp`. The first three may wait for the server or the disk and never run on
/// the main thread; the others wait for nothing.
struct CallCalls {
    /// Asks the server.
    var available: () throws -> Bool
    /// What was found out last.
    var known: () throws -> Bool
    /// Returns the core's id of the call.
    var start: (_ peer: String) throws -> String
    var answer: (_ call: String) -> Void
    var decline: (_ call: String) -> Void
    var hangup: (_ call: String) -> Void
    /// A push came for a call: the news bring it, or that nothing rings.
    var woken: () -> Void
    var listen: (_ on: Bool) -> Void
    var networkChanged: () -> Void
    var media: (_ call: String, _ event: CallMediaEvent) -> Void
}

extension CallCalls {
    init(core: CoreApp) {
        self.init(
            available: { try core.callsAvailable() },
            known: { try core.callsKnown() },
            start: { try core.callStart(to: $0) },
            answer: { core.callAnswer(call: $0) },
            decline: { core.callDecline(call: $0) },
            hangup: { core.callHangup(call: $0) },
            woken: { core.callWoken() },
            listen: { core.callListen(on: $0) },
            networkChanged: { core.callNetworkChanged() },
            media: { core.callMedia(call: $0, event: $1) })
    }
}
