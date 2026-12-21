import Foundation

/// What a scanned code is, wherever it was scanned: every scanner of the
/// settings takes every code of ZeroGrid and passes it on to where it belongs.
enum BaseCode: Equatable {
    /// `zerogrid://pair?…`, shown by Base under "Gerät verbinden".
    case pair(String)
    /// `zerogrid://login?…` or `zerogrid://invite?…`.
    case account(String)
    /// A plain `http(s)` address, as `ShareAddress.accept` returns it.
    case address(String)

    /// The kind of `text`, or nil for a foreign code. `isPairCode` is the
    /// core's check, which reads the whole pairing code.
    static func classify(_ text: String, isPairCode: (String) -> Bool) -> BaseCode? {
        let code = text.trimmingCharacters(in: .whitespacesAndNewlines)
        if isPairCode(code) { return .pair(code) }
        if AccountLink.looksLikeOne(code) { return .account(code) }
        if let address = ShareAddress.accept(code) { return .address(address) }
        return nil
    }
}

/// How a connection stands, for its card under "Verbindungen".
enum ConnectionState: Equatable {
    /// Everything works; with the address.
    case connected(String)
    /// Base at home with an address and without a pairing: maps and routes, no sending.
    case mapsOnly(String)
    case none
    /// The last reading failed; with the reason.
    case unreachable(String)

    /// Base at home: `source` is its address, `paired` whether tours can be
    /// sent, `catalogError` why the last reading of its catalog failed.
    static func base(source: String, paired: Bool, catalogError: String?) -> ConnectionState {
        if source.isEmpty && !paired { return .none }
        if let catalogError { return .unreachable(catalogError) }
        return paired ? .connected(source) : .mapsOnly(source)
    }

    /// The server: `source` is its address, `error` why the last reading failed.
    static func server(source: String, error: String?) -> ConnectionState {
        if source.isEmpty { return .none }
        if let error { return .unreachable(error) }
        return .connected(source)
    }

    var text: String {
        switch self {
        case .connected: return "● verbunden"
        case .mapsOnly: return "◐ nur Karten – zum Senden den QR-Code in Base scannen"
        case .none: return "○ nicht verbunden"
        case .unreachable: return "○ gerade nicht erreichbar"
        }
    }

    /// The sign alone, for the row "Verbindungen".
    var mark: String {
        switch self {
        case .connected: return "●"
        case .mapsOnly: return "◐"
        case .none, .unreachable: return "○"
        }
    }
}

/// The pages of the settings.
enum SettingsPage: Hashable {
    case account
    /// "Körperdaten", for the energy of the tours.
    case body
    case connections
    case mapLook
    case routePresets
    case navigation
    case recording
    case tripTiles
    case about
}

/// The one scanner of the settings: what it takes and where a code goes.
struct CodeScanner {
    /// The code if it is one of ZeroGrid, else nil.
    let accept: (String) -> String?
    /// Called once the scanner is gone, with what `accept` returned.
    let found: (String) -> Void
}
