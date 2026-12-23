import XCTest
@testable import ZeroGridTrail

/// The lines of voice calls in a conversation, worded as Base shows them
/// (`callLine` in `apps/base/ui/src/messages-logic.ts`), with the time behind.
final class CallTextsTests: XCTestCase {
    private var berlin: Calendar {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "Europe/Berlin")!
        return calendar
    }

    /// 2026-12-14, 14:30 in Berlin.
    private let halfPastTwo: Int64 = 1_797_255_000_000

    private func note(_ attachment: AttachmentInfo?, fromMe: Bool) -> String? {
        let message = MessageInfo(
            id: "m", fromMe: fromMe, text: "", attachment: attachment, sentAtMs: halfPastTwo, state: "sent",
            reason: "", filesWaiting: 0)
        return CallTexts.note(message, calendar: berlin)
    }

    /// The line of a call, one's own and the other's.
    private func check(
        _ outcome: String, _ durationS: UInt32? = nil, own: String, other: String, line: UInt = #line
    ) {
        let call = AttachmentInfo.call(outcome: outcome, durationS: durationS)
        XCTAssertEqual(note(call, fromMe: true), own, "own", line: line)
        XCTAssertEqual(note(call, fromMe: false), other, "other", line: line)
    }

    func testAnAnsweredCallSaysHowLong() {
        check("answered", 272, own: "Anruf · 4:32 min · 14:30", other: "Anruf · 4:32 min · 14:30")
        check("answered", own: "Anruf · 14:30", other: "Anruf · 14:30")
        check("answered", 3_599, own: "Anruf · 59:59 min · 14:30", other: "Anruf · 59:59 min · 14:30")
        check("answered", 3_872, own: "Anruf · 1:04:32 h · 14:30", other: "Anruf · 1:04:32 h · 14:30")
    }

    func testACallNobodyTookIsMissedByTheOneCalled() {
        for outcome in ["no_answer", "cancelled", "busy"] {
            check(outcome, own: "Anruf · nicht angenommen · 14:30", other: "Verpasster Anruf · 14:30")
        }
    }

    func testADeclinedCall() {
        check("declined", own: "Anruf · abgelehnt · 14:30", other: "Anruf abgelehnt · 14:30")
    }

    func testAFailedAndAnUnknownOutcome() {
        check("failed", own: "Anruf · fehlgeschlagen · 14:30", other: "Anruf · fehlgeschlagen · 14:30")
        check("hologram", own: "Anruf · 14:30", other: "Anruf · 14:30")
    }

    func testOtherMessagesAreNoCallLines() {
        XCTAssertNil(note(nil, fromMe: false))
        XCTAssertNil(note(.unknown, fromMe: false))
        XCTAssertNil(note(.live(begins: false, untilMs: nil, running: false), fromMe: true))
    }

    func testClock() {
        XCTAssertEqual(CallTexts.clock(0), "0:00")
        XCTAssertEqual(CallTexts.clock(59), "0:59")
        XCTAssertEqual(CallTexts.clock(272), "4:32")
        XCTAssertEqual(CallTexts.clock(3_599), "59:59")
        XCTAssertEqual(CallTexts.clock(3_600), "1:00:00")
        XCTAssertEqual(CallTexts.clock(3_872), "1:04:32")
    }

    /// The page redraws exactly when a second is full, where the difference of two dates may
    /// fall just short of it.
    func testTheTimeOfACallCountsFullSeconds() {
        let since = Date(timeIntervalSinceReferenceDate: 820_000_000.123_456_7)
        for second in 0..<200 {
            let now = since.addingTimeInterval(Double(second))
            XCTAssertEqual(CallTexts.lasting(since: since, now: now), CallTexts.clock(second))
            XCTAssertEqual(CallTexts.lasting(since: since, now: now.addingTimeInterval(-1e-6)), CallTexts.clock(second))
            XCTAssertEqual(CallTexts.lasting(since: since, now: now.addingTimeInterval(0.9)), CallTexts.clock(second))
        }
        XCTAssertEqual(CallTexts.lasting(since: since, now: since.addingTimeInterval(-5)), "0:00")
    }

    func testTheWordsWithAName() {
        XCTAssertEqual(CallTexts.callLabel("Kim"), "Kim anrufen")
        XCTAssertEqual(CallTexts.with("Kim"), "Gespräch mit Kim")
        XCTAssertEqual(CallTexts.noMicrophone("Kim"), "Kein Zugriff auf das Mikrofon: Kim hört dich nicht.")
    }
}
