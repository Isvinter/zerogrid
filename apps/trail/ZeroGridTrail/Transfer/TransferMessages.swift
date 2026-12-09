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
        // Sent from the list: a tour of the account whose points are still at the server.
        case "not_fetched_yet": return "Die Tour ist noch nicht ganz auf dem iPhone. „Ansehen“ holt sie."
        default: return failed
        }
    }

    /// The state of a tour; without an entry it was not sent. In the list an
    /// incomplete tour is only "Unvollständig gesendet", in the tour (`detail`) with the count.
    static func status(_ info: TourTransferInfo?, detail: Bool = false) -> String {
        switch info?.status ?? "not_sent" {
        case "sent": return "gesendet"
        case "incomplete":
            guard detail, let missing = info?.missing, missing > 0 else { return "Unvollständig gesendet" }
            let count = missing == 1 ? "1 Foto oder Notiz" : "\(missing) Fotos oder Notizen"
            return "Unvollständig gesendet · \(count) nicht übernommen"
        case "updates": return "Neues seit dem Senden"
        case "waiting": return "In Base bestätigen"
        case "deleted_in_base": return "In Base gelöscht"
        default: return "nicht gesendet"
        }
    }

    /// What the send is doing; when several are sent, which tour it is at.
    static func progress(_ progress: SendProgressInfo, batch: Bool) -> String {
        let phase: String
        switch progress.phase {
        case "comparing": phase = "Wird mit Base abgeglichen …"
        case "packing": phase = "Paket wird gebaut …"
        case "uploading": phase = "Wird gesendet … \(percent(progress)) %"
        case "importing": phase = "Base importiert …"
        default: phase = "Wird gesendet …"
        }
        guard batch else { return phase }
        return "Tour \(progress.index + 1) von \(progress.total): \(phase)"
    }

    /// How much Base confirmed, 0 to 100; 0 while the size is not known.
    static func percent(_ progress: SendProgressInfo) -> Int {
        guard progress.totalBytes > 0 else { return 0 }
        return Int(min(progress.doneBytes, progress.totalBytes) * 100 / progress.totalBytes)
    }

    /// "2 gesendet · 1 fehlgeschlagen", only the parts that are not 0; then why it stopped early.
    static func summary(_ summary: SendSummaryInfo, reason: String?) -> String {
        let failed = summary.tours.filter { $0.error != nil }
        let done = summary.tours.filter { $0.error == nil }
        let count = { (status: String) in done.filter { $0.status == status }.count }
        let parts = [
            (count("sent"), "gesendet"), (count("incomplete"), "unvollständig"),
            (count("waiting"), "in Base bestätigen"), (count("deleted_in_base"), "in Base gelöscht"),
            (failed.count, "fehlgeschlagen"),
        ].filter { $0.0 > 0 }.map { "\($0.0) \($0.1)" }
        let text = parts.joined(separator: " · ")
        guard let reason else { return text }
        return text.isEmpty ? reason : "\(text). \(reason)"
    }

    /// The code of a failure of the core; any other error counts as a failure without a code.
    static func code(_ error: Error) -> String {
        if case CoreError.Failed(let code, _) = error { return code }
        return "unknown"
    }
}
