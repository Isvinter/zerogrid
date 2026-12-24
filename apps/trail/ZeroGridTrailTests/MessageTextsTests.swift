import XCTest
@testable import ZeroGridTrail

/// The texts and display rules of the messages as Base shows them
/// (`messages.*` in `apps/base/ui/src/i18n/de.ts`, `apps/base/ui/src/messages-logic.ts`).
final class MessageTextsTests: XCTestCase {
    private struct Other: Error {}

    private var berlin: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        calendar.locale = Locale(identifier: "de_DE")
        return calendar
    }

    /// A wall-clock time in Berlin.
    private func at(_ year: Int, _ month: Int, _ day: Int, _ hour: Int, _ minute: Int) -> Date {
        berlin.date(from: DateComponents(year: year, month: month, day: day, hour: hour, minute: minute))!
    }

    private func ms(_ date: Date) -> Int64 {
        Int64((date.timeIntervalSince1970 * 1000).rounded())
    }

    private func chat(
        name: String = "Anna", text: String, attachment: String? = nil, fromMe: Bool = false
    ) -> ChatInfo {
        ChatInfo(
            peer: "p", name: name, lastText: text, lastAttachment: attachment, lastAtMs: 0, lastFromMe: fromMe,
            unread: 0)
    }

    private func message(_ id: String, _ date: Date) -> MessageInfo {
        MessageInfo(
            id: id, fromMe: false, text: id, attachment: nil, sentAtMs: ms(date), state: "sent", reason: "",
            filesWaiting: 0)
    }

    func testDayLabelOverMidnightInBerlin() {
        // 00:30 in Berlin is still the day before in UTC.
        let now = at(2026, 3, 12, 0, 30)
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2026, 3, 12, 0, 5)), now: now, calendar: berlin), "Heute")
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2026, 3, 11, 23, 50)), now: now, calendar: berlin), "Gestern")
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2026, 3, 11, 0, 0)), now: now, calendar: berlin), "Gestern")
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2026, 3, 10, 23, 59)), now: now, calendar: berlin), "10.03.2026")
    }

    func testDayLabelOverTheTurnOfTheYear() {
        let now = at(2027, 1, 1, 0, 10)
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2027, 1, 1, 0, 0)), now: now, calendar: berlin), "Heute")
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2026, 12, 31, 23, 55)), now: now, calendar: berlin), "Gestern")
        XCTAssertEqual(MessageTexts.dayLabel(ms(at(2026, 12, 30, 12, 0)), now: now, calendar: berlin), "30.12.2026")
    }

    func testTimeAndListTime() {
        let now = at(2026, 3, 12, 18, 0)
        XCTAssertEqual(MessageTexts.time(ms(at(2026, 3, 12, 14, 2)), calendar: berlin), "14:02")
        XCTAssertEqual(MessageTexts.time(ms(at(2026, 3, 12, 0, 5)), calendar: berlin), "00:05")
        XCTAssertEqual(MessageTexts.listTime(ms(at(2026, 3, 12, 14, 2)), now: now, calendar: berlin), "14:02")
        XCTAssertEqual(MessageTexts.listTime(ms(at(2026, 3, 11, 14, 2)), now: now, calendar: berlin), "Gestern")
        XCTAssertEqual(MessageTexts.listTime(ms(at(2026, 3, 1, 9, 0)), now: now, calendar: berlin), "01.03.2026")

        // The formatters are kept, but each time zone writes its own clock.
        var utc = berlin
        utc.timeZone = TimeZone(identifier: "UTC")!
        XCTAssertEqual(MessageTexts.time(ms(at(2026, 3, 12, 14, 2)), calendar: utc), "13:02")
        XCTAssertEqual(MessageTexts.time(ms(at(2026, 3, 12, 14, 2)), calendar: berlin), "14:02")
    }

    func testDaysKeepTheOrderAndStartWhereTheLabelChanges() {
        let now = at(2026, 3, 12, 18, 0)
        let a = message("a", at(2026, 3, 9, 10, 0))
        let b = message("b", at(2026, 3, 9, 22, 0))
        let c = message("c", at(2026, 3, 11, 8, 0))
        let d = message("d", at(2026, 3, 12, 0, 1))
        let e = message("e", at(2026, 3, 12, 17, 59))
        XCTAssertEqual(MessageTexts.days([a, b, c, d, e], now: now, calendar: berlin), [
            MessageDay(label: "09.03.2026", messages: [a, b]),
            MessageDay(label: "Gestern", messages: [c]),
            MessageDay(label: "Heute", messages: [d, e]),
        ])
        XCTAssertEqual(MessageTexts.days([], now: now, calendar: berlin), [])
    }

    func testPreviewTakesTheFirstLineAndCutsWholeCharacters() {
        XCTAssertEqual(MessageTexts.preview(chat(text: "Bin am Parkplatz\nKommst du?")), "Bin am Parkplatz")
        XCTAssertEqual(MessageTexts.preview(chat(text: "Oben\r\nunten")), "Oben")
        XCTAssertEqual(MessageTexts.preview(chat(text: "Bin da", fromMe: true)), "Du: Bin da")
        XCTAssertEqual(MessageTexts.preview(chat(text: "")), "")

        let sixty = String(repeating: "a", count: 60)
        XCTAssertEqual(MessageTexts.preview(chat(text: sixty)), sixty)
        XCTAssertEqual(MessageTexts.preview(chat(text: sixty + "b")), sixty + "…")
        XCTAssertEqual(MessageTexts.preview(chat(text: sixty + "b", fromMe: true)), "Du: " + sixty + "…")

        // The 61st character is one family emoji of several scalars: cut as a whole.
        let family = "👨‍👩‍👧‍👦"
        let fiftyNine = String(repeating: "a", count: 59)
        XCTAssertEqual(MessageTexts.preview(chat(text: fiftyNine + family)), fiftyNine + family)
        XCTAssertEqual(MessageTexts.preview(chat(text: sixty + family)), sixty + "…")
        XCTAssertEqual(MessageTexts.preview(chat(text: fiftyNine + family + "b")), fiftyNine + family + "…")
    }

    func testPreviewWithoutTextNamesTheAttachment() {
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "image")), "📷 Bild")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "point")), "📍 Kartenpunkt")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "route")), "Route")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "tour", fromMe: true)), "Du: Tour")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "live")), "📍 Live-Standort")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "live_end")), "Live-Standort beendet")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "unknown")), "Anhang")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "hologram")), "Anhang")
        // The text goes before what comes with it.
        XCTAssertEqual(MessageTexts.preview(chat(text: "Schau mal", attachment: "image")), "Schau mal")
    }

    /// Who did not reach the other one did not miss a call.
    func testAMissedCallOfMineIsPlain() {
        XCTAssertEqual(
            MessageTexts.preview(chat(text: "", attachment: "call_missed", fromMe: true)), "Du: 📞 Anruf")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "call_missed")), "📞 Verpasster Anruf")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "call", fromMe: true)), "Du: 📞 Anruf")
        XCTAssertEqual(MessageTexts.preview(chat(text: "", attachment: "call")), "📞 Anruf")
    }

    func testAMissedCallHints() {
        XCTAssertEqual(
            MessageTexts.hint(chat(name: "Kim", text: "", attachment: "call_missed")), "Kim: 📞 Verpasster Anruf")
    }

    func testBadge() {
        XCTAssertEqual(MessageTexts.badge(0), "")
        XCTAssertEqual(MessageTexts.badge(1), "1")
        XCTAssertEqual(MessageTexts.badge(99), "99")
        XCTAssertEqual(MessageTexts.badge(100), "99+")
    }

    func testName() {
        XCTAssertEqual(MessageTexts.name("Anna"), "Anna")
        XCTAssertEqual(MessageTexts.name(""), "Unbekannt")
    }

    func testPickableLeavesOutUnlistedAndExistingConversations() {
        let contacts = [
            MessageContact(id: "z", name: "Zoe", listed: true),
            MessageContact(id: "a", name: "Anna", listed: true),
            MessageContact(id: "g", name: "Gone", listed: false),
            MessageContact(id: "b", name: "Ben", listed: true),
        ]
        let chats = [
            ChatInfo(
                peer: "a", name: "Anna", lastText: "x", lastAttachment: nil, lastAtMs: 0, lastFromMe: false, unread: 0),
        ]
        // Unlisted and talked-to left out; the order of the core stays (not by name).
        XCTAssertEqual(MessageTexts.pickable(contacts: contacts, chats: chats).map(\.id), ["z", "b"])
        XCTAssertEqual(MessageTexts.pickable(contacts: contacts, chats: []).map(\.id), ["z", "a", "b"])
    }

    func testCanWrite() {
        let contacts = [
            MessageContact(id: "a", name: "Anna", listed: true),
            MessageContact(id: "g", name: "Gone", listed: false),
        ]
        XCTAssertTrue(MessageTexts.canWrite(peer: "a", contacts: contacts))
        XCTAssertFalse(MessageTexts.canWrite(peer: "g", contacts: contacts))
        XCTAssertFalse(MessageTexts.canWrite(peer: "unknown", contacts: contacts))
    }

    func testFailed() {
        XCTAssertEqual(MessageTexts.failed(""), "Nicht gesendet")
        XCTAssertEqual(MessageTexts.failed("unreachable"), "Nicht gesendet")
        XCTAssertEqual(MessageTexts.failed("no_recipient"), "Nicht gesendet – Empfänger nicht erreichbar")
    }

    func testFollows() {
        XCTAssertTrue(MessageTexts.follows(atEnd: true, lastFromMe: true, lastChanged: true))
        XCTAssertTrue(MessageTexts.follows(atEnd: true, lastFromMe: false, lastChanged: true))
        XCTAssertTrue(MessageTexts.follows(atEnd: false, lastFromMe: true, lastChanged: true))
        XCTAssertFalse(MessageTexts.follows(atEnd: false, lastFromMe: false, lastChanged: true))
        // A deletion or pending → sent leaves the last message as it was: the place stays.
        XCTAssertFalse(MessageTexts.follows(atEnd: true, lastFromMe: true, lastChanged: false))
        XCTAssertFalse(MessageTexts.follows(atEnd: true, lastFromMe: false, lastChanged: false))
        XCTAssertFalse(MessageTexts.follows(atEnd: false, lastFromMe: true, lastChanged: false))
        XCTAssertFalse(MessageTexts.follows(atEnd: false, lastFromMe: false, lastChanged: false))
    }

    func testHint() {
        XCTAssertEqual(MessageTexts.hint(chat(text: "Bin am Parkplatz\nBis gleich")), "Anna: Bin am Parkplatz")
        XCTAssertEqual(MessageTexts.hint(chat(text: "Bin da", fromMe: true)), "Anna: Bin da")
        XCTAssertEqual(MessageTexts.hint(chat(name: "", text: "Hallo")), "Unbekannt: Hallo")
        XCTAssertEqual(MessageTexts.hint(chat(text: "", attachment: "image")), "Anna: 📷 Bild")
    }

    func testError() {
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "message_text", message: "text")),
                       "Die Nachricht ist leer oder länger als 4000 Zeichen.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "no_such_contact", message: "contact")),
                       "Dieses Konto gibt es am Server nicht mehr.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "not_signed_in", message: "signed out")),
                       "Melde dich an einem Server an, um Nachrichten zu schreiben.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "attachment_too_large", message: "large")),
                       "Das ist zu groß für eine Nachricht.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "attachment_not_here", message: "not here")),
                       "Dazu fehlt noch eine Datei auf diesem iPhone.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "attachment_damaged", message: "damaged")),
                       "Dieser Anhang ist beschädigt und lässt sich nicht öffnen.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "not_a_takeover", message: "no")),
                       "Das lässt sich nicht übernehmen.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "not_a_picture", message: "no picture")),
                       "Das ist kein Bild, das Trail lesen kann.")
        XCTAssertEqual(MessageTexts.error(CoreError.Failed(code: "contact_id", message: "invalid contact id")),
                       "invalid contact id")
    }

    func testFixedWords() {
        XCTAssertEqual(MessageTexts.title, "Nachrichten")
        XCTAssertEqual(MessageTexts.newMessage, "Neue Nachricht")
        XCTAssertEqual(MessageTexts.pickTitle, "An wen möchtest du schreiben?")
        XCTAssertEqual(MessageTexts.placeholder, "Nachricht …")
        XCTAssertEqual(MessageTexts.you, "Du: ")
        XCTAssertEqual(MessageTexts.empty,
                       "Noch keine Nachrichten. Wähle „Neue Nachricht“, um jemandem an deinem Server zu schreiben.")
    }
}
