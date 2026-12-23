import Foundation

/// The word for a kind of attachment, as the list of conversations shows it in
/// place of a missing text. Shared with the notification extension, which
/// knows nothing else of the app's texts.
enum AttachmentWords {
    static let image = "📷 Bild"
    static let point = "📍 Kartenpunkt"
    static let route = "Route"
    static let tour = "Tour"
    static let live = "📍 Live-Standort"
    static let liveEnded = "Live-Standort beendet"
    static let call = "📞 Anruf"
    static let callMissed = "📞 Verpasster Anruf"
    /// An attachment of a newer version.
    static let attachment = "Anhang"

    /// `kind` as the core and the server name it (`ChatInfo.lastAttachment`,
    /// `WakePreview.attachment`); a kind this version does not know is an attachment.
    static func word(_ kind: String) -> String {
        switch kind {
        case "image": return image
        case "point": return point
        case "route": return route
        case "tour": return tour
        case "live": return live
        case "live_end": return liveEnded
        case "call": return call
        case "call_missed": return callMissed
        default: return attachment
        }
    }
}
