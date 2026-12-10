/// What of the direct send to Base a tour still shows. A tour that an account
/// synchronises reaches Base through the server; for it the direct way is a side
/// path and no state of its own. A phone knows that the server has a tour, not
/// whether Base fetched it, so nothing here claims "sent".
enum SendRule {
    /// `sync`: `TrackSummary.sync`, empty for a tour no account synchronises.
    static func synced(_ sync: String) -> Bool { !sync.isEmpty }

    /// Whether the state at Base is shown. A synchronised tour keeps only the
    /// states a direct send left behind; "nicht gesendet" and "Neues seit dem
    /// Senden" would read as if something were missing.
    static func showsStatus(_ status: String?, sync: String) -> Bool {
        guard synced(sync) else { return true }
        return ["sent", "incomplete", "waiting", "deleted_in_base"].contains(status ?? "")
    }

    /// Whether "Neue an Base senden" counts and sends the tour.
    static func counts(inBatch: Bool, sync: String) -> Bool {
        inBatch && !synced(sync)
    }

    /// Whether the open row of the list offers "An Base senden".
    static func sendsFromRow(sync: String) -> Bool { !synced(sync) }

    /// Whether the tour itself offers the send. Without a pairing the button leads
    /// to the pairing; a synchronised tour does not need that way.
    static func sendsFromTour(sync: String, paired: Bool) -> Bool {
        !synced(sync) || paired
    }

    static func title(sync: String) -> String {
        synced(sync) ? "Direkt an Base senden" : "An Base senden"
    }

    /// Whether the send is the main action of the tour (accent).
    static func isMainAction(sync: String) -> Bool { !synced(sync) }
}
