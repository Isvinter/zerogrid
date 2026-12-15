import XCTest
@testable import ZeroGridTrail

/// What a tapped notice of a message opens, whether one is shown while Trail is
/// in front, and which delivered ones go.
final class WakeNoticesTests: XCTestCase {
    private let wake = "0123456789abcdef0123456789abcdef"

    // MARK: Tapping

    func testTapNamesTheChat() {
        let info: [AnyHashable: Any] = [WakeText.wakeKey: wake, WakeText.peerKey: "anna"]
        XCTAssertEqual(WakeNotices.tap(info), .chat("anna"))
    }

    func testTapWithoutPreviewOpensTheList() {
        // The server was not reached: "Neue Nachricht" names nobody.
        XCTAssertEqual(WakeNotices.tap([WakeText.wakeKey: wake]), .list)
        XCTAssertEqual(WakeNotices.tap([WakeText.wakeKey: wake, WakeText.peerKey: ""]), .list)
    }

    func testGuidanceNoticesAreNotOurs() {
        // The notices of the guidance carry no `wake`.
        XCTAssertNil(WakeNotices.tap([:]))
        XCTAssertNil(WakeNotices.tap([WakeText.peerKey: "anna"]))
    }

    // MARK: Trail in front

    func testOpenChatAndVisibleHintShowNothing() {
        XCTAssertFalse(WakeNotices.presents(peer: "anna", openPeer: "anna", hintVisible: false))
        XCTAssertFalse(WakeNotices.presents(peer: "anna", openPeer: nil, hintVisible: true))
        XCTAssertFalse(WakeNotices.presents(peer: nil, openPeer: nil, hintVisible: true))
        XCTAssertFalse(WakeNotices.presents(peer: "anna", openPeer: "ben", hintVisible: true))
    }

    func testCoveredHintShowsABanner() {
        XCTAssertTrue(WakeNotices.presents(peer: "anna", openPeer: nil, hintVisible: false))
        // Another conversation is open.
        XCTAssertTrue(WakeNotices.presents(peer: "anna", openPeer: "ben", hintVisible: false))
        // "Neue Nachricht" names nobody, so no open conversation is its own.
        XCTAssertTrue(WakeNotices.presents(peer: nil, openPeer: "ben", hintVisible: false))
    }

    // MARK: Tidying

    private func notice(_ id: String, _ peer: String?, at ms: Int64) -> WakeNotices.Notice {
        WakeNotices.Notice(id: id, peer: peer, dateMs: ms)
    }

    func testReadChatClearsItsNotices() {
        let notices = [notice("1", "anna", at: 1_000), notice("2", "ben", at: 1_000), notice("3", "anna", at: 1_500)]
        let gone = WakeNotices.outdated(notices, unread: ["anna": 0, "ben": 2], lastOkMs: 2_000)
        XCTAssertEqual(gone, ["1", "3"])
    }

    func testNoticeNewerThanTheRoundStays() {
        // The message came after the last good round: the conversation reads 0 only
        // because this phone does not have it yet.
        let notices = [notice("1", "anna", at: 2_500)]
        XCTAssertEqual(WakeNotices.outdated(notices, unread: ["anna": 0], lastOkMs: 2_000), [])
        // Never a round: nothing is known.
        XCTAssertEqual(WakeNotices.outdated([notice("1", "anna", at: 1_000)], unread: ["anna": 0], lastOkMs: nil), [])
    }

    func testUnknownConversationKeepsItsNotices() {
        // A conversation this phone does not know yet has no count.
        let notices = [notice("1", "carla", at: 1_000)]
        XCTAssertEqual(WakeNotices.outdated(notices, unread: ["anna": 0], lastOkMs: 2_000), [])
    }

    func testNewMessageNoticesGoInFront() {
        // Asked only while Trail is in front, where the list shows everything.
        let notices = [notice("1", nil, at: 3_000), notice("2", "anna", at: 1_000)]
        XCTAssertEqual(WakeNotices.outdated(notices, unread: ["anna": 1], lastOkMs: nil), ["1"])
    }
}
