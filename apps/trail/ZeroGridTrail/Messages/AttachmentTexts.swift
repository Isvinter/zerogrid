import Foundation

/// The texts of attachments, in the German of Base (`messages.*`, `sendTo.*`,
/// `origin.*`, `settings.fullPictures*` and `error.*` in
/// `apps/base/ui/src/i18n/de.ts`, composed as `message-attachment.ts` and
/// `messages-logic.ts` do), and the rules of how they are shown. Where a file
/// is, what was taken over and what is missing comes from the core. Names and
/// addresses come from others: they stay plain `String`s.
extension MessageTexts {
    // MARK: - Words

    static let image = "📷 Bild"
    static let point = "📍 Kartenpunkt"
    static let route = "Route"
    static let tour = "Tour"
    static let live = "📍 Live-Standort"
    /// An attachment of a newer version, and what is said about it.
    static let attachment = "Anhang"
    static let newer = "Diese Version von Trail kann ihn nicht zeigen."
    /// A point without a name.
    static let unnamedPoint = "Kartenpunkt"

    static let plus = "Anhang hinzufügen"
    static let plusCamera = "Kamera"
    static let plusImages = "Bilder …"
    /// Also the name of a point sent from there.
    static let plusHere = "Mein Standort"
    static let plusPoint = "Punkt von der Karte"
    static let plusTour = "Tour …"
    static let plusRoute = "Route …"
    static let sending = "Wird gesendet …"
    static let close = "Schließen"
    /// More pictures were chosen than can go at once (`PictureBatch.most`).
    static let firstTen = "Höchstens 10 auf einmal: hier sind die ersten 10."
    static let noCamera = "Dieses Gerät hat keine Kamera."
    static let shotFailed = "Das Foto ist nicht gelungen."
    static let locating = "Standort wird gesucht …"
    static let notLocated = "Dein Standort ist nicht bekannt."
    /// The pin over the map, for VoiceOver.
    static let pin = "Nadel in der Mitte der Karte"

    /// Fetches a file that is not here.
    static let fetch = "Laden"
    /// Fetches photos and notes also over mobile data.
    static let loadNow = SyncTexts.loadNow
    static let pointName = "Name des Punkts"
    static let showPoint = "Auf Karte"
    static let routeHere = "Route hierher"
    static let look = "Ansehen"
    static let take = "Übernehmen"
    static let taken = "Übernommen"
    /// Takes over again, for what was missing.
    static let takeMore = "Ergänzen"
    static let nothingNew = "Es war nichts Neues dabei."
    /// Opens the own tour or route made from a message.
    static let reveal = "Öffnen"

    static let searchTour = "Tour suchen"
    static let searchRoute = "Route suchen"
    static let noTours = "Du hast noch keine Touren."
    static let noRoutes = "Du hast noch keine gespeicherten Routen."
    static let noMatch = "Nichts gefunden."
    static let withMedia = "mit Fotos und Notizen"

    static let sendTo = "Senden an …"
    static let sendPointTo = "Punkt senden an …"
    static let sendToText = "Nachricht dazu (freiwillig)"

    static let countsInStats = "Zählt in meiner Statistik"
    static let fullPictures = "Bilder in voller Auflösung senden"
    static let fullPicturesHint =
        "Braucht mehr Datenvolumen. Die Datei geht unverändert hinaus, auch mit dem Aufnahmeort, wenn er darin steht."

    static let tooLarge = "Das ist zu groß für eine Nachricht."
    static let fileMissing = "Dazu fehlt noch eine Datei auf diesem iPhone."
    static let damaged = "Dieser Anhang ist beschädigt und lässt sich nicht öffnen."
    static let notATakeover = "Das lässt sich nicht übernehmen."
    /// The file is none that `PictureFile` can read (`not_a_picture`).
    static let notAPicture = "Das ist kein Bild, das Trail lesen kann."

    /// The longest side of a picture in a conversation, in points.
    private static let imageMax: CGFloat = 260
    /// Narrower than this a picture can hardly be hit.
    private static let imageMinWidth: CGFloat = 48

    // MARK: - What it is

    /// The word for a kind of attachment as the core names it (`ChatInfo.lastAttachment`).
    static func word(_ kind: String) -> String {
        switch kind {
        case "image": return image
        case "point": return point
        case "route": return route
        case "tour": return tour
        case "live": return live
        case "live_end": return LiveTexts.ended
        default: return attachment
        }
    }

    /// The name of what is sent or was; what has none is called by what it is.
    static func title(_ a: AttachmentInfo) -> String {
        switch a {
        case .image: return image
        case .point(_, _, let name, _): return filled(name) ?? unnamedPoint
        case .route(let name, _, _, _, _, _): return filled(name) ?? route
        case .tour(let name, _, _, _, _, _, _, _, _, _, _, _, _): return filled(name) ?? tour
        case .live(let begins, _, _): return begins ? LiveTexts.title : LiveTexts.ended
        case .unknown: return attachment
        }
    }

    /// The line below the name: the address of a point or its coordinates, else
    /// the sport and the numbers; what is zero or not known is left out.
    static func facts(_ a: AttachmentInfo) -> String {
        switch a {
        case .image, .live:
            return ""
        case .point(let lat, let lon, _, let address):
            // Five decimals are about a metre.
            return filled(address) ?? "\(Format.number(lat, digits: 5)), \(Format.number(lon, digits: 5))"
        case .route(_, let profile, let distanceM, let ascentM, _, _):
            return joined([
                profileNames(profile.split(separator: "+").map(String.init)),
                amount(distanceM / 1000, digits: 1, "km"),
                amount(ascentM ?? 0, digits: 0, "hm"),
            ])
        case .tour(_, let activity, _, let distanceM, let ascentM, let photos, let notes, _, _, _, _, _, _):
            return joined([
                Activity.name(activity),
                amount((distanceM ?? 0) / 1000, digits: 1, "km"),
                amount(ascentM ?? 0, digits: 0, "hm"),
                amount(Double(photos), digits: 0, photos == 1 ? "Foto" : "Fotos"),
                amount(Double(notes), digits: 0, notes == 1 ? "Notiz" : "Notizen"),
            ])
        case .unknown:
            return newer
        }
    }

    /// The title above a look at it: "Tour von Anna: Risserkogel", "Deine Tour: Risserkogel".
    static func previewTitle(_ a: AttachmentInfo, name: String, fromMe: Bool) -> String {
        let from = self.name(name)
        switch a {
        case .image: return fromMe ? "Dein Bild" : "Bild von \(from)"
        case .point: return (fromMe ? "Dein Punkt: " : "Punkt von \(from): ") + title(a)
        case .route: return (fromMe ? "Deine Route: " : "Route von \(from): ") + title(a)
        case .tour: return (fromMe ? "Deine Tour: " : "Tour von \(from): ") + title(a)
        case .live: return title(a)
        case .unknown: return attachment
        }
    }

    // MARK: - What became of it

    /// What to say about a file that is not here; `file` is the state the core
    /// gives. A card says nothing about one that is only not fetched: its
    /// buttons fetch it. A picture's box would be empty without the words.
    static func fileState(_ file: String, image: Bool) -> String? {
        switch file {
        case "waiting": return "Noch nicht angekommen"
        case "loading": return image ? "Bild wird geladen …" : "Wird geladen …"
        case "not_fetched": return image ? "Nicht auf diesem iPhone" : nil
        case "failed": return image ? "Bild konnte nicht geladen werden" : "Konnte nicht geladen werden"
        default: return nil
        }
    }

    /// What the own tour made from a message still lacks.
    static func takenState(missing: UInt32) -> String {
        switch missing {
        case 0: return taken
        case 1: return "\(taken) – 1 Foto oder Notiz fehlt noch"
        default: return "\(taken) – \(missing) Fotos oder Notizen fehlen noch"
        }
    }

    /// How many photos and notes of a tour are here; nil once all are.
    static func partsState(here: UInt32, parts: UInt32, waitsForWifi: Bool) -> String? {
        guard here < parts else { return nil }
        let state = parts == 1
            ? "\(here) von 1 Foto oder Notiz ist da" : "\(here) von \(parts) Fotos und Notizen sind da"
        return waitsForWifi ? "\(state) – der Rest kommt im WLAN" : state
    }

    /// What of an own message the server still lacks; nil if it has everything
    /// or does not have the message itself yet.
    static func uploading(_ message: MessageInfo, waitsForWifi: Bool) -> String? {
        guard message.state == "sent", message.filesWaiting > 0 else { return nil }
        switch message.attachment {
        case .image:
            return "Wird übertragen …"
        case .route, .tour:
            let files = message.filesWaiting == 1 ? "1 Datei" : "\(message.filesWaiting) Dateien"
            return "Noch \(files) zu übertragen" + (waitsForWifi ? " – geht im WLAN weiter" : "")
        case .point, .live, .unknown, nil:
            return nil
        }
    }

    /// What to say if photos and notes of a tour could not go along.
    static func leftOut(_ count: UInt32) -> String? {
        switch count {
        case 0: return nil
        case 1: return "1 Foto oder Notiz konnte nicht mitgeschickt werden."
        default: return "\(count) Fotos oder Notizen konnten nicht mitgeschickt werden."
        }
    }

    // MARK: - With a name

    static func sentTo(_ name: String) -> String {
        "An \(self.name(name)) gesendet"
    }

    /// Where an own tour or route came from.
    static func takenFrom(_ name: String) -> String {
        "Übernommen von \(self.name(name))"
    }

    static func sendTour(to name: String) -> String {
        "Tour an \(self.name(name)) senden"
    }

    static func sendRoute(to name: String) -> String {
        "Route an \(self.name(name)) senden"
    }

    /// The draft goes with what is chosen.
    static func textGoesAlong(_ text: String) -> String {
        "Dein Text geht mit: „\(text)“"
    }

    /// Takes the `number`-th picture out before sending, for VoiceOver.
    static func removePicture(_ number: Int) -> String {
        "Bild \(number) entfernen"
    }

    /// The `number`-th picture before sending, for VoiceOver.
    static func picture(_ number: Int) -> String {
        "Bild \(number)"
    }

    // MARK: - Sizes

    /// The size a picture is shown at: within 260 × 260 points, not enlarged, at
    /// least 48 wide. One that comes without a size gets the usual shape.
    static func imageBox(width: UInt32, height: UInt32) -> CGSize {
        guard width > 0, height > 0 else { return CGSize(width: imageMax, height: imageMax * 3 / 4) }
        let scale = min(1, imageMax / CGFloat(width), imageMax / CGFloat(height))
        return CGSize(
            width: max(imageMinWidth, (CGFloat(width) * scale).rounded()),
            height: max(1, (CGFloat(height) * scale).rounded()))
    }

    // MARK: - Helpers

    /// `text` without spaces around it; nil if nothing is left.
    private static func filled(_ text: String?) -> String? {
        guard let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else { return nil }
        return text
    }

    private static func joined(_ facts: [String]) -> String {
        facts.filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// A number with its unit, such as "12,4 km"; empty if it rounds to zero.
    private static func amount(_ value: Double, digits: Int, _ unit: String) -> String {
        let scale = pow(10, Double(digits))
        let rounded = (value * scale).rounded() / scale
        return rounded > 0 ? "\(Format.number(rounded, digits: digits)) \(unit)" : ""
    }
}
