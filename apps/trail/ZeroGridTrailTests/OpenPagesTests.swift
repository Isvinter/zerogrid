import XCTest
@testable import ZeroGridTrail

/// The pages over the sheet and what a tapped notice waits for.
@MainActor
final class OpenPagesTests: XCTestCase {
    private lazy var pages = OpenPages()
    /// How often each page was told to close, by its name.
    private var closes: [String: Int] = [:]
    private var opened: [String] = []

    private func open(_ kind: OpenPages.Kind, _ name: String) -> UUID {
        pages.opened(kind) { [unowned self] in self.closes[name, default: 0] += 1 }
    }

    private func tap(_ peer: String) {
        pages.whenFree { [unowned self] in self.opened.append(peer) }
    }

    func testNothingOpenOpensAtOnce() {
        tap("anna")
        XCTAssertEqual(opened, ["anna"])
        XCTAssertFalse(pages.coversHint)
    }

    func testLookPagesCloseAtOnce() {
        let stats = open(.look, "stats")
        XCTAssertTrue(pages.coversHint)
        tap("anna")
        XCTAssertEqual(closes, ["stats": 1])
        // Only once the page went: a page presented while another goes away is dropped.
        XCTAssertEqual(opened, [])
        pages.recheck()
        XCTAssertEqual(closes, ["stats": 1], "asked once only")
        pages.closed(stats)
        XCTAssertEqual(opened, ["anna"])
        XCTAssertFalse(pages.coversHint)
    }

    func testNestedLookPagesCloseFromOutside() {
        let photo = open(.look, "photo")
        let map = open(.look, "map")
        tap("anna")
        // The outer one takes the nested one along.
        XCTAssertEqual(closes, ["photo": 1])
        pages.closed(map)
        pages.closed(photo)
        XCTAssertEqual(opened, ["anna"])
        XCTAssertEqual(closes, ["photo": 1])
    }

    func testInputPageHoldsTheChatBack() {
        let camera = open(.input, "camera")
        tap("anna")
        XCTAssertEqual(closes, [:], "nothing typed or taken may be lost")
        XCTAssertEqual(opened, [])
        pages.recheck()
        XCTAssertEqual(opened, [])
        pages.closed(camera)
        XCTAssertEqual(opened, ["anna"])
    }

    func testInputInsideALookPageHoldsItOpen() {
        // "Senden an …" over a photo.
        let photo = open(.look, "photo")
        let sendTo = open(.input, "send")
        tap("anna")
        XCTAssertEqual(closes, [:])
        pages.closed(sendTo)
        XCTAssertEqual(closes, ["photo": 1])
        XCTAssertEqual(opened, [])
        pages.closed(photo)
        XCTAssertEqual(opened, ["anna"])
    }

    func testVoiceNoteHoldsTheChatBack() {
        var speaking = true
        pages.blocked = { speaking }
        tap("anna")
        XCTAssertEqual(opened, [])
        pages.recheck()
        XCTAssertEqual(opened, [])
        speaking = false
        pages.recheck()
        XCTAssertEqual(opened, ["anna"])
        pages.recheck()
        XCTAssertEqual(opened, ["anna"], "a job runs once")
    }

    func testVoiceNoteKeepsLookPagesOpen() {
        // Nothing closes while it is not yet time to open.
        var speaking = true
        pages.blocked = { speaking }
        let stats = open(.look, "stats")
        tap("anna")
        XCTAssertEqual(closes, [:])
        speaking = false
        pages.recheck()
        XCTAssertEqual(closes, ["stats": 1])
        pages.closed(stats)
        XCTAssertEqual(opened, ["anna"])
    }

    func testOnlyTheLastTapCounts() {
        let note = open(.input, "note")
        tap("anna")
        tap("ben")
        pages.closed(note)
        XCTAssertEqual(opened, ["ben"])
    }

    func testMessagePagesCoverTheHintButHoldNothing() {
        let messages = pages.openedMessages()
        XCTAssertTrue(pages.coversHint)
        XCTAssertFalse(pages.coversChat)
        tap("anna")
        // There the conversation is switched.
        XCTAssertEqual(opened, ["anna"])
        let camera = open(.input, "camera")
        XCTAssertTrue(pages.coversChat)
        pages.closed(camera)
        pages.closed(messages)
        XCTAssertFalse(pages.coversHint)
    }

    func testPageClosedTwiceOrUnknownChangesNothing() {
        let stats = open(.look, "stats")
        pages.closed(stats)
        pages.closed(stats)
        pages.closed(UUID())
        XCTAssertFalse(pages.coversHint)
    }
}
