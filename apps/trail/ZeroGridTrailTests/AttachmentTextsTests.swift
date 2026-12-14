import XCTest
@testable import ZeroGridTrail

/// The words and display rules of attachments as Base shows them (`messages.*`,
/// `sendTo.*`, `origin.*` in `apps/base/ui/src/i18n/de.ts`, `message-attachment.ts`).
final class AttachmentTextsTests: XCTestCase {
    private let image = AttachmentInfo.image(width: 800, height: 600, file: "here")

    private func point(_ name: String = "Hütte", address: String? = nil) -> AttachmentInfo {
        .point(lat: 47.612344, lon: 11.8, name: name, address: address)
    }

    private func route(
        _ name: String = "Runde", profile: String = "hike", distanceM: Double = 14_200, ascentM: Double? = 860
    ) -> AttachmentInfo {
        .route(name: name, profile: profile, distanceM: distanceM, ascentM: ascentM, file: "here", taken: nil)
    }

    private func tour(
        _ name: String? = "Risserkogel", activity: String = "hike", distanceM: Double? = 12_400,
        ascentM: Double? = 980, photos: UInt32 = 6, notes: UInt32 = 1
    ) -> AttachmentInfo {
        .tour(
            name: name, activity: activity, startedMs: nil, distanceM: distanceM, ascentM: ascentM, photos: photos,
            notes: notes, parts: 7, partsHere: 7, missing: 0, canAdd: 0, file: "here", taken: nil)
    }

    private func message(
        _ attachment: AttachmentInfo?, waiting: UInt32, state: String = "sent"
    ) -> MessageInfo {
        MessageInfo(
            id: "m", fromMe: true, text: "", attachment: attachment, sentAtMs: 0, state: state, reason: "",
            filesWaiting: waiting)
    }

    func testTitleIsTheNameOrWhatItIs() {
        XCTAssertEqual(MessageTexts.title(point()), "Hütte")
        XCTAssertEqual(MessageTexts.title(route(" Runde ")), "Runde")
        XCTAssertEqual(MessageTexts.title(tour()), "Risserkogel")
        XCTAssertEqual(MessageTexts.title(point("")), "Kartenpunkt")
        XCTAssertEqual(MessageTexts.title(point("  ")), "Kartenpunkt")
        XCTAssertEqual(MessageTexts.title(route(" \n")), "Route")
        XCTAssertEqual(MessageTexts.title(tour("  ")), "Tour")
        XCTAssertEqual(MessageTexts.title(tour(nil)), "Tour")
        XCTAssertEqual(MessageTexts.title(image), "📷 Bild")
        XCTAssertEqual(MessageTexts.title(.unknown), "Anhang")
    }

    func testFactsOfATour() {
        XCTAssertEqual(MessageTexts.facts(tour()), "Wandern · 12,4 km · 980 hm · 6 Fotos · 1 Notiz")
        XCTAssertEqual(MessageTexts.facts(tour(activity: "mtb", photos: 1, notes: 2)),
                       "MTB · 12,4 km · 980 hm · 1 Foto · 2 Notizen")
        // Without statistics, and with numbers that round to zero.
        XCTAssertEqual(MessageTexts.facts(tour(distanceM: nil, ascentM: nil, photos: 0, notes: 0)), "Wandern")
        XCTAssertEqual(MessageTexts.facts(tour(distanceM: 49, ascentM: 0.4, photos: 0, notes: 0)), "Wandern")
        XCTAssertEqual(MessageTexts.facts(tour(distanceM: 50, ascentM: 0.5, photos: 0, notes: 0)),
                       "Wandern · 0,1 km · 1 hm")
        XCTAssertEqual(MessageTexts.facts(tour(distanceM: 1_234_560, ascentM: 12_345, photos: 0, notes: 0)),
                       "Wandern · 1.234,6 km · 12.345 hm")
        XCTAssertEqual(MessageTexts.facts(tour(activity: "", distanceM: nil, ascentM: nil)), "6 Fotos · 1 Notiz")
    }

    func testFactsOfARoute() {
        XCTAssertEqual(MessageTexts.facts(route()), "Wandern · 14,2 km · 860 hm")
        XCTAssertEqual(MessageTexts.facts(route(profile: "mtb+hike+mtb", ascentM: nil)), "MTB + Wandern · 14,2 km")
        XCTAssertEqual(MessageTexts.facts(route(profile: "", distanceM: 0, ascentM: 0)), "")
    }

    func testFactsOfAPoint() {
        XCTAssertEqual(MessageTexts.facts(point(address: " Am See 3, Tegernsee ")), "Am See 3, Tegernsee")
        XCTAssertEqual(MessageTexts.facts(point()), "47,61234, 11,80000")
        XCTAssertEqual(MessageTexts.facts(point(address: "  ")), "47,61234, 11,80000")
        XCTAssertEqual(MessageTexts.facts(.point(lat: -0.5, lon: -120.123456, name: "", address: nil)),
                       "-0,50000, -120,12346")
    }

    func testFactsOfOtherKinds() {
        XCTAssertEqual(MessageTexts.facts(image), "")
        XCTAssertEqual(MessageTexts.facts(.unknown), "Diese Version von Trail kann ihn nicht zeigen.")
    }

    /// It is a line in the conversation, see `LiveTexts.note`; there is nothing to load or to count.
    func testALivePosition() {
        let begins = AttachmentInfo.live(begins: true, untilMs: 1, running: true)
        XCTAssertEqual(MessageTexts.title(begins), "Live-Standort")
        XCTAssertEqual(MessageTexts.title(.live(begins: false, untilMs: nil, running: false)), "Live-Standort beendet")
        XCTAssertEqual(MessageTexts.facts(begins), "")
        XCTAssertEqual(MessageTexts.previewTitle(begins, name: "Anna", fromMe: false), "Live-Standort")
        XCTAssertNil(MessageTexts.uploading(message(begins, waiting: 1), waitsForWifi: false))
    }

    func testFileState() {
        XCTAssertNil(MessageTexts.fileState("here", image: true))
        XCTAssertNil(MessageTexts.fileState("here", image: false))
        XCTAssertEqual(MessageTexts.fileState("not_fetched", image: true), "Nicht auf diesem iPhone")
        XCTAssertNil(MessageTexts.fileState("not_fetched", image: false))
        XCTAssertEqual(MessageTexts.fileState("waiting", image: true), "Noch nicht angekommen")
        XCTAssertEqual(MessageTexts.fileState("waiting", image: false), "Noch nicht angekommen")
        XCTAssertEqual(MessageTexts.fileState("loading", image: true), "Bild wird geladen …")
        XCTAssertEqual(MessageTexts.fileState("loading", image: false), "Wird geladen …")
        XCTAssertEqual(MessageTexts.fileState("failed", image: true), "Bild konnte nicht geladen werden")
        XCTAssertEqual(MessageTexts.fileState("failed", image: false), "Konnte nicht geladen werden")
    }

    func testTakenState() {
        XCTAssertEqual(MessageTexts.takenState(missing: 0), "Übernommen")
        XCTAssertEqual(MessageTexts.takenState(missing: 1), "Übernommen – 1 Foto oder Notiz fehlt noch")
        XCTAssertEqual(MessageTexts.takenState(missing: 2), "Übernommen – 2 Fotos oder Notizen fehlen noch")
    }

    func testPartsState() {
        XCTAssertNil(MessageTexts.partsState(here: 0, parts: 0, waitsForWifi: true))
        XCTAssertNil(MessageTexts.partsState(here: 6, parts: 6, waitsForWifi: true))
        XCTAssertEqual(MessageTexts.partsState(here: 3, parts: 6, waitsForWifi: false),
                       "3 von 6 Fotos und Notizen sind da")
        XCTAssertEqual(MessageTexts.partsState(here: 3, parts: 6, waitsForWifi: true),
                       "3 von 6 Fotos und Notizen sind da – der Rest kommt im WLAN")
        XCTAssertEqual(MessageTexts.partsState(here: 0, parts: 1, waitsForWifi: false),
                       "0 von 1 Foto oder Notiz ist da")
    }

    func testUploading() {
        XCTAssertEqual(MessageTexts.uploading(message(image, waiting: 1), waitsForWifi: false), "Wird übertragen …")
        XCTAssertEqual(MessageTexts.uploading(message(image, waiting: 1), waitsForWifi: true), "Wird übertragen …")
        XCTAssertEqual(MessageTexts.uploading(message(tour(), waiting: 3), waitsForWifi: false),
                       "Noch 3 Dateien zu übertragen")
        XCTAssertEqual(MessageTexts.uploading(message(tour(), waiting: 3), waitsForWifi: true),
                       "Noch 3 Dateien zu übertragen – geht im WLAN weiter")
        XCTAssertEqual(MessageTexts.uploading(message(route(), waiting: 1), waitsForWifi: false),
                       "Noch 1 Datei zu übertragen")
        XCTAssertEqual(MessageTexts.uploading(message(route(), waiting: 1), waitsForWifi: true),
                       "Noch 1 Datei zu übertragen – geht im WLAN weiter")

        XCTAssertNil(MessageTexts.uploading(message(tour(), waiting: 0), waitsForWifi: true))
        XCTAssertNil(MessageTexts.uploading(message(tour(), waiting: 3, state: "pending"), waitsForWifi: false))
        XCTAssertNil(MessageTexts.uploading(message(image, waiting: 1, state: "failed"), waitsForWifi: false))
        XCTAssertNil(MessageTexts.uploading(message(nil, waiting: 0), waitsForWifi: false))
    }

    func testLeftOut() {
        XCTAssertNil(MessageTexts.leftOut(0))
        XCTAssertEqual(MessageTexts.leftOut(1), "1 Foto oder Notiz konnte nicht mitgeschickt werden.")
        XCTAssertEqual(MessageTexts.leftOut(2), "2 Fotos oder Notizen konnten nicht mitgeschickt werden.")
    }

    func testNamesOfPeople() {
        XCTAssertEqual(MessageTexts.sentTo("Anna"), "An Anna gesendet")
        XCTAssertEqual(MessageTexts.sentTo(""), "An Unbekannt gesendet")
        XCTAssertEqual(MessageTexts.takenFrom("Anna"), "Übernommen von Anna")
        XCTAssertEqual(MessageTexts.takenFrom(""), "Übernommen von Unbekannt")
        XCTAssertEqual(MessageTexts.sendTour(to: "Anna"), "Tour an Anna senden")
        XCTAssertEqual(MessageTexts.sendRoute(to: "Anna"), "Route an Anna senden")
        XCTAssertEqual(MessageTexts.textGoesAlong("Schau mal"), "Dein Text geht mit: „Schau mal“")
    }

    func testPreviewTitle() {
        XCTAssertEqual(MessageTexts.previewTitle(tour(), name: "Anna", fromMe: false), "Tour von Anna: Risserkogel")
        XCTAssertEqual(MessageTexts.previewTitle(tour(), name: "Anna", fromMe: true), "Deine Tour: Risserkogel")
        XCTAssertEqual(MessageTexts.previewTitle(route(), name: "Anna", fromMe: false), "Route von Anna: Runde")
        XCTAssertEqual(MessageTexts.previewTitle(route(), name: "Anna", fromMe: true), "Deine Route: Runde")
        XCTAssertEqual(MessageTexts.previewTitle(point(), name: "Anna", fromMe: false), "Punkt von Anna: Hütte")
        XCTAssertEqual(MessageTexts.previewTitle(point(" "), name: "Anna", fromMe: true), "Dein Punkt: Kartenpunkt")
        XCTAssertEqual(MessageTexts.previewTitle(tour(nil), name: "", fromMe: false), "Tour von Unbekannt: Tour")
        XCTAssertEqual(MessageTexts.previewTitle(image, name: "Anna", fromMe: false), "Bild von Anna")
        XCTAssertEqual(MessageTexts.previewTitle(image, name: "Anna", fromMe: true), "Dein Bild")
        XCTAssertEqual(MessageTexts.previewTitle(.unknown, name: "Anna", fromMe: false), "Anhang")
    }

    func testImageBox() {
        XCTAssertEqual(MessageTexts.imageBox(width: 4000, height: 3000), CGSize(width: 260, height: 195))
        XCTAssertEqual(MessageTexts.imageBox(width: 3000, height: 4000), CGSize(width: 195, height: 260))
        XCTAssertEqual(MessageTexts.imageBox(width: 100, height: 80), CGSize(width: 100, height: 80))
        XCTAssertEqual(MessageTexts.imageBox(width: 10, height: 4000), CGSize(width: 48, height: 260))
        XCTAssertEqual(MessageTexts.imageBox(width: 40_000, height: 10), CGSize(width: 260, height: 1))
        XCTAssertEqual(MessageTexts.imageBox(width: 0, height: 0), CGSize(width: 260, height: 195))
        XCTAssertEqual(MessageTexts.imageBox(width: 100, height: 0), CGSize(width: 260, height: 195))
    }
}
