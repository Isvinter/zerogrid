import XCTest
@testable import ZeroGridTrail

final class SendRuleTests: XCTestCase {
    func testATourWithoutAccountKeepsEverything() {
        for status in [nil, "not_sent", "updates", "sent", "waiting"] as [String?] {
            XCTAssertTrue(SendRule.showsStatus(status, sync: ""))
        }
        XCTAssertTrue(SendRule.counts(inBatch: true, sync: ""))
        XCTAssertFalse(SendRule.counts(inBatch: false, sync: ""))
        XCTAssertTrue(SendRule.sendsFromRow(sync: ""))
        XCTAssertTrue(SendRule.sendsFromTour(sync: "", paired: false))
        XCTAssertEqual(SendRule.title(sync: ""), "An Base senden")
        XCTAssertTrue(SendRule.isMainAction(sync: ""))
    }

    func testASynchronisedTourShowsNoMissingSend() {
        for sync in ["synced", "waiting", "incomplete", "error"] {
            XCTAssertFalse(SendRule.showsStatus(nil, sync: sync))
            XCTAssertFalse(SendRule.showsStatus("not_sent", sync: sync))
            XCTAssertFalse(SendRule.showsStatus("updates", sync: sync))
            XCTAssertFalse(SendRule.counts(inBatch: true, sync: sync))
            XCTAssertFalse(SendRule.sendsFromRow(sync: sync))
            XCTAssertEqual(SendRule.title(sync: sync), "Direkt an Base senden")
            XCTAssertFalse(SendRule.isMainAction(sync: sync))
        }
    }

    func testWhatADirectSendLeftBehindStaysVisible() {
        for status in ["sent", "incomplete", "waiting", "deleted_in_base"] {
            XCTAssertTrue(SendRule.showsStatus(status, sync: "synced"))
        }
    }

    func testDirectSendOfASynchronisedTourNeedsThePairing() {
        XCTAssertTrue(SendRule.sendsFromTour(sync: "synced", paired: true))
        XCTAssertFalse(SendRule.sendsFromTour(sync: "synced", paired: false))
    }
}
