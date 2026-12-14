import XCTest
@testable import ZeroGridTrail

/// The texts of the live position. The limits of the ages are those of `ageText` and
/// `stale` in Base (`apps/base/ui/src/live-logic.ts`, `live-logic.test.mjs`).
final class LiveTextsTests: XCTestCase {
    private let now = Date(timeIntervalSince1970: 1_797_250_000)

    /// The time `seconds` before `now`; a negative one is ahead of it.
    private func ago(_ seconds: Double) -> Int64 {
        Int64(((now.timeIntervalSince1970 - seconds) * 1000).rounded())
    }

    private func minutes(_ count: Double) -> Double { count * 60 }

    // MARK: Ages

    func testAgeOfAPosition() {
        let expected: [(Double, String)] = [
            (0, "gerade eben"), (59, "gerade eben"), (59.999, "gerade eben"),
            (60, "vor 1 min"), (119, "vor 1 min"), (minutes(4), "vor 4 min"),
            (minutes(59), "vor 59 min"), (minutes(60) - 1, "vor 59 min"),
            (minutes(60), "vor 1 h"), (minutes(65), "vor 1 h 5 min"), (minutes(120), "vor 2 h"),
            // The clock was set back since.
            (-30, "gerade eben"), (-minutes(90), "gerade eben"),
        ]
        for (seconds, text) in expected {
            XCTAssertEqual(LiveTexts.age(ago(seconds), now: now), text, "\(seconds) s")
        }
    }

    func testAPositionIsOldFromFiveMinutes() {
        XCTAssertFalse(LiveTexts.stale(ago(0), now: now))
        XCTAssertFalse(LiveTexts.stale(ago(4 * 60 + 59), now: now))
        XCTAssertTrue(LiveTexts.stale(ago(minutes(5)), now: now))
        XCTAssertFalse(LiveTexts.stale(ago(-minutes(10)), now: now))
    }

    // MARK: The bar

    func testWhoSeesIt() {
        XCTAssertEqual(LiveTexts.sending(to: "Anna"), "Du sendest deinen Standort an Anna")
        XCTAssertEqual(LiveTexts.sending(to: ""), "Du sendest deinen Standort an Unbekannt")
        XCTAssertNil(LiveTexts.others(recipients: 1))
        XCTAssertEqual(LiveTexts.others(recipients: 2), "und 1 weitere Person")
        XCTAssertEqual(LiveTexts.others(recipients: 3), "und 2 weitere")
        XCTAssertEqual(LiveTexts.sentence(["Anna"]), "Du sendest deinen Standort an Anna")
        XCTAssertEqual(LiveTexts.sentence(["Anna", "Kim"]), "Du sendest deinen Standort an Anna und 1 weitere Person")
        XCTAssertEqual(
            LiveTexts.sentence(["Anna", "Kim", "Jonas"]), "Du sendest deinen Standort an Anna und 2 weitere")
    }

    func testHowLongItStillLasts() {
        XCTAssertEqual(LiveTexts.remaining(nil, now: now), "bis du ausschaltest")
        let expected: [(Double, String)] = [
            (minutes(47), "noch 47 min"),
            // A minute begun counts, so that it begins with the whole time and never says 0.
            (minutes(46) + 1, "noch 47 min"), (minutes(60), "noch 1 h"), (minutes(60) - 1, "noch 1 h"),
            (minutes(59), "noch 59 min"), (minutes(60) + 1, "noch 1 h 1 min"), (minutes(240), "noch 4 h"),
            (1, "noch 1 min"), (0, "noch 1 min"), (-5, "noch 1 min"),
        ]
        for (seconds, text) in expected {
            XCTAssertEqual(LiveTexts.remaining(ago(-seconds), now: now), text, "\(seconds) s")
        }
    }

    func testWhenItWasLastReported() {
        XCTAssertEqual(LiveTexts.lastSent(ago(minutes(2)), now: now), "zuletzt gemeldet vor 2 min")
        XCTAssertEqual(LiveTexts.lastSent(ago(10), now: now), "zuletzt gemeldet gerade eben")
        XCTAssertEqual(LiveTexts.lastSent(nil, now: now), "noch nicht gemeldet")
    }

    func testWhatKeepsItFromBeingReported() {
        func text(_ problem: String, sent: Int64?) -> String? {
            let info = LiveInfo(recipients: ["kim"], beganAtMs: 0, untilMs: nil, lastSentMs: sent, problem: problem)
            return LiveTexts.problem(info, now: now)
        }
        XCTAssertNil(text("", sent: ago(minutes(5))))
        XCTAssertEqual(
            text("unreachable", sent: ago(minutes(5))), "Kein Netz – deine letzte Position ist 5 min alt")
        XCTAssertEqual(
            text("unreachable", sent: ago(minutes(65))), "Kein Netz – deine letzte Position ist 1 h 5 min alt")
        XCTAssertEqual(
            text("unreachable", sent: ago(30)), "Kein Netz – deine letzte Position ist unter 1 min alt")
        XCTAssertEqual(text("unreachable", sent: nil), "Kein Netz – deine Position ist noch nicht gemeldet")
        XCTAssertEqual(
            text("server_full", sent: ago(minutes(5))),
            "Der Server nimmt deinen Standort nicht an – deine letzte Position ist 5 min alt")
    }

    // MARK: The conversation

    private var berlin: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }

    /// 2026-12-14 in Berlin.
    private let halfPastTwo: Int64 = 1_797_255_000_000
    private let halfPastThree: Int64 = 1_797_258_600_000

    func testNotesInTheConversation() {
        func note(_ attachment: AttachmentInfo?, fromMe: Bool = false, name: String = "Kim", at ms: Int64) -> String? {
            let message = MessageInfo(
                id: "m", fromMe: fromMe, text: "", attachment: attachment, sentAtMs: ms, state: "sent", reason: "",
                filesWaiting: 0)
            return LiveTexts.note(message, name: name, calendar: berlin)
        }
        let hour = AttachmentInfo.live(begins: true, untilMs: halfPastThree, running: true)
        let open = AttachmentInfo.live(begins: true, untilMs: nil, running: false)
        let end = AttachmentInfo.live(begins: false, untilMs: nil, running: false)
        XCTAssertEqual(note(hour, at: halfPastTwo), "Kim: Live-Standort gestartet · 14:30, bis 15:30")
        XCTAssertEqual(note(open, at: halfPastTwo), "Kim: Live-Standort gestartet · 14:30, bis zum Ausschalten")
        XCTAssertEqual(note(end, at: halfPastTwo + 42 * 60_000), "Kim: Live-Standort beendet · 15:12")
        XCTAssertEqual(note(hour, fromMe: true, at: halfPastTwo), "Du: Live-Standort gestartet · 14:30, bis 15:30")
        XCTAssertEqual(note(end, fromMe: true, at: halfPastTwo), "Du: Live-Standort beendet · 14:30")
        XCTAssertEqual(note(end, name: "", at: halfPastTwo), "Unbekannt: Live-Standort beendet · 14:30")
        XCTAssertNil(note(nil, at: halfPastTwo))
        XCTAssertNil(note(.unknown, at: halfPastTwo))
    }

    func testTheButtonAtTheName() {
        func person(until: Int64?) -> LivePositionInfo {
            LivePositionInfo(
                user: "kim", name: "Kim", lat: 47.5, lon: 11.5, accuracyM: nil, courseDeg: nil, atMs: ago(minutes(2)),
                untilMs: until)
        }
        let timed = person(until: halfPastThree)
        XCTAssertEqual(LiveTexts.personTitle(timed, now: now), "Live-Standort · vor 2 min")
        XCTAssertEqual(LiveTexts.personDetail(timed, calendar: berlin), "bis 15:30")
        XCTAssertEqual(LiveTexts.personDetail(person(until: nil), calendar: berlin), "bis zum Ausschalten")
        XCTAssertEqual(LiveTexts.personTitle(nil, now: now), "Live-Standort")
        XCTAssertEqual(LiveTexts.personDetail(nil, calendar: berlin), "Noch keine Position")
    }

    /// On the card of a person: "Kim · vor 4 min", and below it how exact and until when.
    func testAPersonOnTheMap() {
        func person(_ name: String, accuracy: Float?) -> LivePositionInfo {
            LivePositionInfo(
                user: "kim", name: name, lat: 47.5, lon: 11.5, accuracyM: accuracy, courseDeg: nil,
                atMs: ago(minutes(4)), untilMs: halfPastThree)
        }
        XCTAssertEqual(LiveTexts.person(person("Kim", accuracy: 12.4), now: now), "Kim · vor 4 min")
        XCTAssertEqual(LiveTexts.person(person("", accuracy: nil), now: now), "Unbekannt · vor 4 min")
        XCTAssertEqual(LiveTexts.facts(person("Kim", accuracy: 12.4), calendar: berlin), "± 12 m · bis 15:30")
        XCTAssertEqual(LiveTexts.facts(person("Kim", accuracy: nil), calendar: berlin), "bis 15:30")
    }

    // MARK: Ends and errors

    func testEnds() {
        XCTAssertEqual(LiveTexts.end("over"), "Dein Live-Standort ist abgelaufen.")
        XCTAssertEqual(
            LiveTexts.end("silent"),
            "Dein Live-Standort ist beendet: 12 Stunden lang konnte nichts gesendet werden.")
        XCTAssertEqual(LiveTexts.end("elsewhere"), "Du sendest deinen Standort jetzt von einem anderen Gerät.")
        XCTAssertEqual(LiveTexts.end("no_recipient"), "Es ist niemand mehr da, der deinen Standort sehen kann.")
        for word in ["", "stopped", "signed_out"] { XCTAssertNil(LiveTexts.end(word), word) }
        XCTAssertEqual(
            LiveTexts.ending, "Beendet. Deine letzte Position ist noch sichtbar, bis wieder Netz da ist.")
    }

    func testErrors() {
        func text(_ code: String) -> String? {
            LiveTexts.error(CoreError.Failed(code: code, message: "broken"))
        }
        XCTAssertEqual(
            text("live_unsupported"),
            "Der Server ist zu alt für den Live-Standort. Bitte den Server aktualisieren.")
        XCTAssertNil(text("live_cancelled"))
        XCTAssertEqual(text("not_signed_in"), "Melde dich an einem Server an, um deinen Standort zu senden.")
        XCTAssertEqual(text("no_such_contact"), "Dieses Konto gibt es am Server nicht mehr.")
        XCTAssertEqual(text("unreachable"), "Server nicht erreichbar")
        XCTAssertEqual(text("storage"), "Unerwarteter Fehler (storage)")
    }

    func testWithoutPermission() {
        XCTAssertEqual(
            LiveTexts.noPermission,
            "Ohne Standortzugriff kann Trail deinen Standort nicht senden. Bitte in den Einstellungen erlauben.")
    }
}
