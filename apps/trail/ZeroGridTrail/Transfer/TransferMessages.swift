import Foundation

/// What Trail says when pairing with Base or sending a tour fails. The core's
/// `code` is stable; its `message` only goes to the log.
enum TransferMessages {
    static let localNetworkDenied =
        "Trail darf nicht auf das lokale Netz zugreifen. Erlaube es in den Einstellungen unter ZeroGrid Trail."
    static let failed = "Senden ist fehlgeschlagen."

    /// The text for `code`; nil where nothing is to be shown (a cancel the user asked for).
    static func text(_ code: String) -> String? {
        switch code {
        case "cancelled": return nil
        case "transfer_unreachable": return "Base ist nicht erreichbar. Ist die Freigabe in Base eingeschaltet?"
        case "transfer_interrupted": return "Verbindung unterbrochen. Tippe noch einmal auf Senden, um fortzusetzen."
        case "paused": return "Senden unterbrochen. Tippe noch einmal auf Senden, um fortzusetzen."
        case "transfer_not_paired": return "Base kennt dieses iPhone nicht mehr. Kopple es neu."
        case "transfer_wrong_base":
            return "Unter dieser Adresse meldet sich nicht deine Base. Scanne den Karten-Code in Base neu."
        case "transfer_base_full": return "Base hat nicht genug freien Speicher."
        case "export_no_space": return "Nicht genug freier Speicher für das Paket."
        case "transfer_version": return "Trail und Base passen nicht zusammen. Aktualisiere beide Apps."
        case "transfer_pair_code": return "Das ist kein Kopplungscode von Base."
        case "transfer_pair_expired": return "Der Code ist abgelaufen. Erzeuge in Base einen neuen."
        case "transfer_pair_used": return "Der Code wurde schon benutzt. Erzeuge in Base einen neuen."
        case "transfer_rejected": return "Base konnte die Tour nicht übernehmen."
        default: return failed
        }
    }

    /// The code of a failure of the core; any other error counts as a failure without a code.
    static func code(_ error: Error) -> String {
        if case CoreError.Failed(let code, _) = error { return code }
        return "unknown"
    }
}
