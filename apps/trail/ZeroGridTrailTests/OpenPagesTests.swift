import XCTest
@testable import ZeroGridTrail

/// The pages over the sheet and what a tapped notice waits for.
@MainActor
final class OpenPagesTests: XCTestCase {
    /// What waits to be run later, with its delay; `lookAgain()` runs it.
    private var due: [(delay: TimeInterval, work: @MainActor @Sendable () -> Void)] = []
    private lazy var pages = OpenPages { [unowned self] delay, work in self.due.append((delay, work)) }
    /// How often each page was told to close, by its name.
    private var closes: [String: Int] = [:]
    private var opened: [String] = []

    private func open(_ kind: OpenPages.Kind, _ name: String) -> UUID {
        pages.opened(kind) { [unowned self] in self.closes[name, default: 0] += 1 }
    }

    private func tap(_ peer: String) {
        pages.whenFree { [unowned self] in self.opened.append(peer) }
    }

    /// The time for another look has come.
    private func lookAgain() {
        let now = due
        due = []
        now.forEach { $0.work() }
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

    // MARK: Fixes after the review

    func testOpenAlertHoldsTheChatBackAndIsAskedAgain() {
        var alert = true
        pages.blocked = { alert }
        let stats = open(.look, "stats")
        tap("anna")
        // An alert is like input: nothing closes under it.
        XCTAssertEqual(closes, [:])
        XCTAssertEqual(due.map(\.delay), [OpenPages.lookAgain])
        // Asked again, once at a time, while it stands.
        pages.recheck()
        XCTAssertEqual(due.count, 1)
        lookAgain()
        XCTAssertEqual(due.count, 1)
        XCTAssertEqual(opened, [])
        // Nobody tells when it goes: the next look finds it gone.
        alert = false
        lookAgain()
        XCTAssertEqual(closes, ["stats": 1])
        pages.closed(stats)
        XCTAssertEqual(opened, ["anna"])
        XCTAssertTrue(due.isEmpty, "no more looks without a waiting tap")
    }

    func testNoLookAgainWithoutATap() {
        pages.blocked = { true }
        pages.recheck()
        _ = open(.look, "stats")
        XCTAssertTrue(due.isEmpty)
    }

    func testCameraHandingOverToThePicturesHoldsTheChatBack() {
        // As ChatPage does: the camera is a page; when it took a picture, the page with
        // the pictures follows it only once the camera has gone. Meanwhile the
        // conversation holds the tap back itself (`ChatOverlay.holdsTap`).
        var hold: UUID? = pages.opened(.input) {}
        let camera = open(.input, "camera")
        tap("ben")
        // The picture is taken: the camera goes, the pictures wait in `next`.
        pages.closed(camera)
        XCTAssertEqual(opened, [], "the pictures taken would be lost")
        // The pictures appear; the hand-over is over.
        let pictures = open(.input, "pictures")
        if let id = hold {
            hold = nil
            pages.closed(id)
        }
        XCTAssertEqual(opened, [])
        pages.closed(pictures)
        XCTAssertEqual(opened, ["ben"])
    }

    func testAccountChangeDropsTheWaitingTap() {
        let note = open(.input, "note")
        tap("anna")
        pages.cancel()
        pages.closed(note)
        XCTAssertEqual(opened, [])
        // A tap of the new account works.
        tap("ben")
        XCTAssertEqual(opened, ["ben"])
    }

    func testLookPageThatStaysIsAskedAgainByTheNextTap() {
        // Its `dismiss` had no effect.
        _ = open(.look, "stats")
        tap("anna")
        tap("ben")
        XCTAssertEqual(closes, ["stats": 2])
        XCTAssertEqual(opened, [])
    }

    func testTapHoldHoldsUntilReleasedAndOnlyOnce() {
        let hold = TapHold()
        hold.take(pages)
        hold.take(pages)
        tap("anna")
        XCTAssertEqual(opened, [])
        XCTAssertTrue(pages.coversHint)
        hold.release()
        XCTAssertEqual(opened, ["anna"], "taken twice, released once")
        hold.release()
        // It can be taken again.
        hold.take(pages)
        tap("ben")
        XCTAssertEqual(opened, ["anna"])
        hold.release()
        XCTAssertEqual(opened, ["anna", "ben"])
    }

    func testTapHoldWithoutPagesHoldsNothing() {
        let hold = TapHold()
        hold.take(nil)
        tap("anna")
        XCTAssertEqual(opened, ["anna"])
        hold.release()
    }

    func testTapHoldOfAConversationGoneForGoodIsReleased() {
        // The conversation took the hold while the camera covered it and went for good
        // without appearing again: its state, and the hold with it, is dropped.
        var hold: TapHold? = TapHold()
        hold?.take(pages)
        tap("anna")
        hold = nil
        XCTAssertNil(hold)
        // On the main queue, as it may go from any thread.
        let released = expectation(description: "released")
        DispatchQueue.main.async { released.fulfill() }
        wait(for: [released], timeout: 2)
        XCTAssertEqual(opened, ["anna"])
        XCTAssertFalse(pages.coversHint)
    }

    func testTapHoldNeverTakenChangesNothingWhenDropped() {
        _ = open(.input, "note")
        var hold: TapHold? = TapHold()
        tap("anna")
        hold = nil
        XCTAssertNil(hold)
        let turned = expectation(description: "main queue turned")
        DispatchQueue.main.async { turned.fulfill() }
        wait(for: [turned], timeout: 2)
        XCTAssertEqual(opened, [])
        XCTAssertTrue(pages.coversHint)
    }
}
