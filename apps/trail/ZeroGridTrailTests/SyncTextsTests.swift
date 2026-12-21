import XCTest
@testable import ZeroGridTrail

final class SyncTextsTests: XCTestCase {
    private let body = "Die Körperdaten auf diesem iPhone liegen nicht sicher lesbar am Server und gehen dabei verloren."

    private func unsynced(tours: UInt64 = 0, body: Bool = false) -> UnsyncedInfo {
        UnsyncedInfo(tours: tours, media: 0, routes: 0, gear: 0, modules: 0, lists: 0, messages: 0, body: body)
    }

    func testNothingMissingIsEmpty() {
        XCTAssertEqual(SyncTexts.unsynced(unsynced()), "")
    }

    func testToursAloneKeepTheirSentence() {
        XCTAssertEqual(SyncTexts.unsynced(unsynced(tours: 2)), "Noch nicht am Server: 2 Touren. Das geht dabei verloren.")
    }

    func testBodyDataStandAloneWhenNothingElseIsMissing() {
        XCTAssertEqual(SyncTexts.unsynced(unsynced(body: true)), body)
    }

    func testBodyDataComeAfterTheTours() {
        XCTAssertEqual(
            SyncTexts.unsynced(unsynced(tours: 1, body: true)),
            "Noch nicht am Server: 1 Tour. Das geht dabei verloren. \(body)")
    }
}
